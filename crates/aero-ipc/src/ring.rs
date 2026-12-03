//! Lock-free SPSC shared-memory ring buffer (`no_std + alloc`).

use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};

/// Single-producer / single-consumer shared-memory ring buffer with 4-byte length-prefixed framing.
pub struct SharedMemoryRing {
    buf: Vec<u8>,
    cap: usize,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl SharedMemoryRing {
    pub fn new(capacity_bytes: usize) -> Self {
        let cap = capacity_bytes.max(64).next_power_of_two();
        Self {
            buf: vec![0u8; cap],
            cap,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    pub fn used_bytes(&self) -> usize {
        let h = self.head.load(Ordering::Acquire);
        let t = self.tail.load(Ordering::Acquire);
        h.wrapping_sub(t)
    }

    /// Pushes a length-prefixed frame `[len:u32 LE][payload]` into the ring.
    /// Returns `false` if there is insufficient free space.
    pub fn try_push_frame(&mut self, payload: &[u8]) -> bool {
        let need = 4 + payload.len();
        if need > self.cap - self.used_bytes() {
            return false;
        }
        let h = self.head.load(Ordering::Relaxed);
        let mask = self.cap - 1;
        let len_bytes = (payload.len() as u32).to_le_bytes();
        for (i, &b) in len_bytes.iter().enumerate() {
            self.buf[(h + i) & mask] = b;
        }
        for (i, &b) in payload.iter().enumerate() {
            self.buf[(h + 4 + i) & mask] = b;
        }
        self.head.store(h.wrapping_add(need), Ordering::Release);
        true
    }

    /// Pops the next length-prefixed frame from the ring.
    pub fn try_pop_frame(&self) -> Option<Vec<u8>> {
        let used = self.used_bytes();
        if used < 4 {
            return None;
        }
        let t = self.tail.load(Ordering::Relaxed);
        let mask = self.cap - 1;
        let len_bytes = [
            self.buf[t & mask],
            self.buf[(t + 1) & mask],
            self.buf[(t + 2) & mask],
            self.buf[(t + 3) & mask],
        ];
        let frame_len = u32::from_le_bytes(len_bytes) as usize;
        if used < 4 + frame_len {
            return None;
        }
        let mut out = Vec::with_capacity(frame_len);
        for i in 0..frame_len {
            out.push(self.buf[(t + 4 + i) & mask]);
        }
        self.tail
            .store(t.wrapping_add(4 + frame_len), Ordering::Release);
        Some(out)
    }
}
