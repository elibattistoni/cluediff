//! Which git ClueDiff runs (T260).
//!
//! An app started from Finder or the Dock gets the system's `PATH`
//! (`/usr/bin:/bin:/usr/sbin:/sbin`), so a plain `git` would be
//! `/usr/bin/git`, which may be older than [`MIN_GIT_VERSION`] while a git
//! the user installed (e.g. with Homebrew) is new enough. So, never through
//! a shell:
//!
//! - **the git the user chose**, if any, and only that one: when it can't
//!   be used the error says why, and nothing else is tried;
//! - otherwise **the first usable git** in the folders of the `PATH` the
//!   app was started with, then in Homebrew's and MacPorts' folders
//!   ([`FOLDERS`]). The `PATH` comes first so that, started from Terminal,
//!   ClueDiff uses the git the shell uses (CI's run with the oldest
//!   supported git relies on it). Usable: a program that nobody else on the
//!   computer could replace ([`crate::program::look`]) and whose
//!   `git --version` is [`MIN_GIT_VERSION`] or newer.
//!
//! The git found is started by its real path. Before each call that path is
//! checked again (a few `lstat`s): when the place now leads elsewhere (e.g.
//! after `brew upgrade`) or no longer passes, git is looked for again.
//! Only a success is remembered, so after a failure (git not installed
//! yet, say) the next call looks again.
//!
//! On Windows git is still the one the `PATH` names, unchecked: the check
//! of who could replace a program exists only for Unix, and choosing a git
//! is refused there.

use super::runner::{Git, MIN_GIT_VERSION, parse_version};
use crate::settings::{self, Settings};
use serde::Serialize;
#[cfg(unix)]
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(unix)]
use crate::program::{Found, look};

/// Where git may be besides the `PATH`, after it: Homebrew on Apple
/// silicon, Homebrew on Intel (and many hand-made installs), MacPorts.
#[cfg(unix)]
pub(crate) const FOLDERS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// Whether the user may choose a git: only where [`look`] checks it (Unix).
/// Elsewhere the `PATH`'s git is used, and a saved choice is ignored.
pub const CAN_CHOOSE: bool = cfg!(unix);

/// Why choosing a git is refused where [`CAN_CHOOSE`] is false.
pub const CANT_CHOOSE: &str = "Choosing git isn't available on Windows yet.";

/// How long one search for git may take, every `git --version` in it
/// together: a git that hangs can't hold the others (and the requests
/// waiting for git) longer than that.
const SEARCH_TIME: Duration = Duration::from_secs(10);

/// Why no git is given once a search's time is up.
const OUT_OF_TIME: &str = "ClueDiff ran out of time looking for git";

/// How long one `git --version` may take within [`SEARCH_TIME`]: a git that
/// hangs leaves time to try the places after it.
const PROBE_TIME: Duration = Duration::from_secs(3);

/// What [`look`] finds; on Windows, the `PATH`'s `git`, unchecked.
#[cfg(not(unix))]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    Program(PathBuf),
    Nothing,
    Unguarded(String),
}

#[cfg(not(unix))]
fn look(place: &Path) -> Found {
    Found::Program(place.to_owned())
}

/// The git in use, for the start screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    /// True when the user chose the git; false when ClueDiff looked for it.
    pub chosen: bool,
    /// [`CAN_CHOOSE`]: the start screen offers "Change git…" only then.
    pub can_choose: bool,
    /// The git, when one can be used.
    pub git: Option<UsedGit>,
    /// Why none can be used.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsedGit {
    /// Where it was found or chosen (e.g. `/opt/homebrew/bin/git`).
    pub path: String,
    /// What `git --version` said, e.g. `git version 2.54.0`.
    pub version: String,
}

/// A git that passed the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Checked {
    /// Where it was found or chosen.
    place: PathBuf,
    /// The real path it is started by.
    program: PathBuf,
    /// What `git --version` said.
    version: String,
}

/// The choice, the git it gave, and where the choice is saved.
#[derive(Debug, Default)]
struct State {
    chosen: Option<PathBuf>,
    checked: Option<Checked>,
    /// The settings file; `None` (in tests) saves nothing.
    settings: Option<PathBuf>,
}

static STATE: Mutex<State> = Mutex::new(State {
    chosen: None,
    checked: None,
    settings: None,
});

fn state() -> MutexGuard<'static, State> {
    // Nothing in the state can be left half-changed by a panic.
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The real path of the git to start, or why none can be used, found by
/// `deadline` (the git call's) at the latest.
pub(crate) fn program(deadline: Instant) -> Result<PathBuf, String> {
    let mut state = state();
    let until = search_ends().min(deadline);
    let probe = probe_until(until);
    state
        .current(&candidates_from_env(), &probe, until)
        .map(|checked| checked.program)
}

/// The git in use, or why none can be used, for the start screen: always
/// checked again, so the version shown is the one installed now (a git
/// replaced at the same path, or `/usr/bin/git` after an update of the
/// Command Line Tools, keeps its path).
pub fn info() -> GitInfo {
    let mut state = state();
    let until = search_ends();
    let probe = probe_until(until);
    let found = state.fresh(&candidates_from_env(), &probe, until);
    state.info(found)
}

/// Reads the choice saved in `file` (the app's settings file), once at
/// start.
pub fn load_settings(file: PathBuf) {
    let saved = settings::load(&file);
    let mut state = state();
    state.chosen = chosen_from(saved);
    state.checked = None;
    state.settings = Some(file);
}

/// Uses `path` from now on, if it can be used, and saves the choice.
/// Otherwise nothing changes and the error says why.
pub fn choose(path: PathBuf) -> Result<GitInfo, String> {
    if !CAN_CHOOSE {
        return Err(CANT_CHOOSE.to_owned());
    }
    let mut state = state();
    let place = stable_place(&path, &candidates_from_env());
    let probe = probe_until(search_ends());
    let (path, checked) = checked_choice(&path, place, &probe)?;
    state.save(Some(path.clone()))?;
    state.chosen = Some(path);
    state.checked = Some(checked.clone());
    Ok(state.info(Ok(checked)))
}

/// Goes back to looking for git, and saves that.
pub fn use_automatic() -> Result<GitInfo, String> {
    let mut state = state();
    state.save(None)?;
    state.chosen = None;
    state.checked = None;
    let until = search_ends();
    let probe = probe_until(until);
    let found = state.current(&candidates_from_env(), &probe, until);
    Ok(state.info(found))
}

/// The folder of the git in use, for the picker to start in.
pub fn folder() -> Option<PathBuf> {
    let state = state();
    let place = state.checked.as_ref()?.place.parent()?;
    Some(place.to_owned())
}

impl State {
    /// The git to use: the remembered one if its place still leads to the
    /// same program, else the chosen one or the first usable candidate.
    /// A search for git ends at `until`.
    fn current(
        &mut self,
        candidates: &[PathBuf],
        probe: &dyn Fn(&Path) -> Result<String, String>,
        until: Instant,
    ) -> Result<Checked, String> {
        // Nothing is looked at once the time is up, not even the remembered
        // place: a disk that stopped answering could hold the lock longer.
        if Instant::now() >= until {
            return Err(OUT_OF_TIME.to_owned());
        }
        if let Some(checked) = &self.checked {
            if look(&checked.place) == Found::Program(checked.program.clone()) {
                return Ok(checked.clone());
            }
            self.checked = None;
        }
        let found = match &self.chosen {
            Some(chosen) => check_chosen(chosen, probe)?,
            None => search(candidates, probe, until)?,
        };
        self.checked = Some(found.clone());
        Ok(found)
    }

    /// [`State::current`], without the remembered git: checked again.
    fn fresh(
        &mut self,
        candidates: &[PathBuf],
        probe: &dyn Fn(&Path) -> Result<String, String>,
        until: Instant,
    ) -> Result<Checked, String> {
        self.checked = None;
        self.current(candidates, probe, until)
    }

    fn info(&self, found: Result<Checked, String>) -> GitInfo {
        let (git, error) = match found {
            Ok(checked) => (
                Some(UsedGit {
                    path: shown(&checked.place),
                    version: checked.version,
                }),
                None,
            ),
            Err(e) => (None, Some(e)),
        };
        GitInfo {
            chosen: self.chosen.is_some(),
            can_choose: CAN_CHOOSE,
            git,
            error,
        }
    }

    fn save(&self, git: Option<PathBuf>) -> Result<(), String> {
        match &self.settings {
            Some(file) => settings::update(file, |saved| saved.git = git),
            None => Ok(()),
        }
    }
}

/// The git a saved choice names, where a choice is allowed.
fn chosen_from(saved: Settings) -> Option<PathBuf> {
    saved.git.filter(|_| CAN_CHOOSE)
}

/// A place as the start screen shows it.
fn shown(place: &Path) -> String {
    if cfg!(unix) {
        place.display().to_string()
    } else {
        "git from the PATH".to_owned()
    }
}

/// What `program --version` says, within `each` and before `until`. On the
/// thread of a request, never past the request's own deadline either (see
/// `Git::run`).
fn probe(program: &Path, until: Instant, each: Duration) -> Result<String, String> {
    let out = Git::new(".")
        .program(program)
        .arg("--version")
        .timeout(each)
        .deadline(until)
        .run()?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// When a search for git that starts now ends: after [`SEARCH_TIME`], or
/// at the deadline of the request on this thread if that is sooner.
fn search_ends() -> Instant {
    super::request::deadline_or(Instant::now() + SEARCH_TIME)
}

/// [`probe`] for one search, which ends at `until`.
fn probe_until(until: Instant) -> impl Fn(&Path) -> Result<String, String> {
    move |program| probe(program, until, PROBE_TIME)
}

/// `Ok` when `version` (what `git --version` said) is new enough.
fn supported(version: &str) -> Result<(), String> {
    let (major, minor) = MIN_GIT_VERSION;
    match parse_version(version) {
        Some(found) if found >= MIN_GIT_VERSION => Ok(()),
        Some(_) => Err(format!("{version}, older than {major}.{minor}")),
        None => Err(format!("not git? `--version` said: {version}")),
    }
}

/// The places git may be, in order: each absolute folder of the `PATH`,
/// then [`FOLDERS`], each place once.
#[cfg(unix)]
fn candidates(path: Option<OsString>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    folders.retain(|dir| dir.is_absolute());
    folders.extend(FOLDERS.iter().map(PathBuf::from));
    let mut places: Vec<PathBuf> = Vec::new();
    for place in folders.into_iter().map(|dir| dir.join("git")) {
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places
}

#[cfg(unix)]
fn candidates_from_env() -> Vec<PathBuf> {
    candidates(std::env::var_os("PATH"))
}

/// On Windows, `git` as the `PATH` names it.
#[cfg(not(unix))]
fn candidates_from_env() -> Vec<PathBuf> {
    vec![PathBuf::from("git")]
}

/// The first usable git of `candidates`, or an error that says what was
/// found and why each one can't be used. Places left at `until` aren't
/// looked at (a folder on a disk that stopped answering could hold the
/// search, and every git call waiting for it, much longer).
fn search(
    candidates: &[PathBuf],
    probe: &dyn Fn(&Path) -> Result<String, String>,
    until: Instant,
) -> Result<Checked, String> {
    let mut passed_over = Vec::new();
    let mut tried: Vec<PathBuf> = Vec::new();
    for place in candidates {
        if Instant::now() >= until {
            passed_over.push(format!(
                "{} and the places after it: not checked, the search took over {} s",
                place.display(),
                SEARCH_TIME.as_secs()
            ));
            break;
        }
        let program = match look(place) {
            Found::Program(program) => program,
            Found::Nothing => continue,
            Found::Unguarded(why) => {
                passed_over.push(format!(
                    "{}: someone else on this computer could replace it, because {why}",
                    place.display()
                ));
                continue;
            }
        };
        // Two places leading to the same program (a link) are one git.
        if tried.contains(&program) {
            continue;
        }
        tried.push(program.clone());
        match probe(&program).and_then(|version| supported(&version).map(|()| version)) {
            Ok(version) => {
                return Ok(Checked {
                    place: place.clone(),
                    program,
                    version,
                });
            }
            Err(why) => passed_over.push(format!("{}: {why}", place.display())),
        }
    }
    let (major, minor) = MIN_GIT_VERSION;
    Err(if passed_over.is_empty() {
        format!(
            "git not found. ClueDiff looked for it in the PATH and in {}. Install git \
             {major}.{minor} or newer, or choose one.",
            folders_shown()
        )
    } else {
        format!(
            "ClueDiff needs git {major}.{minor} or newer, and can't use the ones it found \
             ({}). Install a newer git (e.g. with Homebrew), or choose one.",
            passed_over.join("; ")
        )
    })
}

#[cfg(unix)]
fn folders_shown() -> String {
    FOLDERS.join(", ")
}

#[cfg(not(unix))]
fn folders_shown() -> String {
    "no other folder".to_owned()
}

/// Where to remember the git picked at `picked`. The macOS file picker may
/// hand back the file a link leads to, e.g. Homebrew's
/// `/opt/homebrew/Cellar/git/2.54.0/bin/git` for `/opt/homebrew/bin/git`,
/// which an upgrade removes, while the link follows upgrades. So a file
/// (not a link) in Homebrew's layout, `<prefix>/Cellar/git/…`, is
/// remembered by the first of `candidates` that is that prefix's own link,
/// `<prefix>/bin/git`, and leads to it. Anything else is kept as picked: a
/// link the picker handed back, a version picked on purpose, or a link of
/// the user's own (e.g. `~/bin/git`), which could later lead elsewhere.
fn stable_place(picked: &Path, candidates: &[PathBuf]) -> PathBuf {
    let is_link = std::fs::symlink_metadata(picked).is_ok_and(|meta| meta.is_symlink());
    let Found::Program(program) = look(picked) else {
        return picked.to_owned();
    };
    if is_link {
        return picked.to_owned();
    }
    let same_install = |place: &&PathBuf| {
        place
            .parent()
            .and_then(Path::parent)
            .and_then(|prefix| std::fs::canonicalize(prefix).ok())
            .is_some_and(|prefix| program.starts_with(prefix.join("Cellar/git")))
    };
    candidates
        .iter()
        .filter(same_install)
        .find(|place| look(place) == Found::Program(program.clone()))
        .cloned()
        .unwrap_or_else(|| picked.to_owned())
}

/// The place to save for the git picked at `picked`, and that git checked.
/// Only the program picked is run (`--version`); `place` (from
/// [`stable_place`]) is then saved if it still leads to that program, else
/// `picked` itself (an upgrade may have moved the link in between).
fn checked_choice(
    picked: &Path,
    place: PathBuf,
    probe: &dyn Fn(&Path) -> Result<String, String>,
) -> Result<(PathBuf, Checked), String> {
    let checked = check_chosen(picked, probe)?;
    if place != picked && look(&place) == Found::Program(checked.program.clone()) {
        let checked = Checked {
            place: place.clone(),
            ..checked
        };
        return Ok((place, checked));
    }
    Ok((picked.to_owned(), checked))
}

/// The git the user chose at `place`, if it can be used.
fn check_chosen(
    place: &Path,
    probe: &dyn Fn(&Path) -> Result<String, String>,
) -> Result<Checked, String> {
    let shown = place.display();
    let program = match look(place) {
        Found::Program(program) => program,
        Found::Nothing => {
            return Err(format!(
                "The git you chose, {shown}, isn't there, or isn't a program you may run. \
                 Choose another, or use the one ClueDiff finds."
            ));
        }
        Found::Unguarded(why) => {
            return Err(format!(
                "ClueDiff doesn't run the git you chose, {shown}: someone else on this \
                 computer could replace it, because {why}."
            ));
        }
    };
    let version = probe(&program)
        .and_then(|version| supported(&version).map(|()| version))
        .map_err(|why| {
            let (major, minor) = MIN_GIT_VERSION;
            format!(
                "ClueDiff can't use the git you chose, {shown} ({why}): it needs git \
                 {major}.{minor} or newer."
            )
        })?;
    Ok(Checked {
        place: place.to_owned(),
        program,
        version,
    })
}

#[cfg(test)]
mod on_every_system {
    use super::*;

    #[test]
    fn a_saved_choice_counts_only_where_choosing_is_allowed() {
        let saved = Settings {
            git: Some(PathBuf::from("/usr/bin/git")),
            ..Settings::default()
        };
        assert_eq!(chosen_from(saved).is_some(), CAN_CHOOSE);
        assert_eq!(chosen_from(Settings::default()), None);
        assert_eq!(
            State::default().info(Err(String::new())).can_choose,
            CAN_CHOOSE
        );
        if !CAN_CHOOSE {
            assert_eq!(choose(PathBuf::from("git")), Err(CANT_CHOOSE.to_owned()));
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::git::TempDir;
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// A folder for fake gits.
    fn folder() -> TempDir {
        TempDir::new_in(&std::env::temp_dir(), "cluediff-which").unwrap()
    }

    /// A fake git in `dir/<name>/git` that answers `--version` with
    /// `version`. Returns its place.
    fn fake_git(dir: &TempDir, name: &str, version: &str) -> PathBuf {
        let bin = dir.path().join(name);
        fs::create_dir(&bin).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        let git = bin.join("git");
        crate::testing::write_script(&git, &format!("#!/bin/sh\necho '{version}'\n"));
        git
    }

    /// The real probe, with a whole search's time.
    /// [`probe`] with time enough for a fake git on a busy machine.
    fn probe_now(program: &Path) -> Result<String, String> {
        probe(program, later(), Duration::from_secs(60))
    }

    /// When a search that starts now ends: not before its probes are done.
    fn later() -> Instant {
        Instant::now() + Duration::from_secs(60)
    }

    fn real(path: &Path) -> PathBuf {
        fs::canonicalize(path).unwrap()
    }

    #[test]
    fn looks_in_the_path_then_in_the_usual_folders() {
        let path = OsString::from("/usr/bin:relative/bin::/usr/local/bin:/opt/tools");
        assert_eq!(
            candidates(Some(path)),
            [
                "/usr/bin/git",
                "/usr/local/bin/git",
                "/opt/tools/git",
                "/opt/homebrew/bin/git",
                "/opt/local/bin/git",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(candidates(None).len(), FOLDERS.len());
    }

    #[test]
    fn takes_the_first_git_that_is_new_enough() {
        let dir = folder();
        let old = fake_git(&dir, "old", "git version 2.39.5 (Apple Git-154)");
        let new = fake_git(&dir, "new", "git version 2.54.0");
        let newer = fake_git(&dir, "newer", "git version 2.60.0");
        let missing = dir.path().join("missing/git");
        let places = [missing, old.clone(), new.clone(), newer];
        let found = search(&places, &probe_now, later()).unwrap();
        assert_eq!(found.place, new);
        assert_eq!(found.program, real(&new));
        assert_eq!(found.version, "git version 2.54.0");

        // Only too old, or something else: the error names each one.
        let other = fake_git(&dir, "other", "something else");
        let err = search(&[old.clone(), other], &probe_now, later()).unwrap_err();
        assert!(err.contains("needs git 2.45 or newer"), "{err}");
        assert!(
            err.contains("git version 2.39.5 (Apple Git-154), older than 2.45"),
            "{err}"
        );
        assert!(err.contains("not git?"), "{err}");

        let err = search(&[dir.path().join("none/git")], &probe_now, later()).unwrap_err();
        assert!(err.starts_with("git not found"), "{err}");
        assert!(err.contains("/opt/homebrew/bin"), "{err}");
    }

    #[test]
    fn a_git_others_could_replace_is_passed_over() {
        let dir = folder();
        let shared = fake_git(&dir, "shared", "git version 2.54.0");
        let mine = fake_git(&dir, "mine", "git version 2.50.1");
        fs::set_permissions(shared.parent().unwrap(), fs::Permissions::from_mode(0o777)).unwrap();
        let found = search(&[shared.clone(), mine.clone()], &probe_now, later()).unwrap();
        assert_eq!(found.place, mine);
        let err = search(std::slice::from_ref(&shared), &probe_now, later()).unwrap_err();
        assert!(err.contains("could replace it"), "{err}");
        let err = check_chosen(&shared, &probe_now).unwrap_err();
        assert!(err.contains("doesn't run the git you chose"), "{err}");
    }

    #[test]
    fn a_link_to_a_git_already_tried_is_not_tried_again() {
        let dir = folder();
        let old = fake_git(&dir, "old", "git version 2.30.0");
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&old, &link).unwrap();
        let probes = Cell::new(0);
        let counting = |program: &Path| {
            probes.set(probes.get() + 1);
            probe_now(program)
        };
        assert!(search(&[old, link], &counting, later()).is_err());
        assert_eq!(probes.get(), 1);
    }

    #[test]
    fn a_chosen_git_is_the_only_one_tried() {
        let dir = folder();
        let found = fake_git(&dir, "found", "git version 2.54.0");
        let chosen = fake_git(&dir, "chosen", "git version 2.30.0");
        let mut state = State {
            chosen: Some(chosen.clone()),
            ..State::default()
        };
        let err = state
            .current(std::slice::from_ref(&found), &probe_now, later())
            .unwrap_err();
        assert!(err.contains("can't use the git you chose"), "{err}");
        assert!(err.contains("older than 2.45"), "{err}");
        assert!(state.info(Err(err)).chosen);

        let missing = dir.path().join("gone/git");
        let err = check_chosen(&missing, &probe_now).unwrap_err();
        assert!(err.contains("isn't there"), "{err}");

        state.chosen = None;
        assert_eq!(
            state
                .current(std::slice::from_ref(&found), &probe_now, later())
                .unwrap()
                .place,
            found
        );
    }

    #[test]
    fn a_failure_is_retried_and_a_success_remembered_while_it_holds() {
        let dir = folder();
        let git = fake_git(&dir, "bin", "git version 2.54.0");
        let probes = Cell::new(0);
        let answer = Cell::new("git timed out");
        let counting = |_: &Path| {
            probes.set(probes.get() + 1);
            match answer.get() {
                "git timed out" => Err("git timed out".to_owned()),
                version => Ok(version.to_owned()),
            }
        };
        let mut state = State::default();
        let places = [git.clone()];
        assert!(state.current(&places, &counting, later()).is_err());
        answer.set("git version 2.54.0");
        assert!(state.current(&places, &counting, later()).is_ok());
        assert!(state.current(&places, &counting, later()).is_ok());
        assert_eq!(probes.get(), 2, "the last one must be remembered");
        // The start screen asks again, and then remembers the new answer.
        answer.set("git version 2.54.1");
        assert_eq!(
            state.fresh(&places, &counting, later()).unwrap().version,
            "git version 2.54.1"
        );
        assert_eq!(probes.get(), 3);
        assert!(state.current(&places, &counting, later()).is_ok());
        assert_eq!(probes.get(), 3);

        // The place now leads to another program (an upgrade): looked for
        // again.
        fs::remove_file(&git).unwrap();
        let upgraded = fake_git(&dir, "upgraded", "git version 2.55.0");
        std::os::unix::fs::symlink(&upgraded, &git).unwrap();
        let found = state.current(&places, &counting, later()).unwrap();
        assert_eq!(found.program, real(&upgraded));
        assert_eq!(probes.get(), 4);

        // Someone else could replace it now: not used any more.
        fs::set_permissions(
            upgraded.parent().unwrap(),
            fs::Permissions::from_mode(0o777),
        )
        .unwrap();
        assert!(state.current(&places, &counting, later()).is_err());
    }

    /// A folder at `path`, with the missing folders above it, each with mode
    /// 755 whatever the umask: Ubuntu's default (002) would let the group
    /// write to them, and a git in such a folder is refused.
    fn private_tree(path: &Path) {
        if path.is_dir() {
            return;
        }
        private_tree(path.parent().unwrap());
        fs::create_dir(path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Homebrew's layout under `prefix`: `Cellar/git/<version>/bin/git`, and
    /// `bin/git` a link to it. Returns (the versioned file, the link).
    fn homebrew(prefix: &Path, version: &str) -> (PathBuf, PathBuf) {
        let keg_bin = prefix.join("Cellar/git").join(version).join("bin");
        private_tree(&keg_bin);
        let versioned = keg_bin.join("git");
        crate::testing::write_script(
            &versioned,
            &format!("#!/bin/sh\necho 'git version {version}'\n"),
        );
        private_tree(&prefix.join("bin"));
        let link = prefix.join("bin/git");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&versioned, &link).unwrap();
        (versioned, link)
    }

    #[test]
    fn a_picked_git_is_remembered_by_homebrews_own_link() {
        let dir = folder();
        let prefix = dir.path().join("homebrew");
        let (versioned, link) = homebrew(&prefix, "2.54.0");
        let other = fake_git(&dir, "other", "git version 2.50.1");
        let candidates = [other.clone(), link.clone()];

        assert_eq!(stable_place(&versioned, &candidates), link);
        // Already a candidate, or no candidate leads there: kept as picked.
        assert_eq!(stable_place(&other, &candidates), other);
        let pinned = fake_git(&dir, "pinned", "git version 2.49.0");
        assert_eq!(stable_place(&pinned, &candidates), pinned);
        let missing = dir.path().join("missing/git");
        assert_eq!(stable_place(&missing, &candidates), missing);

        // A link from another install, even if it comes first, isn't used.
        private_tree(&dir.path().join("elsewhere/bin"));
        let foreign = dir.path().join("elsewhere/bin/git");
        std::os::unix::fs::symlink(&versioned, &foreign).unwrap();
        let both = [foreign.clone(), link.clone()];
        assert_eq!(stable_place(&versioned, &both), link);
        assert_eq!(
            stable_place(&versioned, std::slice::from_ref(&foreign)),
            versioned
        );

        // A link the picker handed back is kept, whatever comes first.
        assert_eq!(stable_place(&link, &[foreign.clone(), link.clone()]), link);
        assert_eq!(
            stable_place(&foreign, &[link.clone(), foreign.clone()]),
            foreign
        );
    }

    #[test]
    fn a_link_of_ones_own_is_not_taken_for_an_install() {
        // `~/bin/git` leads to `~/tools/git-stable/bin/git`: both under the
        // same folder, but not an install's own link. Picking the file keeps
        // the file, so repointing `~/bin/git` later doesn't change the choice.
        let dir = folder();
        private_tree(&dir.path().join("tools/git-stable/bin"));
        let stable = dir.path().join("tools/git-stable/bin/git");
        crate::testing::write_script(&stable, "#!/bin/sh\necho 'git version 2.54.0'\n");
        private_tree(&dir.path().join("bin"));
        let alias = dir.path().join("bin/git");
        std::os::unix::fs::symlink(&stable, &alias).unwrap();
        assert_eq!(stable_place(&stable, std::slice::from_ref(&alias)), stable);
    }

    #[test]
    fn only_the_picked_git_is_run_and_a_moved_link_is_not_saved() {
        let dir = folder();
        let prefix = dir.path().join("homebrew");
        let (versioned, link) = homebrew(&prefix, "2.54.0");
        let ran = std::cell::RefCell::new(Vec::new());
        let recording = |program: &Path| {
            ran.borrow_mut().push(program.to_owned());
            probe_now(program)
        };

        let place = stable_place(&versioned, std::slice::from_ref(&link));
        assert_eq!(place, link);
        let (saved, checked) = checked_choice(&versioned, place.clone(), &recording).unwrap();
        assert_eq!(saved, link);
        assert_eq!(checked.place, link);
        assert_eq!(checked.program, real(&versioned));

        // An upgrade moves the link between the two steps: the new git is
        // never run, and the pick itself is saved.
        let (newer, _) = homebrew(&prefix, "2.55.0");
        assert_eq!(fs::read_link(&link).unwrap(), newer);
        let (saved, checked) = checked_choice(&versioned, place, &recording).unwrap();
        assert_eq!(saved, versioned);
        assert_eq!(checked.version, "git version 2.54.0");
        assert_eq!(*ran.borrow(), [real(&versioned), real(&versioned)]);
    }

    /// A fake git that hangs.
    fn hanging_git(dir: &TempDir, name: &str) -> PathBuf {
        let git = fake_git(dir, name, "git version 2.54.0");
        crate::testing::write_script(&git, "#!/bin/sh\nsleep 30\n");
        git
    }

    #[test]
    fn a_git_that_hangs_leaves_time_for_the_next_one() {
        let dir = folder();
        let slow = hanging_git(&dir, "slow");
        let fine = fake_git(&dir, "fine", "git version 2.54.0");
        let start = Instant::now();
        // Each probe gets 10 s: enough for the fine one even on a busy
        // machine, and the hanging one (30 s) is given up first.
        let until = start + Duration::from_secs(60);
        let each = |program: &Path| probe(program, until, Duration::from_secs(10));
        let found = search(&[slow, fine.clone()], &each, until).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(found.place, fine);
        assert!(
            start.elapsed() < Duration::from_secs(25),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn nothing_is_looked_at_once_the_time_is_up() {
        let dir = folder();
        let git = fake_git(&dir, "bin", "git version 2.54.0");
        let probes = Cell::new(0);
        let counting = |program: &Path| {
            probes.set(probes.get() + 1);
            probe_now(program)
        };
        let mut state = State::default();
        let places = [git.clone()];
        assert!(state.current(&places, &counting, later()).is_ok());
        // A caller whose deadline has passed: not even the remembered git.
        let past = Instant::now();
        assert_eq!(
            state.current(&places, &counting, past),
            Err(OUT_OF_TIME.to_owned())
        );
        state.checked = None;
        assert_eq!(
            state.current(&places, &counting, past),
            Err(OUT_OF_TIME.to_owned())
        );
        assert_eq!(probes.get(), 1);
        // The search itself stops before its first place, too.
        let err = search(&places, &counting, past).unwrap_err();
        assert!(err.contains("not checked"), "{err}");
        assert_eq!(probes.get(), 1);
    }

    #[test]
    fn a_search_stops_at_its_deadline() {
        let dir = folder();
        let slow = hanging_git(&dir, "slow");
        let slower = hanging_git(&dir, "slower");
        let fine = fake_git(&dir, "fine", "git version 2.54.0");
        let start = Instant::now();
        let until = start + Duration::from_secs(3);
        let quick = |program: &Path| probe(program, until, Duration::from_secs(2));
        let err = search(&[slow, slower.clone(), fine], &quick, until).unwrap_err();
        assert!(err.contains("timed out"), "{err}");
        assert!(
            err.contains("not checked, the search took over 10 s"),
            "{err}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn the_git_on_this_machine_is_found() {
        let info = info();
        let git = info.git.unwrap_or_else(|| panic!("{:?}", info.error));
        assert!(git.version.starts_with("git version "), "{}", git.version);
        assert!(Path::new(&git.path).is_absolute(), "{}", git.path);
    }
}
