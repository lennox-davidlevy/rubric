//! Which of the app's own frame buffers Chromium's next frame is copied into: one Rune is not
//! holding. The bookkeeping only, so the tests need no Vulkan (`frames` owns the buffers).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Buffers per size: one Rune shows, one it may still be reading, one to copy into.
pub const SLOTS: usize = 3;

/// Frees a slot when dropped: Rune ran the frame's `on_read`, or dropped the frame unread.
#[derive(Debug)]
pub struct Release(Arc<AtomicBool>);

impl Drop for Release {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The slots of one frame size. A slot is held from `take` until its `Release` drops.
#[derive(Debug)]
pub struct Pool {
    size: [u32; 2],
    held: [Arc<AtomicBool>; SLOTS],
    next: usize,
    /// Frames dropped because every slot was held.
    pub dropped: u64,
}

impl Default for Pool {
    fn default() -> Self {
        Self::new()
    }
}

impl Pool {
    pub fn new() -> Self {
        Self { size: [0, 0], held: Default::default(), next: 0, dropped: 0 }
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Frames are `size` now: answers true when that is new, and every slot of the old size is
    /// forgotten. A release still coming for one of them frees nothing of the new size.
    pub fn resize(&mut self, size: [u32; 2]) -> bool {
        if self.size == size {
            return false;
        }
        self.size = size;
        self.held = Default::default();
        self.next = 0;
        true
    }

    /// The next free slot after the last one taken, held until its `Release` drops; `None`
    /// (and the frame counted as dropped) when Rune holds all of them.
    pub fn take(&mut self) -> Option<(usize, Release)> {
        for step in 0..SLOTS {
            let i = (self.next + step) % SLOTS;
            if self.held[i].compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                self.next = (i + 1) % SLOTS;
                return Some((i, Release(self.held[i].clone())));
            }
        }
        self.dropped += 1;
        None
    }

    /// Whether slot `i` is held.
    pub fn is_held(&self, i: usize) -> bool {
        self.held[i].load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_rotate_through_free_slots_only() {
        let mut pool = Pool::new();
        pool.resize([800, 600]);
        let (a, ra) = pool.take().unwrap();
        drop(ra);
        let (b, rb) = pool.take().unwrap();
        assert_ne!(a, b, "rotates even when the last slot is free again");
        let (c, rc) = pool.take().unwrap();
        // b and c held: the next is a, which is free.
        let (d, rd) = pool.take().unwrap();
        assert_eq!(d, a);
        assert!(pool.take().is_none(), "all three held: the frame is dropped");
        assert_eq!(pool.dropped, 1);
        drop(rc);
        assert_eq!(pool.take().map(|(i, _)| i), Some(c), "only the freed slot is handed out");
        drop((rb, rd));
    }

    #[test]
    fn a_held_slot_is_never_handed_out() {
        let mut pool = Pool::new();
        pool.resize([10, 10]);
        let (held, keep) = pool.take().unwrap();
        for _ in 0..20 {
            let (i, r) = pool.take().unwrap();
            assert_ne!(i, held);
            drop(r);
        }
        assert!(pool.is_held(held));
        drop(keep);
        assert!(!pool.is_held(held));
    }

    #[test]
    fn resizing_evicts_every_slot_and_old_releases_free_nothing_new() {
        let mut pool = Pool::new();
        assert!(pool.resize([800, 600]));
        assert!(!pool.resize([800, 600]), "same size: nothing changes");
        let old: Vec<_> = (0..SLOTS).map(|_| pool.take().unwrap().1).collect();
        assert!(pool.take().is_none());
        assert!(pool.resize([900, 600]));
        assert!((0..SLOTS).all(|i| !pool.is_held(i)), "a new size starts with every slot free");
        let (i, _new) = pool.take().unwrap();
        drop(old);
        assert!(pool.is_held(i), "an old size's release leaves the new slot held");
    }
}
