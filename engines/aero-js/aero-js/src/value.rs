//! 8-byte NaN-boxed `Value` representation.
//!
//! # Unsafe Contract
//! `Value` encodes `f64`, `i32`, booleans, `undefined`, `null`, `Symbol(u32)`,
//! and 48-bit aligned `GcPtr` pointers in a single `u64` using IEEE-754
//! quiet-NaN payload space (`0x7ffc_...`–`0x7ffe_...`).
//! Pointers stored via `from_ptr` must be valid, 8-byte aligned `GcHeader`
//! allocations managed by `heap::GcHeap`.

use core::fmt;
use core::ptr::NonNull;

use crate::heap::GcHeader;

#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Value(u64);

const _: () = assert!(core::mem::size_of::<Value>() == 8);

const QNAN_MASK: u64 = 0x7ff8_0000_0000_0000;
const TAG_MASK: u64 = 0xffff_0000_0000_0000;
const PAYLOAD_MASK: u64 = 0x0000_ffff_ffff_ffff;

const TAG_INT: u64 = 0x7ffc_0000_0000_0000;
const TAG_SPECIAL: u64 = 0x7ffd_0000_0000_0000;
const TAG_PTR: u64 = 0x7ffe_0000_0000_0000;

const VAL_UNDEFINED: u64 = TAG_SPECIAL | 1;
const VAL_NULL: u64 = TAG_SPECIAL | 2;
const VAL_FALSE: u64 = TAG_SPECIAL | 3;
const VAL_TRUE: u64 = TAG_SPECIAL | 4;
const VAL_TDZ: u64 = TAG_SPECIAL | 5;
const TAG_SYMBOL_BIT: u64 = 0x0000_8000_0000_0000;

impl Value {
    pub const UNDEFINED: Self = Self(VAL_UNDEFINED);
    pub const NULL: Self = Self(VAL_NULL);
    pub const FALSE: Self = Self(VAL_FALSE);
    pub const TRUE: Self = Self(VAL_TRUE);
    pub const TDZ: Self = Self(VAL_TDZ);

    #[inline(always)]
    pub const fn from_bool(b: bool) -> Self {
        if b {
            Self::TRUE
        } else {
            Self::FALSE
        }
    }

    #[inline(always)]
    pub const fn from_i32(i: i32) -> Self {
        Self(TAG_INT | ((i as u32) as u64))
    }

    #[inline(always)]
    pub fn from_f64(n: f64) -> Self {
        if n.is_nan() {
            return Self(QNAN_MASK);
        }
        // Fast path: exact i32 (excluding -0.0)
        let i = n as i32;
        if (i as f64) == n && (i != 0 || !n.is_sign_negative()) {
            return Self::from_i32(i);
        }
        Self(n.to_bits())
    }

    #[inline(always)]
    pub const fn from_symbol(id: u32) -> Self {
        Self(TAG_SPECIAL | TAG_SYMBOL_BIT | (id as u64))
    }

    /// # Safety
    /// `ptr` must point to a valid `GcHeader` whose address fits in 48 bits.
    #[inline(always)]
    pub unsafe fn from_gc_ptr(ptr: NonNull<GcHeader>) -> Self {
        let addr = ptr.as_ptr() as usize as u64;
        debug_assert!((addr & !PAYLOAD_MASK) == 0);
        Self(TAG_PTR | (addr & PAYLOAD_MASK))
    }

    #[inline(always)]
    pub const fn is_undefined(self) -> bool {
        self.0 == VAL_UNDEFINED
    }

    #[inline(always)]
    pub const fn is_tdz(self) -> bool {
        self.0 == VAL_TDZ
    }

    #[inline(always)]
    pub const fn is_null(self) -> bool {
        self.0 == VAL_NULL
    }

    #[inline(always)]
    pub const fn is_nullish(self) -> bool {
        self.0 == VAL_UNDEFINED || self.0 == VAL_NULL
    }

    #[inline(always)]
    pub const fn is_bool(self) -> bool {
        self.0 == VAL_FALSE || self.0 == VAL_TRUE
    }

    #[inline(always)]
    pub const fn as_bool(self) -> Option<bool> {
        match self.0 {
            VAL_TRUE => Some(true),
            VAL_FALSE => Some(false),
            _ => None,
        }
    }

    #[inline(always)]
    pub const fn is_i32(self) -> bool {
        (self.0 & TAG_MASK) == TAG_INT
    }

    #[inline(always)]
    pub const fn as_i32(self) -> Option<i32> {
        if self.is_i32() {
            Some((self.0 & 0xffff_ffff) as u32 as i32)
        } else {
            None
        }
    }

    #[inline(always)]
    pub const fn is_number(self) -> bool {
        self.is_i32() || (self.0 & QNAN_MASK) != QNAN_MASK || self.0 == QNAN_MASK
    }

    #[inline(always)]
    pub fn as_f64(self) -> Option<f64> {
        if let Some(i) = self.as_i32() {
            Some(f64::from(i))
        } else if (self.0 & QNAN_MASK) != QNAN_MASK || self.0 == QNAN_MASK {
            Some(f64::from_bits(self.0))
        } else {
            None
        }
    }

    #[inline(always)]
    pub const fn is_symbol(self) -> bool {
        (self.0 & (TAG_MASK | TAG_SYMBOL_BIT)) == (TAG_SPECIAL | TAG_SYMBOL_BIT)
    }

    #[inline(always)]
    pub const fn as_symbol(self) -> Option<u32> {
        if self.is_symbol() {
            Some((self.0 & 0xffff_ffff) as u32)
        } else {
            None
        }
    }

    #[inline(always)]
    pub const fn is_gc_ptr(self) -> bool {
        (self.0 & TAG_MASK) == TAG_PTR
    }

    #[inline(always)]
    pub fn as_gc_ptr(self) -> Option<NonNull<GcHeader>> {
        if self.is_gc_ptr() {
            let addr = (self.0 & PAYLOAD_MASK) as usize;
            NonNull::new(addr as *mut GcHeader)
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn gc_kind(self) -> Option<crate::heap::GcKind> {
        self.as_gc_ptr()
            .map(|p| unsafe { p.as_ref().kind })
    }

    #[inline(always)]
    pub fn is_string(self) -> bool {
        self.gc_kind() == Some(crate::heap::GcKind::String)
    }

    #[inline(always)]
    pub fn is_object(self) -> bool {
        self.gc_kind() == Some(crate::heap::GcKind::Object)
    }

    #[inline(always)]
    pub fn as_string(self) -> Option<crate::heap::GcPtr<crate::string::JsString>> {
        let p = self.as_gc_ptr()?;
        if unsafe { p.as_ref().kind } == crate::heap::GcKind::String {
            Some(crate::heap::GcPtr::from_header(p))
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn as_object(self) -> Option<crate::heap::GcPtr<crate::object::JsObject>> {
        let p = self.as_gc_ptr()?;
        if unsafe { p.as_ref().kind } == crate::heap::GcKind::Object {
            Some(crate::heap::GcPtr::from_header(p))
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn to_number_f64(self) -> f64 {
        if let Some(n) = self.as_f64() {
            n
        } else if self.0 == VAL_NULL || self.0 == VAL_FALSE {
            0.0
        } else if self.0 == VAL_TRUE {
            1.0
        } else {
            f64::NAN
        }
    }

    #[inline(always)]
    pub fn to_boolean(self) -> bool {
        if self.0 == VAL_TRUE {
            true
        } else if self.0 == VAL_FALSE || self.is_nullish() {
            false
        } else if let Some(i) = self.as_i32() {
            i != 0
        } else if let Some(n) = self.as_f64() {
            n != 0.0 && !n.is_nan()
        } else if let Some(s) = self.as_string() {
            !s.is_empty()
        } else if let Some(bi) = self.as_bigint() {
            !bi.0.is_zero()
        } else {
            true
        }
    }

    #[inline(always)]
    pub const fn raw_bits(self) -> u64 {
        self.0
    }

    #[inline(always)]
    pub const fn from_raw_bits(bits: u64) -> Self {
        Self(bits)
    }

    #[inline(always)]
    pub fn is_bigint(self) -> bool {
        self.gc_kind() == Some(crate::heap::GcKind::BigInt)
    }

    #[inline(always)]
    pub fn as_bigint(self) -> Option<crate::heap::GcPtr<JsBigInt>> {
        let p = self.as_gc_ptr()?;
        if unsafe { p.as_ref().kind } == crate::heap::GcKind::BigInt {
            Some(crate::heap::GcPtr::from_header(p))
        } else {
            None
        }
    }
}

pub struct JsBigInt(pub crate::bigint::BigIntVal);

impl crate::heap::Trace for JsBigInt {
    fn trace(&self, _tracer: &mut crate::heap::Tracer) {}
}

impl Default for Value {
    fn default() -> Self {
        Self::UNDEFINED
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_undefined() {
            write!(f, "undefined")
        } else if self.is_null() {
            write!(f, "null")
        } else if let Some(b) = self.as_bool() {
            write!(f, "{b}")
        } else if let Some(i) = self.as_i32() {
            write!(f, "{i}")
        } else if let Some(n) = self.as_f64() {
            write!(f, "{n}")
        } else if let Some(s) = self.as_symbol() {
            write!(f, "Symbol({s})")
        } else {
            write!(f, "GcPtr(0x{:x})", self.0 & PAYLOAD_MASK)
        }
    }
}
