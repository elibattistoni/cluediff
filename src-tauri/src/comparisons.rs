//! The latest comparisons, behind opaque ids.
//!
//! `changed_files` keeps the comparison it computed and hands the page an
//! id; `file_contents` takes that id and reads from the same comparison. The
//! list and the diff then show the same state of the files, even if an agent
//! changes the worktree in between: what changed since shows after Refresh.
//!
//! Only the last few comparisons are kept: each may hold a snapshot folder
//! on disk. Like repository ids, these ids only index what Rust already
//! holds, so a counter is enough.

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

/// The kept comparisons, newest last.
pub struct Comparisons<T>(Mutex<Inner<T>>);

struct Inner<T> {
    kept: VecDeque<(ComparisonId, Arc<T>)>,
    next: u64,
}

impl<T> Default for Comparisons<T> {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            kept: VecDeque::new(),
            next: 0,
        }))
    }
}

impl<T> Comparisons<T> {
    /// Keeps `comparison` and returns its id, plus the oldest comparison if
    /// it had to make room. The caller drops that one where deleting its
    /// snapshot folder can't block anything.
    pub fn add(&self, comparison: T) -> (ComparisonId, Option<Arc<T>>) {
        let mut inner = self.lock();
        inner.next += 1;
        let id = ComparisonId(format!("comparison-{}", inner.next));
        inner.kept.push_back((id.clone(), Arc::new(comparison)));
        let dropped = (inner.kept.len() > KEPT)
            .then(|| inner.kept.pop_front())
            .flatten()
            .map(|(_, oldest)| oldest);
        (id, dropped)
    }

    /// The comparison behind `id`; an error once it is no longer kept, or
    /// for an id never issued.
    pub fn get(&self, id: &ComparisonId) -> Result<Arc<T>, String> {
        self.lock()
            .kept
            .iter()
            .find(|(kept, _)| kept == id)
            .map(|(_, comparison)| Arc::clone(comparison))
            .ok_or_else(|| "this comparison is out of date; press Refresh".to_owned())
    }

    /// A panic while the lock was held can't leave the list half-written
    /// (every change is one push or pop), so a poisoned lock is still usable.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner<T>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_each_kept_comparison_for_its_id() {
        let kept = Comparisons::default();
        let (a, _) = kept.add("a");
        let (b, _) = kept.add("b");
        assert_ne!(a, b);
        assert_eq!(*kept.get(&a).unwrap(), "a");
        assert_eq!(*kept.get(&b).unwrap(), "b");
    }

    #[test]
    fn keeps_only_the_latest_comparisons() {
        let kept = Comparisons::default();
        let ids: Vec<ComparisonId> = (0..KEPT)
            .map(|n| {
                let (id, dropped) = kept.add(n);
                assert!(dropped.is_none());
                id
            })
            .collect();
        let (newest, dropped) = kept.add(KEPT);
        assert_eq!(dropped.as_deref(), Some(&0));
        assert!(kept.get(&ids[0]).unwrap_err().contains("out of date"));
        assert_eq!(*kept.get(&ids[1]).unwrap(), 1);
        assert_eq!(*kept.get(&newest).unwrap(), KEPT);
    }

    #[test]
    fn rejects_ids_it_never_issued() {
        let kept = Comparisons::default();
        kept.add(());
        for forged in ["comparison-2", "comparison-0", "", "repo-1"] {
            let err = kept.get(&ComparisonId(forged.to_owned())).unwrap_err();
            assert!(err.contains("out of date"), "{forged}: {err}");
        }
    }

    #[test]
    fn a_comparison_in_use_outlives_its_removal() {
        let kept = Comparisons::default();
        let (id, _) = kept.add(String::from("first"));
        let in_use = kept.get(&id).unwrap();
        for n in 0..KEPT {
            kept.add(n.to_string());
        }
        assert!(kept.get(&id).is_err());
        assert_eq!(*in_use, "first");
    }
}
