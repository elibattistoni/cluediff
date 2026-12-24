//! What "ask why" may say about selected lines of a changed file (T330):
//! the lines, the file's diff, the file around them and B's commit message,
//! or a whole pull request's title and description (T320).
//!
//! The page names the lines by comparison, file id, side and line numbers;
//! everything else is read here, from the kept comparison, the same way a
//! preview reads it (see [`Comparison::read`]). So the material is what the
//! diff on screen shows, the page can't put other text in its place, and a
//! file the comparison never read can't be part of it: an ignored file, a
//! hard-linked untracked one or a file outside the comparison's list has no
//! id here (see [`Comparison::file_contents`]).
//!
//! Every part has a size limit, so one click can't send a huge file to the
//! agent: past it the part is cut to what is nearest to the selection, and
//! says so.

use super::commits::CommitCopy;
use super::lineage::commit_of;
use super::runner::{DIFF_FLAGS, Git};
use super::temp::{SNAPSHOT_PREFIX, TempDir, private_dir};
use super::{
    ChangeKind, Comparison, FileContent, FileContents, Request, Side, label, private_git_dir,
    request,
};
use serde::Deserialize;

/// Most lines one question may be about.
pub const MAX_SELECTED_LINES: usize = 400;
/// Most bytes of selected lines.
pub const MAX_SELECTED_BYTES: usize = 32 * 1024;
/// Most bytes of the file's diff; past it, the hunks nearest to the
/// selection.
pub const MAX_DIFF_BYTES: usize = 48 * 1024;
/// Most bytes of the file itself; past it, the lines around the selection.
/// Never under [`MAX_SELECTED_BYTES`], so the selected lines always fit.
pub const MAX_FILE_BYTES: usize = 32 * 1024;
/// Lines kept before and after the selection when the file is cut.
const WINDOW_LINES: usize = 150;
/// Most bytes of B's commit message.
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024;
/// Most bytes of a pull request's title, and of its description.
const MAX_TITLE_BYTES: usize = 1024;
pub const MAX_DESCRIPTION_BYTES: usize = 8 * 1024;
/// Most bytes git may answer with for a commit message, before the cut.
const MAX_MESSAGE_OUTPUT: usize = 1024 * 1024;

/// The side whose lines are selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AskSide {
    A,
    B,
}

/// Selected lines of one side of a file: `first` to `last`, counted from 1,
/// both included, as the diff view numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub side: AskSide,
    pub first: u32,
    pub last: u32,
}

/// What an ask may send (see the module comment). Paths are display labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskContext {
    pub kind: ChangeKind,
    /// Path in B (in A for a deleted file).
    pub path: String,
    /// Path in A, for a renamed or copied file.
    pub old_path: Option<String>,
    pub selection: Selection,
    /// The selected lines, joined with `\n`.
    pub selected: String,
    /// The file's changes from A to B as unified diff hunks; `None` when a
    /// side isn't text (binary or too large).
    pub diff: Option<Excerpt>,
    /// The selected side's version of the file, or the part around the
    /// selection.
    pub file: FileExcerpt,
    pub commit: CommitNote,
}

/// A text that may have been cut to fit its limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    pub text: String,
    /// Nothing was left out.
    pub whole: bool,
}

/// Lines `first_line` to `last_line` (from 1, both included) of a file of
/// `total_lines` lines, joined with `\n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileExcerpt {
    pub text: String,
    pub first_line: usize,
    pub last_line: usize,
    pub total_lines: usize,
}

impl FileExcerpt {
    pub fn is_whole(&self) -> bool {
        self.first_line == 1 && self.last_line == self.total_lines
    }
}

/// What is known about the commit behind side B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitNote {
    /// B is a commit (or a branch or tag naming one): its message, at most
    /// [`MAX_MESSAGE_BYTES`].
    Message(String),
    /// B is a worktree: its changes may not be committed at all.
    Uncommitted,
    /// B names no commit, or its message can't be read.
    Unknown,
    /// B is the newest commit of a pull request shown as a whole: what the
    /// pull request says, as that commit's message explains only a part.
    Pull(PullText),
}

/// What a pull request says about itself, as an ask sends it. Anyone can
/// have written it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullText {
    /// At most [`MAX_TITLE_BYTES`].
    pub title: String,
    /// At most [`MAX_DESCRIPTION_BYTES`], empty without one.
    pub description: Excerpt,
}

impl PullText {
    /// Without the description's HTML comments: the page doesn't show them
    /// (`MarkdownText`), so text for the agent could hide there.
    pub fn new(title: &str, body: &str) -> Self {
        let body = without_comments(body);
        let body = body.trim();
        let description = cut(body, MAX_DESCRIPTION_BYTES);
        Self {
            title: cut(title.trim(), MAX_TITLE_BYTES).to_owned(),
            description: Excerpt {
                text: description.to_owned(),
                whole: description.len() == body.len(),
            },
        }
    }
}

/// `text` without its HTML comments, wherever they are; one that never
/// closes stays. As `withoutComments` in `src/pulls.ts`, which decides what
/// the page hides: never less than that goes.
fn without_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("<!--") {
        let Some(close) = rest[open + 4..].find("-->") else {
            break;
        };
        kept.push_str(&rest[..open]);
        rest = &rest[open + 4 + close + 3..];
    }
    kept.push_str(rest);
    kept
}

impl Comparison {
    /// This comparison as the whole of a pull request: an ask sends `text`
    /// instead of B's commit message.
    pub fn of_pull(self, text: PullText) -> Self {
        Self {
            pull: Some(text),
            ..self
        }
    }

    /// What an ask about `selection` in the file of [`files`](Self::files)
    /// with this id may send. Any other id is refused, like a preview's; so
    /// are lines the selected side doesn't have, a side that isn't text, and
    /// more than [`MAX_SELECTED_LINES`] lines or [`MAX_SELECTED_BYTES`]. One
    /// request (see [`request`]): a preview's deadline.
    pub fn ask_context(&self, id: &str, selection: Selection) -> Result<AskContext, String> {
        request::scoped(Request::Preview, || self.context(id, selection))
    }

    /// [`ask_context`](Self::ask_context), inside its request.
    fn context(&self, id: &str, selection: Selection) -> Result<AskContext, String> {
        // Refuses any id that isn't in the list, before reading anything.
        let contents = self.contents(id, super::ReadFor::Preview)?;
        let Some(file) = self.files.iter().find(|f| f.id() == id) else {
            return Err(format!("{id:?} is not a changed file of this comparison"));
        };
        let chosen = match selection.side {
            AskSide::A => &contents.old,
            AskSide::B => &contents.new,
        };
        let FileContent::Text { text } = chosen else {
            return Err("this side of the file isn't shown as text".to_owned());
        };
        let lines = split_lines(text);
        let (first, last) = (selection.first as usize, selection.last as usize);
        if first < 1 || last < first || last > lines.len() {
            return Err(format!(
                "lines {first} to {last} are not in this side of the file ({} lines); press Refresh",
                lines.len()
            ));
        }
        if last - first + 1 > MAX_SELECTED_LINES {
            return Err(format!(
                "select at most {MAX_SELECTED_LINES} lines to ask about"
            ));
        }
        let selected = lines[first - 1..last].join("\n");
        if selected.len() > MAX_SELECTED_BYTES {
            return Err(format!(
                "the selected lines are larger than {} KiB; select fewer",
                MAX_SELECTED_BYTES / 1024
            ));
        }
        // The hunks are numbered by git, which ends a line only at `\n`.
        let in_git = Selection {
            first: git_line(text, &lines, first) as u32,
            last: git_line(text, &lines, last) as u32,
            ..selection
        };
        let diff = self
            .unified_diff(&contents)
            .map_err(|e| self.explain(e))?
            .map(|diff| nearest_hunks(&diff, in_git, MAX_DIFF_BYTES));
        Ok(AskContext {
            kind: file.kind,
            path: label(&file.path),
            old_path: file.old_path.as_deref().map(label),
            selection,
            selected,
            diff,
            file: around(&lines, first, last, MAX_FILE_BYTES),
            commit: match &self.pull {
                Some(text) => CommitNote::Pull(text.clone()),
                None => self.commit_note()?,
            },
        })
    }

    /// The hunks of `git diff` between the two sides of `contents`, with
    /// three lines of context, computed by git on two private copies like
    /// the line counts (see `count_lines`): no attributes, filters, textconv
    /// or config of the repository or the user. `None` when a side is binary
    /// or too large; a missing side is an empty file.
    fn unified_diff(&self, contents: &FileContents) -> Result<Option<String>, String> {
        fn text_of(c: &FileContent) -> Option<&str> {
            match c {
                FileContent::Missing => Some(""),
                FileContent::Text { text } => Some(text),
                FileContent::Binary { .. } | FileContent::TooLarge { .. } => None,
            }
        }
        let (Some(old), Some(new)) = (text_of(&contents.old), text_of(&contents.new)) else {
            return Ok(None);
        };
        let tmp = TempDir::new_in(&private_dir()?, SNAPSHOT_PREFIX)
            .map_err(|e| format!("temporary folder: {e}"))?;
        let git_dir = private_git_dir(self.view.object_format(), tmp.path(), "git")?;
        std::fs::write(tmp.path().join("a"), old).map_err(|e| format!("temporary file: {e}"))?;
        std::fs::write(tmp.path().join("b"), new).map_err(|e| format!("temporary file: {e}"))?;
        // As `count_lines` runs it (see there for each setting), plus
        // `--text`: a NUL past the first 8000 bytes makes git call the file
        // binary, while the preview shows it as text.
        let out = Git::new(tmp.path())
            .env("GIT_DIR", &git_dir)
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "core.attributesFile=/dev/null", "diff"])
            .args(DIFF_FLAGS)
            .args(["--no-index", "--text", "-U3", "--", "a", "b"])
            .success_codes(&[0, 1])
            .fail_on_stderr()
            .run()?;
        let diff = String::from_utf8_lossy(&out);
        // Without the header: it names the private copies, `a` and `b`.
        let hunks = match diff.find("\n@@ ") {
            Some(at) => &diff[at + 1..],
            None if diff.starts_with("@@ ") => &diff[..],
            None => "",
        };
        Ok(Some(hunks.to_owned()))
    }

    /// B's commit message, if B is a commit whose tree is the one this
    /// comparison shows.
    fn commit_note(&self) -> Result<CommitNote, String> {
        let rev = match &self.b_side {
            Side::Rev { rev } => rev,
            Side::Worktree { .. } => return Ok(CommitNote::Uncommitted),
            Side::Empty => return Ok(CommitNote::Unknown),
        };
        // From a checked copy of the commit. NUL between the tree and the
        // message: neither can hold one.
        let out = commit_of(&self.view, rev).and_then(|id| {
            CommitCopy::of(self.view.git(), self.view.object_format(), &[&id])?
                .git()
                .args([
                    "log",
                    "--no-show-signature",
                    "--no-walk",
                    "--format=format:%T%x00%B",
                    "--end-of-options",
                    &id,
                    "--",
                ])
                .max_output(MAX_MESSAGE_OUTPUT)
                .run()
        });
        let Ok(out) = out else {
            // B names a tree, or the message is larger than the cap: asked
            // without it. Not when the request ran out of time.
            request::check()?;
            return Ok(CommitNote::Unknown);
        };
        let mut fields = out.splitn(2, |b| *b == 0);
        let (Some(tree), Some(message)) = (fields.next(), fields.next()) else {
            return Ok(CommitNote::Unknown);
        };
        if tree != self.b.tree.as_bytes() {
            return Ok(CommitNote::Unknown);
        }
        let message = String::from_utf8_lossy(message);
        let message = cut(message.trim(), MAX_MESSAGE_BYTES);
        Ok(match message.is_empty() {
            true => CommitNote::Unknown,
            false => CommitNote::Message(message.to_owned()),
        })
    }
}

/// The lines of `text` as the diff view numbers them: CodeMirror starts a
/// new line after `\r\n`, `\r` or `\n`, so a text that ends with a line
/// break has a last, empty line. The numbers the page sends count these.
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ending = match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => 0,
        };
        if ending > 0 {
            lines.push(&text[start..i]);
            start = i + ending;
            i = start;
        } else {
            i += 1;
        }
    }
    lines.push(&text[start..]);
    lines
}

/// The number git gives the line where line `line` of `lines` starts
/// (`lines` being [`split_lines`] of `text`). Git ends a line only at `\n`,
/// so in a text with lone `\r`s its numbers are lower than the diff view's.
fn git_line(text: &str, lines: &[&str], line: usize) -> usize {
    // Each line is a slice of `text`: where it starts.
    let start = lines[line - 1].as_ptr() as usize - text.as_ptr() as usize;
    1 + text.as_bytes()[..start]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count()
}

/// `text`, or its start up to `cap` bytes: cut after a whole line when
/// there is one, never inside a character.
fn cut(text: &str, cap: usize) -> &str {
    if text.len() <= cap {
        return text;
    }
    let mut end = cap;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    match text[..end].rfind('\n') {
        Some(line_end) => &text[..line_end + 1],
        None => &text[..end],
    }
}

/// Lines `first..=last` of `lines` with the lines around them: the whole
/// file if it fits in `cap` bytes, else [`WINDOW_LINES`] before and after,
/// then fewer, taken away from the far ends in turn, until it fits. The
/// selected lines always stay (they are under the cap themselves).
fn around(lines: &[&str], first: usize, last: usize, cap: usize) -> FileExcerpt {
    let size = |from: usize, to: usize| -> usize {
        lines[from - 1..to]
            .iter()
            .map(|l| l.len() + 1)
            .sum::<usize>()
            - 1
    };
    let total = lines.len();
    let (mut from, mut to) = (1, total);
    if size(from, to) > cap {
        from = first.saturating_sub(WINDOW_LINES).max(1);
        to = (last + WINDOW_LINES).min(total);
        let mut bytes = size(from, to);
        let mut top = true;
        while bytes > cap && (from < first || to > last) {
            // In turn, while both ends still have lines to give.
            if (top && from < first) || to == last {
                bytes -= lines[from - 1].len() + 1;
                from += 1;
            } else {
                bytes -= lines[to - 1].len() + 1;
                to -= 1;
            }
            top = !top;
        }
    }
    FileExcerpt {
        text: lines[from - 1..to].join("\n"),
        first_line: from,
        last_line: to,
        total_lines: total,
    }
}

/// One hunk of a unified diff: its text, and the lines it covers in the
/// selected side.
struct Hunk<'a> {
    text: &'a str,
    first: usize,
    last: usize,
}

/// `diff` (hunks only), or, past `cap` bytes, the hunks nearest to the
/// selection that fit, in the file's order. A first hunk larger than the cap
/// is cut. `selection` counts lines as git does (see [`git_line`]), like the
/// hunks.
fn nearest_hunks(diff: &str, selection: Selection, cap: usize) -> Excerpt {
    if diff.len() <= cap {
        return Excerpt {
            text: diff.to_owned(),
            whole: true,
        };
    }
    let hunks = hunks(diff, selection.side);
    let (first, last) = (selection.first as usize, selection.last as usize);
    let distance = |hunk: &Hunk| {
        if hunk.last < first {
            first - hunk.last
        } else {
            hunk.first.saturating_sub(last)
        }
    };
    let mut order: Vec<usize> = (0..hunks.len()).collect();
    order.sort_by_key(|&i| distance(&hunks[i]));
    let mut kept = Vec::new();
    let mut bytes = 0;
    for i in order {
        if bytes + hunks[i].text.len() > cap {
            break;
        }
        bytes += hunks[i].text.len();
        kept.push(i);
    }
    kept.sort_unstable();
    let text = match (kept.is_empty(), hunks.first()) {
        // Not even the nearest hunk fits: its start.
        (true, Some(_)) => {
            let nearest = hunks.iter().min_by_key(|h| distance(h)).map(|h| h.text);
            cut(nearest.unwrap_or(""), cap).to_owned()
        }
        _ => kept.iter().map(|&i| hunks[i].text).collect(),
    };
    Excerpt { text, whole: false }
}

/// The hunks of a unified diff, each from its `@@` line to the next one.
fn hunks(diff: &str, side: AskSide) -> Vec<Hunk<'_>> {
    let mut starts: Vec<usize> = Vec::new();
    let mut at = 0;
    for line in diff.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            starts.push(at);
        }
        at += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &start)| {
            let end = starts.get(n + 1).copied().unwrap_or(diff.len());
            let text = &diff[start..end];
            let (first, last) = hunk_lines(text, side).unwrap_or((1, usize::MAX));
            Hunk { text, first, last }
        })
        .collect()
}

/// The lines a hunk covers in `side`, from its header `@@ -a,b +c,d @@`
/// (`,b` left out means one line; `b` = 0 means none: the place between two
/// lines, counted as line `a`).
fn hunk_lines(hunk: &str, side: AskSide) -> Option<(usize, usize)> {
    let mut fields = hunk.strip_prefix("@@ ")?.split(' ');
    let (old, new) = (fields.next()?, fields.next()?);
    let range = match side {
        AskSide::A => old.strip_prefix('-')?,
        AskSide::B => new.strip_prefix('+')?,
    };
    let (start, count) = match range.split_once(',') {
        Some((start, count)) => (start.parse::<usize>().ok()?, count.parse::<usize>().ok()?),
        None => (range.parse::<usize>().ok()?, 1),
    };
    Some((start, start + count.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(first: u32, last: u32) -> Selection {
        Selection {
            side: AskSide::B,
            first,
            last,
        }
    }

    /// What the page hides must not reach the agent unseen: as
    /// `withoutComments` in `src/pulls.ts`.
    #[test]
    fn a_description_is_sent_without_its_comments() {
        for (body, sent) in [
            (
                "<!-- Describe\nyour change -->\r\nFixes it.<!-- x -->\r\n",
                "Fixes it.",
            ),
            ("a <!-- b --> c <!-- d -->e", "a  c e"),
            ("<!-- only a hint -->\n", ""),
            ("kept <!-- never closed", "kept <!-- never closed"),
            ("<!--> still inside --> é", "é"),
            ("", ""),
        ] {
            let text = PullText::new(" Title\n", body);
            assert_eq!(text.title, "Title");
            assert_eq!(text.description.text, sent, "{body:?}");
            assert!(text.description.whole);
        }
        let long = PullText::new(
            &"é".repeat(MAX_TITLE_BYTES),
            &"é".repeat(MAX_DESCRIPTION_BYTES),
        );
        assert_eq!(long.title.len(), MAX_TITLE_BYTES);
        assert_eq!(long.description.text.len(), MAX_DESCRIPTION_BYTES);
        assert!(!long.description.whole);
    }

    /// The page counts lines as CodeMirror does: these must agree, or an
    /// ask would be about other lines than the selected ones.
    #[test]
    fn lines_are_split_like_the_diff_view() {
        assert_eq!(split_lines(""), [""]);
        assert_eq!(split_lines("one"), ["one"]);
        assert_eq!(split_lines("one\n"), ["one", ""]);
        assert_eq!(split_lines("one\ntwo"), ["one", "two"]);
        assert_eq!(
            split_lines("one\r\ntwo\rthree\n"),
            ["one", "two", "three", ""]
        );
        assert_eq!(split_lines("\n\n"), ["", "", ""]);
        // A lone `\r` at the end, and one before a `\r\n`.
        assert_eq!(split_lines("one\r"), ["one", ""]);
        assert_eq!(split_lines("one\r\r\ntwo"), ["one", "", "two"]);
        // Other separators don't start a line there.
        assert_eq!(
            split_lines("one\u{2028}two\u{0085}three"),
            ["one\u{2028}two\u{0085}three"]
        );
    }

    #[test]
    fn a_small_file_is_sent_whole() {
        let lines = ["a", "b", "c"];
        let excerpt = around(&lines, 2, 2, 100);
        assert_eq!(excerpt.text, "a\nb\nc");
        assert!(excerpt.is_whole());
    }

    #[test]
    fn a_large_file_is_cut_around_the_selection() {
        let owned: Vec<String> = (1..=1000).map(|n| format!("line {n:04}")).collect();
        let lines: Vec<&str> = owned.iter().map(String::as_str).collect();
        // 9 bytes a line and a line break: the whole file is 9,999 bytes.
        let excerpt = around(&lines, 500, 502, 5_000);
        assert!(!excerpt.is_whole());
        assert_eq!((excerpt.first_line, excerpt.last_line), (350, 652));
        assert!(excerpt.text.starts_with("line 0350\n") && excerpt.text.ends_with("\nline 0652"));

        // Under the window's size too: lines go from both ends in turn.
        let excerpt = around(&lines, 500, 502, 100);
        assert!(excerpt.text.len() <= 100);
        assert_eq!((excerpt.first_line, excerpt.last_line), (497, 506));

        // At the top of the file, only the end has lines to give.
        let excerpt = around(&lines, 1, 2, 50);
        assert_eq!((excerpt.first_line, excerpt.last_line), (1, 5));
        assert_eq!(excerpt.total_lines, 1000);
    }

    #[test]
    fn the_selected_lines_always_stay() {
        let lines = ["short", "a very long selected line", "short"];
        let excerpt = around(&lines, 2, 2, 10);
        assert_eq!(excerpt.text, "a very long selected line");
        assert_eq!((excerpt.first_line, excerpt.last_line), (2, 2));
    }

    #[test]
    fn reads_the_lines_a_hunk_covers() {
        let hunk = "@@ -10,3 +20,5 @@ fn main() {\n context\n";
        assert_eq!(hunk_lines(hunk, AskSide::A), Some((10, 12)));
        assert_eq!(hunk_lines(hunk, AskSide::B), Some((20, 24)));
        assert_eq!(hunk_lines("@@ -1 +1 @@\n", AskSide::B), Some((1, 1)));
        // An added file: nothing in A, at "line 0".
        assert_eq!(hunk_lines("@@ -0,0 +1,2 @@\n", AskSide::A), Some((0, 0)));
        assert_eq!(hunk_lines("not a hunk", AskSide::A), None);
    }

    #[test]
    fn a_small_diff_is_sent_whole() {
        let diff = "@@ -1 +1 @@\n-a\n+b\n";
        let excerpt = nearest_hunks(diff, b(1, 1), 100);
        assert_eq!(excerpt.text, diff);
        assert!(excerpt.whole);
    }

    #[test]
    fn a_large_diff_keeps_the_hunks_nearest_to_the_selection() {
        let hunk = |at: usize| format!("@@ -{at},1 +{at},1 @@\n-old {at:04}\n+new {at:04}\n");
        let diff: String = [10, 200, 210, 900].into_iter().map(hunk).collect();
        // Room for two hunks: the one selected and the next nearest, in the
        // file's order.
        let excerpt = nearest_hunks(&diff, b(210, 210), 2 * hunk(200).len());
        assert!(!excerpt.whole);
        assert_eq!(excerpt.text, hunk(200) + &hunk(210));
        // Selected between hunks: the nearest one.
        let excerpt = nearest_hunks(&diff, b(880, 885), hunk(900).len());
        assert_eq!(excerpt.text, hunk(900));
        // No hunk fits: the start of the nearest, cut after a whole line.
        let excerpt = nearest_hunks(&diff, b(10, 10), hunk(10).len() - 1);
        assert_eq!(excerpt.text, "@@ -10,1 +10,1 @@\n-old 0010\n");
    }

    #[test]
    fn numbers_a_line_as_git_does() {
        // The view counts 5 lines; git, which ends a line only at `\n`, 3.
        let text = "one\rtwo\r\nthree\rfour\nfive";
        let lines = split_lines(text);
        assert_eq!(lines, ["one", "two", "three", "four", "five"]);
        let in_git: Vec<usize> = (1..=5).map(|n| git_line(text, &lines, n)).collect();
        assert_eq!(in_git, [1, 1, 2, 2, 3]);
        // Without a lone `\r` the numbers are the same.
        let text = "one\r\ntwo\nthree\n";
        let lines = split_lines(text);
        let in_git: Vec<usize> = (1..=4).map(|n| git_line(text, &lines, n)).collect();
        assert_eq!(in_git, [1, 2, 3, 4]);
    }

    #[test]
    fn cuts_after_a_whole_line_and_never_inside_a_character() {
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("one\ntwo\nthree", 9), "one\ntwo\n");
        assert_eq!(cut("héllo", 2), "h");
        assert_eq!(cut("héllo", 3), "hé");
    }
}
