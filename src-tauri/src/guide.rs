//! The user guide on the website (CD-414): Help → ClueDiff Guide, and the
//! panels' "Learn more" links, open it in the user's browser.
//!
//! The page names only a [`Section`], never an address: the app builds the
//! address itself, so nothing on the page can open any other one. The
//! sections and their anchors are the table "Links from the app" in
//! `docs/guide/README.md`; an anchor never changes, because installed apps
//! link to it.

use serde::Deserialize;
use std::process::Command;

/// The guide's address on the website.
pub const ADDRESS: &str = "https://cluediff.com/guide/";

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
/// with the system's own opener (`open` on macOS, `xdg-open` on Linux).
/// Doesn't wait for the browser: the opener is reaped on a thread of its own.
pub fn open(section: Option<Section>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let opener = "/usr/bin/open";
    #[cfg(not(target_os = "macos"))]
    let opener = "xdg-open";
    let mut child = Command::new(opener)
        .arg(address(section))
        .spawn()
        .map_err(|e| format!("Couldn't open the guide in your browser: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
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

    /// Installed apps link to these anchors: each one must stay in the
    /// guide's table of sections and in its "Links from the app".
    #[test]
    fn every_anchor_is_one_of_the_guide_sections() {
        let outline = include_str!("../../docs/guide/README.md");
        let (sections, links) = outline
            .split_once("### Links from the app")
            .expect("the guide outline has \"Links from the app\"");
        for section in Section::ALL {
            let anchor = section.anchor();
            assert!(
                sections.contains(&format!("| `{anchor}` |")),
                "#{anchor} is not a section of docs/guide/README.md"
            );
            assert!(
                links.contains(&format!("`#{anchor}`")),
                "#{anchor} is not in \"Links from the app\""
            );
        }
    }
}
