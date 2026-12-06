//! Work spread over the machine's cores (job 14.16): a run of independent pieces of work, each done
//! once, side by side on scoped threads of the standard library, so the regenerator fills and
//! builds a run of a site's tiles on every core instead of one after another.
//! What is worked out is kept in the run's order, so what is stored is the same as when the pieces
//! are done one after another.
//!
//! What it promises:
//! - [`each`]: `work` done once on every item, side by side on as many threads as the machine has
//!   cores, or items if fewer, taking the next item as each finishes one; returns when all are done,
//!   with how many threads did the work. One item, or one core, is done here, on the calling
//!   thread. A panic in `work` is passed on once the rest have finished.
//! - [`map`]: what `work` gives for each item, in the items' order, worked out as [`each`] works.
//!
//! Depends on the standard library alone. Nothing here is interim.

use std::num::NonZeroUsize;
use std::slice::IterMut;
use std::sync::{Mutex, PoisonError};
use std::thread;

/// Does `work` once on every item, as the module header says, returning how many threads did it.
pub fn each<T: Send>(items: &mut [T], work: impl Fn(&mut T) + Sync) -> usize {
    let cores = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let threads = cores.min(items.len());
    if threads > 1 {
        let queue = Mutex::new(items.iter_mut());
        thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    while let Some(item) = next(&queue) {
                        work(item);
                    }
                });
            }
        });
        threads
    } else {
        items.iter_mut().for_each(work);
        1
    }
}

/// The next item of `queue`, the lock held only to take it. A thread that panicked never held the
/// lock in `work`, so a poisoned queue is still whole.
fn next<'a, T>(queue: &Mutex<IterMut<'a, T>>) -> Option<&'a mut T> {
    queue.lock().unwrap_or_else(PoisonError::into_inner).next()
}

/// What `work` gives for each item, in order, as the module header says.
pub fn map<T: Sync, U: Send>(items: &[T], work: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let mut slots: Vec<(&T, Option<U>)> = items.iter().map(|item| (item, None)).collect();
    each(&mut slots, |(item, out)| *out = Some(work(item)));
    // Every slot is filled; one that were not would be worked out here.
    slots
        .into_iter()
        .map(|(item, out)| out.unwrap_or_else(|| work(item)))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        reason = "test code; the rules are for the crate's own code"
    )]

    use super::{each, map};
    use std::collections::BTreeSet;
    use std::num::NonZeroUsize;
    use std::sync::Mutex;
    use std::thread::{self, ThreadId};

    fn cores() -> usize {
        thread::available_parallelism().map_or(1, NonZeroUsize::get)
    }

    /// Every item is worked on once, by as many threads as there are cores or items if fewer.
    #[test]
    fn each_works_every_item_once_on_as_many_threads_as_it_can() {
        for n in [0_usize, 1, 2, 7, 100] {
            let mut items: Vec<(usize, u32)> = (0..n).map(|k| (k, 0)).collect();
            let threads = each(&mut items, |(_, times)| *times += 1);
            assert!(items.iter().all(|(_, times)| *times == 1), "{n}");
            assert_eq!(
                items.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
                (0..n).collect::<Vec<_>>()
            );
            assert_eq!(threads, cores().min(n).max(1), "{n}");
        }
    }

    /// One item is worked on here, on the calling thread; two or more on threads of their own,
    /// where the machine has more than one core.
    #[test]
    fn one_item_is_worked_here_and_more_on_threads_of_their_own() {
        let here = thread::current().id();
        let mut one = [None::<ThreadId>];
        each(&mut one, |at| *at = Some(thread::current().id()));
        assert_eq!(one, [Some(here)]);
        if cores() > 1 {
            let mut two = [None::<ThreadId>; 2];
            each(&mut two, |at| *at = Some(thread::current().id()));
            assert!(two.iter().all(|at| at.is_some_and(|at| at != here)));
        }
    }

    /// `map` gives each item's value in the items' order, each worked out once.
    #[test]
    fn map_keeps_the_order() {
        let seen = Mutex::new(BTreeSet::new());
        let items: Vec<u64> = (0..50).collect();
        let out = map(&items, |k| {
            assert!(seen.lock().unwrap().insert(*k), "{k} worked out twice");
            k * k
        });
        assert_eq!(out, items.iter().map(|k| k * k).collect::<Vec<_>>());
        assert_eq!(map(&[] as &[u64], |k| *k), Vec::<u64>::new());
    }
}
