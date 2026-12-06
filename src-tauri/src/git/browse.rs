//! Browsing side B of a kept comparison (T180, the Files tab's "All"): its
//! folders, a few at a time, and the content of a file the comparison
//! didn't list as changed.
//!
//! Everything comes from the trees the file list was computed from, never
//! from the disk and never from the repository's own tree objects: a
//! revision side's trees from the checked copies in [`Trees`], a worktree
//! side's from its snapshot. So a folder shows exactly what the comparison
//! saw, and the repository can't swap a tree under the same id (see
//! [`changes`](super::changes)). An ignored file, an untracked folder that
//! holds a `.git` entry and a file with more than one name (hard link) are
//! never in a worktree side's tree, so they can't be listed or read.
//!
//! A file's content is read like a changed file's (see
//! [`Comparison::read`]): from the object store, checked against its id,
//! or again from disk through folder handles when the snapshot found it
//! there and still hashes to that id.
//!
//! [`Trees`]: super::Trees

use super::{
    Blob, ChangeKind, ChangedFile, Comparison, FileContent, Request, escape, file_id, is_oid,
    label, request, split_nul, submodule_commit,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Most entries one folder's listing returns; past it, the first ones in
/// git's order, and the listing says it was cut short.
pub const MAX_FOLDER_ENTRIES: usize = 10_000;
/// Most entries one call returns, all its folders together: the folders
/// past it are cut short too (or come back empty and cut short).
pub const MAX_ENTRIES_PER_CALL: usize = 50_000;
/// Most folders one call may ask for.
pub const MAX_FOLDERS_PER_CALL: usize = 500;
/// Most folders B's tree may have to be browsed: past it, browsing is an
/// error (a repository that large is better read in an editor).
pub const MAX_FOLDERS: usize = 500_000;

/// B's folders by path, as git stores it (`""` for the top), with their
/// tree ids.
pub struct Folders {
    trees: HashMap<Vec<u8>, String>,
}

/// What an entry of a folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Folder,
    File,
    Symlink,
    Submodule,
}

/// One entry of a folder of B: a folder, or a file the comparison didn't
/// list as changed. The page gets its id (as [`ChangedFile::id`] makes it)
/// and its path's label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub kind: EntryKind,
    /// Path in B, as git stores it.
    pub path: Vec<u8>,
}

impl Serialize for FolderEntry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct ForPage {
            kind: EntryKind,
            id: String,
            path: String,
        }
        ForPage {
            kind: self.kind,
            id: file_id(None, &self.path),
            path: label(&self.path),
        }
        .serialize(serializer)
    }
}

/// One folder of B, as [`Comparison::folder_entries`] lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderListing {
    /// The folder's id, as the page asked for it.
    pub folder: String,
    /// Its folders and unchanged files, in git's order. Changed files are
    /// left out: the comparison's list has them.
    pub entries: Vec<FolderEntry>,
    /// Past [`MAX_FOLDER_ENTRIES`] or [`MAX_ENTRIES_PER_CALL`]: only the
    /// first entries are here.
    pub cut_short: bool,
    /// B has no such folder (e.g. it was asked for after a Refresh).
    pub missing: bool,
}

/// How much one call of [`Comparison::folder_entries`] lists.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Folders asked for.
    pub folders: usize,
    /// Entries of one folder.
    pub per_folder: usize,
    /// Entries of all its folders together.
    pub per_call: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            folders: MAX_FOLDERS_PER_CALL,
            per_folder: MAX_FOLDER_ENTRIES,
            per_call: MAX_ENTRIES_PER_CALL,
        }
    }
}

/// One record of a git tree object.
struct Record {
    mode: String,
    name: Vec<u8>,
    oid: String,
}

impl Comparison {
    /// The folders and unchanged files of B's folders `folders`, each named
    /// by its id: a folder's path in B as [`ChangedFile::id`] makes it, `""`
    /// for the top. One request (see [`request`]): a listing's deadline.
    pub fn folder_entries(&self, folders: &[String]) -> Result<Vec<FolderListing>, String> {
        request::scoped(Request::Listing, || {
            self.list_folders(folders, Limits::default())
        })
    }

    /// The content of B's file with this id, a file the comparison didn't
    /// list as changed (so A has the same). Any other id is refused: a
    /// changed file (see [`file_contents`](Self::file_contents)), a folder,
    /// or a path B's tree doesn't have. One request: a preview's deadline.
    pub fn unchanged_file(&self, id: &str) -> Result<FileContent, String> {
        request::scoped(Request::Preview, || self.read_unchanged(id))
    }

    /// [`folder_entries`](Self::folder_entries), inside its request.
    pub(crate) fn list_folders(
        &self,
        ids: &[String],
        limits: Limits,
    ) -> Result<Vec<FolderListing>, String> {
        if ids.len() > limits.folders {
            return Err(format!(
                "asked for {} folders at once; at most {}",
                ids.len(),
                limits.folders
            ));
        }
        self.trees.keep()?;
        self.b.keep_snapshot()?;
        // A git error may come from a temporary folder removed meanwhile:
        // `explain` says so. A refusal is said as it is.
        let explain = |e| self.explain(e);
        let folders = self.folders().map_err(explain)?;
        // Each folder's tree id, for the folders B has.
        let found: Vec<Option<&String>> = ids
            .iter()
            .map(|id| path_of_id(id).and_then(|path| folders.trees.get(&path)))
            .collect();
        let oids: Vec<&str> = found.iter().flatten().map(|oid| oid.as_str()).collect();
        let mut trees = self.read_trees(&oids).map_err(explain)?.into_iter();
        let changed = self.changed_in_b();
        let mut budget = limits.per_call;
        let mut listings = Vec::with_capacity(ids.len());
        for (id, oid) in ids.iter().zip(&found) {
            if oid.is_none() {
                listings.push(FolderListing {
                    folder: id.clone(),
                    entries: Vec::new(),
                    cut_short: false,
                    missing: true,
                });
                continue;
            };
            // `read_trees` answers each id it was given, in order.
            let records = trees.next().ok_or("git cat-file answered too few trees")?;
            let dir = path_of_id(id).unwrap_or_default();
            let mut entries = Vec::new();
            let mut cut_short = false;
            for record in records {
                let path = join(&dir, &record.name);
                let kind = entry_kind(&record.mode, &path)?;
                if kind != EntryKind::Folder && changed.contains(path.as_slice()) {
                    continue;
                }
                if entries.len() == limits.per_folder.min(budget) {
                    cut_short = true;
                    break;
                }
                entries.push(FolderEntry { kind, path });
            }
            budget -= entries.len();
            listings.push(FolderListing {
                folder: id.clone(),
                entries,
                cut_short,
                missing: false,
            });
        }
        Ok(listings)
    }

    /// [`unchanged_file`](Self::unchanged_file), inside its request.
    fn read_unchanged(&self, id: &str) -> Result<FileContent, String> {
        let refused = || format!("{id:?} is not an unchanged file of this comparison");
        let path = path_of_id(id)
            .filter(|p| !p.is_empty())
            .ok_or_else(refused)?;
        if self.changed_in_b().contains(path.as_slice()) {
            return Err(refused());
        }
        self.view
            .mark_in_use()
            .map_err(|_| super::snapshot_gone())?;
        self.trees.keep()?;
        self.b.keep_snapshot()?;
        let (dir, name) = match path.iter().rposition(|b| *b == b'/') {
            Some(cut) => (&path[..cut], &path[cut + 1..]),
            None => (&path[..0], &path[..]),
        };
        let explain = |e| self.explain(e);
        let folders = self.folders().map_err(explain)?;
        let tree = folders.trees.get(dir).ok_or_else(refused)?;
        let records = self
            .read_trees(&[tree])
            .map_err(explain)?
            .pop()
            .unwrap_or_default();
        let record = records
            .into_iter()
            .find(|r| r.name == name)
            .ok_or_else(refused)?;
        match entry_kind(&record.mode, &path)? {
            EntryKind::Folder => Err(refused()),
            EntryKind::Submodule => Ok(submodule_commit(&record.oid)),
            EntryKind::File | EntryKind::Symlink => {
                let blob = Blob {
                    mode: record.mode,
                    oid: record.oid,
                };
                self.read(&self.b, &blob, &path).map_err(explain)
            }
        }
    }

    /// B's paths in the comparison's list: a changed file is shown from
    /// there, never as an unchanged one.
    fn changed_in_b(&self) -> HashSet<&[u8]> {
        self.files
            .iter()
            .filter(|f| f.kind != ChangeKind::Deleted)
            .map(|f: &ChangedFile| f.path.as_slice())
            .collect()
    }

    /// B's folders, listed once per comparison, when first needed.
    fn folders(&self) -> Result<Arc<Folders>, String> {
        let mut kept = self
            .folders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(folders) = kept.as_ref() {
            return Ok(folders.clone());
        }
        let out = self
            .trees
            .git(self.alternates.as_ref())
            .args([
                "ls-tree",
                "-r",
                "-d",
                "-z",
                "--end-of-options",
                &self.b.tree,
            ])
            .run()?;
        let mut trees = HashMap::new();
        trees.insert(Vec::new(), self.b.tree.clone());
        // "<mode> tree <oid>\t<path>"
        for record in split_nul(&out) {
            let bad = || format!("unexpected git ls-tree output: {:?}", label(record));
            let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
            let meta = std::str::from_utf8(&record[..tab]).map_err(|_| bad())?;
            let ["040000", "tree", oid] = meta.split(' ').collect::<Vec<_>>()[..] else {
                return Err(bad());
            };
            if !is_oid(oid) {
                return Err(bad());
            }
            if trees.len() >= MAX_FOLDERS {
                return Err(format!(
                    "B has more than {MAX_FOLDERS} folders: too many to browse"
                ));
            }
            trees.insert(record[tab + 1..].to_vec(), oid.to_owned());
        }
        let folders = Arc::new(Folders { trees });
        *kept = Some(folders.clone());
        Ok(folders)
    }

    /// The records of the trees `oids`, in order, read from the kept trees
    /// (see [`Trees`](super::Trees)) in one `git cat-file --batch`.
    fn read_trees(&self, oids: &[&str]) -> Result<Vec<Vec<Record>>, String> {
        if oids.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(bad) = oids.iter().find(|oid| !is_oid(oid)) {
            return Err(format!("unexpected tree id: {bad:?}"));
        }
        let input: String = oids.iter().map(|oid| format!("{oid}\n")).collect();
        let out = self
            .trees
            .git(self.alternates.as_ref())
            .args(["cat-file", "--batch"])
            .stdin(input.into_bytes())
            .run()?;
        let mut rest = out.as_slice();
        let mut trees = Vec::with_capacity(oids.len());
        for oid in oids {
            let (content, after) = next_tree(rest, oid)?;
            trees.push(parse_tree(content, oid.len() / 2)?);
            rest = after;
        }
        if !rest.is_empty() {
            return Err("unexpected git cat-file output after the last tree".to_owned());
        }
        Ok(trees)
    }
}

/// The path that a page id names (see [`ChangedFile::id`]): `None` unless
/// the id is exactly the one [`file_id`] makes for one path, so a rename's
/// id, a stray `\` or a byte written in another way is refused. `""` is the
/// top folder.
pub(crate) fn path_of_id(id: &str) -> Option<Vec<u8>> {
    let mut path = Vec::with_capacity(id.len());
    let mut bytes = id.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => match bytes.next()? {
                b'\\' => path.push(b'\\'),
                b'x' => {
                    let hex = [bytes.next()?, bytes.next()?];
                    let hex = std::str::from_utf8(&hex).ok()?;
                    path.push(u8::from_str_radix(hex, 16).ok()?);
                }
                _ => return None,
            },
            0 => return None,
            other => path.push(other),
        }
    }
    let valid = path.is_empty()
        || path
            .split(|b| *b == b'/')
            .all(|part| !matches!(part, b"" | b"." | b".."));
    (valid && escape(&path, true) == id).then_some(path)
}

/// `dir/name`, or `name` at the top.
fn join(dir: &[u8], name: &[u8]) -> Vec<u8> {
    if dir.is_empty() {
        return name.to_vec();
    }
    let mut path = Vec::with_capacity(dir.len() + 1 + name.len());
    path.extend_from_slice(dir);
    path.push(b'/');
    path.extend_from_slice(name);
    path
}

/// What a tree record with git mode `mode` is.
fn entry_kind(mode: &str, path: &[u8]) -> Result<EntryKind, String> {
    match mode {
        "40000" | "040000" => Ok(EntryKind::Folder),
        "100644" | "100755" => Ok(EntryKind::File),
        "120000" => Ok(EntryKind::Symlink),
        "160000" => Ok(EntryKind::Submodule),
        _ => Err(format!("unexpected git mode {mode:?} for {}", label(path))),
    }
}

/// The content of the tree `oid` at the start of `out` (`git cat-file
/// --batch`: "<oid> tree <size>\n<content>\n"), and what follows it.
fn next_tree<'a>(out: &'a [u8], oid: &str) -> Result<(&'a [u8], &'a [u8]), String> {
    let bad = || format!("unexpected git cat-file output for tree {oid}");
    let newline = out.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
    let header = std::str::from_utf8(&out[..newline]).map_err(|_| bad())?;
    let [found, "tree", size] = header.split(' ').collect::<Vec<_>>()[..] else {
        return Err(bad());
    };
    let size: usize = size.parse().map_err(|_| bad())?;
    if found != oid {
        return Err(bad());
    }
    let start = newline + 1;
    let end = start.checked_add(size).ok_or_else(bad)?;
    if out.len() <= end || out[end] != b'\n' {
        return Err(bad());
    }
    Ok((&out[start..end], &out[end + 1..]))
}

/// The records of a git tree object: "<mode> <name>\0" then the entry's id,
/// `hash_len` raw bytes, for each.
fn parse_tree(mut content: &[u8], hash_len: usize) -> Result<Vec<Record>, String> {
    let bad = || "unexpected git tree content".to_owned();
    let mut records = Vec::new();
    while !content.is_empty() {
        let space = content.iter().position(|b| *b == b' ').ok_or_else(bad)?;
        let mode = std::str::from_utf8(&content[..space]).map_err(|_| bad())?;
        let rest = &content[space + 1..];
        let nul = rest.iter().position(|b| *b == 0).ok_or_else(bad)?;
        let name = &rest[..nul];
        let rest = &rest[nul + 1..];
        if rest.len() < hash_len || name.is_empty() || name.contains(&b'/') {
            return Err(bad());
        }
        let oid: String = rest[..hash_len]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        records.push(Record {
            mode: mode.to_owned(),
            name: name.to_vec(),
            oid,
        });
        content = &rest[hash_len..];
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_names_one_path_only_when_file_id_makes_it() {
        for path in [
            &b""[..],
            b"a",
            b"src/main.rs",
            b"a\\b",
            b"caf\xC3\xA9",
            b"x\xFFy",
        ] {
            let id = file_id(None, path);
            assert_eq!(path_of_id(&id).as_deref(), Some(path), "{id:?}");
        }
        for id in [
            "a\0b",       // a rename's id
            "a\\b",       // a stray `\`
            "\\x41",      // "A" written another way
            "\\xff",      // lowercase hex
            "\\xC3\\xA9", // UTF-8 written as bytes
            "\\x4",       // cut short
            "/a",
            "a/",
            "a//b",
            "./a",
            "a/../b",
            "..",
        ] {
            assert_eq!(path_of_id(id), None, "{id:?}");
        }
    }

    /// The page finds the folders of a changed file from its id (see
    /// `folderIdsOf` in `src/fileTree.ts`): every `/` stays as it is, so
    /// the part of an id before a `/` is that folder's id, and a rename's
    /// id holds its path after its NUL.
    #[test]
    fn a_files_id_starts_with_its_folders_ids() {
        for path in [&b"a/b/c.txt"[..], b"x\xFF/y\\z/f", b"caf\xC3\xA9/f"] {
            let id = file_id(None, path);
            let mut at = 0;
            for (i, byte) in path.iter().enumerate() {
                if *byte == b'/' {
                    at += id[at..].find('/').unwrap();
                    assert_eq!(id[..at], file_id(None, &path[..i]), "{id:?}");
                    at += 1;
                }
            }
            let renamed = file_id(Some(b"old/name"), path);
            assert_eq!(renamed.split_once('\0').unwrap().1, id);
        }
    }

    #[test]
    fn parses_tree_records() {
        let mut raw = b"100644 a.txt\0".to_vec();
        raw.extend([0xAB; 20]);
        raw.extend(b"40000 src\0");
        raw.extend([0x01; 20]);
        let records = parse_tree(&raw, 20).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].mode, "100644");
        assert_eq!(records[0].name, b"a.txt");
        assert_eq!(records[0].oid, "ab".repeat(20));
        assert_eq!(records[1].mode, "40000");
        assert_eq!(records[1].oid, "01".repeat(20));
        // Cut short, a name with `/`, an empty name.
        assert!(parse_tree(&raw[..raw.len() - 1], 20).is_err());
        let mut slash = b"100644 a/b\0".to_vec();
        slash.extend([0; 20]);
        assert!(parse_tree(&slash, 20).is_err());
        let mut empty = b"100644 \0".to_vec();
        empty.extend([0; 20]);
        assert!(parse_tree(&empty, 20).is_err());
    }

    #[test]
    fn reads_one_tree_answer_at_a_time() {
        let oid = "ab".repeat(20);
        let out = format!("{oid} tree 3\nxyz\n{oid} tree 0\n\n");
        let (first, rest) = next_tree(out.as_bytes(), &oid).unwrap();
        assert_eq!(first, b"xyz");
        let (second, rest) = next_tree(rest, &oid).unwrap();
        assert_eq!((second, rest), (&b""[..], &b""[..]));
        for bad in [
            format!("{oid} blob 3\nxyz\n"),
            format!("{oid} missing\n"),
            format!("{oid} tree 4\nxyz\n"),
            format!("{oid} tree 3\nxyz"),
            format!("{} tree 3\nxyz\n", "cd".repeat(20)),
        ] {
            assert!(next_tree(bad.as_bytes(), &oid).is_err(), "{bad:?}");
        }
    }
}
