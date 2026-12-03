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

/// Cross-process OS shared-memory SPSC ring backed by `shm_open` + `mmap(MAP_SHARED)` on Unix.
#[cfg(all(feature = "std", unix))]
pub struct OsSharedMemoryRing {
    name: std::ffi::CString,
    fd: libc::c_int,
    ptr: *mut u8,
    total_len: usize,
    owner: bool,
}

#[cfg(all(feature = "std", unix))]
#[repr(C)]
struct ShmRingHeader {
    head: AtomicUsize,
    tail: AtomicUsize,
    cap: usize,
}

#[cfg(all(feature = "std", unix))]
unsafe impl Send for OsSharedMemoryRing {}
#[cfg(all(feature = "std", unix))]
unsafe impl Sync for OsSharedMemoryRing {}

#[cfg(all(feature = "std", unix))]
impl OsSharedMemoryRing {
    fn normalize_name(name: &str) -> std::io::Result<std::ffi::CString> {
        let formatted = if name.starts_with('/') {
            name.to_owned()
        } else {
            format!("/{name}")
        };
        std::ffi::CString::new(formatted)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))
    }

    pub fn create(name: &str, capacity_bytes: usize) -> std::io::Result<Self> {
        let cap = capacity_bytes.max(64).next_power_of_two();
        let hdr_size = core::mem::size_of::<ShmRingHeader>();
        let total_len = hdr_size + cap;
        let c_name = Self::normalize_name(name)?;
        unsafe {
            let _ = libc::shm_unlink(c_name.as_ptr());
            let fd = libc::shm_open(
                c_name.as_ptr(),
                libc::O_CREAT | libc::O_RDWR | libc::O_EXCL,
                0o600,
            );
            if fd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ftruncate(fd, total_len as libc::off_t) != 0 {
                let err = std::io::Error::last_os_error();
                libc::close(fd);
                libc::shm_unlink(c_name.as_ptr());
                return Err(err);
            }
            let ptr = libc::mmap(
                core::ptr::null_mut(),
                total_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            );
            if ptr == libc::MAP_FAILED {
                let err = std::io::Error::last_os_error();
                libc::close(fd);
                libc::shm_unlink(c_name.as_ptr());
                return Err(err);
            }
            let hdr = &mut *(ptr as *mut ShmRingHeader);
            hdr.head = AtomicUsize::new(0);
            hdr.tail = AtomicUsize::new(0);
            hdr.cap = cap;
            Ok(Self {
                name: c_name,
                fd,
                ptr: ptr as *mut u8,
                total_len,
                owner: true,
            })
        }
    }

    pub fn open(name: &str) -> std::io::Result<Self> {
        let c_name = Self::normalize_name(name)?;
        unsafe {
            let fd = libc::shm_open(c_name.as_ptr(), libc::O_RDWR, 0o600);
            if fd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut st: libc::stat = core::mem::zeroed();
            if libc::fstat(fd, &mut st) != 0 {
                let err = std::io::Error::last_os_error();
                libc::close(fd);
                return Err(err);
            }
            let total_len = st.st_size as usize;
            if total_len <= core::mem::size_of::<ShmRingHeader>() {
                libc::close(fd);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "shm region too small",
                ));
            }
            let ptr = libc::mmap(
                core::ptr::null_mut(),
                total_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            );
            if ptr == libc::MAP_FAILED {
                let err = std::io::Error::last_os_error();
                libc::close(fd);
                return Err(err);
            }
            Ok(Self {
                name: c_name,
                fd,
                ptr: ptr as *mut u8,
                total_len,
                owner: false,
            })
        }
    }

    fn header(&self) -> &ShmRingHeader {
        unsafe { &*(self.ptr as *const ShmRingHeader) }
    }

    fn data_ptr(&self) -> *mut u8 {
        unsafe { self.ptr.add(core::mem::size_of::<ShmRingHeader>()) }
    }

    pub fn used_bytes(&self) -> usize {
        let hdr = self.header();
        let h = hdr.head.load(Ordering::Acquire);
        let t = hdr.tail.load(Ordering::Acquire);
        h.wrapping_sub(t)
    }

    pub fn try_push_frame(&self, payload: &[u8]) -> bool {
        let hdr = self.header();
        let need = 4 + payload.len();
        if need > hdr.cap - self.used_bytes() {
            return false;
        }
        let h = hdr.head.load(Ordering::Relaxed);
        let mask = hdr.cap - 1;
        let data = self.data_ptr();
        let len_bytes = (payload.len() as u32).to_le_bytes();
        unsafe {
            for (i, &b) in len_bytes.iter().enumerate() {
                *data.add((h + i) & mask) = b;
            }
            for (i, &b) in payload.iter().enumerate() {
                *data.add((h + 4 + i) & mask) = b;
            }
        }
        hdr.head.store(h.wrapping_add(need), Ordering::Release);
        true
    }

    pub fn try_pop_frame(&self) -> Option<Vec<u8>> {
        let hdr = self.header();
        let used = self.used_bytes();
        if used < 4 {
            return None;
        }
        let t = hdr.tail.load(Ordering::Relaxed);
        let mask = hdr.cap - 1;
        let data = self.data_ptr();
        let len_bytes = unsafe {
            [
                *data.add(t & mask),
                *data.add((t + 1) & mask),
                *data.add((t + 2) & mask),
                *data.add((t + 3) & mask),
            ]
        };
        let frame_len = u32::from_le_bytes(len_bytes) as usize;
        if used < 4 + frame_len {
            return None;
        }
        let mut out = Vec::with_capacity(frame_len);
        unsafe {
            for i in 0..frame_len {
                out.push(*data.add((t + 4 + i) & mask));
            }
        }
        hdr.tail
            .store(t.wrapping_add(4 + frame_len), Ordering::Release);
        Some(out)
    }
}

#[cfg(all(feature = "std", unix))]
impl Drop for OsSharedMemoryRing {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.ptr as *mut libc::c_void, self.total_len);
            libc::close(self.fd);
            if self.owner {
                libc::shm_unlink(self.name.as_ptr());
            }
        }
    }
}
