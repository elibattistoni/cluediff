//! The user guide on the website (CD-414): Help → ClueDiff Guide, and the
//! panels' "Learn more" links, open it in the user's browser.
//!
//! The page names only a [`Section`], never an address: the app builds the
//! address itself, so nothing on the page can open any other one. The
//! sections and their anchors are the table "Links from the app" in
//! `docs/guide/README.md`; an anchor never changes, because installed apps
//! link to it.

use serde::Deserialize;
use std::path::Path;
use std::process::Command;

/// The guide's address on the website.
pub const ADDRESS: &str = "https://cluediff.com/guide/";

/// The system's own opener, by its full path, never looked up in `PATH`.
#[cfg(target_os = "macos")]
const OPENER: &str = "/usr/bin/open";
#[cfg(not(target_os = "macos"))]
const OPENER: &str = "/usr/bin/xdg-open";

/// The `PATH` of the opener and the helpers it starts (`xdg-open` is a script
/// that runs others): the system's, as for git and the agents, so a folder
/// someone else can write to is never searched.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// A section the app links to, as its anchor on the guide page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Section {
    TerminalCommand,
    ClaudeCode,
    Codex,
    WhatAskWhySends,
}

impl Section {
    /// Every section, for the tests.
    #[cfg(test)]
    const ALL: [Section; 4] = [
        Section::TerminalCommand,
        Section::ClaudeCode,
        Section::Codex,
        Section::WhatAskWhySends,
    ];

    fn anchor(self) -> &'static str {
        match self {
            Section::TerminalCommand => "terminal-command",
            Section::ClaudeCode => "claude-code",
            Section::Codex => "codex",
            Section::WhatAskWhySends => "what-ask-why-sends",
        }
    }
}

/// The guide's address, at `section` if any.
pub fn address(section: Option<Section>) -> String {
    match section {
        Some(section) => format!("{ADDRESS}#{}", section.anchor()),
        None => ADDRESS.to_string(),
    }
}

/// Opens the guide, at `section` if any, in the user's default browser,
/// with the system's own opener (`open` on macOS, `xdg-open` on Linux), and
/// says if it failed. Blocks until the opener exits (`open` hands the address
/// to the system and exits at once): run it on a blocking thread, never on
/// the main one.
pub fn open(section: Option<Section>) -> Result<(), String> {
    open_address("the guide", &address(section))
}

/// Opens `address`, one the app built itself, in the user's default
/// browser; `what` names it in the error. Blocks as [`open`] does.
pub(crate) fn open_address(what: &str, address: &str) -> Result<(), String> {
    run(Path::new(OPENER), what, address)
}

fn run(opener: &Path, what: &str, address: &str) -> Result<(), String> {
    let failed =
        |why: String| format!("Couldn't open {what} in your browser ({why}). It's at {address}");
    let status = Command::new(opener)
        .arg(address)
        .env("PATH", PATH)
        .status()
        .map_err(|e| failed(e.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(failed(status.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_names_a_section_by_its_anchor() {
        for section in Section::ALL {
            let named: Section =
                serde_json::from_value(serde_json::json!(section.anchor())).unwrap();
            assert_eq!(named, section);
        }
        assert!(serde_json::from_value::<Section>(serde_json::json!("https://x.test")).is_err());
    }

    #[test]
    fn the_address_is_the_guide_with_the_section_anchor() {
        assert_eq!(address(None), "https://cluediff.com/guide/");
        assert_eq!(
            address(Some(Section::WhatAskWhySends)),
            "https://cluediff.com/guide/#what-ask-why-sends"
        );
    }

    #[test]
    fn says_when_the_opener_fails() {
        assert_eq!(
            run(Path::new("/usr/bin/true"), "the guide", ADDRESS),
            Ok(())
        );
        let failed = run(Path::new("/usr/bin/false"), "the guide", ADDRESS).unwrap_err();
        assert!(
            failed.ends_with("It's at https://cluediff.com/guide/"),
            "{failed}"
        );
        assert!(run(Path::new("/nonexistent/opener"), "the guide", ADDRESS).is_err());
    }

    /// The table's rows under `heading`, up to the next heading: each row's cells.
    fn table<'a>(outline: &'a str, heading: &str) -> Vec<Vec<&'a str>> {
        outline
            .lines()
            .skip_while(|line| *line != heading)
            .skip(1)
            .take_while(|line| !line.starts_with('#'))
            .filter(|line| line.starts_with('|') && !line.starts_with("| ---"))
            .skip(1) // the header row
            .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
            .collect()
    }

    /// Installed apps link to these anchors: "Links from the app" in the
    /// guide's outline lists exactly the app's sections, and each one is a
    /// section of the guide.
    #[test]
    fn every_anchor_is_one_of_the_guide_sections() {
        let outline = include_str!("../../docs/guide/README.md");
        let sections: Vec<&str> = table(outline, "## The sections")
            .iter()
            .map(|row| row[1].trim_matches('`'))
            .collect();
        let mut linked: Vec<&str> = table(outline, "### Links from the app")
            .iter()
            .filter_map(|row| row[1].strip_prefix("`#")?.strip_suffix('`'))
            .collect();
        let mut ours: Vec<&str> = Section::ALL.iter().map(|s| s.anchor()).collect();
        linked.sort_unstable();
        ours.sort_unstable();
        assert_eq!(linked, ours, "\"Links from the app\" and guide.rs differ");
        for anchor in ours {
            assert!(
                sections.contains(&anchor),
                "#{anchor} is not a section of the guide"
            );
        }
    }
}
