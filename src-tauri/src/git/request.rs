//! One time limit per request.
//!
//! A request is what one page action asks of the git core: a comparison,
//! the preview of one file, or a listing (branches, commits, worktrees).
//! Each has one deadline, set when it starts, for everything it does: every
//! git call (the runner ends a call at the request's deadline, see
//! [`deadline`]), every file it copies or hashes (see [`Timed`] and
//! [`check`]), and finding and checking the repository and its worktrees.
//! Running out is an error that says so ([`Request::too_long`]), never a
//! partial answer.
//!
//! Two layers:
//!
//! - [`scoped`] sets the deadline for the work it runs on the current
//!   thread (a thread-local value: a helper thread the work starts gets
//!   none, so such a helper must take the deadline as a value, as
//!   `locate_by` does). Any error once the deadline has passed becomes the
//!   request's "took too long" error, whichever step noticed first.
//! - [`detached`] runs a request in a helper thread and stops waiting at
//!   its deadline. ClueDiff reads and copies files in its own process (the
//!   view's metadata, the index, the worktree), and one system call on a
//!   drive that stops answering never returns: no deadline check inside the
//!   work can end it. The app's commands go through it. A helper given up
//!   on stays blocked until the system call returns, holding one of
//!   [`MAX_REQUESTS`] permits, so repeated Refreshes against a hung drive
//!   can't pile up request threads. The pool is apart from the path
//!   resolvers' (see `resolve_with`): a request uses one of those to find
//!   its repository. A git process killed at a deadline while stuck in the
//!   drive is still reaped in the background, outside these counts.

use std::cell::Cell;
use std::io::{self, Read};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Most requests running at once (see [`detached`]).
pub(crate) const MAX_REQUESTS: usize = 32;

/// Counts the live request helpers, apart from the path resolvers.
static REQUESTS: super::Resolvers = super::Resolvers::with_cap(MAX_REQUESTS);

/// The time limit of a comparison or a preview: twice the worktree
/// check's budget, which a comparison with a worktree side includes.
pub(crate) const COMPARISON_LIMIT: Duration = Duration::from_secs(60);
/// The time limit of a listing (branches, commits, worktrees): as before
/// requests had one, the worktree check's budget.
pub(crate) const LISTING_LIMIT: Duration = Duration::from_secs(30);
/// The time limit of a pull request's download: on a slow connection a
/// large one takes far longer than anything read from the disk.
#[cfg(unfinished)]
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(180);

/// What a request does, for its limit and its "took too long" message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// A comparison of A and B (`compare`).
    Comparison,
    /// The old and new content of one changed file.
    Preview,
    /// Branches, commits or worktrees of a repository.
    Listing,
    /// The commits of a pull request, from GitHub (see [`super::pull`]).
    #[cfg(unfinished)]
    Download,
}

impl Request {
    /// How long the request may take.
    pub(crate) fn limit(self) -> Duration {
        #[cfg(test)]
        if let Some(limit) = TEST_LIMIT.get() {
            return limit;
        }
        match self {
            Self::Comparison | Self::Preview => COMPARISON_LIMIT,
            Self::Listing => LISTING_LIMIT,
            #[cfg(unfinished)]
            Self::Download => DOWNLOAD_LIMIT,
        }
    }

    /// The error when the request runs out of time.
    pub(crate) fn too_long(self) -> String {
        let what = match self {
            Self::Comparison => "the comparison",
            Self::Preview => "loading this file",
            Self::Listing => "reading the repository",
            #[cfg(unfinished)]
            Self::Download => "downloading the commits",
        };
        format!(
            "{what} took longer than {} and was stopped; press Refresh to try again",
            shown(self.limit())
        )
    }
}

/// `limit` for a message: whole seconds, or milliseconds below one second
/// (tests use short limits).
fn shown(limit: Duration) -> String {
    if limit >= Duration::from_secs(1) {
        format!("{} s", limit.as_secs())
    } else {
        format!("{} ms", limit.as_millis())
    }
}

/// The request running on a thread: its deadline and what it is.
#[derive(Clone, Copy, Debug)]
struct Current {
    deadline: Instant,
    request: Request,
}

thread_local! {
    /// The request running on this thread, if any (see [`scoped`]).
    static CURRENT: Cell<Option<Current>> = const { Cell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// Tests: a shorter limit for every request started on this thread.
    pub(crate) static TEST_LIMIT: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// Runs `work` as `request` on this thread: from now, it has the request's
/// limit (or less, inside a request that ends sooner). An error returned
/// once that deadline has passed is the request's "took too long" error.
pub(crate) fn scoped<T>(
    request: Request,
    work: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let own = Current {
        deadline: Instant::now() + request.limit(),
        request,
    };
    let outer = CURRENT.get();
    let current = match outer {
        Some(outer) if outer.deadline <= own.deadline => outer,
        _ => own,
    };
    // Restored even if `work` panics, so the thread doesn't keep a deadline.
    struct Restore(Option<Current>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.set(self.0);
        }
    }
    let _restore = Restore(outer);
    CURRENT.set(Some(current));
    work().map_err(|e| {
        if Instant::now() >= current.deadline {
            current.request.too_long()
        } else {
            e
        }
    })
}

/// The request running on this thread, as a value, for worker threads it
/// starts and waits for (see [`within`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Carried(Option<Current>);

/// The request running on this thread (see [`Carried`]).
pub(crate) fn carry() -> Carried {
    Carried(CURRENT.get())
}

/// Runs `work` on this worker thread as part of the request `carried` from
/// the thread that started it: with the same deadline, so its reads (see
/// [`Timed`]) stop when the request's do.
pub(crate) fn within<T>(carried: Carried, work: impl FnOnce() -> T) -> T {
    let outer = CURRENT.replace(carried.0);
    struct Restore(Option<Current>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.set(self.0);
        }
    }
    let _restore = Restore(outer);
    work()
}

/// The deadline of the request running on this thread, if any.
pub(crate) fn deadline() -> Option<Instant> {
    CURRENT.get().map(|c| c.deadline)
}

/// `fallback`, or the current request's deadline if that is sooner.
pub(crate) fn deadline_or(fallback: Instant) -> Instant {
    deadline().map_or(fallback, |d| d.min(fallback))
}

/// An error once the current request's deadline has passed: for loops that
/// work without git (walking, hashing, copying), between steps.
pub(crate) fn check() -> Result<(), String> {
    match CURRENT.get() {
        Some(c) if Instant::now() >= c.deadline => Err(c.request.too_long()),
        _ => Ok(()),
    }
}

/// A reader that fails once the current request's deadline has passed, so
/// one large file can't outlast it. The deadline is the one of the thread
/// that makes the reader.
pub(crate) struct Timed<R> {
    inner: R,
    current: Option<Current>,
}

impl<R> Timed<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            current: CURRENT.get(),
        }
    }
}

impl<R: Read> Read for Timed<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(c) = self.current
            && Instant::now() >= c.deadline
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                c.request.too_long(),
            ));
        }
        self.inner.read(buf)
    }
}

/// Runs `work` as `request` (see [`scoped`]) in a helper thread, and stops
/// waiting for it at the request's deadline. A helper given up on keeps
/// running until `work` returns (its result, e.g. a comparison and its
/// temporary folders, is then dropped there); it holds a permit until then.
pub fn detached<T: Send + 'static>(
    request: Request,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    detached_with(&REQUESTS, request, work)
}

/// [`detached`], counting the helper in `resolvers`.
pub(super) fn detached_with<T: Send + 'static>(
    resolvers: &'static super::Resolvers,
    request: Request,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let limit = request.limit();
    let deadline = Instant::now() + limit;
    let Some(permit) = resolvers.permit() else {
        return Err(
            "busy: too many earlier requests are still running (a hung network drive?); try again in a moment"
                .to_owned(),
        );
    };
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("cluediff-request".into())
        .spawn(move || {
            // Freed when the work ends, not when the caller stops waiting.
            let _permit = permit;
            // The caller's deadline: `scoped` keeps the sooner one.
            CURRENT.set(Some(Current { deadline, request }));
            #[cfg(test)]
            TEST_LIMIT.set(Some(limit));
            let result = scoped(request, work);
            // Never blocks (room for one); nobody may be listening any more.
            let _ = tx.send(result);
        })
        .map_err(|e| format!("could not start the request: {e}"))?;
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(request.too_long()),
        Err(RecvTimeoutError::Disconnected) => Err("the request stopped unexpectedly".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `f` with `limit` as every request's limit on this thread.
    fn with_limit<T>(limit: Duration, f: impl FnOnce() -> T) -> T {
        TEST_LIMIT.set(Some(limit));
        let out = f();
        TEST_LIMIT.set(None);
        out
    }

    #[test]
    fn the_limits_are_one_minute_and_half_a_minute() {
        assert_eq!(Request::Comparison.limit(), Duration::from_secs(60));
        assert_eq!(Request::Preview.limit(), Duration::from_secs(60));
        assert_eq!(Request::Listing.limit(), Duration::from_secs(30));
        assert_eq!(
            Request::Comparison.too_long(),
            "the comparison took longer than 60 s and was stopped; press Refresh to try again"
        );
    }

    #[test]
    fn a_scope_sets_the_deadline_and_restores_the_outer_one() {
        assert_eq!(deadline(), None);
        let before = Instant::now();
        scoped(Request::Comparison, || {
            let outer = deadline().unwrap();
            assert!(outer >= before + Duration::from_secs(60));
            // An inner request that would end later keeps the outer deadline.
            scoped(Request::Preview, || {
                assert_eq!(deadline(), Some(outer));
                Ok(())
            })?;
            // One that ends sooner has its own, until it returns.
            scoped(Request::Listing, || {
                assert!(deadline().unwrap() < outer);
                Ok(())
            })?;
            assert_eq!(deadline(), Some(outer));
            Ok(())
        })
        .unwrap();
        assert_eq!(deadline(), None);
    }

    #[test]
    fn an_error_past_the_deadline_says_it_took_too_long() {
        with_limit(Duration::from_millis(20), || {
            // Before the deadline, an error stays as it is.
            let err = scoped(Request::Comparison, || Err::<(), _>("broken".into()));
            assert_eq!(err.unwrap_err(), "broken");
            let err = scoped(Request::Preview, || {
                std::thread::sleep(Duration::from_millis(40));
                check()?;
                Ok(())
            });
            assert_eq!(
                err.unwrap_err(),
                "loading this file took longer than 20 ms and was stopped; press Refresh to try again"
            );
            // Whatever step noticed: any error once the time is up.
            let err = scoped(Request::Comparison, || {
                std::thread::sleep(Duration::from_millis(40));
                Err::<(), _>("git diff timed out after 0.02s".into())
            });
            assert_eq!(err.unwrap_err(), Request::Comparison.too_long());
            // A success stays a success.
            let ok = scoped(Request::Comparison, || {
                std::thread::sleep(Duration::from_millis(40));
                Ok(1)
            });
            assert_eq!(ok, Ok(1));
        });
    }

    #[test]
    fn a_timed_reader_stops_at_the_deadline() {
        with_limit(Duration::from_millis(20), || {
            scoped(Request::Comparison, || {
                let mut reader = Timed::new(io::repeat(b'x'));
                let mut buf = [0u8; 4];
                assert_eq!(reader.read(&mut buf).unwrap(), 4);
                std::thread::sleep(Duration::from_millis(40));
                let err = reader.read(&mut buf).unwrap_err();
                assert_eq!(err.kind(), io::ErrorKind::TimedOut);
                assert_eq!(err.to_string(), Request::Comparison.too_long());
                Ok(())
            })
            .unwrap();
        });
        // Outside a request, it just reads.
        let mut reader = Timed::new(&b"abc"[..]);
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        assert_eq!(out, b"abc");
    }

    /// A pool of its own, so other tests' helpers don't count.
    fn own_pool() -> &'static super::super::Resolvers {
        Box::leak(Box::new(super::super::Resolvers::new()))
    }

    #[test]
    fn a_detached_request_returns_its_result() {
        let pool = own_pool();
        let got = detached_with(pool, Request::Comparison, || {
            // The helper runs as the request.
            assert!(deadline().is_some());
            Ok(7)
        });
        assert_eq!(got, Ok(7));
        let err = detached_with(pool, Request::Comparison, || Err::<(), _>("no".into()));
        assert_eq!(err.unwrap_err(), "no");
    }

    /// A system call that never returns (a hung drive): the caller gets the
    /// "took too long" error at the deadline; the helper keeps its permit
    /// until the call returns, and only then.
    #[test]
    fn a_hung_request_is_given_up_at_its_deadline() {
        let pool = own_pool();
        let (release, hung) = mpsc::channel::<()>();
        let (ended, end) = mpsc::channel::<()>();
        let started = Instant::now();
        let err = with_limit(Duration::from_millis(200), || {
            detached_with(pool, Request::Comparison, move || {
                let _ = hung.recv();
                let _ = ended.send(());
                Ok(())
            })
        })
        .unwrap_err();
        let waited = started.elapsed();
        assert_eq!(
            err,
            "the comparison took longer than 200 ms and was stopped; press Refresh to try again"
        );
        assert!(waited >= Duration::from_millis(200), "{waited:?}");
        assert!(waited < Duration::from_secs(2), "{waited:?}");
        assert_eq!(pool.running.load(std::sync::atomic::Ordering::SeqCst), 1);
        release.send(()).unwrap();
        end.recv().unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while pool.running.load(std::sync::atomic::Ordering::SeqCst) != 0 {
            assert!(Instant::now() < until, "the permit was never given back");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// With every permit held by hung requests, a new one fails at once
    /// instead of starting another thread.
    #[test]
    fn hung_requests_cant_pile_up() {
        let pool = own_pool();
        let (release, hung) = mpsc::channel::<()>();
        let hung = std::sync::Arc::new(std::sync::Mutex::new(hung));
        with_limit(Duration::from_millis(20), || {
            for _ in 0..super::super::MAX_RESOLVERS {
                let hung = hung.clone();
                let err = detached_with(pool, Request::Preview, move || {
                    let _ = hung.lock().unwrap().recv();
                    Ok(())
                });
                assert!(err.is_err());
            }
            let started = Instant::now();
            let err = detached_with(pool, Request::Preview, || Ok(())).unwrap_err();
            assert!(err.starts_with("busy: too many earlier requests"), "{err}");
            // At once, not at the deadline (generous, for a loaded machine).
            assert!(started.elapsed() < Duration::from_millis(500));
        });
        drop(release);
    }
}
