//! Tracing Garbage Collector (`GcHeap`, `GcPtr<T>`, `Trace`).
//!
//! # Unsafe Contract
//! Every GC-managed allocation is a `Box<GcCell<T>>` whose first field is
//! `#[repr(C)] GcHeader`, linked into `GcHeap::all_objects`.
//! `sweep()` only frees allocations whose `marked` bit is `false` after
//! tracing from `roots` and VM registers/frames.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::ptr::NonNull;

use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GcKind {
    String = 1,
    Object = 2,
    Closure = 3,
    CodeBlock = 4,
    Upvalue = 5,
    BigInt = 6,
}

#[repr(C)]
pub struct GcHeader {
    pub marked: bool,
    pub generation: u8,
    pub kind: GcKind,
    pub alloc_bytes: u32,
    pub next: *mut GcHeader,
    pub drop_fn: unsafe fn(*mut GcHeader),
    pub trace_fn: unsafe fn(*mut GcHeader, &mut Tracer),
}

#[repr(C)]
pub struct GcCell<T> {
    pub header: GcHeader,
    pub data: T,
}

pub struct GcPtr<T> {
    ptr: NonNull<GcCell<T>>,
    _marker: PhantomData<T>,
}

impl<T> Clone for GcPtr<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for GcPtr<T> {}

impl<T> PartialEq for GcPtr<T> {
    fn eq(&self, other: &Self) -> bool {
        self.ptr == other.ptr
    }
}
impl<T> Eq for GcPtr<T> {}

impl<T> GcPtr<T> {
    pub fn as_header(self) -> NonNull<GcHeader> {
        self.ptr.cast::<GcHeader>()
    }

    pub fn from_header(h: NonNull<GcHeader>) -> Self {
        Self {
            ptr: h.cast::<GcCell<T>>(),
            _marker: PhantomData,
        }
    }

    pub fn as_value(self) -> Value {
        // SAFETY: GcCell<T> begins with #[repr(C)] GcHeader.
        unsafe { Value::from_gc_ptr(self.as_header()) }
    }
}

impl<T> Deref for GcPtr<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: Valid while alive in GcHeap.
        unsafe { &self.ptr.as_ref().data }
    }
}

impl<T> DerefMut for GcPtr<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: Single-threaded VM mutator access.
        unsafe { &mut self.ptr.as_mut().data }
    }
}

pub trait Trace {
    fn trace(&self, tracer: &mut Tracer);
}

pub struct Tracer {
    worklist: Vec<NonNull<GcHeader>>,
}

impl Tracer {
    pub fn new() -> Self {
        Self {
            worklist: Vec::new(),
        }
    }

    pub fn mark_header(&mut self, header: NonNull<GcHeader>) {
        // SAFETY: header is a live GcHeader in GcHeap.
        unsafe {
            let h = &mut *header.as_ptr();
            if !h.marked {
                h.marked = true;
                self.worklist.push(header);
            }
        }
    }

    pub fn mark_value(&mut self, val: Value) {
        if let Some(h) = val.as_gc_ptr() {
            self.mark_header(h);
        }
    }

    pub fn mark_ptr<T>(&mut self, ptr: GcPtr<T>) {
        self.mark_header(ptr.as_header());
    }

    pub fn drain(&mut self) {
        while let Some(h) = self.worklist.pop() {
            // SAFETY: h is a live GcHeader.
            unsafe {
                let trace_fn = (*h.as_ptr()).trace_fn;
                trace_fn(h.as_ptr(), self);
            }
        }
    }
}

impl Default for Tracer {
    fn default() -> Self {
        Self::new()
    }
}

pub struct GcHeap {
    head: *mut GcHeader,
    pub alloc_count: usize,
    pub approx_bytes: usize,
    pub nursery_count: usize,
    pub total_collections: usize,
    pub threshold: usize,
    pub stress_mode: bool,
    pub roots: Vec<Value>,
    #[cfg(feature = "std")]
    pub pause_us: Vec<u64>,
}

impl GcHeap {
    pub fn new() -> Self {
        Self {
            head: core::ptr::null_mut(),
            alloc_count: 0,
            approx_bytes: 0,
            nursery_count: 0,
            total_collections: 0,
            threshold: 32768,
            stress_mode: false,
            roots: Vec::new(),
            #[cfg(feature = "std")]
            pause_us: Vec::new(),
        }
    }

    pub fn alloc<T: Trace + 'static>(&mut self, kind: GcKind, data: T) -> GcPtr<T> {
        unsafe fn drop_impl<U>(h: *mut GcHeader) {
            unsafe {
                drop(Box::from_raw(h.cast::<GcCell<U>>()));
            }
        }
        unsafe fn trace_impl<U: Trace>(h: *mut GcHeader, tracer: &mut Tracer) {
            unsafe {
                let cell = &*h.cast::<GcCell<U>>();
                cell.data.trace(tracer);
            }
        }
        let cell_bytes = core::mem::size_of::<GcCell<T>>() as u32;
        let cell = Box::new(GcCell {
            header: GcHeader {
                marked: false,
                generation: 0,
                kind,
                alloc_bytes: cell_bytes,
                next: self.head,
                drop_fn: drop_impl::<T>,
                trace_fn: trace_impl::<T>,
            },
            data,
        });
        let raw = Box::into_raw(cell);
        self.head = raw.cast::<GcHeader>();
        self.alloc_count += 1;
        self.approx_bytes = self.approx_bytes.saturating_add(cell_bytes as usize);
        self.nursery_count += 1;
        // SAFETY: Box::into_raw is non-null.
        GcPtr {
            ptr: unsafe { NonNull::new_unchecked(raw) },
            _marker: PhantomData,
        }
    }

    pub fn should_collect(&self) -> bool {
        self.stress_mode || self.alloc_count >= self.threshold
    }

    pub fn live_count(&self) -> usize {
        self.alloc_count
    }

    pub fn collections(&self) -> usize {
        self.total_collections
    }

    pub fn live_ptr_set(&self) -> hashbrown::HashSet<usize> {
        let mut set = hashbrown::HashSet::with_capacity(self.alloc_count);
        let mut cur = self.head;
        // SAFETY: Traversing intrusive linked list of live GcCells.
        unsafe {
            while !cur.is_null() {
                set.insert(cur as usize);
                cur = (*cur).next;
            }
        }
        set
    }

    pub fn contains_ptr(&self, target: *mut GcHeader) -> bool {
        let mut cur = self.head;
        // SAFETY: Traversing intrusive linked list of live GcCells.
        unsafe {
            while !cur.is_null() {
                if cur == target {
                    return true;
                }
                cur = (*cur).next;
            }
        }
        false
    }

    pub fn collect(&mut self, extra_roots: &[Value]) -> usize {
        #[cfg(feature = "std")]
        let t0 = std::time::Instant::now();
        let mut tracer = Tracer::new();
        for &v in &self.roots {
            tracer.mark_value(v);
        }
        for &v in extra_roots {
            tracer.mark_value(v);
        }
        tracer.drain();

        let mut freed = 0usize;
        let mut prev: *mut *mut GcHeader = &mut self.head;
        // SAFETY: Traversing intrusive linked list of live GcCells.
        unsafe {
            while !(*prev).is_null() {
                let cur = *prev;
                if (*cur).marked {
                    (*cur).marked = false;
                    prev = &mut (*cur).next;
                } else {
                    *prev = (*cur).next;
                    let sz = (*cur).alloc_bytes as usize;
                    let drop_fn = (*cur).drop_fn;
                    drop_fn(cur);
                    freed += 1;
                    self.alloc_count = self.alloc_count.saturating_sub(1);
                    self.approx_bytes = self.approx_bytes.saturating_sub(sz);
                }
            }
        }
        self.total_collections += 1;
        self.threshold = (self.alloc_count * 2).max(32768);
        #[cfg(feature = "std")]
        self.pause_us.push(t0.elapsed().as_micros() as u64);
        freed
    }

    /// Minor nursery collection: sweeps unmarked young objects and promotes survivors to tenured (`generation = 1`).
    pub fn collect_minor(&mut self, extra_roots: &[Value]) -> usize {
        #[cfg(feature = "std")]
        let t0 = std::time::Instant::now();
        let mut tracer = Tracer::new();
        for &v in &self.roots {
            tracer.mark_value(v);
        }
        for &v in extra_roots {
            tracer.mark_value(v);
        }
        tracer.drain();

        let mut freed = 0usize;
        let mut prev: *mut *mut GcHeader = &mut self.head;
        // SAFETY: Traversing intrusive linked list of live GcCells.
        unsafe {
            while !(*prev).is_null() {
                let cur = *prev;
                if (*cur).generation == 0 && !(*cur).marked {
                    *prev = (*cur).next;
                    let sz = (*cur).alloc_bytes as usize;
                    let drop_fn = (*cur).drop_fn;
                    drop_fn(cur);
                    freed += 1;
                    self.alloc_count = self.alloc_count.saturating_sub(1);
                    self.approx_bytes = self.approx_bytes.saturating_sub(sz);
                } else {
                    (*cur).marked = false;
                    (*cur).generation = 1;
                    prev = &mut (*cur).next;
                }
            }
        }
        self.nursery_count = 0;
        self.total_collections += 1;
        #[cfg(feature = "std")]
        self.pause_us.push(t0.elapsed().as_micros() as u64);
        freed
    }

    /// Incremental mark step: drains up to `budget` worklist items from `tracer` and returns `true` when marking is complete.
    pub fn incremental_mark_step(&self, tracer: &mut Tracer, budget: usize) -> bool {
        let mut steps = 0usize;
        while steps < budget {
            let Some(h) = tracer.worklist.pop() else {
                return true;
            };
            // SAFETY: `h` is a live marked GcHeader.
            unsafe {
                let trace_fn = (*h.as_ptr()).trace_fn;
                trace_fn(h.as_ptr(), tracer);
            }
            steps += 1;
        }
        tracer.worklist.is_empty()
    }

    #[cfg(feature = "std")]
    pub fn pause_histogram(&self) -> (usize, u64, u64, u64) {
        if self.pause_us.is_empty() {
            return (0, 0, 0, 0);
        }
        let mut sorted = self.pause_us.clone();
        sorted.sort_unstable();
        let n = sorted.len();
        let p50 = sorted[n / 2];
        let p95 = sorted[((n * 95) / 100).min(n - 1)];
        let max = sorted[n - 1];
        (n, p50, p95, max)
    }
}

impl Default for GcHeap {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GcHeap {
    fn drop(&mut self) {
        let mut cur = self.head;
        // SAFETY: Freeing all remaining GC cells on heap drop.
        unsafe {
            while !cur.is_null() {
                let next = (*cur).next;
                let drop_fn = (*cur).drop_fn;
                drop_fn(cur);
                cur = next;
            }
        }
        self.head = core::ptr::null_mut();
    }
}
