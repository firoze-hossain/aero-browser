//! Arbitrary-precision signed integer (`BigInt`) for ECMAScript 2025 (`no_std + alloc`).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// Arbitrary-precision signed integer using little-endian base-`2^32` limbs.
/// Invariant: `0` is always represented with `neg = false` and `limbs.is_empty()`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BigIntVal {
    pub neg: bool,
    pub limbs: Vec<u32>,
}

impl BigIntVal {
    pub const fn zero() -> Self {
        Self {
            neg: false,
            limbs: Vec::new(),
        }
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    fn normalize(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        if self.limbs.is_empty() {
            self.neg = false;
        }
    }

    pub fn from_u64(v: u64) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let lo = v as u32;
        let hi = (v >> 32) as u32;
        let limbs = if hi == 0 { vec![lo] } else { vec![lo, hi] };
        Self { neg: false, limbs }
    }

    pub fn from_i64(v: i64) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let neg = v < 0;
        let mag = v.unsigned_abs();
        let mut out = Self::from_u64(mag);
        out.neg = neg;
        out
    }

    pub fn from_u128(v: u128) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let mut limbs = Vec::new();
        let mut rem = v;
        while rem > 0 {
            limbs.push(rem as u32);
            rem >>= 32;
        }
        Self { neg: false, limbs }
    }

    pub fn from_i128(v: i128) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let neg = v < 0;
        let mut out = Self::from_u128(v.unsigned_abs());
        out.neg = neg;
        out
    }

    pub fn to_u64_wrapping(&self) -> u64 {
        let lo = self.limbs.first().copied().unwrap_or(0) as u64;
        let hi = self.limbs.get(1).copied().unwrap_or(0) as u64;
        let mag = lo | (hi << 32);
        if self.neg {
            mag.wrapping_neg()
        } else {
            mag
        }
    }

    pub fn to_i64_wrapping(&self) -> i64 {
        self.to_u64_wrapping() as i64
    }

    pub fn to_i128_wrapping(&self) -> i128 {
        let mut mag: u128 = 0;
        for (i, &w) in self.limbs.iter().take(4).enumerate() {
            mag |= (w as u128) << (i * 32);
        }
        if self.neg {
            mag.wrapping_neg() as i128
        } else {
            mag as i128
        }
    }

    pub fn to_f64(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        let mut acc = 0.0_f64;
        for &w in self.limbs.iter().rev() {
            acc = acc * 4294967296.0 + (w as f64);
        }
        if self.neg { -acc } else { acc }
    }

    pub fn negate(&self) -> Self {
        if self.is_zero() {
            return Self::zero();
        }
        Self {
            neg: !self.neg,
            limbs: self.limbs.clone(),
        }
    }

    fn cmp_abs(a: &[u32], b: &[u32]) -> Ordering {
        if a.len() != b.len() {
            return a.len().cmp(&b.len());
        }
        for i in (0..a.len()).rev() {
            if a[i] != b[i] {
                return a[i].cmp(&b[i]);
            }
        }
        Ordering::Equal
    }

    fn add_abs(a: &[u32], b: &[u32]) -> Vec<u32> {
        let n = a.len().max(b.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry: u64 = 0;
        for i in 0..n {
            let av = a.get(i).copied().unwrap_or(0) as u64;
            let bv = b.get(i).copied().unwrap_or(0) as u64;
            let sum = av + bv + carry;
            out.push(sum as u32);
            carry = sum >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        out
    }

    /// Assumes `a >= b` in magnitude.
    fn sub_abs(a: &[u32], b: &[u32]) -> Vec<u32> {
        let mut out = Vec::with_capacity(a.len());
        let mut borrow: i64 = 0;
        for i in 0..a.len() {
            let av = a[i] as i64;
            let bv = b.get(i).copied().unwrap_or(0) as i64;
            let mut diff = av - bv - borrow;
            if diff < 0 {
                diff += 1i64 << 32;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u32);
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    pub fn add(&self, rhs: &Self) -> Self {
        if self.is_zero() {
            return rhs.clone();
        }
        if rhs.is_zero() {
            return self.clone();
        }
        if self.neg == rhs.neg {
            let mut out = Self {
                neg: self.neg,
                limbs: Self::add_abs(&self.limbs, &rhs.limbs),
            };
            out.normalize();
            return out;
        }
        match Self::cmp_abs(&self.limbs, &rhs.limbs) {
            Ordering::Equal => Self::zero(),
            Ordering::Greater => Self {
                neg: self.neg,
                limbs: Self::sub_abs(&self.limbs, &rhs.limbs),
            },
            Ordering::Less => Self {
                neg: rhs.neg,
                limbs: Self::sub_abs(&rhs.limbs, &self.limbs),
            },
        }
    }

    pub fn sub(&self, rhs: &Self) -> Self {
        self.add(&rhs.negate())
    }

    pub fn mul(&self, rhs: &Self) -> Self {
        if self.is_zero() || rhs.is_zero() {
            return Self::zero();
        }
        let mut out = vec![0u32; self.limbs.len() + rhs.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry: u64 = 0;
            let av = a as u64;
            for (j, &b) in rhs.limbs.iter().enumerate() {
                let prod = av * (b as u64) + (out[i + j] as u64) + carry;
                out[i + j] = prod as u32;
                carry = prod >> 32;
            }
            if carry > 0 {
                out[i + rhs.limbs.len()] = out[i + rhs.limbs.len()].wrapping_add(carry as u32);
            }
        }
        let mut res = Self {
            neg: self.neg != rhs.neg,
            limbs: out,
        };
        res.normalize();
        res
    }

    fn bit_len_abs(limbs: &[u32]) -> usize {
        if let Some(&top) = limbs.last() {
            (limbs.len() - 1) * 32 + (32 - top.leading_zeros() as usize)
        } else {
            0
        }
    }

    fn get_bit_abs(limbs: &[u32], idx: usize) -> bool {
        let word = idx / 32;
        let bit = idx % 32;
        limbs.get(word).is_some_and(|&w| ((w >> bit) & 1) != 0)
    }

    fn shl_abs_bits(limbs: &[u32], shift: usize) -> Vec<u32> {
        if limbs.is_empty() || shift == 0 {
            return limbs.to_vec();
        }
        let word_shift = shift / 32;
        let bit_shift = shift % 32;
        let mut out = vec![0u32; limbs.len() + word_shift + 1];
        if bit_shift == 0 {
            for (i, &w) in limbs.iter().enumerate() {
                out[i + word_shift] = w;
            }
        } else {
            let mut carry = 0u32;
            for (i, &w) in limbs.iter().enumerate() {
                out[i + word_shift] = (w << bit_shift) | carry;
                carry = w >> (32 - bit_shift);
            }
            out[limbs.len() + word_shift] = carry;
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    fn shr_abs_bits(limbs: &[u32], shift: usize) -> (Vec<u32>, bool) {
        if limbs.is_empty() || shift == 0 {
            return (limbs.to_vec(), false);
        }
        let word_shift = shift / 32;
        let bit_shift = shift % 32;
        let mut lost_one = false;
        for i in 0..word_shift.min(limbs.len()) {
            if limbs[i] != 0 {
                lost_one = true;
                break;
            }
        }
        if word_shift >= limbs.len() {
            return (Vec::new(), true);
        }
        if bit_shift > 0 && (limbs[word_shift] & ((1u32 << bit_shift) - 1)) != 0 {
            lost_one = true;
        }
        let mut out = Vec::with_capacity(limbs.len() - word_shift);
        if bit_shift == 0 {
            out.extend_from_slice(&limbs[word_shift..]);
        } else {
            for i in word_shift..limbs.len() {
                let lo = limbs[i] >> bit_shift;
                let hi = limbs.get(i + 1).copied().unwrap_or(0) << (32 - bit_shift);
                out.push(lo | hi);
            }
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        (out, lost_one)
    }

    /// Unsigned division returning `(quotient, remainder)`.
    fn div_rem_abs(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
        if b.len() == 1 {
            let d = b[0] as u64;
            let mut q = vec![0u32; a.len()];
            let mut rem: u64 = 0;
            for i in (0..a.len()).rev() {
                let cur = (rem << 32) | (a[i] as u64);
                q[i] = (cur / d) as u32;
                rem = cur % d;
            }
            while q.last() == Some(&0) {
                q.pop();
            }
            let r = if rem == 0 { Vec::new() } else { vec![rem as u32] };
            return (q, r);
        }
        if Self::cmp_abs(a, b) == Ordering::Less {
            return (Vec::new(), a.to_vec());
        }
        let nbits = Self::bit_len_abs(a);
        let mut q = vec![0u32; a.len()];
        let mut r: Vec<u32> = Vec::new();
        for bit in (0..nbits).rev() {
            // r = (r << 1) | bit(a, bit)
            r = Self::shl_abs_bits(&r, 1);
            if Self::get_bit_abs(a, bit) {
                if r.is_empty() {
                    r.push(1);
                } else {
                    r[0] |= 1;
                }
            }
            if Self::cmp_abs(&r, b) != Ordering::Less {
                r = Self::sub_abs(&r, b);
                q[bit / 32] |= 1u32 << (bit % 32);
            }
        }
        while q.last() == Some(&0) {
            q.pop();
        }
        (q, r)
    }

    pub fn div_rem(&self, rhs: &Self) -> Option<(Self, Self)> {
        if rhs.is_zero() {
            return None;
        }
        if self.is_zero() {
            return Some((Self::zero(), Self::zero()));
        }
        let (ql, rl) = Self::div_rem_abs(&self.limbs, &rhs.limbs);
        let mut q = Self {
            neg: self.neg != rhs.neg,
            limbs: ql,
        };
        let mut r = Self {
            neg: self.neg,
            limbs: rl,
        };
        q.normalize();
        r.normalize();
        Some((q, r))
    }

    pub fn pow(&self, exp: &Self) -> Result<Self, &'static str> {
        if exp.neg {
            return Err("Exponent must be positive");
        }
        if exp.is_zero() {
            return Ok(Self::from_u64(1));
        }
        if self.is_zero() {
            return Ok(Self::zero());
        }
        if self.limbs.len() == 1 && self.limbs[0] == 1 {
            let odd = (exp.limbs[0] & 1) == 1;
            return Ok(if self.neg && odd {
                Self::from_i64(-1)
            } else {
                Self::from_u64(1)
            });
        }
        if exp.limbs.len() > 1 || exp.limbs[0] > 1_000_000 {
            return Err("Maximum BigInt size exceeded");
        }
        let mut e = exp.limbs[0];
        let mut base = self.clone();
        let mut acc = Self::from_u64(1);
        while e > 0 {
            if (e & 1) == 1 {
                acc = acc.mul(&base);
                if Self::bit_len_abs(&acc.limbs) > 1_000_000 {
                    return Err("Maximum BigInt size exceeded");
                }
            }
            e >>= 1;
            if e > 0 {
                base = base.mul(&base);
                if Self::bit_len_abs(&base.limbs) > 1_000_000 {
                    return Err("Maximum BigInt size exceeded");
                }
            }
        }
        Ok(acc)
    }

    /// Two's complement representation padded to `nwords` (`sign_word` = `0` or `u32::MAX`).
    fn to_twos_comp(&self, nwords: usize) -> (Vec<u32>, u32) {
        if !self.neg {
            let mut out = vec![0u32; nwords];
            for (i, &w) in self.limbs.iter().enumerate().take(nwords) {
                out[i] = w;
            }
            return (out, 0);
        }
        let mut out = vec![u32::MAX; nwords];
        let mut carry: u64 = 1;
        for i in 0..nwords {
            let w = self.limbs.get(i).copied().unwrap_or(0);
            let inv = (!w) as u64 + carry;
            out[i] = inv as u32;
            carry = inv >> 32;
        }
        (out, u32::MAX)
    }

    fn from_twos_comp(mut words: Vec<u32>, sign_neg: bool) -> Self {
        if !sign_neg {
            let mut out = Self {
                neg: false,
                limbs: words,
            };
            out.normalize();
            return out;
        }
        // Negate two's complement: !words + 1
        let mut carry: u64 = 1;
        for w in &mut words {
            let sum = (!*w) as u64 + carry;
            *w = sum as u32;
            carry = sum >> 32;
        }
        if carry > 0 {
            words.push(carry as u32);
        }
        let mut out = Self {
            neg: true,
            limbs: words,
        };
        out.normalize();
        out
    }

    pub fn bitnot(&self) -> Self {
        self.add(&Self::from_i64(1)).negate()
    }

    pub fn bitand(&self, rhs: &Self) -> Self {
        let n = self.limbs.len().max(rhs.limbs.len()) + 1;
        let (a, sa) = self.to_twos_comp(n);
        let (b, sb) = rhs.to_twos_comp(n);
        let words: Vec<u32> = a.iter().zip(b.iter()).map(|(&x, &y)| x & y).collect();
        Self::from_twos_comp(words, (sa & sb) != 0)
    }

    pub fn bitor(&self, rhs: &Self) -> Self {
        let n = self.limbs.len().max(rhs.limbs.len()) + 1;
        let (a, sa) = self.to_twos_comp(n);
        let (b, sb) = rhs.to_twos_comp(n);
        let words: Vec<u32> = a.iter().zip(b.iter()).map(|(&x, &y)| x | y).collect();
        Self::from_twos_comp(words, (sa | sb) != 0)
    }

    pub fn bitxor(&self, rhs: &Self) -> Self {
        let n = self.limbs.len().max(rhs.limbs.len()) + 1;
        let (a, sa) = self.to_twos_comp(n);
        let (b, sb) = rhs.to_twos_comp(n);
        let words: Vec<u32> = a.iter().zip(b.iter()).map(|(&x, &y)| x ^ y).collect();
        Self::from_twos_comp(words, (sa ^ sb) != 0)
    }

    pub fn shl(&self, rhs: &Self) -> Result<Self, &'static str> {
        if rhs.is_zero() || self.is_zero() {
            return Ok(self.clone());
        }
        if rhs.neg {
            return self.shr(&rhs.negate());
        }
        if rhs.limbs.len() > 1 || rhs.limbs[0] > 1_000_000 {
            return Err("Maximum BigInt size exceeded");
        }
        let shift = rhs.limbs[0] as usize;
        let mut out = Self {
            neg: self.neg,
            limbs: Self::shl_abs_bits(&self.limbs, shift),
        };
        out.normalize();
        Ok(out)
    }

    pub fn shr(&self, rhs: &Self) -> Result<Self, &'static str> {
        if rhs.is_zero() || self.is_zero() {
            return Ok(self.clone());
        }
        if rhs.neg {
            return self.shl(&rhs.negate());
        }
        if rhs.limbs.len() > 1 || rhs.limbs[0] > 1_000_000 {
            return Ok(if self.neg {
                Self::from_i64(-1)
            } else {
                Self::zero()
            });
        }
        let shift = rhs.limbs[0] as usize;
        let (mut mag, lost_one) = Self::shr_abs_bits(&self.limbs, shift);
        if self.neg && lost_one {
            mag = Self::add_abs(&mag, &[1]);
        }
        let mut out = Self {
            neg: self.neg,
            limbs: mag,
        };
        out.normalize();
        Ok(out)
    }

    pub fn as_uint_n(&self, bits: u64) -> Self {
        if bits == 0 || self.is_zero() {
            return Self::zero();
        }
        let b = (bits as usize).min(1_000_000);
        let nwords = (b + 31) / 32;
        let (mut words, _) = self.to_twos_comp(nwords);
        let rem_bits = b % 32;
        if rem_bits != 0 {
            let mask = (1u32 << rem_bits) - 1;
            if let Some(last) = words.last_mut() {
                *last &= mask;
            }
        }
        let mut out = Self {
            neg: false,
            limbs: words,
        };
        out.normalize();
        out
    }

    pub fn as_int_n(&self, bits: u64) -> Self {
        if bits == 0 || self.is_zero() {
            return Self::zero();
        }
        let b = (bits as usize).min(1_000_000);
        let u = self.as_uint_n(b as u64);
        let sign_bit = Self::get_bit_abs(&u.limbs, b - 1);
        if !sign_bit {
            return u;
        }
        // Negative: u - 2^b
        let nwords = (b + 31) / 32;
        let (mut words, _) = u.to_twos_comp(nwords);
        let rem_bits = b % 32;
        if rem_bits != 0 {
            let fill = !((1u32 << rem_bits) - 1);
            if let Some(last) = words.last_mut() {
                *last |= fill;
            }
        }
        Self::from_twos_comp(words, true)
    }

    pub fn cmp_f64(&self, f: f64) -> Option<Ordering> {
        if f.is_nan() {
            return None;
        }
        if f == f64::INFINITY {
            return Some(Ordering::Less);
        }
        if f == f64::NEG_INFINITY {
            return Some(Ordering::Greater);
        }
        if f == 0.0 {
            return Some(if self.is_zero() {
                Ordering::Equal
            } else if self.neg {
                Ordering::Less
            } else {
                Ordering::Greater
            });
        }
        let f_neg = f < 0.0;
        if self.is_zero() {
            return Some(if f_neg { Ordering::Greater } else { Ordering::Less });
        }
        if self.neg != f_neg {
            return Some(if self.neg { Ordering::Less } else { Ordering::Greater });
        }
        // Both same sign and non-zero. Extract IEEE-754 integer part of |f|.
        let bits = f.abs().to_bits();
        let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
        let frac = bits & ((1u64 << 52) - 1);
        if exp < 0 {
            // |f| < 1, while |self| >= 1
            return Some(if self.neg { Ordering::Less } else { Ordering::Greater });
        }
        let sig = (1u64 << 52) | frac;
        let (f_int, has_fract) = if exp >= 52 {
            let shift = (exp - 52) as usize;
            let mut mag = Self::from_u64(sig);
            mag.limbs = Self::shl_abs_bits(&mag.limbs, shift);
            mag.neg = f_neg;
            (mag, false)
        } else {
            let rshift = (52 - exp) as u32;
            let mask = (1u64 << rshift) - 1;
            let has_fract = (sig & mask) != 0;
            let mut mag = Self::from_u64(sig >> rshift);
            mag.neg = f_neg;
            (mag, has_fract)
        };
        match self.cmp(&f_int) {
            Ordering::Equal => {
                if has_fract {
                    Some(if f_neg { Ordering::Greater } else { Ordering::Less })
                } else {
                    Some(Ordering::Equal)
                }
            }
            ord => Some(ord),
        }
    }

    pub fn from_str_radix(s: &str, radix: u32) -> Option<Self> {
        if !(2..=36).contains(&radix) || s.is_empty() {
            return None;
        }
        let mut acc = Self::zero();
        let r_big = Self::from_u64(radix as u64);
        for b in s.bytes() {
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u32,
                b'a'..=b'z' => (b - b'a' + 10) as u32,
                b'A'..=b'Z' => (b - b'A' + 10) as u32,
                _ => return None,
            };
            if d >= radix {
                return None;
            }
            acc = acc.mul(&r_big).add(&Self::from_u64(d as u64));
        }
        Some(acc)
    }

    pub fn parse_js_literal(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_end_matches('n');
        Self::parse_js_string(s)
    }

    /// ES spec `StringToBigInt(str)`: empty/whitespace -> `0n`; no `n` suffix allowed;
    /// `0b`/`0B`/`0o`/`0O`/`0x`/`0X` only without sign; decimal allows optional `+`/`-`.
    pub fn parse_js_string(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if s.is_empty() {
            return Some(Self::zero());
        }
        if let Some(b) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) {
            return Self::from_str_radix(b, 2);
        }
        if let Some(o) = s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")) {
            return Self::from_str_radix(o, 8);
        }
        if let Some(x) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            return Self::from_str_radix(x, 16);
        }
        let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
            (true, r)
        } else if let Some(r) = s.strip_prefix('+') {
            (false, r)
        } else {
            (false, s)
        };
        let mut val = Self::from_str_radix(rest, 10)?;
        if neg && !val.is_zero() {
            val.neg = true;
        }
        Some(val)
    }

    pub fn to_str_radix(&self, radix: u32) -> String {
        if self.is_zero() {
            return String::from("0");
        }
        let mut out_digits: Vec<u8> = Vec::new();
        let mut cur = self.limbs.clone();
        let base = Self::from_u64(radix as u64).limbs;
        while !cur.is_empty() {
            let (q, r) = Self::div_rem_abs(&cur, &base);
            let d = r.first().copied().unwrap_or(0) as u8;
            let ch = if d < 10 { b'0' + d } else { b'a' + (d - 10) };
            out_digits.push(ch);
            cur = q;
        }
        if self.neg {
            out_digits.push(b'-');
        }
        out_digits.reverse();
        String::from_utf8(out_digits).unwrap_or_else(|_| String::from("0"))
    }
}

impl Ord for BigIntVal {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.is_zero() && other.is_zero() {
            return Ordering::Equal;
        }
        if self.neg != other.neg {
            return if self.neg { Ordering::Less } else { Ordering::Greater };
        }
        let mag_ord = Self::cmp_abs(&self.limbs, &other.limbs);
        if self.neg {
            mag_ord.reverse()
        } else {
            mag_ord
        }
    }
}

impl PartialOrd for BigIntVal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
