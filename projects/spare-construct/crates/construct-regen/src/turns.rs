//! One regeneration pass of a project at a time on one regenerator (piece A114).
//!
//! A server regenerates a project from two places: its shape keeper, after each entry of the log
//! (the server's `shapes`), and every read that must see the log regenerated first (a view, a
//! sheet, dimensions, a plan, a section, a package, an export: [`Regenerator::caught_up`]). Both
//! step from the project's one cursor and write the same rows. Run at once, they built the same
//! entries twice, and in the store one lost at the cursor and began again; on the real store their
//! commits' batches could also meet each other's locks, which the store now waits out (issue
//! #1376's retry, which stays as the guard).
//!
//! What it promises:
//! - [`Turns::take`] hands out one turn per project. A pass takes its project's turn before its
//!   first step and holds it to its last ([`Regenerator::catch_up`],
//!   [`Regenerator::catch_up_alone`], [`Regenerator::rebuild`]), so a second pass waits for the one
//!   running and then begins where it ended, with built what it built: nothing is built twice, and
//!   what a read reads is what it read before, only built by whichever pass came first. Turns are
//!   handed out in the order they were asked for.
//! - Passes of different projects never wait for each other.
//! - A pass dropped part way (a read whose page went away) gives its turn back, and one dropped
//!   while it waits stops waiting.
//! - A project is held here only while a pass of it runs or waits.
//!
//! What it does not cover: two servers over one store, or an operator's tool run against a live
//! store, do not share a regenerator. Their passes still meet only in the store, where the cursor
//! lets one win and the others start again from where it stopped, as before.
//!
//! Depends on kit-core (project ids) and tokio's lock (MIT), whose waiters are served in order.
//! Nothing here is interim.
//!
//! [`Regenerator::caught_up`]: crate::regenerator::Regenerator::caught_up
//! [`Regenerator::catch_up`]: crate::regenerator::Regenerator::catch_up
//! [`Regenerator::catch_up_alone`]: crate::regenerator::Regenerator::catch_up_alone
//! [`Regenerator::rebuild`]: crate::regenerator::Regenerator::rebuild

use kit_core::Id;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{Mutex as Lock, OwnedMutexGuard};

/// By project: its lock, and how many passes hold it or wait for it.
type Projects = BTreeMap<Id, (Arc<Lock<()>>, usize)>;

/// Each project's turn, while a pass of it runs or waits (the module header).
#[derive(Default)]
pub struct Turns {
    projects: Mutex<Projects>,
}

/// A project's turn, held by one pass and given back when it is dropped.
pub struct Turn<'a> {
    // Fields drop in this order: the lock is given back before the pass stops being counted, so a
    // project is forgotten only when no pass holds its lock.
    _held: OwnedMutexGuard<()>,
    _counted: Counted<'a>,
}

/// One pass counted against a project, from asking for its turn until it gives the turn back or
/// stops waiting.
struct Counted<'a> {
    turns: &'a Turns,
    project: Id,
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        let mut projects = self.turns.projects();
        if let Some((_, passes)) = projects.get_mut(&self.project) {
            *passes = passes.saturating_sub(1);
            if *passes == 0 {
                projects.remove(&self.project);
            }
        }
    }
}

impl Turns {
    fn projects(&self) -> MutexGuard<'_, Projects> {
        self.projects.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for `project`'s turn: at once when no pass of it runs, else once each pass that
    /// asked before has had its turn.
    pub async fn take(&self, project: &Id) -> Turn<'_> {
        let lock = {
            let mut projects = self.projects();
            let (lock, passes) = projects.entry(project.clone()).or_default();
            *passes = passes.saturating_add(1);
            lock.clone()
        };
        let counted = Counted {
            turns: self,
            project: project.clone(),
        };
        Turn {
            _held: lock.lock_owned().await,
            _counted: counted,
        }
    }

    /// How many passes of `project` run or wait now.
    #[cfg(test)]
    fn passes(&self, project: &Id) -> usize {
        self.projects()
            .get(project)
            .map_or(0, |(_, passes)| *passes)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code")]

    use super::Turns;
    use kit_core::Id;
    use std::future::Future;
    use std::pin::{Pin, pin};
    use std::task::{Context, Poll, Waker};

    fn i(text: &str) -> Id {
        Id::parse(text).unwrap()
    }

    /// One poll, without waiting: a turn not free leaves it pending.
    fn once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
        future.poll(&mut Context::from_waker(Waker::noop()))
    }

    /// A second pass of a project waits until the first gives its turn back.
    #[test]
    fn a_second_pass_waits_for_the_first() {
        let turns = Turns::default();
        let p = i("p");
        let first = pin!(turns.take(&p));
        let Poll::Ready(first) = once(first) else {
            panic!("the first pass waited");
        };
        let mut second = pin!(turns.take(&p));
        assert!(once(second.as_mut()).is_pending());
        assert_eq!(turns.passes(&p), 2);
        drop(first);
        assert!(once(second.as_mut()).is_ready());
    }

    /// Passes of two projects take their turns at once.
    #[test]
    fn passes_of_two_projects_do_not_wait() {
        let turns = Turns::default();
        let (p, q) = (i("p"), i("q"));
        let Poll::Ready(on_p) = once(pin!(turns.take(&p))) else {
            panic!("the first pass waited");
        };
        assert!(once(pin!(turns.take(&q))).is_ready());
        assert_eq!((turns.passes(&p), turns.passes(&q)), (1, 0));
        drop(on_p);
    }

    /// Turns go in the order they were asked for.
    #[test]
    fn turns_go_in_the_order_asked() {
        let turns = Turns::default();
        let p = i("p");
        let first = pin!(turns.take(&p));
        let Poll::Ready(first) = once(first) else {
            panic!("the first pass waited");
        };
        let mut second = pin!(turns.take(&p));
        let mut third = pin!(turns.take(&p));
        assert!(once(second.as_mut()).is_pending());
        assert!(once(third.as_mut()).is_pending());
        drop(first);
        assert!(once(third.as_mut()).is_pending());
        let Poll::Ready(second) = once(second.as_mut()) else {
            panic!("the second pass waited after the first");
        };
        drop(second);
        assert!(once(third.as_mut()).is_ready());
    }

    /// A pass that stops waiting, and one that gives its turn back, leave nothing held; the
    /// project's next pass takes its turn at once.
    #[test]
    fn nothing_is_held_once_every_pass_has_gone() {
        let turns = Turns::default();
        let p = i("p");
        {
            let first = pin!(turns.take(&p));
            let Poll::Ready(first) = once(first) else {
                panic!("the first pass waited");
            };
            let mut waiting = Box::pin(turns.take(&p));
            assert!(once(waiting.as_mut()).is_pending());
            drop(waiting);
            assert_eq!(turns.passes(&p), 1);
            drop(first);
        }
        assert_eq!(turns.passes(&p), 0);
        assert!(turns.projects().is_empty());
        assert!(once(pin!(turns.take(&p))).is_ready());
    }
}
