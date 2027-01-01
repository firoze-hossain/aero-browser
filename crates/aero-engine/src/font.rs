//! # Aero Font Metrics & Glyph Rasterizer
//!
//! Provides crisp software font rendering and text measurement for web pages and UI chrome.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, string::String, vec, vec::Vec};

use crate::css::Color;

pub const FONT_WIDTH_8X8: usize = 8;
pub const FONT_HEIGHT_8X8: usize = 8;

pub const FONT_WIDTH_8X16: usize = 8;
pub const FONT_HEIGHT_8X16: usize = 16;

/// Complete 95-character printable ASCII set (32..=126) for 8x8 font cells.
pub static FONT_8X8: [[u8; 8]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // 32 ' '
    [0x18, 0x3C, 0x3C, 0x18, 0x18, 0x00, 0x18, 0x00], // 33 '!'
    [0x66, 0x66, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00], // 34 '"'
    [0x6C, 0x6C, 0xFE, 0x6C, 0xFE, 0x6C, 0x6C, 0x00], // 35 '#'
    [0x18, 0x3E, 0x60, 0x3C, 0x06, 0x7C, 0x18, 0x00], // 36 '$'
    [0x00, 0xC6, 0xCC, 0x18, 0x30, 0x66, 0xC6, 0x00], // 37 '%'
    [0x38, 0x6C, 0x38, 0x76, 0xDC, 0xCC, 0x76, 0x00], // 38 '&'
    [0x18, 0x18, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00], // 39 "'"
    [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00], // 40 '('
    [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00], // 41 ')'
    [0x00, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0x00, 0x00], // 42 '*'
    [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00], // 43 '+'
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30], // 44 ','
    [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00], // 45 '-'
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00], // 46 '.'
    [0x06, 0x0C, 0x18, 0x30, 0x60, 0xC0, 0x80, 0x00], // 47 '/'
    [0x38, 0x6C, 0xC6, 0xD6, 0xC6, 0x6C, 0x38, 0x00], // 48 '0'
    [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00], // 49 '1'
    [0x7C, 0xC6, 0x06, 0x1C, 0x30, 0x66, 0xFE, 0x00], // 50 '2'
    [0x7C, 0xC6, 0x06, 0x3C, 0x06, 0xC6, 0x7C, 0x00], // 51 '3'
    [0x1C, 0x3C, 0x6C, 0xCC, 0xFE, 0x0C, 0x1E, 0x00], // 52 '4'
    [0xFE, 0xC0, 0xC0, 0xFC, 0x06, 0xC6, 0x7C, 0x00], // 53 '5'
    [0x38, 0x60, 0xC0, 0xFC, 0xC6, 0xC6, 0x7C, 0x00], // 54 '6'
    [0xFE, 0xC6, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x00], // 55 '7'
    [0x7C, 0xC6, 0xC6, 0x7C, 0xC6, 0xC6, 0x7C, 0x00], // 56 '8'
    [0x7C, 0xC6, 0xC6, 0x7E, 0x06, 0x0C, 0x78, 0x00], // 57 '9'
    [0x00, 0x18, 0x18, 0x00, 0x00, 0x18, 0x18, 0x00], // 58 ':'
    [0x00, 0x18, 0x18, 0x00, 0x00, 0x18, 0x18, 0x30], // 59 ';'
    [0x06, 0x0C, 0x18, 0x30, 0x18, 0x0C, 0x06, 0x00], // 60 '<'
    [0x00, 0x00, 0x7E, 0x00, 0x00, 0x7E, 0x00, 0x00], // 61 '='
    [0x60, 0x30, 0x18, 0x0C, 0x18, 0x30, 0x60, 0x00], // 62 '>'
    [0x7C, 0xC6, 0x0C, 0x18, 0x18, 0x00, 0x18, 0x00], // 63 '?'
    [0x7C, 0xC6, 0xDE, 0xDE, 0xDE, 0xC0, 0x78, 0x00], // 64 '@'
    [0x38, 0x6C, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0x00], // 65 'A'
    [0xFC, 0x66, 0x66, 0x7C, 0x66, 0x66, 0xFC, 0x00], // 66 'B'
    [0x3C, 0x66, 0xC0, 0xC0, 0xC0, 0x66, 0x3C, 0x00], // 67 'C'
    [0xF8, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0xF8, 0x00], // 68 'D'
    [0xFE, 0x62, 0x68, 0x78, 0x68, 0x62, 0xFE, 0x00], // 69 'E'
    [0xFE, 0x62, 0x68, 0x78, 0x68, 0x60, 0xF0, 0x00], // 70 'F'
    [0x3C, 0x66, 0xC0, 0xC0, 0xCE, 0x66, 0x3A, 0x00], // 71 'G'
    [0xC6, 0xC6, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0x00], // 72 'H'
    [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00], // 73 'I'
    [0x1E, 0x0C, 0x0C, 0x0C, 0xCC, 0xCC, 0x78, 0x00], // 74 'J'
    [0xE6, 0x66, 0x6C, 0x78, 0x6C, 0x66, 0xE6, 0x00], // 75 'K'
    [0xF0, 0x60, 0x60, 0x60, 0x62, 0x66, 0xFE, 0x00], // 76 'L'
    [0xC6, 0xEE, 0xFE, 0xFE, 0xD6, 0xC6, 0xC6, 0x00], // 77 'M'
    [0xC6, 0xE6, 0xF6, 0xDE, 0xCE, 0xC6, 0xC6, 0x00], // 78 'N'
    [0x7C, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00], // 79 'O'
    [0xFC, 0x66, 0x66, 0x7C, 0x60, 0x60, 0xF0, 0x00], // 80 'P'
    [0x7C, 0xC6, 0xC6, 0xC6, 0xC6, 0xCE, 0x7C, 0x0E], // 81 'Q'
    [0xFC, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0xE6, 0x00], // 82 'R'
    [0x3C, 0x66, 0x30, 0x18, 0x0C, 0x66, 0x3C, 0x00], // 83 'S'
    [0x7E, 0x7E, 0x5A, 0x18, 0x18, 0x18, 0x3C, 0x00], // 84 'T'
    [0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00], // 85 'U'
    [0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x6C, 0x38, 0x00], // 86 'V'
    [0xC6, 0xC6, 0xC6, 0xD6, 0xD6, 0xFE, 0x6C, 0x00], // 87 'W'
    [0xC6, 0xC6, 0x6C, 0x38, 0x6C, 0xC6, 0xC6, 0x00], // 88 'X'
    [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x3C, 0x00], // 89 'Y'
    [0xFE, 0xC6, 0x8C, 0x18, 0x32, 0x66, 0xFE, 0x00], // 90 'Z'
    [0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00], // 91 '['
    [0xC0, 0x60, 0x30, 0x18, 0x0C, 0x06, 0x02, 0x00], // 92 '\\'
    [0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00], // 93 ']'
    [0x10, 0x38, 0x6C, 0xC6, 0x00, 0x00, 0x00, 0x00], // 94 '^'
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF], // 95 '_'
    [0x30, 0x18, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x00], // 96 '`'
    [0x00, 0x00, 0x78, 0x0C, 0x7C, 0xCC, 0x76, 0x00], // 97 'a'
    [0xE0, 0x60, 0x7C, 0x66, 0x66, 0x66, 0xDC, 0x00], // 98 'b'
    [0x00, 0x00, 0x7C, 0xC6, 0xC0, 0xC6, 0x7C, 0x00], // 99 'c'
    [0x1C, 0x0C, 0x7C, 0xCC, 0xCC, 0xCC, 0x76, 0x00], // 100 'd'
    [0x00, 0x00, 0x7C, 0xC6, 0xFE, 0xC0, 0x7C, 0x00], // 101 'e'
    [0x3C, 0x66, 0x60, 0xF8, 0x60, 0x60, 0xF0, 0x00], // 102 'f'
    [0x00, 0x00, 0x76, 0xCC, 0xCC, 0x7C, 0x0C, 0xF8], // 103 'g'
    [0xE0, 0x60, 0x6C, 0x76, 0x66, 0x66, 0xE6, 0x00], // 104 'h'
    [0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x3C, 0x00], // 105 'i'
    [0x06, 0x00, 0x06, 0x06, 0x06, 0x66, 0x66, 0x3C], // 106 'j'
    [0xE0, 0x60, 0x66, 0x6C, 0x78, 0x6C, 0xE6, 0x00], // 107 'k'
    [0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00], // 108 'l'
    [0x00, 0x00, 0xEC, 0xFE, 0xD6, 0xD6, 0xD6, 0x00], // 109 'm'
    [0x00, 0x00, 0xDC, 0x66, 0x66, 0x66, 0x66, 0x00], // 110 'n'
    [0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xC6, 0x7C, 0x00], // 111 'o'
    [0x00, 0x00, 0xDC, 0x66, 0x66, 0x7C, 0x60, 0xF0], // 112 'p'
    [0x00, 0x00, 0x76, 0xCC, 0xCC, 0x7C, 0x0C, 0x1E], // 113 'q'
    [0x00, 0x00, 0xDC, 0x76, 0x60, 0x60, 0xF0, 0x00], // 114 'r'
    [0x00, 0x00, 0x7E, 0xC0, 0x7C, 0x06, 0xFC, 0x00], // 115 's'
    [0x30, 0x30, 0xFC, 0x30, 0x30, 0x36, 0x1C, 0x00], // 116 't'
    [0x00, 0x00, 0xCC, 0xCC, 0xCC, 0xCC, 0x76, 0x00], // 117 'u'
    [0x00, 0x00, 0xC6, 0xC6, 0xC6, 0x6C, 0x38, 0x00], // 118 'v'
    [0x00, 0x00, 0xC6, 0xD6, 0xD6, 0xFE, 0x6C, 0x00], // 119 'w'
    [0x00, 0x00, 0xC6, 0x6C, 0x38, 0x6C, 0xC6, 0x00], // 120 'x'
    [0x00, 0x00, 0xC6, 0xC6, 0xC6, 0x7E, 0x06, 0xFC], // 121 'y'
    [0x00, 0x00, 0x7E, 0x4C, 0x18, 0x32, 0x7E, 0x00], // 122 'z'
    [0x0E, 0x18, 0x18, 0x70, 0x18, 0x18, 0x0E, 0x00], // 123 '{'
    [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00], // 124 '|'
    [0x70, 0x18, 0x18, 0x0E, 0x18, 0x18, 0x70, 0x00], // 125 '}'
    [0x76, 0xDC, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // 126 '~'
];

/// Complete 95-character printable ASCII set (32..=126) for 8x16 font cells.
pub static FONT_8X16: [[u8; 16]; 95] = [
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 32 ' '
    [
        0x00, 0x00, 0x18, 0x3C, 0x3C, 0x3C, 0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00,
        0x00,
    ], // 33 '!'
    [
        0x00, 0x66, 0x66, 0x66, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 34 '"'
    [
        0x00, 0x00, 0x00, 0x6C, 0x6C, 0xFE, 0x6C, 0x6C, 0x6C, 0xFE, 0x6C, 0x6C, 0x00, 0x00, 0x00,
        0x00,
    ], // 35 '#'
    [
        0x18, 0x18, 0x7C, 0xC6, 0xC2, 0xC0, 0x7C, 0x06, 0x06, 0x86, 0xC6, 0x7C, 0x18, 0x18, 0x00,
        0x00,
    ], // 36 '$'
    [
        0x00, 0x00, 0x00, 0x00, 0xC2, 0xC6, 0x0C, 0x18, 0x30, 0x60, 0xC6, 0x86, 0x00, 0x00, 0x00,
        0x00,
    ], // 37 '%'
    [
        0x00, 0x00, 0x38, 0x6C, 0x6C, 0x38, 0x76, 0xDC, 0xCC, 0xCC, 0xCC, 0x76, 0x00, 0x00, 0x00,
        0x00,
    ], // 38 '&'
    [
        0x00, 0x30, 0x30, 0x30, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 39 "'"
    [
        0x00, 0x00, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00, 0x00, 0x00,
        0x00,
    ], // 40 '('
    [
        0x00, 0x00, 0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00, 0x00, 0x00,
        0x00,
    ], // 41 ')'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 42 '*'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 43 '+'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x30, 0x00, 0x00,
        0x00,
    ], // 44 ','
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFE, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 45 '-'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00,
        0x00,
    ], // 46 '.'
    [
        0x00, 0x00, 0x00, 0x00, 0x02, 0x06, 0x0C, 0x18, 0x30, 0x60, 0xC0, 0x80, 0x00, 0x00, 0x00,
        0x00,
    ], // 47 '/'
    [
        0x00, 0x00, 0x38, 0x6C, 0xC6, 0xC6, 0xD6, 0xD6, 0xC6, 0xC6, 0x6C, 0x38, 0x00, 0x00, 0x00,
        0x00,
    ], // 48 '0'
    [
        0x00, 0x00, 0x18, 0x38, 0x78, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00, 0x00, 0x00,
        0x00,
    ], // 49 '1'
    [
        0x00, 0x00, 0x7C, 0xC6, 0x06, 0x0C, 0x18, 0x30, 0x60, 0xC0, 0xC6, 0xFE, 0x00, 0x00, 0x00,
        0x00,
    ], // 50 '2'
    [
        0x00, 0x00, 0x7C, 0xC6, 0x06, 0x06, 0x3C, 0x06, 0x06, 0x06, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 51 '3'
    [
        0x00, 0x00, 0x0C, 0x1C, 0x3C, 0x6C, 0xCC, 0xFE, 0x0C, 0x0C, 0x0C, 0x1E, 0x00, 0x00, 0x00,
        0x00,
    ], // 52 '4'
    [
        0x00, 0x00, 0xFE, 0xC0, 0xC0, 0xC0, 0xFC, 0x06, 0x06, 0x06, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 53 '5'
    [
        0x00, 0x00, 0x38, 0x60, 0xC0, 0xC0, 0xFC, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 54 '6'
    [
        0x00, 0x00, 0xFE, 0xC6, 0x06, 0x06, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x30, 0x00, 0x00, 0x00,
        0x00,
    ], // 55 '7'
    [
        0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xC6, 0x7C, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 56 '8'
    [
        0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xC6, 0x7E, 0x06, 0x06, 0x06, 0x0C, 0x78, 0x00, 0x00, 0x00,
        0x00,
    ], // 57 '9'
    [
        0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 58 ':'
    [
        0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30, 0x00, 0x00, 0x00,
        0x00,
    ], // 59 ';'
    [
        0x00, 0x00, 0x00, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x30, 0x18, 0x0C, 0x06, 0x00, 0x00, 0x00,
        0x00,
    ], // 60 '<'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 61 '='
    [
        0x00, 0x00, 0x00, 0x60, 0x30, 0x18, 0x0C, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x00, 0x00, 0x00,
        0x00,
    ], // 62 '>'
    [
        0x00, 0x00, 0x7C, 0xC6, 0xC6, 0x0C, 0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00,
        0x00,
    ], // 63 '?'
    [
        0x00, 0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xDE, 0xDE, 0xDE, 0xDC, 0xC0, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 64 '@'
    [
        0x00, 0x00, 0x10, 0x38, 0x6C, 0xC6, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 65 'A'
    [
        0x00, 0x00, 0xFC, 0x66, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x66, 0x66, 0xFC, 0x00, 0x00, 0x00,
        0x00,
    ], // 66 'B'
    [
        0x00, 0x00, 0x3C, 0x66, 0xC2, 0xC0, 0xC0, 0xC0, 0xC0, 0xC2, 0x66, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 67 'C'
    [
        0x00, 0x00, 0xF8, 0x6C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x6C, 0xF8, 0x00, 0x00, 0x00,
        0x00,
    ], // 68 'D'
    [
        0x00, 0x00, 0xFE, 0x66, 0x62, 0x68, 0x78, 0x68, 0x60, 0x62, 0x66, 0xFE, 0x00, 0x00, 0x00,
        0x00,
    ], // 69 'E'
    [
        0x00, 0x00, 0xFE, 0x66, 0x62, 0x68, 0x78, 0x68, 0x60, 0x60, 0x60, 0xF0, 0x00, 0x00, 0x00,
        0x00,
    ], // 70 'F'
    [
        0x00, 0x00, 0x3C, 0x66, 0xC2, 0xC0, 0xC0, 0xDE, 0xC6, 0xC6, 0x66, 0x3A, 0x00, 0x00, 0x00,
        0x00,
    ], // 71 'G'
    [
        0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 72 'H'
    [
        0x00, 0x00, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 73 'I'
    [
        0x00, 0x00, 0x1E, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0xCC, 0xCC, 0x78, 0x00, 0x00, 0x00,
        0x00,
    ], // 74 'J'
    [
        0x00, 0x00, 0xE6, 0x66, 0x66, 0x6C, 0x78, 0x78, 0x6C, 0x66, 0x66, 0xE6, 0x00, 0x00, 0x00,
        0x00,
    ], // 75 'K'
    [
        0x00, 0x00, 0xF0, 0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x62, 0x66, 0xFE, 0x00, 0x00, 0x00,
        0x00,
    ], // 76 'L'
    [
        0x00, 0x00, 0xC6, 0xEE, 0xFE, 0xFE, 0xD6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 77 'M'
    [
        0x00, 0x00, 0xC6, 0xE6, 0xF6, 0xDE, 0xCE, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 78 'N'
    [
        0x00, 0x00, 0x38, 0x6C, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x6C, 0x38, 0x00, 0x00, 0x00,
        0x00,
    ], // 79 'O'
    [
        0x00, 0x00, 0xFC, 0x66, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x60, 0xF0, 0x00, 0x00, 0x00,
        0x00,
    ], // 80 'P'
    [
        0x00, 0x00, 0x38, 0x6C, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xDE, 0x7C, 0x38, 0x1C, 0x0E, 0x00,
        0x00,
    ], // 81 'Q'
    [
        0x00, 0x00, 0xFC, 0x66, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0x66, 0x66, 0xE6, 0x00, 0x00, 0x00,
        0x00,
    ], // 82 'R'
    [
        0x00, 0x00, 0x7C, 0xC6, 0xC6, 0x60, 0x38, 0x0C, 0x06, 0xC6, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 83 'S'
    [
        0x00, 0x00, 0x7E, 0x5A, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 84 'T'
    [
        0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 85 'U'
    [
        0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x6C, 0x38, 0x10, 0x00, 0x00, 0x00,
        0x00,
    ], // 86 'V'
    [
        0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xC6, 0xD6, 0xD6, 0xD6, 0xFE, 0xEE, 0x6C, 0x00, 0x00, 0x00,
        0x00,
    ], // 87 'W'
    [
        0x00, 0x00, 0xC6, 0xC6, 0x6C, 0x7C, 0x38, 0x38, 0x7C, 0x6C, 0xC6, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 88 'X'
    [
        0x00, 0x00, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 89 'Y'
    [
        0x00, 0x00, 0xFE, 0xC6, 0x86, 0x0C, 0x18, 0x30, 0x60, 0xC2, 0xC6, 0xFE, 0x00, 0x00, 0x00,
        0x00,
    ], // 90 'Z'
    [
        0x00, 0x00, 0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 91 '['
    [
        0x00, 0x00, 0x00, 0x80, 0xC0, 0xE0, 0x70, 0x38, 0x1C, 0x0E, 0x06, 0x02, 0x00, 0x00, 0x00,
        0x00,
    ], // 92 '\\'
    [
        0x00, 0x00, 0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 93 ']'
    [
        0x10, 0x38, 0x6C, 0xC6, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 94 '^'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00,
        0x00,
    ], // 95 '_'
    [
        0x30, 0x30, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 96 '`'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x78, 0x0C, 0x7C, 0xCC, 0xCC, 0xCC, 0x76, 0x00, 0x00, 0x00,
        0x00,
    ], // 97 'a'
    [
        0x00, 0x00, 0xE0, 0x60, 0x60, 0x78, 0x6C, 0x66, 0x66, 0x66, 0x66, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 98 'b'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0xC6, 0xC0, 0xC0, 0xC0, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 99 'c'
    [
        0x00, 0x00, 0x1C, 0x0C, 0x0C, 0x3C, 0x6C, 0xCC, 0xCC, 0xCC, 0xCC, 0x76, 0x00, 0x00, 0x00,
        0x00,
    ], // 100 'd'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0xC6, 0xFE, 0xC0, 0xC0, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 101 'e'
    [
        0x00, 0x00, 0x38, 0x6C, 0x64, 0x60, 0xF0, 0x60, 0x60, 0x60, 0x60, 0xF0, 0x00, 0x00, 0x00,
        0x00,
    ], // 102 'f'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x76, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0x7C, 0x0C, 0xCC, 0x78,
        0x00,
    ], // 103 'g'
    [
        0x00, 0x00, 0xE0, 0x60, 0x60, 0x6C, 0x76, 0x66, 0x66, 0x66, 0x66, 0xE6, 0x00, 0x00, 0x00,
        0x00,
    ], // 104 'h'
    [
        0x00, 0x00, 0x18, 0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 105 'i'
    [
        0x00, 0x00, 0x06, 0x06, 0x00, 0x0E, 0x06, 0x06, 0x06, 0x06, 0x06, 0x06, 0x66, 0x66, 0x3C,
        0x00,
    ], // 106 'j'
    [
        0x00, 0x00, 0xE0, 0x60, 0x60, 0x66, 0x6C, 0x78, 0x78, 0x6C, 0x66, 0xE6, 0x00, 0x00, 0x00,
        0x00,
    ], // 107 'k'
    [
        0x00, 0x00, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00,
        0x00,
    ], // 108 'l'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xEC, 0xFE, 0xD6, 0xD6, 0xD6, 0xD6, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 109 'm'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xDC, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x00, 0x00, 0x00,
        0x00,
    ], // 110 'n'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 111 'o'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xDC, 0x66, 0x66, 0x66, 0x66, 0x66, 0x7C, 0x60, 0x60, 0xF0,
        0x00,
    ], // 112 'p'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x76, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0x7C, 0x0C, 0x0C, 0x1E,
        0x00,
    ], // 113 'q'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xDC, 0x76, 0x66, 0x60, 0x60, 0x60, 0xF0, 0x00, 0x00, 0x00,
        0x00,
    ], // 114 'r'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0xC6, 0x60, 0x38, 0x0C, 0xC6, 0x7C, 0x00, 0x00, 0x00,
        0x00,
    ], // 115 's'
    [
        0x00, 0x00, 0x10, 0x30, 0x30, 0xFC, 0x30, 0x30, 0x30, 0x30, 0x36, 0x1C, 0x00, 0x00, 0x00,
        0x00,
    ], // 116 't'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0x76, 0x00, 0x00, 0x00,
        0x00,
    ], // 117 'u'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00, 0x00, 0x00,
        0x00,
    ], // 118 'v'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xC6, 0xC6, 0xD6, 0xD6, 0xD6, 0xFE, 0x6C, 0x00, 0x00, 0x00,
        0x00,
    ], // 119 'w'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xC6, 0x6C, 0x38, 0x38, 0x38, 0x6C, 0xC6, 0x00, 0x00, 0x00,
        0x00,
    ], // 120 'x'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7E, 0x06, 0x0C, 0xF8,
        0x00,
    ], // 121 'y'
    [
        0x00, 0x00, 0x00, 0x00, 0x00, 0xFE, 0xCC, 0x18, 0x30, 0x60, 0xC6, 0xFE, 0x00, 0x00, 0x00,
        0x00,
    ], // 122 'z'
    [
        0x00, 0x00, 0x0E, 0x18, 0x18, 0x18, 0x70, 0x18, 0x18, 0x18, 0x18, 0x0E, 0x00, 0x00, 0x00,
        0x00,
    ], // 123 '{'
    [
        0x00, 0x00, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x00, 0x00,
        0x00,
    ], // 124 '|'
    [
        0x00, 0x00, 0x70, 0x18, 0x18, 0x18, 0x0E, 0x18, 0x18, 0x18, 0x18, 0x70, 0x00, 0x00, 0x00,
        0x00,
    ], // 125 '}'
    [
        0x00, 0x00, 0x76, 0xDC, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ], // 126 '~'
];

/// Measures the rendered width and height of a string given a target font size.
pub fn measure_text(text: &str, font_size: f32) -> (f32, f32) {
    measure_text_styled(text, font_size, false)
}

/// Measures the rendered width and height of a string with bold awareness.
/// Collapses runs of HTML whitespace (` `, `\t`, `\n`, `\r`) into a single space for `white-space: normal`/`nowrap`.
pub fn collapse_html_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_ws = false;
    for ch in text.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0c') {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GenericFontFamily {
    #[default]
    Sans,
    Serif,
    Mono,
    WebFont(u16),
}

pub fn classify_font_family(val: Option<&crate::css::Value>) -> GenericFontFamily {
    let raw = match val {
        Some(crate::css::Value::Keyword(k)) | Some(crate::css::Value::Text(k)) => k.as_str(),
        _ => return GenericFontFamily::Sans,
    };
    #[cfg(feature = "std")]
    if let Some(wf_idx) = ttf::find_web_font_by_family_list(raw) {
        return GenericFontFamily::WebFont(wf_idx as u16);
    }
    for part in raw.split(',') {
        let token = part.trim().trim_matches(|c| c == '"' || c == '\'').to_ascii_lowercase();
        if token.is_empty() {
            continue;
        }
        if token == "sans-serif"
            || token == "system-ui"
            || token == "arial"
            || token == "helvetica"
            || token == "verdana"
            || token == "fira sans"
        {
            return GenericFontFamily::Sans;
        }
        if token == "monospace"
            || token == "ui-monospace"
            || token.contains("mono")
            || token == "courier"
            || token == "courier new"
            || token == "consolas"
            || token == "menlo"
            || token == "monaco"
            || token == "source code pro"
        {
            return GenericFontFamily::Mono;
        }
        if token == "serif"
            || token == "georgia"
            || token == "times"
            || token == "times new roman"
            || token.contains("serif")
            || token == "alfa slab one"
        {
            return GenericFontFamily::Serif;
        }
    }
    GenericFontFamily::Sans
}

pub fn measure_text_styled(text: &str, font_size: f32, bold: bool) -> (f32, f32) {
    measure_text_family(text, font_size, bold, GenericFontFamily::Sans)
}

pub fn measure_text_family(
    text: &str,
    font_size: f32,
    bold: bool,
    family: GenericFontFamily,
) -> (f32, f32) {
    #[cfg(feature = "std")]
    if let Some((w, h)) = ttf::measure_text_ttf_family(text, font_size, bold, family) {
        return (w, h);
    }
    let _ = (bold, family);
    let char_count = text.chars().count() as f32;
    if font_size <= 11.0 {
        (char_count * 8.0, 8.0)
    } else if font_size >= 24.0 {
        (char_count * 16.0, 32.0)
    } else {
        (char_count * 8.0, 16.0)
    }
}

/// Returns `(char_width, line_height)` in pixels for a given font size.
pub fn font_cell_size(font_size: f32) -> (f32, f32) {
    #[cfg(feature = "std")]
    if let Some((w, h)) = ttf::cell_size_ttf(font_size) {
        return (w, h);
    }
    if font_size <= 11.0 {
        (8.0, 12.0)
    } else if font_size >= 24.0 {
        (16.0, 34.0)
    } else {
        (8.0, 20.0)
    }
}

/// Word-wraps `text` into lines that fit within `max_width` pixels.
pub fn wrap_text(text: &str, font_size: f32, max_width: f32) -> Vec<String> {
    wrap_text_styled(text, font_size, max_width, false)
}

/// Word-wraps `text` into lines using bold/regular metrics.
pub fn wrap_text_styled(text: &str, font_size: f32, max_width: f32, bold: bool) -> Vec<String> {
    wrap_text_family(text, font_size, max_width, bold, GenericFontFamily::Sans)
}

/// Word-wraps `text` into lines using explicit generic family metrics.
pub fn wrap_text_family(
    text: &str,
    font_size: f32,
    max_width: f32,
    bold: bool,
    family: GenericFontFamily,
) -> Vec<String> {
    if max_width <= 0.0 {
        return vec![text.to_owned()];
    }
    #[cfg(feature = "std")]
    if let Some(lines) = ttf::wrap_text_ttf_family(text, font_size, max_width, bold, family) {
        return lines;
    }
    let _ = (bold, family);
    let (char_w, _) = font_cell_size(font_size);
    let max_chars = ((max_width / char_w) as usize).max(1);
    let mut lines = Vec::new();

    for raw_line in text.split('\n') {
        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            let word_len = word.chars().count();
            let cur_len = current.chars().count();
            if cur_len == 0 {
                if word_len <= max_chars {
                    current.push_str(word);
                } else {
                    // Break long word across lines
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        chunk.push(ch);
                        if chunk.chars().count() >= max_chars {
                            lines.push(chunk);
                            chunk = String::new();
                        }
                    }
                    current = chunk;
                }
            } else if cur_len + 1 + word_len <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(current);
                current = word.to_owned();
            }
        }
        if !current.is_empty() || lines.is_empty() {
            lines.push(current);
        }
    }
    lines
}

/// Measures wrapped text bounding box `(max_line_width, total_height)`.
pub fn measure_text_wrapped(text: &str, font_size: f32, max_width: f32) -> (f32, f32) {
    measure_text_wrapped_styled(text, font_size, max_width, false)
}

/// Measures wrapped text bounding box with bold awareness.
pub fn measure_text_wrapped_styled(
    text: &str,
    font_size: f32,
    max_width: f32,
    bold: bool,
) -> (f32, f32) {
    let lines = wrap_text_styled(text, font_size, max_width, bold);
    let (_, line_h) = font_cell_size(font_size);
    let max_w = lines
        .iter()
        .map(|l| measure_text_styled(l, font_size, bold).0)
        .fold(0.0f32, f32::max);
    let total_h = (lines.len() as f32) * line_h;
    (max_w, total_h)
}

/// Blends a single foreground pixel with an alpha channel onto a background 32-bit XRGB pixel.
#[inline(always)]
pub fn blend_pixel(bg: u32, fg_col: Color, alpha: u8) -> u32 {
    let a = ((fg_col.a as u32 * alpha as u32) + 128) >> 8;
    if a >= 255 {
        return fg_col.to_xrgb();
    } else if a == 0 {
        return bg;
    }

    let inv_a = 255 - a;
    let bg_r = (bg >> 16) & 0xFF;
    let bg_g = (bg >> 8) & 0xFF;
    let bg_b = bg & 0xFF;

    let r = ((fg_col.r as u32 * a + bg_r * inv_a) >> 8) & 0xFF;
    let g = ((fg_col.g as u32 * a + bg_g * inv_a) >> 8) & 0xFF;
    let b = ((fg_col.b as u32 * a + bg_b * inv_a) >> 8) & 0xFF;

    (r << 16) | (g << 8) | b
}

/// Renders a character glyph onto a 32-bit pixel surface.
#[allow(clippy::too_many_arguments)]
pub fn render_char(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    x: i32,
    y: i32,
    c: char,
    color: Color,
    font_size: f32,
    bold: bool,
) {
    if c == ' ' {
        return;
    }

    let code = c as u32;
    let (char_idx, custom_8x8) = if (32..=126).contains(&code) {
        ((code - 32) as usize, None)
    } else {
        match code {
            0x2022 | 0x00B7 => (0, Some([0x00, 0x00, 0x18, 0x3C, 0x3C, 0x18, 0x00, 0x00])), // Bullet • / middle dot ·
            0x25CF => (0, Some([0x00, 0x3C, 0x7E, 0x7E, 0x7E, 0x7E, 0x3C, 0x00])), // Circle / Dot ●
            0x25B6 | 0x25BA => (0, Some([0x00, 0x30, 0x3C, 0x3F, 0x3C, 0x30, 0x00, 0x00])), // Play ▶
            0x23F8 => (0, Some([0x00, 0x66, 0x66, 0x66, 0x66, 0x66, 0x00, 0x00])), // Pause ⏸
            0x23EE => (0, Some([0x00, 0x63, 0x67, 0x6F, 0x67, 0x63, 0x00, 0x00])), // Prev ⏮
            0x23ED => (0, Some([0x00, 0xC6, 0xE6, 0xF6, 0xE6, 0xC6, 0x00, 0x00])), // Next ⏭
            0x2713 | 0x2714 => (0, Some([0x00, 0x02, 0x06, 0x8C, 0xD8, 0x70, 0x20, 0x00])), // Checkmark ✔
            0x2261 => (0, Some([0x00, 0x7E, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00])), // Hamburger ≡
            0x1F50D | 0x1F50E => (0, Some([0x3C, 0x42, 0x42, 0x3C, 0x18, 0x0C, 0x06, 0x03])), // Search 🔍
            0x1F3E0 => (0, Some([0x18, 0x3C, 0x7E, 0xFF, 0xDB, 0xDB, 0xDB, 0x00])), // Home 🏠
            0x26A1 => (0, Some([0x0C, 0x18, 0x30, 0x7E, 0x0C, 0x18, 0x30, 0x60])),  // Lightning ⚡
            0x1F4FA => (0, Some([0x66, 0x3C, 0xFF, 0x81, 0xBD, 0xBD, 0xFF, 0x00])), // TV 📺
            0x1F464 => (0, Some([0x3C, 0x3C, 0x18, 0x7E, 0xFF, 0xFF, 0x7E, 0x00])), // User 👤
            0x1F552 | 0x23F0 => (0, Some([0x3C, 0x42, 0x95, 0x95, 0x9D, 0x42, 0x3C, 0x00])), // Clock 🕒
            0x1F3B5 => (0, Some([0x0F, 0x0B, 0x09, 0x09, 0x39, 0x7B, 0x33, 0x00])), // Music 🎵
            0x1F3AE => (0, Some([0x3C, 0xFF, 0xDB, 0xFF, 0xE7, 0xDB, 0x81, 0x00])), // Gaming 🎮
            0x1F4F0 => (0, Some([0x7E, 0x42, 0x5E, 0x5E, 0x5E, 0x42, 0x7E, 0x00])), // News 📰
            0x1F4A1 => (0, Some([0x3C, 0x42, 0x42, 0x3C, 0x18, 0x18, 0x18, 0x00])), // Idea 💡
            0x1F399 => (0, Some([0x18, 0x3C, 0x3C, 0x3C, 0x42, 0x3C, 0x18, 0x3C])), // Mic 🎙
            0x1F50A | 0x1F508 => (0, Some([0x10, 0x32, 0x75, 0x75, 0x75, 0x32, 0x10, 0x00])), // Speaker 🔊
            0x1F6E1 => (0, Some([0x7E, 0xFF, 0xEF, 0xE7, 0x6E, 0x3C, 0x18, 0x00])), // Shield 🛡
            0x1F44D => (0, Some([0x18, 0x1C, 0x1E, 0x7F, 0x7F, 0x7F, 0x3E, 0x00])), // Thumb up 👍
            0x1F44E => (0, Some([0x00, 0x3E, 0x7F, 0x7F, 0x7F, 0x1E, 0x1C, 0x18])), // Thumb down 👎
            0x2699 => (0, Some([0x5A, 0x3C, 0xE7, 0xC3, 0xE7, 0x3C, 0x5A, 0x00])),  // Settings ⚙
            0x26F6 => (0, Some([0xC3, 0x81, 0x00, 0x00, 0x00, 0x00, 0x81, 0xC3])),  // Fullscreen ⛶
            0x2197 => (0, Some([0x00, 0x1F, 0x0F, 0x17, 0x33, 0x61, 0x40, 0x00])), // Arrow up-right ↗
            0x2B07 => (0, Some([0x18, 0x18, 0x18, 0x18, 0xDB, 0x7E, 0x3C, 0x18])), // Arrow down ⬇
            0x1F4BE => (0, Some([0x7E, 0x72, 0x72, 0x7E, 0x7E, 0x5A, 0x5A, 0x00])), // Save disk 💾
            0x1F4D6 => (0, Some([0x00, 0x6E, 0xBB, 0xBB, 0xBB, 0xBB, 0x6E, 0x00])), // Book 📖
            0x2581 => (0, Some([0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF])), // Block
            0x2582 => (0, Some([0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF])), // Block ▂
            0x2583 => (0, Some([0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF])), // Block ▃
            0x2584 => (0, Some([0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF])), // Block ▄
            0x2585 => (0, Some([0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])), // Block ▅
            0x2586 => (0, Some([0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])), // Block ▆
            0x2587 => (0, Some([0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])), // Block ▇
            0x2588 => (0, Some([0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])), // Block █
            0xFE0F => (0, Some([0x00; 8])), // Variation Selector-16
            _ => return,
        }
    };

    if let Some(bitmap) = custom_8x8 {
        let y_offset = if font_size > 11.0 { 4 } else { 0 };
        for (row, &row_bits) in bitmap.iter().enumerate() {
            let py = y + y_offset + row as i32;
            if py < 0 || py >= surface_h as i32 {
                continue;
            }
            let row_offset = py as usize * surface_w;
            for col in 0..8 {
                let px = x + col;
                if px < 0 || px >= surface_w as i32 {
                    continue;
                }
                let bit_set = (row_bits & (0x80 >> col)) != 0;
                let bold_set = bold && col > 0 && (row_bits & (0x80 >> (col - 1))) != 0;
                if bit_set || bold_set {
                    surface[row_offset + px as usize] = color.to_xrgb();
                }
            }
        }
        return;
    }

    if font_size <= 11.0 {
        // Small 8x8 font
        let bitmap = FONT_8X8[char_idx];
        for (row, &row_bits) in bitmap.iter().enumerate() {
            let py = y + row as i32;
            if py < 0 || py >= surface_h as i32 {
                continue;
            }
            let row_offset = py as usize * surface_w;
            for col in 0..8 {
                let px = x + col;
                if px < 0 || px >= surface_w as i32 {
                    continue;
                }
                let bit_set = (row_bits & (0x80 >> col)) != 0;
                let bold_set = bold && col > 0 && (row_bits & (0x80 >> (col - 1))) != 0;
                if bit_set || bold_set {
                    surface[row_offset + px as usize] = color.to_xrgb();
                }
            }
        }
    } else if font_size >= 24.0 {
        // 2x Scaled 16x32 font for titles
        let bitmap = FONT_8X16[char_idx];
        for (row, &row_bits) in bitmap.iter().enumerate() {
            let py0 = y + (row as i32 * 2);
            for dy in 0..2 {
                let py = py0 + dy;
                if py < 0 || py >= surface_h as i32 {
                    continue;
                }
                let row_offset = py as usize * surface_w;
                for col in 0..8 {
                    let px0 = x + (col * 2);
                    let bit_set = (row_bits & (0x80 >> col)) != 0;
                    if bit_set {
                        for dx in 0..2 {
                            let px = px0 + dx;
                            if px >= 0 && px < surface_w as i32 {
                                surface[row_offset + px as usize] = color.to_xrgb();
                            }
                        }
                    }
                }
            }
        }
    } else {
        // Standard 1:1 8x16 font (super crisp body, tabs, buttons, omnibox)
        let bitmap = FONT_8X16[char_idx];
        for (row, &row_bits) in bitmap.iter().enumerate() {
            let py = y + row as i32;
            if py < 0 || py >= surface_h as i32 {
                continue;
            }
            let row_offset = py as usize * surface_w;
            for col in 0..8 {
                let px = x + col;
                if px < 0 || px >= surface_w as i32 {
                    continue;
                }
                let bit_set = (row_bits & (0x80 >> col)) != 0;
                let bold_set = bold && col > 0 && (row_bits & (0x80 >> (col - 1))) != 0;
                if bit_set || bold_set {
                    surface[row_offset + px as usize] = color.to_xrgb();
                }
            }
        }
    }
}

/// Renders a full string of text onto a 32-bit pixel surface with word clipping.
#[allow(clippy::too_many_arguments)]
pub fn render_text(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    x: i32,
    y: i32,
    text: &str,
    color: Color,
    font_size: f32,
    bold: bool,
) {
    render_text_clipped(
        surface, surface_w, surface_h, x, y, text, color, font_size, bold, None,
    );
}

/// Renders text onto a 32-bit pixel surface respecting an optional clip rectangle `(x0, y0, x1, y1)`.
#[allow(clippy::too_many_arguments)]
pub fn render_text_clipped(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    x: i32,
    y: i32,
    text: &str,
    color: Color,
    font_size: f32,
    bold: bool,
    clip: Option<(i32, i32, i32, i32)>,
) {
    render_text_clipped_family(
        surface,
        surface_w,
        surface_h,
        x,
        y,
        text,
        color,
        font_size,
        bold,
        GenericFontFamily::Sans,
        clip,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_text_clipped_family(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    x: i32,
    y: i32,
    text: &str,
    color: Color,
    font_size: f32,
    bold: bool,
    family: GenericFontFamily,
    clip: Option<(i32, i32, i32, i32)>,
) {
    #[cfg(feature = "std")]
    if ttf::render_text_ttf_family(
        surface, surface_w, surface_h, x, y, text, color, font_size, bold, family, clip,
    ) {
        return;
    }

    let char_w = if font_size <= 11.0 {
        8
    } else if font_size >= 24.0 {
        16
    } else {
        8
    };

    let (cx0, cy0, cx1, cy1) = clip.unwrap_or((0, 0, surface_w as i32, surface_h as i32));
    let mut cur_x = x;
    for c in text.chars() {
        if cur_x + char_w > cx1 {
            break;
        }
        if cur_x + char_w > cx0 && y + 32 > cy0 && y < cy1 {
            render_char(
                surface, surface_w, surface_h, cur_x, y, c, color, font_size, bold,
            );
        }
        cur_x += char_w;
    }
}

#[cfg(feature = "std")]
mod ttf {
    use super::{blend_pixel, Color};
    use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    struct GlyphBitmap {
        w: usize,
        h: usize,
        left: i32,
        top: i32,
        alpha: Vec<u8>,
    }

    #[derive(Clone)]
    struct LoadedFont {
        arc: FontArc,
        raw: std::sync::Arc<[u8]>,
        ot: Option<crate::opentype::OpenTypeTables>,
    }

    const WEB_FONT_BASE_IDX: usize = 10000;
    const MAX_WEB_FONTS: usize = 64;

    static WEB_FONTS: OnceLock<Mutex<Vec<(String, LoadedFont)>>> = OnceLock::new();

    fn web_fonts_store() -> &'static Mutex<Vec<(String, LoadedFont)>> {
        WEB_FONTS.get_or_init(|| Mutex::new(Vec::new()))
    }

    fn snapshot_web_fonts() -> Vec<LoadedFont> {
        let Some(store) = WEB_FONTS.get() else {
            return Vec::new();
        };
        let Ok(guard) = store.lock() else {
            return Vec::new();
        };
        if guard.is_empty() {
            Vec::new()
        } else {
            guard.iter().map(|(_, f)| f.clone()).collect()
        }
    }

    /// Decodes a TTF/OTF/WOFF2 font buffer and registers it for fallback/web-font shaping.
    pub fn register_web_font_bytes(family: &str, bytes: &[u8]) -> bool {
        let sfnt = if bytes.starts_with(b"wOF2") {
            match super::decompress_woff2(bytes) {
                Some(v) => v,
                None => return false,
            }
        } else if bytes.len() >= 12
            && (bytes.starts_with(&[0x00, 0x01, 0x00, 0x00])
                || bytes.starts_with(b"OTTO")
                || bytes.starts_with(b"true")
                || bytes.starts_with(b"ttcf"))
        {
            bytes.to_vec()
        } else {
            return false;
        };

        let ot = crate::opentype::OpenTypeTables::from_font_bytes(&sfnt);
        let raw: std::sync::Arc<[u8]> = std::sync::Arc::from(sfnt.as_slice());
        let Ok(arc) = FontArc::try_from_vec(sfnt) else {
            return false;
        };
        let key = family.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
        let Ok(mut guard) = web_fonts_store().lock() else {
            return false;
        };
        let loaded = LoadedFont { arc, raw, ot };
        if !key.is_empty() {
            if let Some((idx, slot)) = guard
                .iter_mut()
                .enumerate()
                .find(|(_, (name, existing))| {
                    name == &key
                        && existing.raw.len() == loaded.raw.len()
                        && existing.raw.as_ref() == loaded.raw.as_ref()
                })
            {
                *slot = (key, loaded);
                if let Some(eng) = engine() {
                    if let Ok(mut cache) = eng.cache.lock() {
                        let fidx = WEB_FONT_BASE_IDX + idx;
                        cache.retain(|k, _| k.0 != fidx);
                    }
                }
                return true;
            }
        }
        if guard.len() >= MAX_WEB_FONTS {
            return false;
        }
        guard.push((key, loaded));
        true
    }

    pub fn find_web_font_by_family_list(raw: &str) -> Option<usize> {
        let Ok(guard) = web_fonts_store().lock() else {
            return None;
        };
        for part in raw.split(',') {
            let key = part.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            if let Some(idx) = guard.iter().position(|(name, _)| name == &key) {
                return Some(idx);
            }
        }
        None
    }

    pub fn web_font_count() -> usize {
        WEB_FONTS
            .get()
            .and_then(|m| m.lock().ok())
            .map(|g| g.len())
            .unwrap_or(0)
    }

    #[cfg(test)]
    pub fn clear_web_fonts() {
        if let Some(m) = WEB_FONTS.get() {
            if let Ok(mut g) = m.lock() {
                g.clear();
            }
        }
        if let Some(eng) = engine() {
            if let Ok(mut cache) = eng.cache.lock() {
                cache.retain(|k, _| k.0 < WEB_FONT_BASE_IDX);
            }
        }
    }

    struct FontEngine {
        regular: Vec<LoadedFont>,
        bold: Vec<LoadedFont>,
        serif_regular: Vec<LoadedFont>,
        serif_bold: Vec<LoadedFont>,
        mono_regular: Vec<LoadedFont>,
        mono_bold: Vec<LoadedFont>,
        cache: Mutex<HashMap<(usize, u16, u16), GlyphBitmap>>,
    }

    fn load_first_available(paths: &[&str]) -> Vec<LoadedFont> {
        let mut out = Vec::new();
        for p in paths {
            if let Ok(bytes) = std::fs::read(p) {
                let ot = crate::opentype::OpenTypeTables::from_font_bytes(&bytes);
                let raw: std::sync::Arc<[u8]> = std::sync::Arc::from(bytes.as_slice());
                if let Ok(arc) = FontArc::try_from_vec(bytes) {
                    out.push(LoadedFont { arc, raw, ot });
                }
            }
        }
        out
    }

    fn engine() -> Option<&'static FontEngine> {
        static ENGINE: OnceLock<Option<FontEngine>> = OnceLock::new();
        ENGINE
            .get_or_init(|| {
                let regular = load_first_available(&[
                    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansBengali-Regular.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansMath-Regular.ttf",
                    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
                    "/System/Library/Fonts/SFNS.ttf",
                    "/System/Library/Fonts/Helvetica.ttc",
                    "/System/Library/Fonts/KohinoorBangla.ttc",
                    "/System/Library/Fonts/Supplemental/Bangla MN.ttc",
                    "/System/Library/Fonts/Supplemental/Bangla Sangam MN.ttc",
                    "/System/Library/Fonts/SFArabic.ttf",
                    "/System/Library/Fonts/GeezaPro.ttc",
                    "/System/Library/Fonts/PingFang.ttc",
                    "/Library/Fonts/Arial.ttf",
                    "C:\\Windows\\Fonts\\segoeui.ttf",
                    "C:\\Windows\\Fonts\\Nirmala.ttf",
                    "C:\\Windows\\Fonts\\vrinda.ttf",
                    "C:\\Windows\\Fonts\\arial.ttf",
                ]);
                if regular.is_empty() {
                    return None;
                }
                let mut bold = load_first_available(&[
                    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                    "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansBengali-Bold.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansArabic-Bold.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Bold.ttf",
                ]);
                if bold.is_empty() {
                    bold = load_first_available(&[
                        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
                        "/System/Library/Fonts/SFNS.ttf",
                        "/System/Library/Fonts/Helvetica.ttc",
                        "/System/Library/Fonts/KohinoorBangla.ttc",
                        "/System/Library/Fonts/SFArabic.ttf",
                    ]);
                    if bold.is_empty() {
                        bold = regular
                            .iter()
                            .map(|f| LoadedFont {
                                arc: f.arc.clone(),
                                raw: f.raw.clone(),
                                ot: f.ot.clone(),
                            })
                            .collect();
                    }
                }
                let serif_regular = load_first_available(&[
                    "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf",
                ]);
                let serif_bold = load_first_available(&[
                    "/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSerif-Bold.ttf",
                ]);
                let mono_regular = load_first_available(&[
                    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                    "/usr/share/fonts/truetype/noto/NotoMono-Regular.ttf",
                ]);
                let mono_bold = load_first_available(&[
                    "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
                ]);
                Some(FontEngine {
                    regular,
                    bold,
                    serif_regular,
                    serif_bold,
                    mono_regular,
                    mono_bold,
                    cache: Mutex::new(HashMap::new()),
                })
            })
            .as_ref()
    }

    fn pick_font<'a>(
        eng: &'a FontEngine,
        web_fonts: &'a [LoadedFont],
        ch: char,
        bold: bool,
        family: super::GenericFontFamily,
    ) -> (usize, &'a LoadedFont, ab_glyph::GlyphId) {
        if let super::GenericFontFamily::WebFont(wf_idx) = family {
            if let Some(wf) = web_fonts.get(wf_idx as usize) {
                let gid = wf.arc.glyph_id(ch);
                if gid.0 != 0 {
                    return (WEB_FONT_BASE_IDX + wf_idx as usize, wf, gid);
                }
            }
        }
        let (fam_list, fam_base): (&[LoadedFont], usize) = match (family, bold) {
            (super::GenericFontFamily::Serif, false) if !eng.serif_regular.is_empty() => {
                (&eng.serif_regular, 2000)
            }
            (super::GenericFontFamily::Serif, true) if !eng.serif_bold.is_empty() => {
                (&eng.serif_bold, 3000)
            }
            (super::GenericFontFamily::Serif, true) if !eng.serif_regular.is_empty() => {
                (&eng.serif_regular, 2000)
            }
            (super::GenericFontFamily::Mono, false) if !eng.mono_regular.is_empty() => {
                (&eng.mono_regular, 4000)
            }
            (super::GenericFontFamily::Mono, true) if !eng.mono_bold.is_empty() => {
                (&eng.mono_bold, 5000)
            }
            (super::GenericFontFamily::Mono, true) if !eng.mono_regular.is_empty() => {
                (&eng.mono_regular, 4000)
            }
            _ => (&[], 0),
        };
        let has_outline = |f: &LoadedFont, gid: ab_glyph::GlyphId| -> bool {
            ch.is_whitespace()
                || f.arc
                    .outline_glyph(gid.with_scale_and_position(
                        ab_glyph::PxScale::from(16.0),
                        ab_glyph::point(0.0, 0.0),
                    ))
                    .is_some()
        };
        for (i, f) in fam_list.iter().enumerate() {
            let gid = f.arc.glyph_id(ch);
            if gid.0 != 0 && has_outline(f, gid) {
                return (fam_base + i, f, gid);
            }
        }
        let list = if bold { &eng.bold } else { &eng.regular };
        let base_idx = if bold { 1000 } else { 0 };
        for (i, f) in list.iter().enumerate() {
            let gid = f.arc.glyph_id(ch);
            if gid.0 != 0 && has_outline(f, gid) {
                return (base_idx + i, f, gid);
            }
        }
        // Fallback into regular list if bold lacked script glyph (e.g. Symbols/CJK)
        if bold {
            for (i, f) in eng.regular.iter().enumerate() {
                let gid = f.arc.glyph_id(ch);
                if gid.0 != 0 && has_outline(f, gid) {
                    return (i, f, gid);
                }
            }
        }
        // Fallback into registered @font-face web fonts for icon/PUA or missing script glyphs
        for (i, wf) in web_fonts.iter().enumerate() {
            let gid = wf.arc.glyph_id(ch);
            if gid.0 != 0 && has_outline(wf, gid) {
                return (WEB_FONT_BASE_IDX + i, wf, gid);
            }
        }
        let fallback_f = &eng.regular[0];
        (0, fallback_f, fallback_f.arc.glyph_id(ch))
    }

    fn font_by_idx<'a>(
        eng: &'a FontEngine,
        web_fonts: &'a [LoadedFont],
        font_idx: usize,
    ) -> &'a LoadedFont {
        if font_idx >= WEB_FONT_BASE_IDX {
            if let Some(wf) = web_fonts.get(font_idx - WEB_FONT_BASE_IDX) {
                return wf;
            }
        }
        if font_idx >= 5000 && !eng.mono_bold.is_empty() {
            &eng.mono_bold[(font_idx - 5000).min(eng.mono_bold.len() - 1)]
        } else if font_idx >= 4000 && !eng.mono_regular.is_empty() {
            &eng.mono_regular[(font_idx - 4000).min(eng.mono_regular.len() - 1)]
        } else if font_idx >= 3000 && !eng.serif_bold.is_empty() {
            &eng.serif_bold[(font_idx - 3000).min(eng.serif_bold.len() - 1)]
        } else if font_idx >= 2000 && !eng.serif_regular.is_empty() {
            &eng.serif_regular[(font_idx - 2000).min(eng.serif_regular.len() - 1)]
        } else if font_idx >= 1000 {
            &eng.bold[(font_idx - 1000).min(eng.bold.len().saturating_sub(1))]
        } else {
            &eng.regular[font_idx.min(eng.regular.len().saturating_sub(1))]
        }
    }

    #[derive(Clone, Copy)]
    enum RunScript {
        Bengali,
        Arabic,
        Other,
    }

    fn classify_script(ch: char) -> Option<RunScript> {
        let u = ch as u32;
        if (0x0980..=0x09FF).contains(&u) {
            Some(RunScript::Bengali)
        } else if (0x0600..=0x06FF).contains(&u)
            || (0x0750..=0x077F).contains(&u)
            || (0x08A0..=0x08FF).contains(&u)
        {
            Some(RunScript::Arabic)
        } else if matches!(u, 0x200C | 0x200D) {
            None
        } else {
            Some(RunScript::Other)
        }
    }

    fn css_px_to_ab_scale(font: &FontArc, px: f32) -> PxScale {
        let upem = font.units_per_em().unwrap_or(1000.0).max(1.0);
        PxScale::from(px * font.height_unscaled() / upem)
    }

    struct ShapedGlyph {
        font_idx: usize,
        gid: ab_glyph::GlyphId,
        ab_scale: PxScale,
        x_advance: f32,
        x_offset: f32,
        y_offset: f32,
    }

    fn shape_text_runs(
        eng: &FontEngine,
        web_fonts: &[LoadedFont],
        text: &str,
        scale: PxScale,
        bold: bool,
        family: super::GenericFontFamily,
    ) -> Vec<ShapedGlyph> {
        // Segment into (font_idx, script, slice) runs, using real OpenType GSUB/GPOS where available
        let mut runs: Vec<(usize, RunScript, String)> = Vec::new();
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            let (fidx, _, _) = pick_font(eng, web_fonts, ch, bold, family);
            let sc = classify_script(ch)
                .unwrap_or_else(|| runs.last().map(|r| r.1).unwrap_or(RunScript::Other));
            if let Some(last) = runs.last_mut() {
                if last.0 == fidx
                    && core::mem::discriminant(&last.1) == core::mem::discriminant(&sc)
                {
                    last.2.push(ch);
                    continue;
                }
            }
            let mut s = String::new();
            s.push(ch);
            runs.push((fidx, sc, s));
        }

        let mut out = Vec::with_capacity(text.chars().count());
        for (fidx, sc, run_text) in runs {
            let lf = font_by_idx(eng, web_fonts, fidx);
            let ab_scale = css_px_to_ab_scale(&lf.arc, scale.y);
            if let Some(face) = rustybuzz::Face::from_slice(&lf.raw, 0) {
                let mut rb_buf = rustybuzz::UnicodeBuffer::new();
                rb_buf.push_str(&run_text);
                rb_buf.guess_segment_properties();
                if matches!(sc, RunScript::Arabic) {
                    rb_buf.set_direction(rustybuzz::Direction::RightToLeft);
                }
                let glyph_buf = rustybuzz::shape(&face, &[], rb_buf);
                let unit_to_px = scale.y / (face.units_per_em().max(1) as f32);
                for (info, pos) in glyph_buf
                    .glyph_infos()
                    .iter()
                    .zip(glyph_buf.glyph_positions().iter())
                {
                    let gid = ab_glyph::GlyphId(info.glyph_id as u16);
                    out.push(ShapedGlyph {
                        font_idx: fidx,
                        gid,
                        ab_scale,
                        x_advance: (pos.x_advance as f32 * unit_to_px).max(0.0),
                        x_offset: pos.x_offset as f32 * unit_to_px,
                        y_offset: pos.y_offset as f32 * unit_to_px,
                    });
                }
                continue;
            }
            let scaled = lf.arc.as_scaled(ab_scale);
            let ot_opt = lf.ot.as_ref().filter(|ot| ot.has_gsub() || ot.has_gpos());
            let unit_to_px = ot_opt
                .map(|ot| scale.y / (ot.units_per_em.max(1) as f32))
                .unwrap_or(0.0);

            let shaped_pos: Vec<crate::opentype::GlyphPos> = match (sc, ot_opt) {
                (RunScript::Bengali, Some(ot)) if ot.has_gsub() => {
                    crate::opentype::shape_bengali_opentype(ot, &run_text, |c| lf.arc.glyph_id(c).0)
                }
                (RunScript::Arabic, Some(ot)) if ot.has_gsub() => {
                    crate::opentype::shape_arabic_opentype(ot, &run_text, |c| lf.arc.glyph_id(c).0)
                }
                (RunScript::Bengali, _) => super::shape_bengali_run(&run_text)
                    .chars()
                    .map(|c| {
                        crate::opentype::GlyphPos::new(
                            lf.arc.glyph_id(c).0,
                            crate::opentype::MASK_GLOBAL,
                        )
                    })
                    .collect(),
                (RunScript::Arabic, _) => super::shape_text_for_visual(&run_text, false)
                    .chars()
                    .map(|c| {
                        crate::opentype::GlyphPos::new(
                            lf.arc.glyph_id(c).0,
                            crate::opentype::MASK_GLOBAL,
                        )
                    })
                    .collect(),
                (RunScript::Other, ot_some) => {
                    let mut buf: Vec<crate::opentype::GlyphPos> = run_text
                        .chars()
                        .map(|c| {
                            crate::opentype::GlyphPos::new(
                                lf.arc.glyph_id(c).0,
                                crate::opentype::MASK_GLOBAL,
                            )
                        })
                        .collect();
                    if let Some(ot) = ot_some {
                        ot.apply_gsub(
                            &mut buf,
                            &[*b"latn", *b"DFLT"],
                            &[
                                (*b"ccmp", crate::opentype::MASK_GLOBAL),
                                (*b"liga", crate::opentype::MASK_GLOBAL),
                                (*b"clig", crate::opentype::MASK_GLOBAL),
                            ],
                        );
                        ot.apply_gpos(
                            &mut buf,
                            &[*b"latn", *b"DFLT"],
                            &[
                                (*b"kern", crate::opentype::MASK_GLOBAL),
                                (*b"mark", crate::opentype::MASK_GLOBAL),
                                (*b"mkmk", crate::opentype::MASK_GLOBAL),
                            ],
                        );
                    }
                    buf
                }
            };

            for gp in shaped_pos {
                let gid = ab_glyph::GlyphId(gp.gid);
                let base_adv = scaled.h_advance(gid);
                out.push(ShapedGlyph {
                    font_idx: fidx,
                    gid,
                    ab_scale,
                    x_advance: (base_adv + gp.x_advance_delta as f32 * unit_to_px).max(0.0),
                    x_offset: gp.x_offset as f32 * unit_to_px,
                    y_offset: gp.y_offset as f32 * unit_to_px,
                });
            }
        }
        out
    }

    fn effective_px(font_size: f32) -> f32 {
        font_size.clamp(1.0, 256.0)
    }

    pub fn cell_size_ttf(font_size: f32) -> Option<(f32, f32)> {
        let eng = engine()?;
        let px = effective_px(font_size);
        let scaled = eng.regular[0]
            .arc
            .as_scaled(css_px_to_ab_scale(&eng.regular[0].arc, px));
        let line_h = (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(font_size * 1.15);
        let char_w = scaled
            .h_advance(eng.regular[0].arc.glyph_id('M'))
            .max(font_size * 0.55);
        Some((char_w, line_h))
    }

    pub fn measure_text_ttf(text: &str, font_size: f32, bold: bool) -> Option<(f32, f32)> {
        measure_text_ttf_family(text, font_size, bold, super::GenericFontFamily::Sans)
    }

    pub fn measure_text_ttf_family(
        text: &str,
        font_size: f32,
        bold: bool,
        family: super::GenericFontFamily,
    ) -> Option<(f32, f32)> {
        let eng = engine()?;
        let web_fonts = snapshot_web_fonts();
        let px = effective_px(font_size);
        let scale = PxScale::from(px);
        let glyphs = shape_text_runs(eng, &web_fonts, text, scale, bold, family);
        let width: f32 = glyphs.iter().map(|g| g.x_advance).sum();
        let primary = glyphs
            .first()
            .map(|g| &font_by_idx(eng, &web_fonts, g.font_idx).arc)
            .unwrap_or(&eng.regular[0].arc);
        let scaled0 = primary.as_scaled(css_px_to_ab_scale(primary, px));
        let line_h =
            (scaled0.ascent() - scaled0.descent() + scaled0.line_gap()).max(font_size * 1.25);
        Some((width, line_h))
    }

    pub fn wrap_text_ttf(
        text: &str,
        font_size: f32,
        max_width: f32,
        bold: bool,
    ) -> Option<Vec<String>> {
        wrap_text_ttf_family(
            text,
            font_size,
            max_width,
            bold,
            super::GenericFontFamily::Sans,
        )
    }

    pub fn wrap_text_ttf_family(
        text: &str,
        font_size: f32,
        max_width: f32,
        bold: bool,
        family: super::GenericFontFamily,
    ) -> Option<Vec<String>> {
        let eng = engine()?;
        let px = effective_px(font_size);
        let scale = PxScale::from(px);
        let (_, f_space, g_space) = pick_font(eng, &[], ' ', bold, family);
        let space_w = f_space.arc.as_scaled(scale).h_advance(g_space);
        let mut lines = Vec::new();

        for raw_line in text.split('\n') {
            let leading_space = raw_line.starts_with(char::is_whitespace);
            let trailing_space = raw_line.ends_with(char::is_whitespace);
            let words: Vec<&str> = raw_line.split_whitespace().collect();
            if words.is_empty() {
                if !raw_line.is_empty() {
                    lines.push(" ".to_owned());
                } else {
                    lines.push(String::new());
                }
                continue;
            }
            let mut current = String::new();
            let mut cur_w = 0.0f32;
            if leading_space {
                current.push(' ');
                cur_w += space_w;
            }
            for (wi, word) in words.iter().enumerate() {
                let word_w = measure_text_ttf_family(word, font_size, bold, family)
                    .map(|x| x.0)
                    .unwrap_or(0.0);
                // UAX#14 CJK breakable segments when a single non-space token exceeds max_width
                if word_w > max_width && word.chars().any(super::is_cjk_ideograph) {
                    if !current.trim().is_empty() {
                        lines.push(current);
                        current = String::new();
                        cur_w = 0.0;
                    }
                    for cluster in super::grapheme_clusters(word) {
                        let cw = measure_text_ttf_family(cluster, font_size, bold, family)
                            .map(|x| x.0)
                            .unwrap_or(0.0);
                        if !current.is_empty() && cur_w + cw > max_width {
                            lines.push(current);
                            current = cluster.to_owned();
                            cur_w = cw;
                        } else {
                            current.push_str(cluster);
                            cur_w += cw;
                        }
                    }
                    continue;
                }
                let need_space = wi > 0 && !current.ends_with(' ');
                let add_w = if need_space { space_w + word_w } else { word_w };
                if !current.trim().is_empty() && cur_w + add_w > max_width {
                    lines.push(current);
                    current = (*word).to_owned();
                    cur_w = word_w;
                } else {
                    if need_space {
                        current.push(' ');
                    }
                    current.push_str(word);
                    cur_w += add_w;
                }
            }
            if trailing_space && !current.ends_with(' ') {
                current.push(' ');
            }
            lines.push(current);
        }
        Some(lines)
    }

    #[allow(clippy::too_many_arguments, dead_code)]
    pub fn render_text_ttf(
        surface: &mut [u32],
        surface_w: usize,
        surface_h: usize,
        x: i32,
        y: i32,
        text: &str,
        color: Color,
        font_size: f32,
        bold: bool,
        clip: Option<(i32, i32, i32, i32)>,
    ) -> bool {
        render_text_ttf_family(
            surface,
            surface_w,
            surface_h,
            x,
            y,
            text,
            color,
            font_size,
            bold,
            super::GenericFontFamily::Sans,
            clip,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_text_ttf_family(
        surface: &mut [u32],
        surface_w: usize,
        surface_h: usize,
        x: i32,
        y: i32,
        text: &str,
        color: Color,
        font_size: f32,
        bold: bool,
        family: super::GenericFontFamily,
        clip: Option<(i32, i32, i32, i32)>,
    ) -> bool {
        let Some(eng) = engine() else {
            return false;
        };
        let px = effective_px(font_size);
        let scale = PxScale::from(px);
        let size_key = (px * 10.0) as u16;
        let web_fonts = snapshot_web_fonts();
        let glyphs = shape_text_runs(eng, &web_fonts, text, scale, bold, family);
        let primary = glyphs
            .first()
            .map(|g| &font_by_idx(eng, &web_fonts, g.font_idx).arc)
            .unwrap_or(&eng.regular[0].arc);
        let ascent = primary.as_scaled(css_px_to_ab_scale(primary, px)).ascent();
        let baseline_y = y as f32 + ascent;
        let (cx0, cy0, cx1, cy1) = clip.unwrap_or((0, 0, surface_w as i32, surface_h as i32));
        let x0_clip = cx0.max(0);
        let y0_clip = cy0.max(0);
        let x1_clip = cx1.min(surface_w as i32);
        let y1_clip = cy1.min(surface_h as i32);

        let mut pen_x = x as f32;
        for sg in glyphs {
            if pen_x >= x1_clip as f32 {
                break;
            }
            let font = &font_by_idx(eng, &web_fonts, sg.font_idx).arc;
            let gid = sg.gid;
            let key = (sg.font_idx, gid.0, size_key);
            let mut guard = match eng.cache.lock() {
                Ok(g) => g,
                Err(_) => return false,
            };
            let entry = guard.entry(key).or_insert_with(|| {
                let glyph = gid.with_scale_and_position(sg.ab_scale, ab_glyph::point(0.0, 0.0));
                if let Some(outlined) = font.outline_glyph(glyph) {
                    let bb = outlined.px_bounds();
                    let w = (bb.max.x - bb.min.x).ceil().max(0.0) as usize;
                    let h = (bb.max.y - bb.min.y).ceil().max(0.0) as usize;
                    let mut alpha = vec![0u8; w * h];
                    outlined.draw(|gx, gy, cov| {
                        let ix = gx as usize;
                        let iy = gy as usize;
                        if ix < w && iy < h {
                            alpha[iy * w + ix] = (cov.clamp(0.0, 1.0) * 255.0) as u8;
                        }
                    });
                    GlyphBitmap {
                        w,
                        h,
                        left: bb.min.x.round() as i32,
                        top: bb.min.y.round() as i32,
                        alpha,
                    }
                } else {
                    GlyphBitmap {
                        w: 0,
                        h: 0,
                        left: 0,
                        top: 0,
                        alpha: Vec::new(),
                    }
                }
            });

            let gx0 = (pen_x + sg.x_offset).round() as i32 + entry.left;
            let gy0 = (baseline_y - sg.y_offset).round() as i32 + entry.top;
            let gw = entry.w as i32;
            let gh = entry.h as i32;
            if gx0 + gw > x0_clip && gx0 < x1_clip && gy0 + gh > y0_clip && gy0 < y1_clip {
                for row in 0..entry.h {
                    let py = gy0 + row as i32;
                    if py < y0_clip || py >= y1_clip {
                        continue;
                    }
                    let surf_row = py as usize * surface_w;
                    let bmp_row = row * entry.w;
                    for col in 0..entry.w {
                        let px_i = gx0 + col as i32;
                        if px_i < x0_clip || px_i >= x1_clip {
                            continue;
                        }
                        let a = entry.alpha[bmp_row + col];
                        if a > 0 {
                            let idx = surf_row + px_i as usize;
                            surface[idx] = blend_pixel(surface[idx], color, a);
                        }
                    }
                }
            }
            pen_x += sg.x_advance;
        }
        true
    }
}

// ============================================================================
// Phase 3.1 & 3.2: Unicode (UAX#29, UAX#14, UAX#9 Bidi), Bengali/Arabic Shaping & WOFF1
// ============================================================================

/// Returns true if `ch` is a Unicode combining/extending mark that stays in the preceding grapheme cluster.
fn is_grapheme_extend(ch: char) -> bool {
    let u = ch as u32;
    matches!(
        u,
        0x0300..=0x036F
            | 0x064B..=0x065F
            | 0x0670
            | 0x0981..=0x0983
            | 0x09BC
            | 0x09BE..=0x09CC
            | 0x09CD
            | 0x09D7
            | 0x09E2..=0x09E3
            | 0x09FE
            | 0x200C..=0x200D
            | 0xFE00..=0xFE0F
    )
}

/// UAX#29 Grapheme Cluster Segmentation (handles CRLF, combining marks, ZWJ, and Bengali conjuncts).
pub fn grapheme_clusters(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut prev_virama_or_zwj = false;
    let mut prev_cr = false;

    for (idx, ch) in text.char_indices() {
        if idx == 0 {
            prev_cr = ch == '\r';
            prev_virama_or_zwj = ch == '\u{09CD}' || ch == '\u{200D}';
            continue;
        }
        let extend = (prev_cr && ch == '\n') || is_grapheme_extend(ch) || prev_virama_or_zwj;
        if !extend {
            out.push(&text[start..idx]);
            start = idx;
        }
        prev_cr = ch == '\r';
        prev_virama_or_zwj = ch == '\u{09CD}' || ch == '\u{200D}';
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

fn is_cjk_ideograph(ch: char) -> bool {
    let u = ch as u32;
    matches!(
        u,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF
    )
}

/// UAX#14 Line Break Opportunities (byte offsets where a line break is permitted).
pub fn line_break_opportunities(text: &str) -> Vec<usize> {
    let mut breaks = Vec::new();
    let clusters = grapheme_clusters(text);
    let mut offset = 0usize;
    for cluster in clusters {
        offset += cluster.len();
        let last_ch = cluster.chars().next_back().unwrap_or(' ');
        if last_ch == '\n' || last_ch.is_whitespace() || last_ch == '-' || is_cjk_ideograph(last_ch)
        {
            breaks.push(offset);
        }
    }
    if breaks.last().copied() != Some(text.len()) {
        breaks.push(text.len());
    }
    breaks
}

/// Returns true if `ch` has strong right-to-left (Arabic/Hebrew/Syriac/Thaana) directionality.
pub fn is_rtl_char(ch: char) -> bool {
    let u = ch as u32;
    matches!(
        u,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC
    )
}

fn mirror_bidi_char(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        _ => ch,
    }
}

/// UAX#9 Simplified Bidi visual reordering for mixed LTR/RTL paragraphs.
pub fn reorder_bidi_visual(text: &str, base_rtl: bool) -> String {
    let has_rtl = text.chars().any(is_rtl_char);
    if !has_rtl && !base_rtl {
        return text.to_owned();
    }

    // Split into directional runs (RTL vs LTR/Numeric)
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Dir {
        Ltr,
        Rtl,
    }
    let mut runs: Vec<(Dir, String)> = Vec::new();
    for ch in text.chars() {
        let dir = if is_rtl_char(ch) {
            Dir::Rtl
        } else if ch.is_ascii_digit() || ch.is_ascii_alphabetic() {
            Dir::Ltr
        } else if base_rtl {
            Dir::Rtl
        } else {
            runs.last().map(|(d, _)| *d).unwrap_or(Dir::Ltr)
        };
        if let Some((last_dir, buf)) = runs.last_mut() {
            if *last_dir == dir {
                buf.push(ch);
                continue;
            }
        }
        let mut s = String::new();
        s.push(ch);
        runs.push((dir, s));
    }

    if base_rtl {
        runs.reverse();
    }
    let mut out = String::with_capacity(text.len());
    for (dir, run) in runs {
        if dir == Dir::Rtl {
            for ch in run.chars().rev() {
                out.push(mirror_bidi_char(ch));
            }
        } else {
            out.push_str(&run);
        }
    }
    out
}

fn is_bengali_consonant(ch: char) -> bool {
    let u = ch as u32;
    matches!(u, 0x0995..=0x09B9 | 0x09DC..=0x09DF)
}

/// Shapes Bengali pre-base matras (`ি`, `ে`, `ৈ`, split `ো`/`ৌ`) and conjunct clusters (`যুক্তাক্ষর`).
pub fn shape_bengali_run(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for cluster in grapheme_clusters(text) {
        let chars: Vec<char> = cluster.chars().collect();
        if chars.is_empty() {
            continue;
        }
        let starts_bengali = is_bengali_consonant(chars[0]);
        if !starts_bengali {
            out.push_str(cluster);
            continue;
        }
        let mut pre_base: Option<char> = None;
        let mut post_base: Option<char> = None;
        let mut has_reph = false;
        let mut body_chars: Vec<char> = Vec::new();
        // Bengali Reph: `র` (0x09B0) + `্` (0x09CD) + Consonant
        let start_idx = if chars.len() >= 3 && chars[0] == '\u{09B0}' && chars[1] == '\u{09CD}' {
            has_reph = true;
            2
        } else {
            0
        };
        for &c in &chars[start_idx..] {
            match c {
                '\u{09BF}' | '\u{09C7}' | '\u{09C8}' => pre_base = Some(c),
                '\u{09CB}' => {
                    pre_base = Some('\u{09C7}');
                    post_base = Some('\u{09BE}');
                }
                '\u{09CC}' => {
                    pre_base = Some('\u{09C7}');
                    post_base = Some('\u{09D7}');
                }
                _ => body_chars.push(c),
            }
        }
        if let Some(pre) = pre_base {
            out.push(pre);
        }
        for c in body_chars {
            out.push(c);
        }
        if has_reph {
            // Canonical Reph marker sequence preserved after base consonant/conjunct
            out.push('\u{09B0}');
            out.push('\u{09CD}');
        }
        if let Some(post) = post_base {
            out.push(post);
        }
    }
    out
}

/// Arabic contextual joining forms `(isolated, final, initial, medial)` for Presentation Forms-B.
fn arabic_forms(ch: char) -> Option<(char, char, Option<char>, Option<char>)> {
    match ch {
        '\u{0627}' => Some(('\u{FE8D}', '\u{FE8E}', None, None)), // Alef
        '\u{0628}' => Some(('\u{FE8F}', '\u{FE90}', Some('\u{FE91}'), Some('\u{FE92}'))), // Beh
        '\u{062A}' => Some(('\u{FE95}', '\u{FE96}', Some('\u{FE97}'), Some('\u{FE98}'))), // Teh
        '\u{062C}' => Some(('\u{FE9D}', '\u{FE9E}', Some('\u{FE9F}'), Some('\u{FEA0}'))), // Jeem
        '\u{062D}' => Some(('\u{FEA1}', '\u{FEA2}', Some('\u{FEA3}'), Some('\u{FEA4}'))), // Hah
        '\u{062F}' => Some(('\u{FEA9}', '\u{FEAA}', None, None)), // Dal
        '\u{0631}' => Some(('\u{FEAD}', '\u{FEAE}', None, None)), // Reh
        '\u{0633}' => Some(('\u{FEB1}', '\u{FEB2}', Some('\u{FEB3}'), Some('\u{FEB4}'))), // Seen
        '\u{0634}' => Some(('\u{FEB5}', '\u{FEB6}', Some('\u{FEB7}'), Some('\u{FEB8}'))), // Sheen
        '\u{0635}' => Some(('\u{FEB9}', '\u{FEBA}', Some('\u{FEBB}'), Some('\u{FEBC}'))), // Sad
        '\u{0639}' => Some(('\u{FEC9}', '\u{FECA}', Some('\u{FECB}'), Some('\u{FECC}'))), // Ain
        '\u{0641}' => Some(('\u{FED1}', '\u{FED2}', Some('\u{FED3}'), Some('\u{FED4}'))), // Feh
        '\u{0642}' => Some(('\u{FED5}', '\u{FED6}', Some('\u{FED7}'), Some('\u{FED8}'))), // Qaf
        '\u{0643}' => Some(('\u{FED9}', '\u{FEDA}', Some('\u{FEDB}'), Some('\u{FEDC}'))), // Kaf
        '\u{0644}' => Some(('\u{FEDD}', '\u{FEDE}', Some('\u{FEDF}'), Some('\u{FEE0}'))), // Lam
        '\u{0645}' => Some(('\u{FEE1}', '\u{FEE2}', Some('\u{FEE3}'), Some('\u{FEE4}'))), // Meem
        '\u{0646}' => Some(('\u{FEE5}', '\u{FEE6}', Some('\u{FEE7}'), Some('\u{FEE8}'))), // Noon
        '\u{0647}' => Some(('\u{FEE9}', '\u{FEEA}', Some('\u{FEEB}'), Some('\u{FEEC}'))), // Heh
        '\u{0648}' => Some(('\u{FEED}', '\u{FEEE}', None, None)), // Waw
        '\u{064A}' => Some(('\u{FEF1}', '\u{FEF2}', Some('\u{FEF3}'), Some('\u{FEF4}'))), // Yeh
        _ => None,
    }
}

/// Applies Arabic contextual joining (isolated/initial/medial/final) before Bidi visual reordering.
pub fn shape_arabic_joining(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for i in 0..chars.len() {
        let ch = chars[i];
        let Some((iso, fin, init, med)) = arabic_forms(ch) else {
            out.push(ch);
            continue;
        };
        let prev_joins_left =
            i > 0 && arabic_forms(chars[i - 1]).is_some_and(|(_, _, i_f, _)| i_f.is_some());
        let next_joins_right = i + 1 < chars.len() && arabic_forms(chars[i + 1]).is_some();
        let shaped = match (prev_joins_left, next_joins_right) {
            (true, true) => med.unwrap_or(fin),
            (true, false) => fin,
            (false, true) => init.unwrap_or(iso),
            (false, false) => iso,
        };
        out.push(shaped);
    }
    out
}

/// Full visual shaping pipeline: Bengali matra/conjunct shaping + Arabic contextual joining + UAX#9 Bidi.
pub fn shape_text_for_visual(text: &str, base_rtl: bool) -> String {
    let bengali = shape_bengali_run(text);
    let arabic = shape_arabic_joining(&bengali);
    reorder_bidi_visual(&arabic, base_rtl)
}

/// Parsed WOFF1 (`wOFF`) header metadata (`no_std + alloc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WoffHeader {
    pub flavor: u32,
    pub length: u32,
    pub num_tables: u16,
    pub total_sfnt_size: u32,
}

/// Parses a WOFF1 binary header (`0x774F4646` magic).
pub fn parse_woff1_header(bytes: &[u8]) -> Option<WoffHeader> {
    if bytes.len() < 44 || &bytes[0..4] != b"wOFF" {
        return None;
    }
    let flavor = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let length = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let num_tables = u16::from_be_bytes([bytes[12], bytes[13]]);
    let total_sfnt_size = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    Some(WoffHeader {
        flavor,
        length,
        num_tables,
        total_sfnt_size,
    })
}

/// Evaluates a CSS `@font-face` `unicode-range` descriptor (e.g. `U+0980-09FF, U+0020-007F`).
pub fn matches_unicode_range(range_spec: &str, ch: char) -> bool {
    let cp = ch as u32;
    for part in range_spec.split(',') {
        let tok = part
            .trim()
            .trim_start_matches("U+")
            .trim_start_matches("u+");
        if tok.is_empty() {
            continue;
        }
        if let Some((start_s, end_s)) = tok.split_once('-') {
            if let (Ok(s), Ok(e)) = (
                u32::from_str_radix(start_s.trim(), 16),
                u32::from_str_radix(end_s.trim(), 16),
            ) {
                if (s..=e).contains(&cp) {
                    return true;
                }
            }
        } else if let Ok(single) = u32::from_str_radix(tok, 16) {
            if cp == single {
                return true;
            }
        }
    }
    false
}

/// Parsed WOFF2 (`wOF2`) header metadata (`no_std + alloc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Woff2Header {
    pub flavor: u32,
    pub length: u32,
    pub num_tables: u16,
    pub total_sfnt_size: u32,
}

/// Parses a WOFF2 binary header (`0x774F4632` magic).
pub fn parse_woff2_header(bytes: &[u8]) -> Option<Woff2Header> {
    if bytes.len() < 48 || &bytes[0..4] != b"wOF2" {
        return None;
    }
    let flavor = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let length = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let num_tables = u16::from_be_bytes([bytes[12], bytes[13]]);
    let total_sfnt_size = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    Some(Woff2Header {
        flavor,
        length,
        num_tables,
        total_sfnt_size,
    })
}

#[cfg(feature = "std")]
const WOFF2_KNOWN_TAGS: &[[u8; 4]; 63] = &[
    *b"cmap", *b"head", *b"hhea", *b"hmtx", *b"maxp", *b"name", *b"OS/2", *b"post", *b"cvt ",
    *b"fpgm", *b"glyf", *b"loca", *b"prep", *b"CFF ", *b"VORG", *b"EBDT", *b"EBLC", *b"gasp",
    *b"hdmx", *b"kern", *b"LTSH", *b"PCLT", *b"VDMX", *b"vhea", *b"vmtx", *b"BASE", *b"GDEF",
    *b"GPOS", *b"GSUB", *b"EBSC", *b"JSTF", *b"MATH", *b"CBDT", *b"CBLC", *b"COLR", *b"CPAL",
    *b"SVG ", *b"sbix", *b"acnt", *b"avar", *b"bdat", *b"bloc", *b"bsln", *b"cvar", *b"fdsc",
    *b"feat", *b"fmtx", *b"fvar", *b"gvar", *b"hsty", *b"just", *b"lcar", *b"mort", *b"morx",
    *b"opbd", *b"prop", *b"trak", *b"Zapf", *b"Silf", *b"Glat", *b"Gloc", *b"Feat", *b"Sill",
];

#[cfg(feature = "std")]
fn read_uint_base128(data: &[u8], pos: &mut usize) -> Option<u32> {
    let mut accum = 0u32;
    for i in 0..5 {
        let b = *data.get(*pos)?;
        *pos += 1;
        if i == 0 && b == 0x80 {
            return None;
        }
        if (accum & 0xFE00_0000) != 0 {
            return None;
        }
        accum = (accum << 7) | ((b & 0x7f) as u32);
        if (b & 0x80) == 0 {
            return Some(accum);
        }
    }
    None
}

/// Decompresses a WOFF2 (`wOF2`) Brotli-compressed font into a standard SFNT (`.ttf`/`.otf`) byte stream.
#[cfg(feature = "std")]
pub fn decompress_woff2(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 48 || &bytes[0..4] != b"wOF2" {
        return None;
    }
    let flavor = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let num_tables = u16::from_be_bytes([bytes[12], bytes[13]]) as usize;
    let total_compressed_size =
        u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as usize;
    if num_tables == 0 {
        return None;
    }

    struct Woff2DirEntry {
        tag: [u8; 4],
        orig_len: usize,
        stream_len: usize,
        transform_ver: u8,
    }

    let mut pos = 48usize;
    let mut entries = Vec::with_capacity(num_tables);
    for _ in 0..num_tables {
        let flags = *bytes.get(pos)?;
        pos += 1;
        let known_idx = (flags & 0x3f) as usize;
        let tag = if known_idx == 63 {
            let t = bytes.get(pos..pos + 4)?;
            pos += 4;
            [t[0], t[1], t[2], t[3]]
        } else {
            *WOFF2_KNOWN_TAGS.get(known_idx)?
        };
        let orig_len = read_uint_base128(bytes, &mut pos)? as usize;
        let transform_ver = (flags >> 6) & 0x03;
        let is_glyf_or_loca = tag == *b"glyf" || tag == *b"loca";
        let has_transform = if is_glyf_or_loca {
            transform_ver != 3
        } else {
            transform_ver != 0
        };
        let stream_len = if has_transform {
            read_uint_base128(bytes, &mut pos)? as usize
        } else {
            orig_len
        };
        entries.push(Woff2DirEntry {
            tag,
            orig_len,
            stream_len,
            transform_ver,
        });
    }

    let comp_end = pos.checked_add(total_compressed_size)?;
    let compressed = bytes.get(pos..comp_end)?;
    let mut decompressed = Vec::new();
    let mut cursor = std::io::Cursor::new(compressed);
    brotli::BrotliDecompress(&mut cursor, &mut decompressed).ok()?;

    // Extract raw decompressed stream slices for each table.
    let mut stream_pos = 0usize;
    let mut raw_slices: Vec<(Woff2DirEntry, Vec<u8>)> = Vec::with_capacity(num_tables);
    for ent in entries {
        let slice_end = stream_pos.checked_add(ent.stream_len)?;
        let slice = decompressed.get(stream_pos..slice_end)?.to_vec();
        stream_pos = slice_end;
        raw_slices.push((ent, slice));
    }

    // Check if glyf is transformed (transform_ver == 0) and reconstruct glyf + loca.
    let glyf_transformed = raw_slices
        .iter()
        .any(|(e, _)| e.tag == *b"glyf" && e.transform_ver != 3);
    if glyf_transformed {
        let glyf_raw = raw_slices
            .iter()
            .find(|(e, _)| e.tag == *b"glyf")
            .map(|(_, s)| s.as_slice())?;
        let (glyf_out, loca_out, index_format) = reconstruct_woff2_glyf_loca(glyf_raw)?;
        for (ent, payload) in &mut raw_slices {
            if ent.tag == *b"glyf" {
                *payload = glyf_out.clone();
            } else if ent.tag == *b"loca" {
                *payload = loca_out.clone();
            } else if ent.tag == *b"head" && payload.len() >= 52 {
                let fmt = (index_format as u16).to_be_bytes();
                payload[50] = fmt[0];
                payload[51] = fmt[1];
            }
        }
    }

    // Reconstruct SFNT header + 16-byte table records + 4-byte padded table payloads
    let mut sfnt = Vec::with_capacity(12 + num_tables * 16 + decompressed.len());
    sfnt.extend_from_slice(&flavor.to_be_bytes());
    sfnt.extend_from_slice(&(num_tables as u16).to_be_bytes());
    let max_pow2 = (num_tables as u16).next_power_of_two()
        >> if (num_tables as u16).is_power_of_two() {
            0
        } else {
            1
        };
    let search_range = max_pow2 * 16;
    let entry_selector = max_pow2.trailing_zeros() as u16;
    let range_shift = (num_tables as u16) * 16 - search_range;
    sfnt.extend_from_slice(&search_range.to_be_bytes());
    sfnt.extend_from_slice(&entry_selector.to_be_bytes());
    sfnt.extend_from_slice(&range_shift.to_be_bytes());

    let mut data_offset = 12 + num_tables * 16;
    let mut table_slices: Vec<(Woff2DirEntry, Vec<u8>, u32, usize)> =
        Vec::with_capacity(num_tables);
    for (ent, payload) in raw_slices {
        let mut csum = 0u32;
        for chunk in payload.chunks(4) {
            let mut b = [0u8; 4];
            b[..chunk.len()].copy_from_slice(chunk);
            csum = csum.wrapping_add(u32::from_be_bytes(b));
        }
        let padded_len = (payload.len() + 3) & !3;
        table_slices.push((ent, payload, csum, data_offset));
        data_offset += padded_len;
    }

    for (ent, payload, csum, off) in &table_slices {
        sfnt.extend_from_slice(&ent.tag);
        sfnt.extend_from_slice(&csum.to_be_bytes());
        sfnt.extend_from_slice(&(*off as u32).to_be_bytes());
        sfnt.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    }
    for (_, payload, _, _) in &table_slices {
        sfnt.extend_from_slice(payload);
        let pad = (4 - (payload.len() % 4)) % 4;
        sfnt.resize(sfnt.len() + pad, 0);
    }
    Some(sfnt)
}

fn read_255u16(data: &[u8], pos: &mut usize) -> Option<u16> {
    let code = *data.get(*pos)?;
    *pos += 1;
    if code == 253 {
        let hi = *data.get(*pos)? as u16;
        let lo = *data.get(*pos + 1)? as u16;
        *pos += 2;
        Some((hi << 8) | lo)
    } else if code == 255 {
        let v = *data.get(*pos)? as u16;
        *pos += 1;
        Some(v + 253)
    } else if code == 254 {
        let v = *data.get(*pos)? as u16;
        *pos += 1;
        Some(v + 506)
    } else {
        Some(code as u16)
    }
}

fn reconstruct_woff2_glyf_loca(data: &[u8]) -> Option<(Vec<u8>, Vec<u8>, u16)> {
    if data.len() < 36 {
        return None;
    }
    let be_u16 = |o: usize| u16::from_be_bytes([data[o], data[o + 1]]);
    let be_u32 = |o: usize| u32::from_be_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
    let _version = be_u32(0);
    let num_glyphs = be_u16(4) as usize;
    let index_format = be_u16(6);
    let n_contour_sz = be_u32(8) as usize;
    let n_points_sz = be_u32(12) as usize;
    let flag_sz = be_u32(16) as usize;
    let glyph_sz = be_u32(20) as usize;
    let composite_sz = be_u32(24) as usize;
    let bbox_sz = be_u32(28) as usize;
    let inst_sz = be_u32(32) as usize;

    let mut off = 36usize;
    let take = |o: &mut usize, len: usize| -> Option<&[u8]> {
        let end = o.checked_add(len)?;
        let s = data.get(*o..end)?;
        *o = end;
        Some(s)
    };
    let n_contour_stream = take(&mut off, n_contour_sz)?;
    let n_points_stream = take(&mut off, n_points_sz)?;
    let flag_stream = take(&mut off, flag_sz)?;
    let glyph_stream = take(&mut off, glyph_sz)?;
    let composite_stream = take(&mut off, composite_sz)?;
    let bbox_stream = take(&mut off, bbox_sz)?;
    let inst_stream = take(&mut off, inst_sz)?;

    let bitmap_len = ((num_glyphs + 31) / 32) * 4;
    if bbox_stream.len() < bitmap_len {
        return None;
    }
    let bbox_bitmap = &bbox_stream[..bitmap_len];
    let mut bbox_pos = bitmap_len;

    let mut nc_pos = 0usize;
    let mut np_pos = 0usize;
    let mut fl_pos = 0usize;
    let mut gl_pos = 0usize;
    let mut co_pos = 0usize;
    let mut in_pos = 0usize;

    let mut glyf_out = Vec::with_capacity(data.len() * 2);
    let mut loca_offsets: Vec<u32> = Vec::with_capacity(num_glyphs + 1);

    for gid in 0..num_glyphs {
        loca_offsets.push(glyf_out.len() as u32);
        let nc = i16::from_be_bytes([
            *n_contour_stream.get(nc_pos)?,
            *n_contour_stream.get(nc_pos + 1)?,
        ]);
        nc_pos += 2;
        let has_bbox = (bbox_bitmap[gid >> 3] & (0x80 >> (gid & 7))) != 0;
        let mut explicit_bbox = [0u8; 8];
        if has_bbox {
            explicit_bbox.copy_from_slice(bbox_stream.get(bbox_pos..bbox_pos + 8)?);
            bbox_pos += 8;
        }

        if nc == 0 {
            continue;
        } else if nc < 0 {
            // Composite glyph
            let glyf_start = glyf_out.len();
            glyf_out.extend_from_slice(&nc.to_be_bytes());
            glyf_out.extend_from_slice(&explicit_bbox);
            let mut have_inst = false;
            loop {
                let cflags = u16::from_be_bytes([
                    *composite_stream.get(co_pos)?,
                    *composite_stream.get(co_pos + 1)?,
                ]);
                let comp_start = co_pos;
                co_pos += 4; // flags + glyphIndex
                if (cflags & 0x0001) != 0 {
                    co_pos += 4;
                } else {
                    co_pos += 2;
                }
                if (cflags & 0x0008) != 0 {
                    co_pos += 2;
                } else if (cflags & 0x0040) != 0 {
                    co_pos += 4;
                } else if (cflags & 0x0080) != 0 {
                    co_pos += 8;
                }
                glyf_out.extend_from_slice(composite_stream.get(comp_start..co_pos)?);
                if (cflags & 0x0100) != 0 {
                    have_inst = true;
                }
                if (cflags & 0x0020) == 0 {
                    break;
                }
            }
            if have_inst {
                let inst_len = read_255u16(glyph_stream, &mut gl_pos)? as usize;
                glyf_out.extend_from_slice(&(inst_len as u16).to_be_bytes());
                let ib = inst_stream.get(in_pos..in_pos + inst_len)?;
                in_pos += inst_len;
                glyf_out.extend_from_slice(ib);
            }
            while (glyf_out.len() - glyf_start) % 4 != 0 {
                glyf_out.push(0);
            }
        } else {
            // Simple glyph
            let n_contours = nc as usize;
            let mut end_pts = Vec::with_capacity(n_contours);
            let mut total_pts = 0usize;
            for _ in 0..n_contours {
                let cnt = read_255u16(n_points_stream, &mut np_pos)? as usize;
                total_pts += cnt;
                end_pts.push((total_pts.saturating_sub(1)) as u16);
            }
            let mut xs = Vec::with_capacity(total_pts);
            let mut ys = Vec::with_capacity(total_pts);
            let mut tt_flags = Vec::with_capacity(total_pts);
            let mut cur_x: i32 = 0;
            let mut cur_y: i32 = 0;
            let mut min_x = i16::MAX;
            let mut min_y = i16::MAX;
            let mut max_x = i16::MIN;
            let mut max_y = i16::MIN;

            for _ in 0..total_pts {
                let raw_flag = *flag_stream.get(fl_pos)?;
                fl_pos += 1;
                let on_curve = (raw_flag & 0x80) == 0;
                let f = raw_flag & 0x7f;
                let (dx, dy): (i32, i32) = if f < 10 {
                    let b0 = *glyph_stream.get(gl_pos)? as i32;
                    gl_pos += 1;
                    let sign = if (f & 1) == 0 { -1 } else { 1 };
                    (0, sign * (((f >> 1) as i32) * 256 + b0))
                } else if f < 20 {
                    let b0 = *glyph_stream.get(gl_pos)? as i32;
                    gl_pos += 1;
                    let k = f - 10;
                    let sign = if (k & 1) == 0 { -1 } else { 1 };
                    (sign * (((k >> 1) as i32) * 256 + b0), 0)
                } else if f < 84 {
                    let b0 = (f - 20) as i32;
                    let b1 = *glyph_stream.get(gl_pos)? as i32;
                    gl_pos += 1;
                    let x_sign = if (b0 & 1) == 0 { -1 } else { 1 };
                    let y_sign = if (b0 & 2) == 0 { -1 } else { 1 };
                    let dx_val = 1 + ((b0 >> 2) & 3) * 16 + (b1 >> 4);
                    let dy_val = 1 + ((b0 >> 4) & 3) * 16 + (b1 & 0x0f);
                    (x_sign * dx_val, y_sign * dy_val)
                } else if f < 120 {
                    let b0 = (f - 84) as i32;
                    let b1 = *glyph_stream.get(gl_pos)? as i32;
                    let b2 = *glyph_stream.get(gl_pos + 1)? as i32;
                    gl_pos += 2;
                    let x_sign = if (b0 & 1) == 0 { -1 } else { 1 };
                    let y_sign = if (b0 & 2) == 0 { -1 } else { 1 };
                    let k = b0 >> 2;
                    let dx_val = 1 + (k / 3) * 256 + b1;
                    let dy_val = 1 + (k % 3) * 256 + b2;
                    (x_sign * dx_val, y_sign * dy_val)
                } else if f < 124 {
                    let b0 = (f - 120) as i32;
                    let b1 = *glyph_stream.get(gl_pos)? as i32;
                    let b2 = *glyph_stream.get(gl_pos + 1)? as i32;
                    let b3 = *glyph_stream.get(gl_pos + 2)? as i32;
                    gl_pos += 3;
                    let x_sign = if (b0 & 1) == 0 { -1 } else { 1 };
                    let y_sign = if (b0 & 2) == 0 { -1 } else { 1 };
                    let dx_val = (b1 << 4) | (b2 >> 4);
                    let dy_val = ((b2 & 0x0f) << 8) | b3;
                    (x_sign * dx_val, y_sign * dy_val)
                } else {
                    let b0 = (f - 124) as i32;
                    let b1 = *glyph_stream.get(gl_pos)? as i32;
                    let b2 = *glyph_stream.get(gl_pos + 1)? as i32;
                    let b3 = *glyph_stream.get(gl_pos + 2)? as i32;
                    let b4 = *glyph_stream.get(gl_pos + 3)? as i32;
                    gl_pos += 4;
                    let x_sign = if (b0 & 1) == 0 { -1 } else { 1 };
                    let y_sign = if (b0 & 2) == 0 { -1 } else { 1 };
                    let dx_val = (b1 << 8) | b2;
                    let dy_val = (b3 << 8) | b4;
                    (x_sign * dx_val, y_sign * dy_val)
                };
                cur_x += dx;
                cur_y += dy;
                if gid == 113 && xs.len() < 4 && std::env::var_os("AERO_DEBUG_WOFF2").is_some() {
                    eprintln!("gid=113 pt={} raw_flag={:#04x} f={} dx={} dy={} cur=({},{}) has_bbox={} exp={:?}", xs.len(), raw_flag, f, dx, dy, cur_x, cur_y, has_bbox, explicit_bbox);
                }
                let xi = cur_x as i16;
                let yi = cur_y as i16;
                min_x = min_x.min(xi);
                min_y = min_y.min(yi);
                max_x = max_x.max(xi);
                max_y = max_y.max(yi);
                xs.push(dx as i16);
                ys.push(dy as i16);
                tt_flags.push(if on_curve { 0x01u8 } else { 0x00u8 });
            }

            let inst_len = read_255u16(glyph_stream, &mut gl_pos)? as usize;
            let ib = inst_stream.get(in_pos..in_pos + inst_len)?;
            in_pos += inst_len;

            let glyf_start = glyf_out.len();
            glyf_out.extend_from_slice(&nc.to_be_bytes());
            if has_bbox {
                glyf_out.extend_from_slice(&explicit_bbox);
            } else if total_pts > 0 {
                glyf_out.extend_from_slice(&min_x.to_be_bytes());
                glyf_out.extend_from_slice(&min_y.to_be_bytes());
                glyf_out.extend_from_slice(&max_x.to_be_bytes());
                glyf_out.extend_from_slice(&max_y.to_be_bytes());
            } else {
                glyf_out.extend_from_slice(&[0u8; 8]);
            }
            for ep in end_pts {
                glyf_out.extend_from_slice(&ep.to_be_bytes());
            }
            glyf_out.extend_from_slice(&(inst_len as u16).to_be_bytes());
            glyf_out.extend_from_slice(ib);
            glyf_out.extend_from_slice(&tt_flags);
            for dx in xs {
                glyf_out.extend_from_slice(&dx.to_be_bytes());
            }
            for dy in ys {
                glyf_out.extend_from_slice(&dy.to_be_bytes());
            }
            while (glyf_out.len() - glyf_start) % 4 != 0 {
                glyf_out.push(0);
            }
        }
    }
    loca_offsets.push(glyf_out.len() as u32);

    let use_long = index_format != 0 || glyf_out.len() > 0x1_FFFE;
    let final_fmt = if use_long { 1u16 } else { 0u16 };
    let mut loca_out = Vec::with_capacity(loca_offsets.len() * if use_long { 4 } else { 2 });
    for off in loca_offsets {
        if use_long {
            loca_out.extend_from_slice(&off.to_be_bytes());
        } else {
            loca_out.extend_from_slice(&((off / 2) as u16).to_be_bytes());
        }
    }
    Some((glyf_out, loca_out, final_fmt))
}

/// CSS `@font-face` `font-display` strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontDisplay {
    #[default]
    Auto,
    Block,
    Swap,
    Fallback,
    Optional,
}

impl FontDisplay {
    pub fn from_css(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "block" => Self::Block,
            "swap" => Self::Swap,
            "fallback" => Self::Fallback,
            "optional" => Self::Optional,
            _ => Self::Auto,
        }
    }
}

/// Cross-OS system font discovery (Linux/macOS/Windows).
#[cfg(feature = "std")]
pub fn discover_system_fonts() -> Vec<std::path::PathBuf> {
    let mut dirs = vec![
        std::path::PathBuf::from("/usr/share/fonts"),
        std::path::PathBuf::from("/usr/local/share/fonts"),
        std::path::PathBuf::from("/System/Library/Fonts"),
        std::path::PathBuf::from("/Library/Fonts"),
        std::path::PathBuf::from("C:\\Windows\\Fonts"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(std::path::PathBuf::from(&home).join(".local/share/fonts"));
        dirs.push(std::path::PathBuf::from(home).join("Library/Fonts"));
    }
    let mut found = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>, depth: usize) {
        if depth > 3 || out.len() >= 256 || !dir.is_dir() {
            return;
        }
        if let Ok(rd) = std::fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    walk(&p, out, depth + 1);
                } else if matches!(
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .as_deref(),
                    Some("ttf" | "otf" | "ttc" | "woff" | "woff2")
                ) {
                    out.push(p);
                }
            }
        }
    }
    for d in &dirs {
        walk(d, &mut found, 0);
    }
    found
}

/// Registers a downloaded or embedded web font (`TTF`/`OTF`/`WOFF2`) for fallback glyph shaping.
pub fn register_web_font(family: &str, bytes: &[u8]) -> bool {
    #[cfg(feature = "std")]
    {
        ttf::register_web_font_bytes(family, bytes)
    }
    #[cfg(not(feature = "std"))]
    {
        let _ = (family, bytes);
        false
    }
}

/// Returns the count of dynamically registered web fonts.
pub fn web_font_count() -> usize {
    #[cfg(feature = "std")]
    {
        ttf::web_font_count()
    }
    #[cfg(not(feature = "std"))]
    {
        0
    }
}

#[cfg(all(test, feature = "std"))]
mod web_font_tests {
    use super::*;

    #[test]
    fn test_register_web_font_rejects_invalid_and_accepts_system_sfnt() {
        ttf::clear_web_fonts();
        assert!(!register_web_font("Broken", b"not-a-font"));

        let candidates = discover_system_fonts();
        if let Some(ttf_path) = candidates.into_iter().find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf"))
        }) {
            if let Ok(bytes) = std::fs::read(&ttf_path) {
                if bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]) || bytes.starts_with(b"OTTO") {
                    assert!(register_web_font("CustomTestSans", &bytes));
                    assert_eq!(web_font_count(), 1);
                    // Re-registering the same family replaces in place without duplicates.
                    assert!(register_web_font("customtestsans", &bytes));
                    assert_eq!(web_font_count(), 1);
                }
            }
        }
        ttf::clear_web_fonts();
    }

    #[test]
    fn test_woff2_alfa_slab_one_rust() {
        let Ok(bytes) = std::fs::read("/tmp/alfa.woff2") else {
            return;
        };
        let sfnt = decompress_woff2(&bytes).expect("decompress_woff2");
        let face = rustybuzz::Face::from_slice(&sfnt, 0).expect("rustybuzz");
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str("Rust");
        buf.guess_segment_properties();
        let gbuf = rustybuzz::shape(&face, &[], buf);
        for (info, pos) in gbuf.glyph_infos().iter().zip(gbuf.glyph_positions().iter()) {
            eprintln!("rb gid={} x_adv={} x_off={} y_off={}", info.glyph_id, pos.x_advance, pos.x_offset, pos.y_offset);
        }
        use ab_glyph::{Font, FontArc};
        let arc = FontArc::try_from_vec(sfnt).expect("FontArc");
        for ch in ['R', 'u', 's', 't'] {
            let gid = arc.glyph_id(ch);
            let sg = gid.with_scale(96.0);
            let mut npts = 0;
            let bounds = arc.outline_glyph(sg).map(|o| {
                let b = o.px_bounds();
                let mut first = None;
                o.draw(|x, y, _| {
                    if first.is_none() { first = Some((x, y)); }
                    npts += 1;
                });
                (b, first, npts)
            });
            eprintln!("ab '{ch}' gid={gid:?} bounds={bounds:?}");
        }
    }
}
