//! The latest comparisons, behind opaque ids.
//!
//! `changed_files` keeps the comparison it computed and hands the page an
//! id; `file_contents` takes that id and reads from the same comparison. The
//! list and the diff then show the same state of the files, even if an agent
//! changes the worktree in between: what changed since shows after Refresh.
//!
//! Only the latest few comparisons are kept: each may hold a snapshot folder
//! on disk. "Latest" means latest *started*: switching A and B quickly
//! starts several comparisons, and a slow one that finishes last must not
//! push out the newest one, which the page shows. Like repository ids,
//! these ids only index what Rust already holds, so a counter is enough.
//!
//! Each comparison belongs to the repository (the repo tab) it compared:
//! closing the tab drops them all (`drop_repo`), so a closed tab's files
//! can't be read through a comparison either.

use crate::repos::RepoId;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// How many comparisons are kept. More than one, so a preview still loads
/// while a Refresh computes the next comparison.
const KEPT: usize = 4;

/// Opaque handle for a kept comparison, e.g. `"comparison-1"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ComparisonId(String);

/// The kept comparisons, ordered by when they started.
pub struct Comparisons<T>(Mutex<Inner<T>>);

struct Inner<T> {
    kept: VecDeque<(Ticket, ComparisonId, RepoId, Arc<T>)>,
    next: u64,
}

/// When a comparison started: later tickets are newer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(u64);

impl<T> Default for Comparisons<T> {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            kept: VecDeque::new(),
            next: 0,
        }))
    }
}

impl<T> Comparisons<T> {
    /// Call when a comparison starts, before computing it.
    pub fn start(&self) -> Ticket {
        let mut inner = self.lock();
        inner.next += 1;
        Ticket(inner.next)
    }

    /// Keeps the comparison of `repo` started with `ticket` and returns its
    /// id (`None` if it is already out of date: newer ones filled every
    /// place), plus the comparison that started first if room was needed
    /// (possibly this one). The caller drops it where deleting its snapshot
    /// folder can't block anything.
    ///
    /// `open` says whether `repo`'s tab is still open; it is asked under
    /// this list's lock, so a comparison whose tab closed while it was
    /// computed is never kept, not even for a moment, and pushes out no
    /// other: it comes back as the error, to be dropped the same way.
    /// (`drop_repo`, called after the tab closes, waits for this lock: a
    /// comparison kept before is dropped there.)
    pub fn add(
        &self,
        ticket: Ticket,
        repo: RepoId,
        comparison: T,
        open: impl FnOnce(&RepoId) -> bool,
    ) -> Result<(Option<ComparisonId>, Option<Arc<T>>), T> {
        let mut inner = self.lock();
        if !open(&repo) {
            return Err(comparison);
        }
        let id = ComparisonId(format!("comparison-{}", ticket.0));
        let at = inner.kept.partition_point(|(t, ..)| *t < ticket);
        inner
            .kept
            .insert(at, (ticket, id.clone(), repo, Arc::new(comparison)));
        let dropped = (inner.kept.len() > KEPT)
            .then(|| inner.kept.pop_front())
            .flatten();
        Ok(match dropped {
            Some((oldest, _, _, comparison)) => {
                ((oldest != ticket).then_some(id), Some(comparison))
            }
            None => (Some(id), None),
        })
    }

    /// The comparison behind `id`; an error once it is no longer kept, or
    /// for an id never issued.
    pub fn get(&self, id: &ComparisonId) -> Result<Arc<T>, String> {
        self.lock()
            .kept
            .iter()
            .find(|(_, kept, ..)| kept == id)
            .map(|(.., comparison)| Arc::clone(comparison))
            .ok_or_else(|| "this comparison is out of date; press Refresh".to_owned())
    }

    /// Removes every kept comparison and returns them, so the caller decides
    /// where they are dropped (and their snapshot folders deleted). A
    /// comparison a preview is still reading lives until that preview ends.
    pub fn clear(&self) -> Vec<Arc<T>> {
        self.lock()
            .kept
            .drain(..)
            .map(|(.., comparison)| comparison)
            .collect()
    }

    /// Removes the kept comparisons of `repo` (its tab was closed) and
    /// returns them, to be dropped as `clear`'s are.
    pub fn drop_repo(&self, repo: &RepoId) -> Vec<Arc<T>> {
        let mut inner = self.lock();
        let (dropped, kept) = inner
            .kept
            .drain(..)
            .partition(|(_, _, owner, _)| owner == repo);
        inner.kept = kept;
        dropped
            .into_iter()
            .map(|(.., comparison)| comparison)
            .collect::<Vec<_>>()
    }

    /// A panic while the lock was held can't leave the list half-written
    /// (every change is one insert or pop), so a poisoned lock is still
    /// usable.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner<T>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> RepoId {
        serde_json::from_str(&format!("{name:?}")).unwrap()
    }

    /// Every tab is still open.
    fn open(_: &RepoId) -> bool {
        true
    }

    /// Starts and keeps a comparison of `repo-1` at once.
    fn add<T>(kept: &Comparisons<T>, comparison: T) -> (ComparisonId, Option<Arc<T>>) {
        add_for(kept, "repo-1", comparison)
    }

    fn add_for<T>(
        kept: &Comparisons<T>,
        owner: &str,
        comparison: T,
    ) -> (ComparisonId, Option<Arc<T>>) {
        let ticket = kept.start();
        let (id, dropped) = kept
            .add(ticket, repo(owner), comparison, open)
            .ok()
            .unwrap();
        (id.expect("the newest comparison is kept"), dropped)
    }

    #[test]
    fn returns_each_kept_comparison_for_its_id() {
        let kept = Comparisons::default();
        let (a, _) = add(&kept, "a");
        let (b, _) = add(&kept, "b");
        assert_ne!(a, b);
        assert_eq!(*kept.get(&a).unwrap(), "a");
        assert_eq!(*kept.get(&b).unwrap(), "b");
    }

    #[test]
    fn keeps_only_the_latest_comparisons() {
        let kept = Comparisons::default();
        let ids: Vec<ComparisonId> = (0..KEPT)
            .map(|n| {
                let (id, dropped) = add(&kept, n);
                assert!(dropped.is_none());
                id
            })
            .collect();
        let (newest, dropped) = add(&kept, KEPT);
        assert_eq!(dropped.as_deref(), Some(&0));
        assert!(kept.get(&ids[0]).unwrap_err().contains("out of date"));
        assert_eq!(*kept.get(&ids[1]).unwrap(), 1);
        assert_eq!(*kept.get(&newest).unwrap(), KEPT);
    }

    /// The page shows the comparison it started last. Older comparisons
    /// that finish after it (slow snapshots) must not push it out.
    #[test]
    fn comparisons_finishing_late_never_push_out_a_newer_one() {
        let kept = Comparisons::default();
        let tickets: Vec<Ticket> = (0..=KEPT).map(|_| kept.start()).collect();
        let (newest, _) = kept
            .add(tickets[KEPT], repo("repo-1"), "newest", open)
            .unwrap();
        let newest = newest.unwrap();
        for ticket in &tickets[1..KEPT] {
            let (id, _) = kept.add(*ticket, repo("repo-1"), "older", open).unwrap();
            assert!(id.is_some());
        }
        // The oldest finishes last: out of date at once, and said so.
        let (id, dropped) = kept
            .add(tickets[0], repo("repo-1"), "oldest", open)
            .unwrap();
        assert_eq!(id, None);
        assert_eq!(dropped.as_deref(), Some(&"oldest"));
        assert_eq!(*kept.get(&newest).unwrap(), "newest");
    }

    #[test]
    fn rejects_ids_it_never_issued() {
        let kept = Comparisons::default();
        add(&kept, ());
        for forged in ["comparison-2", "comparison-0", "", "repo-1"] {
            let err = kept.get(&ComparisonId(forged.to_owned())).unwrap_err();
            assert!(err.contains("out of date"), "{forged}: {err}");
        }
    }

    #[test]
    fn clear_hands_back_every_kept_comparison() {
        let kept = Comparisons::default();
        let ids: Vec<ComparisonId> = (0..KEPT).map(|n| add(&kept, n).0).collect();
        let mut cleared: Vec<usize> = kept.clear().iter().map(|c| **c).collect();
        cleared.sort();
        assert_eq!(cleared, (0..KEPT).collect::<Vec<_>>());
        for id in &ids {
            assert!(kept.get(id).unwrap_err().contains("out of date"));
        }
        assert!(kept.clear().is_empty());
    }

    #[test]
    fn closing_a_tab_drops_its_comparisons_only() {
        let kept = Comparisons::default();
        let (a1, _) = add_for(&kept, "repo-1", "a1");
        let (b, _) = add_for(&kept, "repo-2", "b");
        let (a2, _) = add_for(&kept, "repo-1", "a2");
        let mut dropped: Vec<&str> = kept
            .drop_repo(&repo("repo-1"))
            .iter()
            .map(|c| **c)
            .collect();
        dropped.sort();
        assert_eq!(dropped, ["a1", "a2"]);
        for id in [&a1, &a2] {
            assert!(kept.get(id).unwrap_err().contains("out of date"));
        }
        assert_eq!(*kept.get(&b).unwrap(), "b");
        assert!(kept.drop_repo(&repo("repo-1")).is_empty());
    }

    /// Its tab closed while it compared: never kept, and no other pushed out.
    #[test]
    fn a_comparison_of_a_closed_tab_is_never_kept() {
        let kept = Comparisons::default();
        let ids: Vec<ComparisonId> = (0..KEPT).map(|n| add_for(&kept, "repo-2", n).0).collect();
        let ticket = kept.start();
        let back = kept.add(ticket, repo("repo-1"), KEPT, |repo| {
            *repo != super::tests::repo("repo-1")
        });
        assert_eq!(back.err(), Some(KEPT));
        assert!(
            kept.get(&ComparisonId(format!("comparison-{}", ticket.0)))
                .is_err()
        );
        for (n, id) in ids.iter().enumerate() {
            assert_eq!(*kept.get(id).unwrap(), n);
        }
    }

    #[test]
    fn a_comparison_in_use_outlives_its_removal() {
        let kept = Comparisons::default();
        let (id, _) = add(&kept, String::from("first"));
        let in_use = kept.get(&id).unwrap();
        for n in 0..KEPT {
            add(&kept, n.to_string());
        }
        assert!(kept.get(&id).is_err());
        assert_eq!(*in_use, "first");
    }
}
