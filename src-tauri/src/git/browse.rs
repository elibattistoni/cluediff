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
//! holds a `.git` entry and an untracked file with more than one name (hard
//! link) are never in a worktree side's tree, so they can't be listed or
//! read. A tracked hard-linked file keeps the content the index has: it can
//! show under "All" with that content; the file on disk is never read.
//!
//! A file's content is read like a changed file's (see
//! [`Comparison::read`]): from the object store, checked against its id,
//! or again from disk through folder handles when the snapshot found it
//! there and still hashes to that id.
//!
//! [`Trees`]: super::Trees

use super::runner::MAX_OUTPUT;
use super::{
    Blob, ChangeKind, ChangedFile, Comparison, FileContent, Request, escape, file_id, is_oid,
    label, request, snapshot_gone, split_nul, submodule_commit,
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
/// Most bytes of JSON one call returns, all its folders together (see
/// [`json_len`]): a deep folder's paths are long, and each entry carries
/// its whole path twice.
pub const MAX_BYTES_PER_CALL: usize = 16 * 1024 * 1024;
/// Most bytes of folder ids one call may ask with.
pub const MAX_ID_BYTES_PER_CALL: usize = 1024 * 1024;
/// Most bytes of tree objects one `git cat-file --batch` reads, well under
/// the runner's limit on git's answer: a call reads its folders in groups
/// up to this, and only while it can still return entries. A folder whose
/// tree alone is larger is cut short, unlisted.
pub const MAX_TREE_BYTES_PER_READ: usize = 32 * 1024 * 1024;
/// Most folders one call may ask for.
pub const MAX_FOLDERS_PER_CALL: usize = 500;
/// Tree records read between two checks of the request's deadline.
const CHECK_EVERY: usize = 1_000;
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
    /// Past [`MAX_FOLDER_ENTRIES`], or past [`MAX_BYTES_PER_CALL`] on its
    /// own: only the first entries are here.
    pub cut_short: bool,
    /// B has no such folder (e.g. it was asked for after a Refresh).
    pub missing: bool,
    /// Not listed: the folders before it in this call used up the call's
    /// limits ([`MAX_ENTRIES_PER_CALL`], [`MAX_BYTES_PER_CALL`]). Ask
    /// again; a call always lists its first folder.
    pub later: bool,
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
    /// Bytes of JSON of all its folders together.
    pub bytes: usize,
    /// Bytes of the folder ids asked for.
    pub id_bytes: usize,
    /// Bytes of tree objects one read of git's takes.
    pub read: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            folders: MAX_FOLDERS_PER_CALL,
            per_folder: MAX_FOLDER_ENTRIES,
            per_call: MAX_ENTRIES_PER_CALL,
            bytes: MAX_BYTES_PER_CALL,
            id_bytes: MAX_ID_BYTES_PER_CALL,
            read: MAX_TREE_BYTES_PER_READ,
        }
    }
}

/// One record of a git tree object, borrowed from git's answer.
struct Record<'a> {
    mode: &'a str,
    name: &'a [u8],
    /// The entry's id, raw bytes.
    oid: &'a [u8],
}

impl Record<'_> {
    /// The entry's id, in hex.
    fn oid(&self) -> String {
        self.oid.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Git's answer for some trees, each read one record at a time when needed
/// (see [`parse_tree`]): a large answer is never copied record by record.
struct TreeBatch {
    out: Vec<u8>,
    /// Each tree's content in `out`, in the order asked for.
    trees: Vec<std::ops::Range<usize>>,
    hash_len: usize,
}

impl TreeBatch {
    fn tree(&self, i: usize) -> Option<Records<'_>> {
        let range = self.trees.get(i)?.clone();
        Some(parse_tree(&self.out[range], self.hash_len))
    }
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
        let id_bytes: usize = ids.iter().map(String::len).sum();
        if id_bytes > limits.id_bytes {
            return Err(format!(
                "asked with {id_bytes} bytes of folder ids at once; at most {}",
                limits.id_bytes
            ));
        }
        self.trees.keep()?;
        self.b.keep_snapshot()?;
        // A git error may come from a temporary folder removed meanwhile:
        // `explain` says so. A refusal is said as it is.
        let explain = |e| self.explain_trees(e);
        let folders = self.folders().map_err(explain)?;
        // Each folder's tree id, for the folders B has.
        let found: Vec<Option<&String>> = ids
            .iter()
            .map(|id| path_of_id(id).and_then(|path| folders.trees.get(&path)))
            .collect();
        let oids: Vec<&str> = found.iter().flatten().map(|oid| oid.as_str()).collect();
        let sizes = self.tree_sizes(&oids).map_err(explain)?;
        // The trees read so far: a group of `oids`, from the one at `start`.
        let mut batch: Option<(usize, TreeBatch)> = None;
        // B's changed files by folder, so an entry is checked by its name,
        // without building its path.
        let mut changed: HashMap<&[u8], HashSet<&[u8]>> = HashMap::new();
        for path in self.changed_in_b() {
            let (dir, name) = split_path(path);
            changed.entry(dir).or_default().insert(name);
        }
        let none = HashSet::new();
        // What the call can still return, and whether a folder already
        // used some of it (then one that doesn't fit waits for a later call).
        // Every listing's own JSON (its folder's id echoed) comes first; the
        // first folder listed gets the bytes it would have alone, so it is
        // never cut short by the others' ids (the answer then passes the
        // limit by those ids, at most about 6 MiB).
        let mut entries_left = limits.per_call;
        let listing_bytes = |id: &str| LISTING_JSON + json_len(id);
        let all_listings: usize = ids.iter().map(|id| listing_bytes(id)).sum();
        let mut spent = 0;
        let mut used = false;
        let mut full = false;
        let mut next_tree = 0;
        let mut listings = Vec::with_capacity(ids.len());
        for (id, oid) in ids.iter().zip(&found) {
            let mut listing = FolderListing {
                folder: id.clone(),
                entries: Vec::new(),
                cut_short: false,
                missing: oid.is_none(),
                later: false,
            };
            if listing.missing {
                listings.push(listing);
                continue;
            }
            let k = next_tree;
            next_tree += 1;
            if full {
                listing.later = true;
                listings.push(listing);
                continue;
            }
            if sizes[k] > limits.read {
                listing.cut_short = true;
                listings.push(listing);
                continue;
            }
            if !batch
                .as_ref()
                .is_some_and(|(start, b)| k < start + b.trees.len())
            {
                // The next group: the trees from this one while they fit
                // one read together.
                let mut end = k;
                let mut total = 0;
                while end < oids.len() && total + sizes[end] <= limits.read {
                    total += sizes[end];
                    end += 1;
                }
                let read = self
                    .read_trees(&oids[k..end], limits.read)
                    .map_err(explain)?;
                batch = Some((k, read));
            }
            let Some((start, trees)) = &batch else {
                unreachable!("read above");
            };
            // `read_trees` answers each id it was given, in order.
            let records = trees
                .tree(k - start)
                .ok_or("git cat-file answered too few trees")?;
            let dir = path_of_id(id).unwrap_or_default();
            let changed_here = changed.get(dir.as_slice()).unwrap_or(&none);
            let bytes_allowed = limits.bytes.saturating_sub(if used {
                all_listings
            } else {
                listing_bytes(id)
            });
            let mut bytes = 0;
            let mut call_limit = false;
            for (n, record) in records.enumerate() {
                if n % CHECK_EVERY == 0 {
                    request::check()?;
                }
                let record = record.map_err(explain)?;
                let (kind, _) = entry_kind(record.mode)
                    .ok_or_else(|| unknown_mode(record.mode, record.name))?;
                if kind != EntryKind::Folder && changed_here.contains(record.name) {
                    continue;
                }
                if listing.entries.len() == limits.per_folder {
                    listing.cut_short = true;
                    break;
                }
                // Each byte of the path is at least one in its id and one
                // in its label: checked before the path is built, so a
                // huge name or a deep folder never costs more than the
                // budget allows.
                let parts = if dir.is_empty() { 0 } else { dir.len() + 1 };
                let least = 2 * (parts + record.name.len());
                let call_full =
                    listing.entries.len() == entries_left || spent + bytes + least > bytes_allowed;
                let path = (!call_full).then(|| join(&dir, record.name));
                let cost = path.as_deref().map_or(0, entry_bytes);
                if call_full || spent + bytes + cost > bytes_allowed {
                    listing.cut_short = true;
                    call_limit = true;
                    break;
                }
                bytes += cost;
                listing.entries.push(FolderEntry {
                    kind,
                    path: path.unwrap_or_default(),
                });
            }
            if call_limit && used {
                // Listed whole by a later call, never cut short by others.
                listing.entries = Vec::new();
                listing.cut_short = false;
                listing.later = true;
                full = true;
            } else {
                entries_left -= listing.entries.len();
                spent += bytes;
                used = true;
                // No entries left: the folders after wait, unread.
                full = call_limit || entries_left == 0;
            }
            listings.push(listing);
        }
        Ok(listings)
    }

    /// [`unchanged_file`](Self::unchanged_file), inside its request.
    fn read_unchanged(&self, id: &str) -> Result<FileContent, String> {
        // Never longer than the listing's budget lets an id be; a refusal
        // says at most the start of it.
        let shown: String = id.chars().take(200).collect();
        let more = if shown.len() < id.len() { "…" } else { "" };
        let refused = || format!("{shown:?}{more} is not an unchanged file of this comparison");
        if id.len() > MAX_BYTES_PER_CALL {
            return Err(refused());
        }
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
        let (dir, name) = split_path(&path);
        let explain_trees = |e| self.explain_trees(e);
        let folders = self.folders().map_err(explain_trees)?;
        let tree = folders.trees.get(dir).ok_or_else(refused)?;
        let batch = self
            .read_trees(&[tree], MAX_OUTPUT)
            .map_err(explain_trees)?;
        let mut record = None;
        for (n, found) in batch.tree(0).into_iter().flatten().enumerate() {
            if n % CHECK_EVERY == 0 {
                request::check()?;
            }
            let found = found.map_err(explain_trees)?;
            if found.name == name {
                record = Some(found);
                break;
            }
        }
        let record = record.ok_or_else(refused)?;
        let (kind, mode) =
            entry_kind(record.mode).ok_or_else(|| unknown_mode(record.mode, record.name))?;
        match kind {
            EntryKind::Folder => Err(refused()),
            // A worktree's submodule whose checked-out commit couldn't be
            // read safely has a made-up id on both sides of a worktree
            // compared with itself: say so instead of showing it.
            EntryKind::Submodule => match self.b.unreadable.get(&path) {
                Some(why) => Err(format!(
                    "{}: ClueDiff can't safely read which commit this submodule has checked out ({why})",
                    label(&path)
                )),
                None => Ok(submodule_commit(&record.oid())),
            },
            EntryKind::File | EntryKind::Symlink => {
                let blob = Blob {
                    mode: mode.to_owned(),
                    oid: record.oid(),
                };
                self.read(&self.b, &blob, &path, super::ReadFor::Preview)
                    .map_err(|e| self.explain(e))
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
        // "<mode> tree <oid>\t<path>", or "<mode> commit …" for a submodule"
        for (n, record) in split_nul(&out).enumerate() {
            if n % CHECK_EVERY == 0 {
                request::check()?;
            }
            let bad = || format!("unexpected git ls-tree output: {:?}", label(record));
            let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
            let meta = std::str::from_utf8(&record[..tab]).map_err(|_| bad())?;
            let (is_folder, oid) = match meta.split(' ').collect::<Vec<_>>()[..] {
                ["040000", "tree", oid] => (true, oid),
                // `-d` lists submodules too: not folders of B.
                ["160000", "commit", oid] => (false, oid),
                _ => return Err(bad()),
            };
            if !is_oid(oid) {
                return Err(bad());
            }
            if !is_folder {
                continue;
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

    /// The trees `oids`, in order, read from the kept trees (see
    /// [`Trees`](super::Trees)) in one `git cat-file --batch`.
    /// `read` is the trees' size together, at most; git's answer adds a
    /// line per tree.
    fn read_trees(&self, oids: &[&str], read: usize) -> Result<TreeBatch, String> {
        let hash_len = oids.first().map_or(20, |oid| oid.len() / 2);
        if oids.is_empty() {
            return Ok(TreeBatch {
                out: Vec::new(),
                trees: Vec::new(),
                hash_len,
            });
        }
        if let Some(bad) = oids.iter().find(|oid| !is_oid(oid)) {
            return Err(format!("unexpected tree id: {bad:?}"));
        }
        #[cfg(test)]
        TREE_READS.with(|reads| reads.set(reads.get() + 1));
        let input: String = oids.iter().map(|oid| format!("{oid}\n")).collect();
        let out = self
            .trees
            .git(self.alternates.as_ref())
            .args(["cat-file", "--batch"])
            .stdin(input.into_bytes())
            .max_output(
                read.saturating_add(TREE_HEADER * oids.len())
                    .min(MAX_OUTPUT),
            )
            .run()?;
        let mut rest = out.as_slice();
        let mut trees = Vec::with_capacity(oids.len());
        for oid in oids {
            let (content, after) = next_tree(rest, oid)?;
            let start = content.as_ptr() as usize - out.as_ptr() as usize;
            trees.push(start..start + content.len());
            rest = after;
        }
        if !rest.is_empty() {
            return Err("unexpected git cat-file output after the last tree".to_owned());
        }
        Ok(TreeBatch {
            out,
            trees,
            hash_len,
        })
    }

    /// The sizes of the trees `oids`, in order, from the kept trees (see
    /// [`read_trees`](Self::read_trees)) in one `git cat-file --batch-check`.
    fn tree_sizes(&self, oids: &[&str]) -> Result<Vec<usize>, String> {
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
            .args(["cat-file", "--batch-check"])
            .stdin(input.into_bytes())
            .max_output(TREE_HEADER * oids.len())
            .run()?;
        let lines: Vec<&[u8]> = out
            .strip_suffix(b"\n")
            .unwrap_or(&out)
            .split(|b| *b == b'\n')
            .collect();
        if lines.len() != oids.len() {
            return Err("git cat-file answered another number of trees".to_owned());
        }
        oids.iter()
            .zip(lines)
            .map(|(oid, line)| {
                let bad = || format!("unexpected git cat-file output for tree {oid}");
                let line = std::str::from_utf8(line).map_err(|_| bad())?;
                match line.split(' ').collect::<Vec<_>>()[..] {
                    [found, "tree", size] if found == *oid => size.parse().map_err(|_| bad()),
                    _ => Err(bad()),
                }
            })
            .collect()
    }

    /// [`explain`](Self::explain) for an error reading the kept trees,
    /// which every comparison has: one removed in part (cleanup removes a
    /// folder file by file) makes git miss an object.
    fn explain_trees(&self, e: String) -> String {
        if !self.trees.git_dir.exists() {
            return snapshot_gone();
        }
        let e = self.explain(e);
        if e.contains("press Refresh") {
            e
        } else {
            format!("{e} (if this comparison's temporary files were removed, press Refresh)")
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: how many reads of trees (`git cat-file --batch`) were made on
    /// this thread.
    pub(crate) static TREE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Bytes of git's line before a tree's content (`<oid> tree <size>`), at
/// most.
const TREE_HEADER: usize = 128;
/// Bytes of a listing's JSON besides its folder's id and its entries, at
/// most: `{"folder":"","entries":[],"cutShort":false,"missing":false,"later":false},`.
const LISTING_JSON: usize = 96;
/// Bytes of an entry's JSON besides its id and label, at most:
/// `{"kind":"submodule","id":"","path":""},`.
const ENTRY_JSON: usize = 48;

/// The bytes an entry adds to a listing's JSON: its id, its label and the
/// rest.
pub(crate) fn entry_bytes(path: &[u8]) -> usize {
    ENTRY_JSON + json_len(&file_id(None, path)) + json_len(&label(path))
}

/// Bytes of `text` as a JSON string's content, at most: `"` and `\\` take
/// two, a control character up to six (`\u0001`).
pub(crate) fn json_len(text: &str) -> usize {
    text.bytes()
        .map(|b| match b {
            b'"' | b'\\' => 2,
            0..=0x1f => 6,
            _ => 1,
        })
        .sum()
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

/// A path's folder and name (`""` for the top folder).
fn split_path(path: &[u8]) -> (&[u8], &[u8]) {
    match path.iter().rposition(|b| *b == b'/') {
        Some(cut) => (&path[..cut], &path[cut + 1..]),
        None => (&path[..0], path),
    }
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

/// What a tree record with git mode `mode` is, and its mode as git reads
/// it (`canon_mode` in git's `object.h`): any regular-file mode is a file,
/// executable when its owner may run it, since older git versions recorded
/// e.g. `100664`; a folder, symlink or submodule only by its exact mode.
fn entry_kind(mode: &str) -> Option<(EntryKind, &'static str)> {
    if mode.is_empty() || mode.len() > 6 || !mode.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    let bits = u32::from_str_radix(mode, 8).ok()?;
    match bits {
        0o040000 => Some((EntryKind::Folder, "40000")),
        0o120000 => Some((EntryKind::Symlink, "120000")),
        0o160000 => Some((EntryKind::Submodule, "160000")),
        _ if bits & 0o170000 == 0o100000 => Some(if bits & 0o100 != 0 {
            (EntryKind::File, "100755")
        } else {
            (EntryKind::File, "100644")
        }),
        _ => None,
    }
}

/// The error for a tree record named `name` whose git mode is unknown:
/// only the start of the mode and of the name, cut before anything is built
/// from them.
fn unknown_mode(mode: &str, name: &[u8]) -> String {
    let shown_mode: String = mode.chars().take(40).collect();
    let shown_name = label(&name[..name.len().min(200)]);
    let more = if shown_mode.len() < mode.len() || name.len() > 200 {
        "…"
    } else {
        ""
    };
    format!("unexpected git mode {shown_mode:?} in a folder of B, for {shown_name}{more}")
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

/// The records of a git tree object, one at a time: "<mode> <name>\0"
/// then the entry's id, `hash_len` raw bytes, for each. After an error,
/// nothing more.
fn parse_tree(content: &[u8], hash_len: usize) -> Records<'_> {
    Records { content, hash_len }
}

struct Records<'a> {
    content: &'a [u8],
    hash_len: usize,
}

impl<'a> Iterator for Records<'a> {
    type Item = Result<Record<'a>, String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.content.is_empty() {
            return None;
        }
        let record = self.parse();
        if record.is_err() {
            self.content = &[];
        }
        Some(record)
    }
}

impl<'a> Records<'a> {
    fn parse(&mut self) -> Result<Record<'a>, String> {
        let bad = || "unexpected git tree content".to_owned();
        let content = self.content;
        let space = content.iter().position(|b| *b == b' ').ok_or_else(bad)?;
        let mode = std::str::from_utf8(&content[..space]).map_err(|_| bad())?;
        let rest = &content[space + 1..];
        let nul = rest.iter().position(|b| *b == 0).ok_or_else(bad)?;
        let name = &rest[..nul];
        let rest = &rest[nul + 1..];
        if rest.len() < self.hash_len || name.is_empty() || name.contains(&b'/') {
            return Err(bad());
        }
        self.content = &rest[self.hash_len..];
        Ok(Record {
            mode,
            name,
            oid: &rest[..self.hash_len],
        })
    }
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

    /// The JSON bytes a listing counts are at least what it takes.
    #[test]
    fn counts_at_least_a_listings_json() {
        let path = b"dir\x01\"\\/x\xFFy";
        let entry = FolderEntry {
            kind: EntryKind::Submodule,
            path: path.to_vec(),
        };
        let one = serde_json::to_string(&entry).unwrap();
        assert!(one.len() < entry_bytes(path), "{one}");
        let folder = file_id(None, b"dir\x01");
        let listing = FolderListing {
            folder: folder.clone(),
            entries: Vec::new(),
            cut_short: false,
            missing: false,
            later: false,
        };
        let empty = serde_json::to_string(&listing).unwrap();
        assert!(empty.len() < LISTING_JSON + json_len(&folder), "{empty}");
    }

    /// Modes as git reads them: older regular-file modes too.
    #[test]
    fn reads_modes_as_git_does() {
        for (mode, expected) in [
            ("100644", Some((EntryKind::File, "100644"))),
            ("100755", Some((EntryKind::File, "100755"))),
            ("100664", Some((EntryKind::File, "100644"))),
            ("100775", Some((EntryKind::File, "100755"))),
            ("100000", Some((EntryKind::File, "100644"))),
            ("40000", Some((EntryKind::Folder, "40000"))),
            ("040000", Some((EntryKind::Folder, "40000"))),
            ("120000", Some((EntryKind::Symlink, "120000"))),
            ("160000", Some((EntryKind::Submodule, "160000"))),
            ("40755", None),
            ("120644", None),
            ("170000", None),
            ("100648", None),
            ("1000644", None),
            ("", None),
        ] {
            assert_eq!(entry_kind(mode), expected, "{mode:?}");
        }
        let err = unknown_mode(&"7".repeat(1_000), &[b'n'; 100_000]);
        assert!(err.len() < 400 && err.ends_with('…'), "{err}");
    }

    #[test]
    fn parses_tree_records() {
        let mut raw = b"100644 a.txt\0".to_vec();
        raw.extend([0xAB; 20]);
        raw.extend(b"40000 src\0");
        raw.extend([0x01; 20]);
        fn all(raw: &[u8]) -> Result<Vec<Record<'_>>, String> {
            parse_tree(raw, 20).collect()
        }
        let records = all(&raw).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].mode, "100644");
        assert_eq!(records[0].name, b"a.txt");
        assert_eq!(records[0].oid(), "ab".repeat(20));
        assert_eq!(records[1].mode, "40000");
        assert_eq!(records[1].oid(), "01".repeat(20));
        // Cut short, a name with `/`, an empty name.
        assert!(all(&raw[..raw.len() - 1]).is_err());
        let mut slash = b"100644 a/b\0".to_vec();
        slash.extend([0; 20]);
        assert!(all(&slash).is_err());
        let mut empty = b"100644 \0".to_vec();
        empty.extend([0; 20]);
        assert!(all(&empty).is_err());
        // Nothing after an error.
        let mut after = slash.clone();
        after.extend(&raw);
        let mut records = parse_tree(&after, 20);
        assert!(records.next().unwrap().is_err());
        assert!(records.next().is_none());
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
