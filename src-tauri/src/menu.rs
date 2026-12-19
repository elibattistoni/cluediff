//! The app's menu: Tauri's default menu (`Menu::default`, Tauri 2.13), with
//! "Close Window" on ⌘⇧W (Ctrl+Shift+W elsewhere) instead of ⌘W.
//!
//! ⌘W closes the repo tab shown (Elisa's choice, T170), as in browsers and
//! editors: the page handles it, with ⌘R (Refresh), as it handles the other
//! tab keys. A menu item with ⌘W would take the key before the page sees it;
//! with no tab left, the page closes the window itself.
//!
//! "Review a worktree…" (File, CD-451) asks the page to offer the shown
//! repository's worktrees, on ⌘⇧O (Ctrl+Shift+O elsewhere).
//!
//! "Use with Claude Code / Codex…" (ClueDiff menu, CD-399; also in the Help menu,
//! where users look for it, CD-418) opens the page's panel that installs the
//! `cluediff` command and agent integrations: the menu only tells the page
//! ([`Requests`]); nothing is installed from here.
//!
//! "ClueDiff Guide" (Help menu, CD-414) opens the user guide in the browser
//! (see `guide.rs`), without the page.

use serde::Serialize;
use std::sync::Mutex;
use tauri::menu::{
    AboutMetadata, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Manager, Runtime};

/// The id of the "Close Window" item.
const CLOSE_WINDOW: &str = "close-window";
/// The id of the "Use with Claude Code / Codex…" item.
const USE_WITH_AGENTS: &str = "use-with-agents";
/// The id of the same item in the Help menu: each item has its own id.
#[cfg(target_os = "macos")]
const HELP_USE_WITH_AGENTS: &str = "help-use-with-agents";
const REVIEW_WORKTREE: &str = "review-worktree";
/// The id of the "ClueDiff Guide" item.
const GUIDE: &str = "guide";

/// A menu item the page handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Item {
    UseWithAgents,
    ReviewWorktree,
}

/// Tells the page about an item; `false` when the page is gone.
type Tell = Box<dyn Fn(Item) -> bool + Send>;

/// The page's listener, and an item chosen before it listened (e.g. while
/// it reloads), told once it does.
#[derive(Default)]
pub struct Requests(Mutex<(Option<Tell>, Option<Item>)>);

impl Requests {
    /// `tell` hears of every item from now on, first of one waiting.
    pub fn listen(&self, tell: impl Fn(Item) -> bool + Send + 'static) {
        let mut inner = self.lock();
        inner.0 = Some(Box::new(tell));
        if let Some(item) = inner.1.take() {
            Self::deliver(&mut inner, item);
        }
    }

    fn tell(&self, item: Item) {
        Self::deliver(&mut self.lock(), item);
    }

    fn deliver(inner: &mut (Option<Tell>, Option<Item>), item: Item) {
        if !inner.0.as_ref().is_some_and(|tell| tell(item)) {
            inner.0 = None;
            inner.1 = Some(item);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (Option<Tell>, Option<Item>)> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The menu, as Tauri's default but for "Close Window" (see the module).
pub(crate) fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let pkg_info = app.package_info();
    let config = app.config();
    let about_metadata = AboutMetadata {
        name: Some(pkg_info.name.clone()),
        version: Some(pkg_info.version.to_string()),
        copyright: config.bundle.copyright.clone(),
        authors: config.bundle.publisher.clone().map(|p| vec![p]),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    let use_with_agents =
        |id: &str| MenuItem::with_id(app, id, "Use with Claude Code / Codex…", true, None::<&str>);
    let close_window = || {
        MenuItem::with_id(
            app,
            CLOSE_WINDOW,
            "Close Window",
            true,
            Some("CmdOrCtrl+Shift+W"),
        )
    };

    let window_menu = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            #[cfg(target_os = "macos")]
            &PredefinedMenuItem::separator(app)?,
            &close_window()?,
        ],
    )?;
    let help_menu = Submenu::with_id_and_items(
        app,
        HELP_SUBMENU_ID,
        "Help",
        true,
        &[
            #[cfg(not(target_os = "macos"))]
            &PredefinedMenuItem::about(app, None, Some(about_metadata.clone()))?,
            &MenuItem::with_id(app, GUIDE, "ClueDiff Guide", true, None::<&str>)?,
            // The panel is macOS-only for now, like the ClueDiff menu.
            #[cfg(target_os = "macos")]
            &use_with_agents(HELP_USE_WITH_AGENTS)?,
        ],
    )?;

    Menu::with_items(
        app,
        &[
            #[cfg(target_os = "macos")]
            &Submenu::with_items(
                app,
                pkg_info.name.clone(),
                true,
                &[
                    &PredefinedMenuItem::about(app, None, Some(about_metadata))?,
                    &PredefinedMenuItem::separator(app)?,
                    &use_with_agents(USE_WITH_AGENTS)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::services(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::hide(app, None)?,
                    &PredefinedMenuItem::hide_others(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::quit(app, None)?,
                ],
            )?,
            #[cfg(not(any(
                target_os = "linux",
                target_os = "dragonfly",
                target_os = "freebsd",
                target_os = "netbsd",
                target_os = "openbsd"
            )))]
            &Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &MenuItem::with_id(
                        app,
                        REVIEW_WORKTREE,
                        "Review a worktree…",
                        true,
                        Some("CmdOrCtrl+Shift+O"),
                    )?,
                    &PredefinedMenuItem::separator(app)?,
                    &close_window()?,
                    #[cfg(not(target_os = "macos"))]
                    &PredefinedMenuItem::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &PredefinedMenuItem::undo(app, None)?,
                    &PredefinedMenuItem::redo(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::cut(app, None)?,
                    &PredefinedMenuItem::copy(app, None)?,
                    &PredefinedMenuItem::paste(app, None)?,
                    &PredefinedMenuItem::select_all(app, None)?,
                ],
            )?,
            #[cfg(target_os = "macos")]
            &Submenu::with_items(
                app,
                "View",
                true,
                &[&PredefinedMenuItem::fullscreen(app, None)?],
            )?,
            &window_menu,
            &help_menu,
        ],
    )
}

/// Handles the menu's own items ("Close Window": the window in front;
/// "Use with Claude Code / Codex…", from either menu: told to the page, and
/// its window shown; "ClueDiff Guide": the guide in the browser).
pub(crate) fn on_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    if event.id() == GUIDE {
        // Off the main thread, as the opener is waited for. Nothing to show
        // if the browser can't be started: the menu has no place for an
        // error, and the guide is also on the website.
        drop(tauri::async_runtime::spawn_blocking(|| {
            drop(crate::guide::open(None));
        }));
        return;
    }
    #[cfg(target_os = "macos")]
    let use_with_agents = event.id() == USE_WITH_AGENTS || event.id() == HELP_USE_WITH_AGENTS;
    #[cfg(not(target_os = "macos"))]
    let use_with_agents = event.id() == USE_WITH_AGENTS;
    if use_with_agents || event.id() == REVIEW_WORKTREE {
        app.state::<Requests>().tell(if use_with_agents {
            Item::UseWithAgents
        } else {
            Item::ReviewWorktree
        });
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        return;
    }
    if event.id() != CLOSE_WINDOW {
        return;
    }
    let front = app
        .webview_windows()
        .into_values()
        .find(|window| window.is_focused().unwrap_or(false))
        .or_else(|| app.get_webview_window("main"));
    if let Some(window) = front {
        drop(window.close());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn an_item_chosen_before_the_page_listens_is_told_once_it_does() {
        let requests = Requests::default();
        requests.tell(Item::UseWithAgents);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&heard);
        requests.listen(move |item| {
            into.lock().unwrap().push(item);
            true
        });
        requests.tell(Item::UseWithAgents);
        assert_eq!(*heard.lock().unwrap(), [Item::UseWithAgents; 2]);
    }

    #[test]
    fn a_page_that_is_gone_leaves_the_item_for_the_next() {
        let requests = Requests::default();
        requests.listen(|_| false);
        requests.tell(Item::UseWithAgents);
        let heard = Arc::new(Mutex::new(0));
        let into = Arc::clone(&heard);
        requests.listen(move |_| {
            *into.lock().unwrap() += 1;
            true
        });
        assert_eq!(*heard.lock().unwrap(), 1);
    }
}
