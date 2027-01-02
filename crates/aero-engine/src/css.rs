//! # Aero CSS3 Parser & Cascade Engine
//!
//! Pure-Rust, `no_std + alloc` CSS3 tokenizer, parser, complex selector matcher
//! (combinators, attribute selectors, pseudo-classes), `@media` query evaluator,
//! CSS custom properties (`--var` / `var()`), `calc()`/`min()`/`max()`/`clamp()`,
//! `!important`, and shorthand property expansion.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, boxed::Box, format, string::String, vec, vec::Vec};

use crate::dom::{DomTreeView, ElementData};

/// 32-bit ARGB / XRGB color representation with alpha channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { a, r, g, b }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { a: 255, r, g, b }
    }

    pub const fn to_xrgb(&self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub const fn to_argb(&self) -> u32 {
        ((self.a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const BRAVE_ORANGE: Color = Color::rgb(255, 85, 0);
    pub const BRAVE_LION_PURPLE: Color = Color::rgb(76, 29, 149);
    pub const CHROME_BLUE: Color = Color::rgb(26, 115, 232);
    pub const FIREFOX_ACCENT: Color = Color::rgb(255, 74, 96);
    pub const DARK_BG: Color = Color::rgb(15, 23, 42);
    pub const CARD_BG: Color = Color::rgb(30, 41, 59);
    pub const BORDER_COLOR: Color = Color::rgb(51, 65, 85);
    pub const TEXT_MAIN: Color = Color::rgb(241, 245, 249);
    pub const TEXT_MUTED: Color = Color::rgb(148, 163, 184);

    /// Parses a CSS color string (`#hex`, `rgb()`, `rgba()`, `hsl()`, `hsla()`, or named colors).
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_lowercase();
        if let Some(hex) = s.strip_prefix('#') {
            match hex.len() {
                3 => {
                    let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
                    let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
                    let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
                    Some(Color::rgb(r, g, b))
                }
                4 => {
                    let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
                    let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
                    let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
                    let a = u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?;
                    Some(Color::rgba(r, g, b, a))
                }
                6 => {
                    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                    Some(Color::rgb(r, g, b))
                }
                8 => {
                    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                    let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                    Some(Color::rgba(r, g, b, a))
                }
                _ => None,
            }
        } else if (s.starts_with("rgb(") || s.starts_with("rgba(")) && s.ends_with(')') {
            let start = if s.starts_with("rgba(") { 5 } else { 4 };
            let inner = &s[start..s.len() - 1];
            // Support both `rgb(r, g, b)` and CSS4 `rgb(r g b / a)`
            let (rgb_part, slash_alpha) = if let Some(slash) = inner.find('/') {
                (&inner[..slash], Some(inner[slash + 1..].trim()))
            } else {
                (inner, None)
            };
            let parts: Vec<&str> = if rgb_part.contains(',') {
                rgb_part
                    .split(',')
                    .map(|p| p.trim())
                    .filter(|p| !p.is_empty())
                    .collect()
            } else {
                rgb_part.split_whitespace().collect()
            };
            if parts.len() >= 3 {
                let r = parse_rgb_channel(parts[0])?;
                let g = parse_rgb_channel(parts[1])?;
                let b = parse_rgb_channel(parts[2])?;
                let a = if let Some(sa) = slash_alpha {
                    parse_alpha_channel(sa)?
                } else if parts.len() >= 4 {
                    parse_alpha_channel(parts[3])?
                } else {
                    255
                };
                Some(Color::rgba(r, g, b, a))
            } else {
                None
            }
        } else if (s.starts_with("hsl(") || s.starts_with("hsla(")) && s.ends_with(')') {
            let start = if s.starts_with("hsla(") { 5 } else { 4 };
            let inner = &s[start..s.len() - 1];
            let (hsl_part, slash_alpha) = if let Some(slash) = inner.find('/') {
                (&inner[..slash], Some(inner[slash + 1..].trim()))
            } else {
                (inner, None)
            };
            let parts: Vec<&str> = if hsl_part.contains(',') {
                hsl_part
                    .split(',')
                    .map(|p| p.trim())
                    .filter(|p| !p.is_empty())
                    .collect()
            } else {
                hsl_part.split_whitespace().collect()
            };
            if parts.len() >= 3 {
                let h = parts[0].trim_end_matches("deg").parse::<f32>().ok()?;
                let sat = parts[1].trim_end_matches('%').parse::<f32>().ok()? / 100.0;
                let lig = parts[2].trim_end_matches('%').parse::<f32>().ok()? / 100.0;
                let a = if let Some(sa) = slash_alpha {
                    parse_alpha_channel(sa)?
                } else if parts.len() >= 4 {
                    parse_alpha_channel(parts[3])?
                } else {
                    255
                };
                let (r, g, b) = hsl_to_rgb(h, sat.clamp(0.0, 1.0), lig.clamp(0.0, 1.0));
                Some(Color::rgba(r, g, b, a))
            } else {
                None
            }
        } else {
            #[cfg(feature = "std")]
            if s.starts_with("light-dark(") && s.ends_with(')') {
                let inner = &s[11..s.len() - 1];
                let mut depth = 0usize;
                let mut comma_pos = None;
                for (i, ch) in inner.char_indices() {
                    match ch {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        ',' if depth == 0 => {
                            comma_pos = Some(i);
                            break;
                        }
                        _ => {}
                    }
                }
                if let Some(cp) = comma_pos {
                    // Default color-scheme is light, so resolve to the first argument.
                    if let Some(light_col) = Color::parse(inner[..cp].trim()) {
                        return Some(light_col);
                    }
                }
            }
            #[cfg(feature = "std")]
            if s.starts_with("color-mix(") && s.ends_with(')') {
                if let Some(mixed) = parse_color_mix(&s[10..s.len() - 1]) {
                    return Some(mixed);
                }
            }
            #[cfg(feature = "std")]
            if (s.starts_with("oklch(") || s.starts_with("oklab(")) && s.ends_with(')') {
                let is_lch = s.starts_with("oklch(");
                let inner = &s[6..s.len() - 1];
                let (core, slash_alpha) = if let Some(sl) = inner.find('/') {
                    (&inner[..sl], Some(inner[sl + 1..].trim()))
                } else {
                    (inner, None)
                };
                let parts: Vec<&str> = core.split_whitespace().collect();
                if parts.len() >= 3 {
                    let l_raw = parts[0].trim();
                    let l = if let Some(p) = l_raw.strip_suffix('%') {
                        p.parse::<f32>().ok()? / 100.0
                    } else {
                        l_raw.parse::<f32>().ok()?
                    };
                    let c_or_a = parts[1].parse::<f32>().ok()?;
                    let h_or_b = parts[2].trim_end_matches("deg").parse::<f32>().ok()?;
                    let (a_ok, b_ok) = if is_lch {
                        let rad = h_or_b.to_radians();
                        (c_or_a * rad.cos(), c_or_a * rad.sin())
                    } else {
                        (c_or_a, h_or_b)
                    };
                    let l_ = l + 0.39633778 * a_ok + 0.21580376 * b_ok;
                    let m_ = l - 0.105561346 * a_ok - 0.06385417 * b_ok;
                    let s_ = l - 0.08948418 * a_ok - 1.2914855 * b_ok;
                    let l3 = l_ * l_ * l_;
                    let m3 = m_ * m_ * m_;
                    let s3 = s_ * s_ * s_;
                    let lin_to_srgb = |v: f32| -> u8 {
                        let c = v.clamp(0.0, 1.0);
                        let srgb = if c <= 0.0031308 {
                            12.92 * c
                        } else {
                            1.055 * c.powf(1.0 / 2.4) - 0.055
                        };
                        (srgb * 255.0).round().clamp(0.0, 255.0) as u8
                    };
                    let r = lin_to_srgb(4.0767417 * l3 - 3.3077116 * m3 + 0.23096994 * s3);
                    let g = lin_to_srgb(-1.268438 * l3 + 2.6097574 * m3 - 0.34131938 * s3);
                    let b = lin_to_srgb(-0.0041960863 * l3 - 0.7034186 * m3 + 1.7076147 * s3);
                    let a = if let Some(sa) = slash_alpha {
                        parse_alpha_channel(sa).unwrap_or(255)
                    } else {
                        255
                    };
                    return Some(Color::rgba(r, g, b, a));
                }
            }
            match s.as_str() {
                "white" => Some(Color::rgb(255, 255, 255)),
                "black" => Some(Color::rgb(0, 0, 0)),
                "red" => Some(Color::rgb(239, 68, 68)),
                "green" => Some(Color::rgb(34, 197, 94)),
                "blue" => Some(Color::rgb(59, 130, 246)),
                "yellow" => Some(Color::rgb(234, 179, 8)),
                "orange" => Some(Color::rgb(249, 115, 22)),
                "purple" => Some(Color::rgb(168, 85, 247)),
                "pink" => Some(Color::rgb(236, 72, 153)),
                "indigo" => Some(Color::rgb(99, 102, 241)),
                "teal" => Some(Color::rgb(20, 184, 166)),
                "lime" => Some(Color::rgb(132, 204, 22)),
                "amber" => Some(Color::rgb(245, 158, 11)),
                "emerald" => Some(Color::rgb(16, 185, 129)),
                "sky" => Some(Color::rgb(14, 165, 233)),
                "violet" => Some(Color::rgb(139, 92, 246)),
                "rose" => Some(Color::rgb(244, 63, 94)),
                "cyan" | "aqua" => Some(Color::rgb(6, 182, 212)),
                "magenta" | "fuchsia" => Some(Color::rgb(217, 70, 239)),
                "maroon" => Some(Color::rgb(128, 0, 0)),
                "olive" => Some(Color::rgb(128, 128, 0)),
                "navy" => Some(Color::rgb(0, 0, 128)),
                "silver" => Some(Color::rgb(192, 192, 192)),
                "gold" => Some(Color::rgb(255, 215, 0)),
                "coral" => Some(Color::rgb(255, 127, 80)),
                "crimson" => Some(Color::rgb(220, 20, 60)),
                "brown" => Some(Color::rgb(165, 42, 42)),
                "gray" | "grey" => Some(Color::rgb(100, 116, 139)),
                "lightgray" | "lightgrey" => Some(Color::rgb(203, 213, 225)),
                "darkgray" | "darkgrey" => Some(Color::rgb(30, 41, 59)),
                "dimgray" | "dimgrey" => Some(Color::rgb(105, 105, 105)),
                "slategray" | "slategrey" => Some(Color::rgb(112, 128, 144)),
                "transparent" => Some(Color::TRANSPARENT),
                _ => None,
            }
        }
    }
}

fn parse_rgb_channel(s: &str) -> Option<u8> {
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok()?;
        Some(((v.clamp(0.0, 100.0) / 100.0) * 255.0) as u8)
    } else if let Ok(v) = s.parse::<u8>() {
        Some(v)
    } else if let Ok(v) = s.parse::<f32>() {
        Some(v.clamp(0.0, 255.0) as u8)
    } else {
        None
    }
}

fn parse_alpha_channel(s: &str) -> Option<u8> {
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok()?;
        Some(((v.clamp(0.0, 100.0) / 100.0) * 255.0) as u8)
    } else if let Ok(alpha_float) = s.parse::<f32>() {
        if alpha_float <= 1.0 {
            Some((alpha_float.clamp(0.0, 1.0) * 255.0) as u8)
        } else {
            Some(alpha_float.clamp(0.0, 255.0) as u8)
        }
    } else {
        None
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r1 + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).clamp(0.0, 255.0) as u8,
    )
}

/// Measurement unit for CSS Lengths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit {
    Px,
    Pt,
    Em,
    Rem,
    Percent,
    Vw,
    Vh,
    Vmin,
    Vmax,
    Fr,
    Ch,
}

/// Evaluated CSS value representation.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Keyword(String),
    Length(f32, Unit),
    ColorValue(Color),
    Number(f32),
    Text(String),
}

impl Value {
    /// Resolves non-viewport-relative length to pixels using 16px default font context.
    /// Viewport-relative units (`vw`, `vh`, `vmin`, `vmax`) and `%` require [`Self::to_px_with_context`].
    pub fn to_px(&self) -> f32 {
        self.to_px_with_context(16.0, 0.0, 0.0, 0.0)
    }

    /// Resolves length to pixels with explicit em/viewport/percent-basis context.
    pub fn to_px_with_context(
        &self,
        em_px: f32,
        vw_px: f32,
        vh_px: f32,
        percent_basis: f32,
    ) -> f32 {
        match self {
            Value::Length(val, Unit::Px) => *val,
            Value::Length(val, Unit::Pt) => *val * 1.3333334,
            Value::Length(val, Unit::Em) => *val * em_px,
            Value::Length(val, Unit::Rem) => *val * 16.0,
            Value::Length(val, Unit::Ch) => *val * (em_px * 0.55),
            Value::Length(val, Unit::Percent) => {
                if percent_basis > 0.0 {
                    percent_basis * (*val / 100.0)
                } else {
                    0.0
                }
            }
            Value::Length(val, Unit::Vw) => vw_px * (*val / 100.0),
            Value::Length(val, Unit::Vh) => vh_px * (*val / 100.0),
            Value::Length(val, Unit::Vmin) => vw_px.min(vh_px) * (*val / 100.0),
            Value::Length(val, Unit::Vmax) => vw_px.max(vh_px) * (*val / 100.0),
            Value::Length(val, Unit::Fr) => *val,
            Value::Number(val) => *val,
            Value::Keyword(kw) => {
                let kl = kw.trim().to_ascii_lowercase();
                if kl.starts_with("calc(")
                    || kl.starts_with("min(")
                    || kl.starts_with("max(")
                    || kl.starts_with("clamp(")
                {
                    eval_math_func_ctx(&kl, em_px, vw_px, vh_px, percent_basis).unwrap_or(0.0)
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    pub fn to_color(&self) -> Option<Color> {
        match self {
            Value::ColorValue(c) => Some(*c),
            Value::Keyword(k) => Color::parse(k),
            _ => None,
        }
    }
}

/// Selector specificity triple: `(a: IDs, b: Classes/Attributes/Pseudo-classes, c: Tag names)`.
pub type Specificity = (usize, usize, usize);

/// CSS Attribute selector (`[attr]`, `[attr=val]`, `[attr^=val]`, etc.).
#[derive(Debug, Clone, PartialEq)]
pub enum AttributeSelector {
    Presence(String),
    Equals(String, String),
    Includes(String, String),
    DashMatch(String, String),
    Prefix(String, String),
    Suffix(String, String),
    Substring(String, String),
}

impl AttributeSelector {
    pub fn matches_attr_val(&self, attr_val: Option<&str>) -> bool {
        match self {
            AttributeSelector::Presence(_) => attr_val.is_some(),
            AttributeSelector::Equals(_, v) => attr_val == Some(v.as_str()),
            AttributeSelector::Includes(_, v) => {
                attr_val.is_some_and(|val| val.split_whitespace().any(|w| w == v))
            }
            AttributeSelector::DashMatch(_, v) => attr_val.is_some_and(|val| {
                val == v || (val.starts_with(v.as_str()) && val[v.len()..].starts_with('-'))
            }),
            AttributeSelector::Prefix(_, v) => {
                !v.is_empty() && attr_val.is_some_and(|val| val.starts_with(v.as_str()))
            }
            AttributeSelector::Suffix(_, v) => {
                !v.is_empty() && attr_val.is_some_and(|val| val.ends_with(v.as_str()))
            }
            AttributeSelector::Substring(_, v) => {
                !v.is_empty() && attr_val.is_some_and(|val| val.contains(v.as_str()))
            }
        }
    }

    pub fn attr_name(&self) -> &str {
        match self {
            AttributeSelector::Presence(k)
            | AttributeSelector::Equals(k, _)
            | AttributeSelector::Includes(k, _)
            | AttributeSelector::DashMatch(k, _)
            | AttributeSelector::Prefix(k, _)
            | AttributeSelector::Suffix(k, _)
            | AttributeSelector::Substring(k, _) => k.as_str(),
        }
    }

    pub fn matches(&self, elem: &ElementData) -> bool {
        self.matches_attr_val(elem.get_attr(self.attr_name()))
    }

    pub fn matches_in_dom<D: DomTreeView>(&self, dom: &D, node_id: usize) -> bool {
        let key = match self {
            AttributeSelector::Presence(k)
            | AttributeSelector::Equals(k, _)
            | AttributeSelector::Includes(k, _)
            | AttributeSelector::DashMatch(k, _)
            | AttributeSelector::Prefix(k, _)
            | AttributeSelector::Suffix(k, _)
            | AttributeSelector::Substring(k, _) => k.as_str(),
        };
        self.matches_attr_val(dom.view_attr(node_id, key))
    }
}

/// CSS Pseudo-class selector.
#[derive(Debug, Clone, PartialEq)]
pub enum PseudoClass {
    Root,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    Empty,
    NthChild(i32, i32), // a*n + b (1-based)
    NthLastChild(i32, i32),
    NthOfType(i32, i32),
    NthLastOfType(i32, i32),
    Not(Box<SimpleSelector>),
    NotList(Vec<ComplexSelector>),
    Is(Vec<ComplexSelector>),
    Where(Vec<ComplexSelector>),
    Has(Vec<(Combinator, ComplexSelector)>),
    Hover,
    Focus,
    FocusWithin,
    PlaceholderShown,
    Active,
    Link,
    AnyLink,
    Visited,
    Disabled,
    Enabled,
    Checked,
    Unsupported,
}

/// Simple CSS selector representation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SimpleSelector {
    pub tag_name: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attributes: Vec<AttributeSelector>,
    pub pseudo_classes: Vec<PseudoClass>,
    pub pseudo_element: Option<String>,
}

impl SimpleSelector {
    pub fn specificity(&self) -> Specificity {
        let mut a = if self.id.is_some() { 1 } else { 0 };
        let mut b = self.classes.len() + self.attributes.len();
        let mut c = if self.tag_name.is_some() && self.tag_name.as_deref() != Some("*") {
            1
        } else {
            0
        };
        for pc in &self.pseudo_classes {
            match pc {
                PseudoClass::Not(inner) => {
                    let (ia, ib, ic) = inner.specificity();
                    a += ia;
                    b += ib;
                    c += ic;
                }
                PseudoClass::NotList(list) | PseudoClass::Is(list) => {
                    if let Some((ia, ib, ic)) = list.iter().map(|cs| cs.specificity()).max() {
                        a += ia;
                        b += ib;
                        c += ic;
                    }
                }
                PseudoClass::Has(list) => {
                    if let Some((ia, ib, ic)) = list.iter().map(|(_, cs)| cs.specificity()).max() {
                        a += ia;
                        b += ib;
                        c += ic;
                    }
                }
                PseudoClass::Where(_) => {
                    // :where() always has 0 specificity
                }
                _ => b += 1,
            }
        }
        if self.pseudo_element.is_some() {
            c += 1;
        }
        (a, b, c)
    }

    pub fn matches(&self, elem: &ElementData) -> bool {
        if self.pseudo_element.is_some() {
            return false;
        }
        if let Some(ref tag) = self.tag_name {
            if tag != "*" && elem.tag_name != *tag {
                return false;
            }
        }
        if let Some(ref id) = self.id {
            if elem.id() != Some(id.as_str()) {
                return false;
            }
        }
        for class in &self.classes {
            if !elem.has_class(class) {
                return false;
            }
        }
        for attr in &self.attributes {
            if !attr.matches(elem) {
                return false;
            }
        }
        true
    }

    pub fn matches_in_dom<D: DomTreeView>(&self, dom: &D, node_id: usize) -> bool {
        if self.pseudo_element.is_some() {
            return false;
        }
        let Some(tag_name) = dom.view_tag_name(node_id) else {
            return false;
        };
        if let Some(ref tag) = self.tag_name {
            if tag != "*" && tag_name != tag.as_str() {
                return false;
            }
        }
        if let Some(ref id) = self.id {
            if dom.view_attr(node_id, "id") != Some(id.as_str()) {
                return false;
            }
        }
        if !self.classes.is_empty() {
            let cls_attr = dom.view_attr(node_id, "class").unwrap_or("");
            for class in &self.classes {
                if !cls_attr.split_whitespace().any(|c| c == class.as_str()) {
                    return false;
                }
            }
        }
        for attr in &self.attributes {
            if !attr.matches_in_dom(dom, node_id) {
                return false;
            }
        }
        if self.pseudo_classes.is_empty() {
            return true;
        }

        let parent_id = dom.view_parent_id(node_id);
        let is_root_elem = parent_id.is_none_or(|pid| !dom.view_is_element(pid));

        let mut pos_1_based = 1usize;
        let mut total_elem_siblings = 1usize;
        let mut type_pos_1_based = 1usize;
        let mut total_type_siblings = 1usize;
        if let Some(pid) = parent_id {
            let mut count_e = 0usize;
            let mut count_t = 0usize;
            let n_kids = dom.view_children_count(pid);
            for i in 0..n_kids {
                if let Some(sid) = dom.view_child_at(pid, i) {
                    if let Some(sib_tag) = dom.view_tag_name(sid) {
                        count_e += 1;
                        if sib_tag == tag_name {
                            count_t += 1;
                        }
                        if sid == node_id {
                            pos_1_based = count_e;
                            type_pos_1_based = count_t.max(1);
                        }
                    }
                }
            }
            total_elem_siblings = count_e.max(1);
            total_type_siblings = count_t.max(1);
        }

        let eval_nth = |a: i32, b: i32, n_val: i32| -> bool {
            if a == 0 {
                n_val == b
            } else {
                let diff = n_val - b;
                diff % a == 0 && diff / a >= 0
            }
        };

        for pc in &self.pseudo_classes {
            let ok = match pc {
                PseudoClass::Root => tag_name == "html" || is_root_elem,
                PseudoClass::FirstChild => pos_1_based == 1,
                PseudoClass::LastChild => pos_1_based == total_elem_siblings,
                PseudoClass::OnlyChild => total_elem_siblings == 1,
                PseudoClass::FirstOfType => type_pos_1_based == 1,
                PseudoClass::LastOfType => type_pos_1_based == total_type_siblings,
                PseudoClass::OnlyOfType => total_type_siblings == 1,
                PseudoClass::Empty => dom.view_children_count(node_id) == 0,
                PseudoClass::NthChild(a, b) => eval_nth(*a, *b, pos_1_based as i32),
                PseudoClass::NthLastChild(a, b) => {
                    eval_nth(*a, *b, (total_elem_siblings + 1 - pos_1_based) as i32)
                }
                PseudoClass::NthOfType(a, b) => eval_nth(*a, *b, type_pos_1_based as i32),
                PseudoClass::NthLastOfType(a, b) => {
                    eval_nth(*a, *b, (total_type_siblings + 1 - type_pos_1_based) as i32)
                }
                PseudoClass::Not(inner) => !inner.matches_in_dom(dom, node_id),
                PseudoClass::NotList(list) => {
                    !list.iter().any(|cs| cs.matches_in_dom(dom, node_id))
                }
                PseudoClass::Is(list) | PseudoClass::Where(list) => {
                    list.iter().any(|cs| cs.matches_in_dom(dom, node_id))
                }
                PseudoClass::Has(list) => matches_has_list(dom, node_id, list),
                PseudoClass::Link | PseudoClass::AnyLink => {
                    (tag_name == "a" || tag_name == "area")
                        && dom.view_attr(node_id, "href").is_some()
                }
                PseudoClass::Disabled => dom.view_attr(node_id, "disabled").is_some(),
                PseudoClass::Enabled => dom.view_attr(node_id, "disabled").is_none(),
                PseudoClass::Checked => dom.view_attr(node_id, "checked").is_some(),
                PseudoClass::PlaceholderShown => {
                    dom.view_attr(node_id, "placeholder").is_some()
                        && dom.view_attr(node_id, "value").is_none_or(|v| v.is_empty())
                }
                PseudoClass::Focus => dom.view_is_focused(node_id) || dom.view_is_focus_visible(node_id),
                PseudoClass::FocusWithin => dom.view_is_focus_within(node_id),
                PseudoClass::Hover => dom.view_is_hovered(node_id),
                PseudoClass::Active => dom.view_is_active(node_id),
                PseudoClass::Visited | PseudoClass::Unsupported => false,
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

/// Combinator between compound selectors in a complex selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combinator {
    Descendant,      // ' '
    Child,           // '>'
    AdjacentSibling, // '+'
    GeneralSibling,  // '~'
}

/// A chain of `SimpleSelector`s linked by `Combinator`s (stored left-to-right).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ComplexSelector {
    pub parts: Vec<(SimpleSelector, Option<Combinator>)>,
}

impl ComplexSelector {
    pub fn from_simple(s: SimpleSelector) -> Self {
        ComplexSelector {
            parts: vec![(s, None)],
        }
    }

    pub fn specificity(&self) -> Specificity {
        let mut total = (0usize, 0usize, 0usize);
        for (sel, _) in &self.parts {
            let (a, b, c) = sel.specificity();
            total.0 += a;
            total.1 += b;
            total.2 += c;
        }
        total
    }

    /// Matches a complex selector right-to-left against a DOM node in any [`DomTreeView`].
    pub fn matches_in_dom<D: DomTreeView>(&self, dom: &D, node_id: usize) -> bool {
        if self.parts.is_empty() {
            return false;
        }
        let last_idx = self.parts.len() - 1;
        if !self.parts[last_idx].0.matches_in_dom(dom, node_id) {
            return false;
        }
        self.match_remaining(last_idx, dom, node_id)
    }

    fn match_remaining<D: DomTreeView>(&self, part_idx: usize, dom: &D, node_id: usize) -> bool {
        if part_idx == 0 {
            return true;
        }
        let prev_idx = part_idx - 1;
        let Some(comb) = self.parts[prev_idx].1 else {
            return false;
        };
        let target_sel = &self.parts[prev_idx].0;

        match comb {
            Combinator::Child => {
                if let Some(pid) = dom.view_parent_id(node_id) {
                    if dom.view_is_element(pid)
                        && target_sel.matches_in_dom(dom, pid)
                        && self.match_remaining(prev_idx, dom, pid)
                    {
                        return true;
                    }
                }
                false
            }
            Combinator::Descendant => {
                let mut cur = dom.view_parent_id(node_id);
                while let Some(anc_id) = cur {
                    if dom.view_is_element(anc_id)
                        && target_sel.matches_in_dom(dom, anc_id)
                        && self.match_remaining(prev_idx, dom, anc_id)
                    {
                        return true;
                    }
                    cur = dom.view_parent_id(anc_id);
                }
                false
            }
            Combinator::AdjacentSibling => {
                if let Some(pid) = dom.view_parent_id(node_id) {
                    let n = dom.view_children_count(pid);
                    if let Some(pos) = (0..n).find(|&i| dom.view_child_at(pid, i) == Some(node_id))
                    {
                        for i in (0..pos).rev() {
                            if let Some(sib_id) = dom.view_child_at(pid, i) {
                                if dom.view_is_element(sib_id) {
                                    return target_sel.matches_in_dom(dom, sib_id)
                                        && self.match_remaining(prev_idx, dom, sib_id);
                                }
                            }
                        }
                    }
                }
                false
            }
            Combinator::GeneralSibling => {
                if let Some(pid) = dom.view_parent_id(node_id) {
                    let n = dom.view_children_count(pid);
                    if let Some(pos) = (0..n).find(|&i| dom.view_child_at(pid, i) == Some(node_id))
                    {
                        for i in (0..pos).rev() {
                            if let Some(sib_id) = dom.view_child_at(pid, i) {
                                if dom.view_is_element(sib_id)
                                    && target_sel.matches_in_dom(dom, sib_id)
                                    && self.match_remaining(prev_idx, dom, sib_id)
                                {
                                    return true;
                                }
                            }
                        }
                    }
                }
                false
            }
        }
    }
}

/// A CSS declaration `property: value [!important];`.
#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub value: Value,
    pub important: bool,
}

/// A CSS rule combining selectors and a declaration block.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub selectors: Vec<SimpleSelector>,
    pub complex_selectors: Vec<ComplexSelector>,
    pub declarations: Vec<Declaration>,
    pub layer: Option<String>,
    pub scope: Option<(Vec<ComplexSelector>, Option<Vec<ComplexSelector>>)>,
    pub container_query: Option<(Option<String>, String)>,
    pub is_ua: bool,
}

/// Parsed `@font-face` rule descriptor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FontFaceRule {
    pub font_family: String,
    pub src: String,
    pub font_weight: Option<String>,
    pub font_style: Option<String>,
    pub unicode_range: Option<String>,
}

/// A single keyframe stop (`from`, `to`, `50%`).
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeStep {
    pub offset: f32,
    pub declarations: Vec<Declaration>,
}

/// Parsed `@keyframes` rule.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframesRule {
    pub name: String,
    pub steps: Vec<KeyframeStep>,
}

/// A parsed stylesheet holding multiple styling rules.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleSheet {
    pub rules: Vec<Rule>,
    pub layer_order: Vec<String>,
    pub font_faces: Vec<FontFaceRule>,
    pub keyframes: Vec<KeyframesRule>,
}

impl StyleSheet {
    pub fn new() -> Self {
        StyleSheet {
            rules: Vec::new(),
            layer_order: Vec::new(),
            font_faces: Vec::new(),
            keyframes: Vec::new(),
        }
    }

    pub fn add_rule(&mut self, rule: Rule) {
        self.rules.push(rule);
    }

    pub fn register_layer(&mut self, name: &str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() && !self.layer_order.iter().any(|l| l == trimmed) {
            self.layer_order.push(trimmed.to_owned());
        }
    }

    pub fn extend(&mut self, other: StyleSheet) {
        for layer in other.layer_order {
            self.register_layer(&layer);
        }
        self.rules.extend(other.rules);
        self.font_faces.extend(other.font_faces);
        self.keyframes.extend(other.keyframes);
    }
}

/// Fast parser for CSS3 stylesheets and inline `style="..."` attributes.
pub struct CssParser {
    chars: Vec<char>,
    pos: usize,
    viewport_w: f32,
    viewport_h: f32,
}

impl CssParser {
    pub fn new(css: &str) -> Self {
        CssParser {
            chars: css.chars().collect(),
            pos: 0,
            viewport_w: 0.0,
            viewport_h: 0.0,
        }
    }

    pub fn parse(css: &str) -> StyleSheet {
        Self::parse_with_viewport(css, 0.0, 0.0)
    }

    pub fn parse_with_viewport(css: &str, viewport_w: f32, viewport_h: f32) -> StyleSheet {
        let mut parser = CssParser {
            chars: css.chars().collect(),
            pos: 0,
            viewport_w,
            viewport_h,
        };
        parser.parse_stylesheet()
    }

    /// Parses a comma-separated CSS selector list (e.g. for `querySelectorAll`).
    pub fn parse_selector_list(selector: &str) -> Vec<ComplexSelector> {
        let mut parser = CssParser::new(selector);
        parser.parse_complex_selectors()
    }

    /// Parses an inline style string (e.g. `color: red; padding: 10px;`) into declarations.
    pub fn parse_inline_declarations(style_attr: &str) -> Vec<Declaration> {
        let mut parser = CssParser::new(style_attr);
        parser.parse_declarations()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn consume_whitespace(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.next();
            } else if c == '/' && self.chars.get(self.pos + 1) == Some(&'*') {
                self.pos += 2;
                while self.pos < self.chars.len() {
                    if self.chars[self.pos] == '*' && self.chars.get(self.pos + 1) == Some(&'/') {
                        self.pos += 2;
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn parse_stylesheet(&mut self) -> StyleSheet {
        let mut sheet = StyleSheet::new();
        while self.pos < self.chars.len() && sheet.rules.len() < 500_000 {
            self.consume_whitespace();
            if self.pos >= self.chars.len() {
                break;
            }
            if self.peek() == Some('@') {
                self.parse_at_rule(&mut sheet);
                continue;
            }
            if !self.parse_rule_into(&mut sheet, &[]) {
                // Recover from unexpected token
                self.next();
            }
        }
        sheet
    }

    fn parse_at_rule(&mut self, sheet: &mut StyleSheet) {
        self.next(); // '@'
        let name = self.parse_identifier().to_lowercase();
        let mut prelude = String::new();
        while let Some(c) = self.peek() {
            if c == '{' || c == ';' {
                break;
            }
            prelude.push(c);
            self.next();
        }
        if self.peek() == Some(';') {
            self.next();
            if name == "layer" {
                for layer_name in prelude.split(',') {
                    sheet.register_layer(layer_name);
                }
            }
            return;
        }
        if self.peek() == Some('{') {
            self.next();
            let block = self.consume_balanced_braces();
            match name.as_str() {
                "media" => {
                    if self.eval_media_query(&prelude) {
                        let inner =
                            Self::parse_with_viewport(&block, self.viewport_w, self.viewport_h);
                        sheet.extend(inner);
                    }
                }
                "supports" => {
                    if eval_supports_condition(&prelude) {
                        let inner =
                            Self::parse_with_viewport(&block, self.viewport_w, self.viewport_h);
                        sheet.extend(inner);
                    }
                }
                "container" => {
                    let (cname, query) = if let Some(paren_idx) = prelude.find('(') {
                        let before = prelude[..paren_idx].trim();
                        let name_opt = if before.is_empty() {
                            None
                        } else {
                            Some(before.to_owned())
                        };
                        (name_opt, prelude[paren_idx..].trim().to_owned())
                    } else {
                        (None, prelude.trim().to_owned())
                    };
                    let mut inner =
                        Self::parse_with_viewport(&block, self.viewport_w, self.viewport_h);
                    for r in &mut inner.rules {
                        if r.container_query.is_none() {
                            r.container_query = Some((cname.clone(), query.clone()));
                        }
                    }
                    sheet.extend(inner);
                }
                "layer" => {
                    let layer_name = prelude.trim();
                    if !layer_name.is_empty() {
                        sheet.register_layer(layer_name);
                    }
                    let mut inner =
                        Self::parse_with_viewport(&block, self.viewport_w, self.viewport_h);
                    if !layer_name.is_empty() {
                        for r in &mut inner.rules {
                            if r.layer.is_none() {
                                r.layer = Some(layer_name.to_owned());
                            }
                        }
                    }
                    sheet.extend(inner);
                }
                "scope" => {
                    // `@scope (<root>) [to (<limit>)] { ... }`
                    let trimmed = prelude.trim();
                    let (root_part, limit_part) = if let Some(to_idx) = trimmed.find(" to ") {
                        (&trimmed[..to_idx], Some(&trimmed[to_idx + 4..]))
                    } else {
                        (trimmed, None)
                    };
                    fn strip_parens(s: &str) -> &str {
                        let t = s.trim();
                        if t.starts_with('(') && t.ends_with(')') && t.len() >= 2 {
                            t[1..t.len() - 1].trim()
                        } else {
                            t
                        }
                    }
                    let root_sels = Self::parse_selector_list(strip_parens(root_part));
                    let limit_sels = limit_part.map(|lp| Self::parse_selector_list(strip_parens(lp)));
                    let mut inner =
                        Self::parse_with_viewport(&block, self.viewport_w, self.viewport_h);
                    if !root_sels.is_empty() {
                        for r in &mut inner.rules {
                            if r.scope.is_none() {
                                r.scope = Some((root_sels.clone(), limit_sels.clone()));
                            }
                        }
                    }
                    sheet.extend(inner);
                }
                "font-face" => {
                    let mut p =
                        CssParser::new_with_viewport(&block, self.viewport_w, self.viewport_h);
                    let decls = p.parse_declarations();
                    let mut ff = FontFaceRule::default();
                    for d in decls {
                        let val_str = match &d.value {
                            Value::Keyword(s) | Value::Text(s) => s.clone(),
                            Value::Number(n) => format!("{n}"),
                            _ => String::new(),
                        };
                        match d.name.as_str() {
                            "font-family" => {
                                ff.font_family = val_str.trim_matches(['"', '\'', ' ']).to_owned();
                            }
                            "src" => ff.src = val_str,
                            "font-weight" => ff.font_weight = Some(val_str),
                            "font-style" => ff.font_style = Some(val_str),
                            "unicode-range" => ff.unicode_range = Some(val_str),
                            _ => {}
                        }
                    }
                    if !ff.font_family.is_empty() {
                        sheet.font_faces.push(ff);
                    }
                }
                "keyframes" | "-webkit-keyframes" => {
                    let kf_name = prelude.trim().to_owned();
                    let steps = parse_keyframes_block(&block, self.viewport_w, self.viewport_h);
                    if !kf_name.is_empty() {
                        sheet.keyframes.push(KeyframesRule {
                            name: kf_name,
                            steps,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn consume_balanced_braces(&mut self) -> String {
        let mut depth = 1usize;
        let mut out = String::new();
        while let Some(c) = self.next() {
            if c == '{' {
                depth += 1;
                out.push(c);
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                out.push(c);
            } else {
                out.push(c);
            }
        }
        out
    }

    pub fn eval_media_query_standalone(query: &str, viewport_w: f32, viewport_h: f32) -> bool {
        let parser = CssParser {
            chars: Vec::new(),
            pos: 0,
            viewport_w,
            viewport_h,
        };
        parser.eval_media_query(query)
    }

    fn eval_media_query(&self, query: &str) -> bool {
        // Comma-separated media query list succeeds if ANY branch matches
        for branch in query.split(',') {
            if self.eval_media_branch(branch.trim()) {
                return true;
            }
        }
        false
    }

    fn eval_media_branch(&self, query: &str) -> bool {
        let mut q_raw = query.trim().to_lowercase();
        if let Some(rest) = q_raw.strip_prefix("only ") {
            q_raw = rest.trim().to_owned();
        }
        let (negated, q) = if let Some(rest) = q_raw.strip_prefix("not ") {
            (true, rest.trim().to_owned())
        } else if q_raw.starts_with("not(") {
            (true, q_raw[3..].trim().to_owned())
        } else {
            (false, q_raw)
        };
        let matched = self.eval_media_conditions(&q);
        if negated {
            !matched
        } else {
            matched
        }
    }

    fn eval_media_conditions(&self, q: &str) -> bool {
        if q.contains("print") && !q.contains("screen") && !q.contains("all") {
            return false;
        }
        if q.contains("prefers-color-scheme") {
            let wants_dark =
                q.contains("prefers-color-scheme: dark") || q.contains("prefers-color-scheme:dark");
            if wants_dark && !q.contains("light") {
                return false;
            }
        }
        if q.contains("prefers-reduced-motion: reduce")
            || q.contains("prefers-reduced-motion:reduce")
        {
            return false;
        }
        if q.contains("prefers-contrast: more")
            || q.contains("prefers-contrast:more")
            || q.contains("prefers-contrast: high")
            || q.contains("prefers-contrast:high")
            || q.contains("prefers-contrast: custom")
            || q.contains("prefers-contrast:custom")
        {
            return false;
        }
        if q.contains("prefers-reduced-transparency: reduce")
            || q.contains("prefers-reduced-transparency:reduce")
        {
            return false;
        }
        if q.contains("forced-colors: active") || q.contains("forced-colors:active") {
            return false;
        }
        let compact = q.replace(' ', "");
        if compact.contains("hover:none") || compact.contains("any-hover:none") {
            return false;
        }
        if compact.contains("pointer:coarse")
            || compact.contains("pointer:none")
            || compact.contains("any-pointer:coarse")
            || compact.contains("any-pointer:none")
        {
            return false;
        }
        // Check all min-width / max-width / min-height / max-height constraints in this branch
        let mut scan = q;
        while let Some(idx) = scan.find("min-width") {
            let after = scan[idx + 9..].trim_start();
            if let Some(rest) = after.strip_prefix(':') {
                if let Some(px) = extract_first_px(rest) {
                    if self.viewport_w < px {
                        return false;
                    }
                }
            }
            scan = &scan[idx + 9..];
        }
        let mut scan = q;
        while let Some(idx) = scan.find("max-width") {
            let after = scan[idx + 9..].trim_start();
            if let Some(rest) = after.strip_prefix(':') {
                if let Some(px) = extract_first_px(rest) {
                    if self.viewport_w > px {
                        return false;
                    }
                }
            }
            scan = &scan[idx + 9..];
        }
        let mut scan = q;
        while let Some(idx) = scan.find("min-height") {
            let after = scan[idx + 10..].trim_start();
            if let Some(rest) = after.strip_prefix(':') {
                if let Some(px) = extract_first_px(rest) {
                    if self.viewport_h < px {
                        return false;
                    }
                }
            }
            scan = &scan[idx + 10..];
        }
        let mut scan = q;
        while let Some(idx) = scan.find("max-height") {
            let after = scan[idx + 10..].trim_start();
            if let Some(rest) = after.strip_prefix(':') {
                if let Some(px) = extract_first_px(rest) {
                    if self.viewport_h > px {
                        return false;
                    }
                }
            }
            scan = &scan[idx + 10..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("width<=") {
            if let Some(px) = extract_first_px(&s[idx + 7..]) {
                if self.viewport_w > px {
                    return false;
                }
            }
            s = &s[idx + 7..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("width>=") {
            if let Some(px) = extract_first_px(&s[idx + 7..]) {
                if self.viewport_w < px {
                    return false;
                }
            }
            s = &s[idx + 7..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("(width<") {
            if !s[idx..].starts_with("(width<=") {
                if let Some(px) = extract_first_px(&s[idx + 7..]) {
                    if self.viewport_w >= px {
                        return false;
                    }
                }
            }
            s = &s[idx + 7..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("(width>") {
            if !s[idx..].starts_with("(width>=") {
                if let Some(px) = extract_first_px(&s[idx + 7..]) {
                    if self.viewport_w <= px {
                        return false;
                    }
                }
            }
            s = &s[idx + 7..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("height<=") {
            if let Some(px) = extract_first_px(&s[idx + 8..]) {
                if self.viewport_h > px {
                    return false;
                }
            }
            s = &s[idx + 8..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("height>=") {
            if let Some(px) = extract_first_px(&s[idx + 8..]) {
                if self.viewport_h < px {
                    return false;
                }
            }
            s = &s[idx + 8..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("(height<") {
            if !s[idx..].starts_with("(height<=") {
                if let Some(px) = extract_first_px(&s[idx + 8..]) {
                    if self.viewport_h >= px {
                        return false;
                    }
                }
            }
            s = &s[idx + 8..];
        }
        let mut s = compact.as_str();
        while let Some(idx) = s.find("(height>") {
            if !s[idx..].starts_with("(height>=") {
                if let Some(px) = extract_first_px(&s[idx + 8..]) {
                    if self.viewport_h <= px {
                        return false;
                    }
                }
            }
            s = &s[idx + 8..];
        }
        true
    }

    fn parse_rule_into(
        &mut self,
        sheet: &mut StyleSheet,
        parent_selectors: &[ComplexSelector],
    ) -> bool {
        let mut complex_selectors = self.parse_complex_selectors();
        if complex_selectors.is_empty() {
            return false;
        }
        if !parent_selectors.is_empty() {
            let mut combined = Vec::new();
            for p in parent_selectors {
                for c in &complex_selectors {
                    let mut parts = p.parts.clone();
                    if let Some(last) = parts.last_mut() {
                        last.1 = Some(Combinator::Descendant);
                    }
                    parts.extend(c.parts.clone());
                    combined.push(ComplexSelector { parts });
                }
            }
            complex_selectors = combined;
        }
        self.consume_whitespace();
        if self.peek() == Some('{') {
            self.next();
        } else {
            return false;
        }
        let body_str = self.consume_balanced_braces();
        let mut inner_parser = CssParser {
            chars: body_str.chars().collect(),
            pos: 0,
            viewport_w: self.viewport_w,
            viewport_h: self.viewport_h,
        };
        let mut declarations = Vec::new();
        while inner_parser.pos < inner_parser.chars.len() {
            inner_parser.consume_whitespace();
            if inner_parser.pos >= inner_parser.chars.len() {
                break;
            }
            if inner_parser.peek() == Some('@') {
                inner_parser.next();
                let at_name = inner_parser.parse_identifier().to_lowercase();
                let mut prelude = String::new();
                while let Some(c) = inner_parser.peek() {
                    if c == '{' || c == ';' {
                        break;
                    }
                    prelude.push(c);
                    inner_parser.next();
                }
                if inner_parser.peek() == Some(';') {
                    inner_parser.next();
                } else if inner_parser.peek() == Some('{') {
                    inner_parser.next();
                    let sub_block = inner_parser.consume_balanced_braces();
                    if (at_name == "media" && inner_parser.eval_media_query(&prelude))
                        || at_name == "supports"
                        || at_name == "layer"
                    {
                        let mut sub_p = CssParser::new_with_viewport(
                            &sub_block,
                            inner_parser.viewport_w,
                            inner_parser.viewport_h,
                        );
                        let sub_decls = sub_p.parse_declarations();
                        if !sub_decls.is_empty() {
                            let sels = complex_selectors
                                .iter()
                                .filter_map(|cs| cs.parts.last().map(|(s, _)| s.clone()))
                                .collect();
                            sheet.add_rule(Rule {
                                selectors: sels,
                                complex_selectors: complex_selectors.clone(),
                                declarations: sub_decls,
                                layer: None,
                                scope: None,
                                container_query: None,
                                is_ua: false,
                            });
                        }
                    }
                }
                continue;
            }

            // Detect nested rule block (`{` appears before `;` at paren_depth 0)
            let is_nested_rule = {
                let mut k = inner_parser.pos;
                let mut pdepth = 0usize;
                let mut found_brace = false;
                while k < inner_parser.chars.len() {
                    let c = inner_parser.chars[k];
                    if c == '(' {
                        pdepth += 1;
                    } else if c == ')' && pdepth > 0 {
                        pdepth -= 1;
                    } else if pdepth == 0 {
                        if c == '{' {
                            found_brace = true;
                            break;
                        }
                        if c == ';' {
                            break;
                        }
                    }
                    k += 1;
                }
                found_brace
            };

            if is_nested_rule {
                if !inner_parser.parse_rule_into(sheet, &complex_selectors) {
                    inner_parser.next();
                }
                continue;
            }

            let name = inner_parser.parse_identifier();
            if name.is_empty() {
                inner_parser.next();
                continue;
            }
            inner_parser.consume_whitespace();
            if inner_parser.peek() == Some(':') {
                inner_parser.next();
            }
            let (raw_val, important) = inner_parser.parse_raw_value_and_important();
            let val = Self::parse_value_from_str(&raw_val);
            let lower_name = if name.starts_with("--") {
                name
            } else {
                name.to_lowercase()
            };
            Self::expand_shorthands(&lower_name, &raw_val, important, &mut declarations);
            declarations.push(Declaration {
                name: lower_name,
                value: val,
                important,
            });
            inner_parser.consume_whitespace();
            if inner_parser.peek() == Some(';') {
                inner_parser.next();
            }
        }

        if !declarations.is_empty() {
            let selectors = complex_selectors
                .iter()
                .filter_map(|cs| cs.parts.last().map(|(s, _)| s.clone()))
                .collect();
            sheet.add_rule(Rule {
                selectors,
                complex_selectors,
                declarations,
                layer: None,
                scope: None,
                container_query: None,
                is_ua: false,
            });
        }
        true
    }

    fn new_with_viewport(css: &str, viewport_w: f32, viewport_h: f32) -> Self {
        CssParser {
            chars: css.chars().collect(),
            pos: 0,
            viewport_w,
            viewport_h,
        }
    }

    fn parse_complex_selectors(&mut self) -> Vec<ComplexSelector> {
        let mut list = Vec::new();
        loop {
            self.consume_whitespace();
            if let Some(cs) = self.parse_complex_selector() {
                list.push(cs);
            }
            self.consume_whitespace();
            if self.peek() == Some(',') {
                self.next();
            } else {
                break;
            }
        }
        list
    }

    fn parse_complex_selector(&mut self) -> Option<ComplexSelector> {
        let mut parts: Vec<(SimpleSelector, Option<Combinator>)> = Vec::new();
        loop {
            self.consume_whitespace();
            let simple = match self.parse_simple_selector() {
                Some(s) => s,
                None => break,
            };

            // Check for combinator without consuming '{' or ','
            let had_ws = self.peek().is_some_and(|c| c.is_whitespace());
            self.consume_whitespace();
            let comb = match self.peek() {
                Some('>') => {
                    self.next();
                    Some(Combinator::Child)
                }
                Some('+') => {
                    self.next();
                    Some(Combinator::AdjacentSibling)
                }
                Some('~') => {
                    self.next();
                    Some(Combinator::GeneralSibling)
                }
                Some('{') | Some(',') | None => {
                    parts.push((simple, None));
                    break;
                }
                Some(_) if had_ws => Some(Combinator::Descendant),
                _ => {
                    parts.push((simple, None));
                    break;
                }
            };
            parts.push((simple, comb));
        }

        if parts.is_empty() {
            None
        } else {
            Some(ComplexSelector { parts })
        }
    }

    fn parse_simple_selector(&mut self) -> Option<SimpleSelector> {
        let mut selector = SimpleSelector::default();
        let mut has_part = false;

        while self.pos < self.chars.len() {
            let start_pos = self.pos;
            match self.peek() {
                Some('#') => {
                    self.next();
                    let id = self.parse_identifier();
                    if !id.is_empty() {
                        selector.id = Some(id);
                        has_part = true;
                    }
                }
                Some('.') => {
                    self.next();
                    let cls = self.parse_identifier();
                    if !cls.is_empty() {
                        selector.classes.push(cls);
                        has_part = true;
                    }
                }
                Some('[') => {
                    if let Some(attr_sel) = self.parse_attribute_selector() {
                        selector.attributes.push(attr_sel);
                        has_part = true;
                    }
                }
                Some(':') => {
                    self.next();
                    if self.peek() == Some(':') {
                        self.next();
                        let pe = self.parse_identifier().to_lowercase();
                        if !pe.is_empty() {
                            selector.pseudo_element = Some(pe);
                            has_part = true;
                        }
                    } else {
                        // Single-colon legacy pseudo-elements (`:before`, `:after`, `:first-line`, `:first-letter`)
                        let save_pos = self.pos;
                        let pe_name = self.parse_identifier().to_lowercase();
                        if matches!(
                            pe_name.as_str(),
                            "before" | "after" | "first-line" | "first-letter"
                        ) {
                            selector.pseudo_element = Some(pe_name);
                            has_part = true;
                        } else {
                            self.pos = save_pos;
                            let pc = self.parse_pseudo_class()?;
                            selector.pseudo_classes.push(pc);
                            has_part = true;
                        }
                    }
                }
                Some('*') => {
                    self.next();
                    selector.tag_name = Some("*".to_owned());
                    has_part = true;
                }
                Some('&') => {
                    self.next();
                    has_part = true;
                }
                Some(c) if c.is_alphabetic() => {
                    selector.tag_name = Some(self.parse_identifier().to_lowercase());
                    has_part = true;
                }
                _ => break,
            }
            if self.pos == start_pos {
                self.next();
                break;
            }
        }

        if has_part {
            Some(selector)
        } else {
            None
        }
    }

    fn parse_attribute_selector(&mut self) -> Option<AttributeSelector> {
        self.next(); // '['
        self.consume_whitespace();
        let name = self.parse_identifier().to_lowercase();
        self.consume_whitespace();
        if self.peek() == Some(']') {
            self.next();
            return Some(AttributeSelector::Presence(name));
        }
        let mut op = String::new();
        while let Some(c) = self.peek() {
            if matches!(c, '=' | '~' | '|' | '^' | '$' | '*') {
                op.push(c);
                self.next();
                if c == '=' {
                    break;
                }
            } else {
                break;
            }
        }
        self.consume_whitespace();
        let val = self.parse_quoted_or_unquoted_until(']');
        self.consume_whitespace();
        if self.peek() == Some(']') {
            self.next();
        }
        match op.as_str() {
            "=" => Some(AttributeSelector::Equals(name, val)),
            "~=" => Some(AttributeSelector::Includes(name, val)),
            "|=" => Some(AttributeSelector::DashMatch(name, val)),
            "^=" => Some(AttributeSelector::Prefix(name, val)),
            "$=" => Some(AttributeSelector::Suffix(name, val)),
            "*=" => Some(AttributeSelector::Substring(name, val)),
            _ => Some(AttributeSelector::Presence(name)),
        }
    }

    fn parse_pseudo_class(&mut self) -> Option<PseudoClass> {
        let name = self.parse_identifier().to_lowercase();
        if self.peek() == Some('(') {
            self.next();
            let mut inner = String::new();
            let mut depth = 1usize;
            while let Some(c) = self.next() {
                if c == '(' {
                    depth += 1;
                    inner.push(c);
                } else if c == ')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    inner.push(c);
                } else {
                    inner.push(c);
                }
            }
            let inner_trim = inner.trim();
            match name.as_str() {
                "nth-child" => parse_anb(inner_trim).map(|(a, b)| PseudoClass::NthChild(a, b)),
                "nth-last-child" => {
                    parse_anb(inner_trim).map(|(a, b)| PseudoClass::NthLastChild(a, b))
                }
                "nth-of-type" => parse_anb(inner_trim).map(|(a, b)| PseudoClass::NthOfType(a, b)),
                "nth-last-of-type" => {
                    parse_anb(inner_trim).map(|(a, b)| PseudoClass::NthLastOfType(a, b))
                }
                "is" => {
                    let list = CssParser::parse_selector_list(inner_trim);
                    if list.is_empty() {
                        Some(PseudoClass::Unsupported)
                    } else {
                        Some(PseudoClass::Is(list))
                    }
                }
                "where" => {
                    let list = CssParser::parse_selector_list(inner_trim);
                    if list.is_empty() {
                        Some(PseudoClass::Unsupported)
                    } else {
                        Some(PseudoClass::Where(list))
                    }
                }
                "has" => {
                    let rel_list = parse_has_selector_list(inner_trim);
                    if rel_list.is_empty() {
                        Some(PseudoClass::Unsupported)
                    } else {
                        Some(PseudoClass::Has(rel_list))
                    }
                }
                "not" => {
                    let list = CssParser::parse_selector_list(inner_trim);
                    if list.len() > 1 || list.first().is_some_and(|cs| cs.parts.len() > 1) {
                        Some(PseudoClass::NotList(list))
                    } else {
                        let mut p = CssParser::new(inner_trim);
                        p.parse_simple_selector()
                            .map(|s| PseudoClass::Not(Box::new(s)))
                            .or(Some(PseudoClass::Unsupported))
                    }
                }
                _ => Some(PseudoClass::Unsupported),
            }
        } else {
            match name.as_str() {
                "root" => Some(PseudoClass::Root),
                "first-child" => Some(PseudoClass::FirstChild),
                "last-child" => Some(PseudoClass::LastChild),
                "only-child" => Some(PseudoClass::OnlyChild),
                "first-of-type" => Some(PseudoClass::FirstOfType),
                "last-of-type" => Some(PseudoClass::LastOfType),
                "only-of-type" => Some(PseudoClass::OnlyOfType),
                "empty" => Some(PseudoClass::Empty),
                "hover" => Some(PseudoClass::Hover),
                "focus" | "focus-visible" => Some(PseudoClass::Focus),
                "focus-within" => Some(PseudoClass::FocusWithin),
                "placeholder-shown" => Some(PseudoClass::PlaceholderShown),
                "active" => Some(PseudoClass::Active),
                "link" => Some(PseudoClass::Link),
                "any-link" => Some(PseudoClass::AnyLink),
                "visited" => Some(PseudoClass::Visited),
                "disabled" => Some(PseudoClass::Disabled),
                "enabled" => Some(PseudoClass::Enabled),
                "checked" => Some(PseudoClass::Checked),
                _ => Some(PseudoClass::Unsupported),
            }
        }
    }

    fn parse_quoted_or_unquoted_until(&mut self, stop: char) -> String {
        let q = self.peek();
        if q == Some('"') || q == Some('\'') {
            let qc = q.unwrap();
            self.next();
            let mut val = String::new();
            while let Some(c) = self.next() {
                if c == qc {
                    break;
                }
                val.push(c);
            }
            val
        } else {
            let mut val = String::new();
            while let Some(c) = self.peek() {
                if c == stop || c.is_whitespace() {
                    break;
                }
                val.push(c);
                self.next();
            }
            val
        }
    }

    pub fn parse_declarations(&mut self) -> Vec<Declaration> {
        let mut declarations = Vec::new();
        loop {
            self.consume_whitespace();
            if self.peek() == Some('}') || self.peek().is_none() {
                break;
            }
            if self.peek() == Some('@') {
                // Skip nested at-rule (either `;`-terminated or `{ ... }`-block) inside declaration list
                self.next();
                let mut brace_depth = 0usize;
                while let Some(ch) = self.peek() {
                    if ch == '{' {
                        brace_depth += 1;
                        self.next();
                    } else if ch == '}' {
                        if brace_depth == 0 {
                            break;
                        }
                        brace_depth -= 1;
                        self.next();
                        if brace_depth == 0 {
                            break;
                        }
                    } else if ch == ';' && brace_depth == 0 {
                        self.next();
                        break;
                    } else {
                        self.next();
                    }
                }
                continue;
            }

            let name = self.parse_identifier();
            if name.is_empty() {
                self.next();
                continue;
            }

            self.consume_whitespace();
            if self.peek() == Some(':') {
                self.next();
            }

            let (raw_val, important) = self.parse_raw_value_and_important();
            let val = Self::parse_value_from_str(&raw_val);
            let lower_name = if name.starts_with("--") {
                name
            } else {
                name.to_lowercase()
            };

            Self::expand_shorthands(&lower_name, &raw_val, important, &mut declarations);
            declarations.push(Declaration {
                name: lower_name,
                value: val,
                important,
            });

            self.consume_whitespace();
            if self.peek() == Some(';') {
                self.next();
            }
        }
        declarations
    }

    fn parse_raw_value_and_important(&mut self) -> (String, bool) {
        self.consume_whitespace();
        let mut raw = String::new();
        let mut paren_depth = 0usize;
        while let Some(c) = self.peek() {
            if c == '(' {
                paren_depth += 1;
            } else if c == ')' && paren_depth > 0 {
                paren_depth -= 1;
            } else if (c == ';' || c == '}') && paren_depth == 0 {
                break;
            }
            raw.push(c);
            self.next();
        }
        let trimmed = raw.trim();
        if let Some(idx) = trimmed.to_lowercase().rfind("!important") {
            let clean = trimmed[..idx].trim().to_owned();
            (clean, true)
        } else {
            (trimmed.to_owned(), false)
        }
    }

    pub fn parse_value_from_str(s: &str) -> Value {
        let trimmed = s.trim();
        if trimmed.starts_with("calc(")
            || trimmed.starts_with("min(")
            || trimmed.starts_with("max(")
            || trimmed.starts_with("clamp(")
        {
            if let Some(val) = Self::eval_math_func(trimmed) {
                return val;
            }
        }
        if let Some(val) = Self::try_parse_length(trimmed) {
            return val;
        }
        if let Some(col) = Color::parse(trimmed) {
            return Value::ColorValue(col);
        }
        Value::Keyword(trimmed.to_owned())
    }

    fn eval_math_func(s: &str) -> Option<Value> {
        let lower = s.trim().to_lowercase();
        // Defer expressions containing `%`, `vw`, `vh`, `vmin`, `vmax` to `to_px_with_context`
        // so `min(100%, 1280px)` or `calc(100% - 32px)` uses the real containing block & viewport!
        if lower.contains('%')
            || lower.contains("vw")
            || lower.contains("vh")
            || lower.contains("vmin")
            || lower.contains("vmax")
        {
            return None;
        }
        eval_math_func_ctx(&lower, 16.0, 0.0, 0.0, 0.0).map(|px| Value::Length(px, Unit::Px))
    }

    pub fn expand_shorthands(
        name: &str,
        raw_val: &str,
        important: bool,
        declarations: &mut Vec<Declaration>,
    ) {
        let parts: Vec<&str> = raw_val.split_whitespace().collect();
        if parts.is_empty() {
            return;
        }

        if name == "border"
            || name == "border-top"
            || name == "border-bottom"
            || name == "border-left"
            || name == "border-right"
        {
            let mut parsed_width = None;
            let mut parsed_color = None;

            for part in &parts {
                if *part == "none" || *part == "0" {
                    parsed_width = Some(Value::Length(0.0, Unit::Px));
                } else if let Some(len) = Self::try_parse_length(part) {
                    parsed_width = Some(len);
                } else if let Some(col) = Color::parse(part) {
                    parsed_color = Some(Value::ColorValue(col));
                }
            }

            let width_val = parsed_width.unwrap_or(Value::Length(1.0, Unit::Px));
            let sides: &[&str] = match name {
                "border" => &["border-top", "border-right", "border-bottom", "border-left"],
                "border-top" => &["border-top"],
                "border-right" => &["border-right"],
                "border-bottom" => &["border-bottom"],
                "border-left" => &["border-left"],
                _ => &[],
            };

            for side in sides {
                declarations.push(Declaration {
                    name: format!("{}-width", side),
                    value: width_val.clone(),
                    important,
                });
                if let Some(ref col) = parsed_color {
                    declarations.push(Declaration {
                        name: format!("{}-color", side),
                        value: col.clone(),
                        important,
                    });
                }
            }

            if name == "border" {
                declarations.push(Declaration {
                    name: "border-width".to_owned(),
                    value: width_val,
                    important,
                });
                if let Some(col) = parsed_color {
                    declarations.push(Declaration {
                        name: "border-color".to_owned(),
                        value: col,
                        important,
                    });
                }
            }
        } else if name == "padding" || name == "margin" || name == "inset" {
            let mut lengths = Vec::new();
            for part in &parts {
                if *part == "auto" {
                    lengths.push(Value::Keyword("auto".to_owned()));
                } else if let Some(len) = Self::try_parse_length(part) {
                    lengths.push(len);
                }
            }
            if !lengths.is_empty() {
                let (top, right, bottom, left) = match lengths.len() {
                    1 => (
                        lengths[0].clone(),
                        lengths[0].clone(),
                        lengths[0].clone(),
                        lengths[0].clone(),
                    ),
                    2 => (
                        lengths[0].clone(),
                        lengths[1].clone(),
                        lengths[0].clone(),
                        lengths[1].clone(),
                    ),
                    3 => (
                        lengths[0].clone(),
                        lengths[1].clone(),
                        lengths[2].clone(),
                        lengths[1].clone(),
                    ),
                    _ => (
                        lengths[0].clone(),
                        lengths[1].clone(),
                        lengths[2].clone(),
                        lengths[3].clone(),
                    ),
                };
                let (k_top, k_right, k_bottom, k_left) = if name == "inset" {
                    (
                        "top".to_owned(),
                        "right".to_owned(),
                        "bottom".to_owned(),
                        "left".to_owned(),
                    )
                } else {
                    (
                        format!("{}-top", name),
                        format!("{}-right", name),
                        format!("{}-bottom", name),
                        format!("{}-left", name),
                    )
                };
                declarations.push(Declaration {
                    name: k_top,
                    value: top,
                    important,
                });
                declarations.push(Declaration {
                    name: k_right,
                    value: right,
                    important,
                });
                declarations.push(Declaration {
                    name: k_bottom,
                    value: bottom,
                    important,
                });
                declarations.push(Declaration {
                    name: k_left,
                    value: left,
                    important,
                });
            }
        } else if name == "font" {
            let mut style_val: Option<&str> = None;
            let mut weight_val: Option<&str> = None;
            let mut size_val: Option<Value> = None;
            let mut lh_val: Option<Value> = None;
            let mut family_start: Option<usize> = None;
            for (idx, part) in parts.iter().enumerate() {
                let lp = part.to_ascii_lowercase();
                if size_val.is_none() {
                    if lp == "italic" || lp == "oblique" {
                        style_val = Some(*part);
                        continue;
                    }
                    if lp == "bold"
                        || lp == "bolder"
                        || lp == "lighter"
                        || (lp.len() == 3 && lp.chars().all(|c| c.is_ascii_digit()))
                    {
                        weight_val = Some(*part);
                        continue;
                    }
                    if lp == "normal" || lp == "small-caps" {
                        continue;
                    }
                    if let Some((sz_s, lh_s)) = part.split_once('/') {
                        if let Some(sz) = Self::try_parse_length(sz_s) {
                            size_val = Some(sz);
                            if let Some(lh) = Self::try_parse_length(lh_s) {
                                lh_val = Some(lh);
                            } else if let Ok(n) = lh_s.parse::<f32>() {
                                lh_val = Some(Value::Number(n));
                            }
                            family_start = Some(idx + 1);
                            break;
                        }
                    } else if let Some(sz) = Self::try_parse_length(part) {
                        size_val = Some(sz);
                        family_start = Some(idx + 1);
                        break;
                    }
                }
            }
            if let Some(st) = style_val {
                declarations.push(Declaration {
                    name: "font-style".to_owned(),
                    value: Value::Keyword(st.to_owned()),
                    important,
                });
            }
            if let Some(wt) = weight_val {
                declarations.push(Declaration {
                    name: "font-weight".to_owned(),
                    value: Value::Keyword(wt.to_owned()),
                    important,
                });
            }
            if let Some(sz) = size_val {
                declarations.push(Declaration {
                    name: "font-size".to_owned(),
                    value: sz,
                    important,
                });
            }
            if let Some(lh) = lh_val {
                declarations.push(Declaration {
                    name: "line-height".to_owned(),
                    value: lh,
                    important,
                });
            }
            if let Some(fs_idx) = family_start {
                if fs_idx < parts.len() {
                    let fam = parts[fs_idx..].join(" ");
                    declarations.push(Declaration {
                        name: "font-family".to_owned(),
                        value: Value::Text(fam),
                        important,
                    });
                }
            }
        } else if name == "border-start-start-radius"
            || name == "border-start-end-radius"
            || name == "border-end-start-radius"
            || name == "border-end-end-radius"
            || name == "margin-inline-start"
            || name == "margin-inline-end"
            || name == "padding-inline-start"
            || name == "padding-inline-end"
            || name == "inset-inline-start"
            || name == "inset-inline-end"
            || name == "border-inline-start-width"
            || name == "border-inline-end-width"
            || name == "border-block-start-width"
            || name == "border-block-end-width"
            || name == "border-inline-start-color"
            || name == "border-inline-end-color"
            || name == "border-block-start-color"
            || name == "border-block-end-color"
            || name == "inline-size"
            || name == "max-inline-size"
            || name == "min-inline-size"
            || name == "block-size"
            || name == "max-block-size"
            || name == "min-block-size"
        {
            let mapped = match name {
                "border-start-start-radius" => "border-top-left-radius",
                "border-start-end-radius" => "border-top-right-radius",
                "border-end-start-radius" => "border-bottom-left-radius",
                "border-end-end-radius" => "border-bottom-right-radius",
                "margin-inline-start" => "margin-left",
                "margin-inline-end" => "margin-right",
                "padding-inline-start" => "padding-left",
                "padding-inline-end" => "padding-right",
                "inset-inline-start" => "left",
                "inset-inline-end" => "right",
                "border-inline-start-width" => "border-left-width",
                "border-inline-end-width" => "border-right-width",
                "border-block-start-width" => "border-top-width",
                "border-block-end-width" => "border-bottom-width",
                "border-inline-start-color" => "border-left-color",
                "border-inline-end-color" => "border-right-color",
                "border-block-start-color" => "border-top-color",
                "border-block-end-color" => "border-bottom-color",
                "inline-size" => "width",
                "max-inline-size" => "max-width",
                "min-inline-size" => "min-width",
                "block-size" => "height",
                "max-block-size" => "max-height",
                "min-block-size" => "min-height",
                _ => "",
            };
            declarations.push(Declaration {
                name: mapped.to_owned(),
                value: Self::parse_value_from_str(raw_val),
                important,
            });
        } else if name == "margin-inline"
            || name == "padding-inline"
            || name == "inset-inline"
            || name == "margin-block"
            || name == "padding-block"
            || name == "inset-block"
        {
            let mut lengths = Vec::new();
            for part in &parts {
                if *part == "auto" {
                    lengths.push(Value::Keyword("auto".to_owned()));
                } else if let Some(len) = Self::try_parse_length(part) {
                    lengths.push(len);
                }
            }
            if !lengths.is_empty() {
                let first = lengths[0].clone();
                let second = lengths.get(1).cloned().unwrap_or_else(|| first.clone());
                let (k1, k2) = match name {
                    "margin-inline" => ("margin-left", "margin-right"),
                    "padding-inline" => ("padding-left", "padding-right"),
                    "inset-inline" => ("left", "right"),
                    "margin-block" => ("margin-top", "margin-bottom"),
                    "padding-block" => ("padding-top", "padding-bottom"),
                    "inset-block" => ("top", "bottom"),
                    _ => ("", ""),
                };
                declarations.push(Declaration {
                    name: k1.to_owned(),
                    value: first,
                    important,
                });
                declarations.push(Declaration {
                    name: k2.to_owned(),
                    value: second,
                    important,
                });
            }
        } else if name == "border-radius" {
            let mut lengths = Vec::new();
            for part in &parts {
                if let Some(len) = Self::try_parse_length(part) {
                    lengths.push(len);
                }
            }
            if !lengths.is_empty() {
                let (tl, tr, br, bl) = match lengths.len() {
                    1 => (
                        lengths[0].clone(),
                        lengths[0].clone(),
                        lengths[0].clone(),
                        lengths[0].clone(),
                    ),
                    2 => (
                        lengths[0].clone(),
                        lengths[1].clone(),
                        lengths[0].clone(),
                        lengths[1].clone(),
                    ),
                    3 => (
                        lengths[0].clone(),
                        lengths[1].clone(),
                        lengths[2].clone(),
                        lengths[1].clone(),
                    ),
                    _ => (
                        lengths[0].clone(),
                        lengths[1].clone(),
                        lengths[2].clone(),
                        lengths[3].clone(),
                    ),
                };
                declarations.push(Declaration {
                    name: "border-top-left-radius".to_owned(),
                    value: tl,
                    important,
                });
                declarations.push(Declaration {
                    name: "border-top-right-radius".to_owned(),
                    value: tr,
                    important,
                });
                declarations.push(Declaration {
                    name: "border-bottom-right-radius".to_owned(),
                    value: br,
                    important,
                });
                declarations.push(Declaration {
                    name: "border-bottom-left-radius".to_owned(),
                    value: bl,
                    important,
                });
            }
        } else if name == "flex" {
            // flex: <grow> [<shrink>] [<basis>] | none | auto
            if parts[0] == "none" {
                declarations.push(Declaration {
                    name: "flex-grow".to_owned(),
                    value: Value::Number(0.0),
                    important,
                });
                declarations.push(Declaration {
                    name: "flex-shrink".to_owned(),
                    value: Value::Number(0.0),
                    important,
                });
                declarations.push(Declaration {
                    name: "flex-basis".to_owned(),
                    value: Value::Keyword("auto".to_owned()),
                    important,
                });
            } else if parts[0] == "auto" {
                declarations.push(Declaration {
                    name: "flex-grow".to_owned(),
                    value: Value::Number(1.0),
                    important,
                });
                declarations.push(Declaration {
                    name: "flex-shrink".to_owned(),
                    value: Value::Number(1.0),
                    important,
                });
                declarations.push(Declaration {
                    name: "flex-basis".to_owned(),
                    value: Value::Keyword("auto".to_owned()),
                    important,
                });
            } else if let Ok(grow) = parts[0].parse::<f32>() {
                declarations.push(Declaration {
                    name: "flex-grow".to_owned(),
                    value: Value::Number(grow),
                    important,
                });
                let mut has_basis = false;
                if let Some(p1) = parts.get(1) {
                    if let Ok(shrink) = p1.parse::<f32>() {
                        declarations.push(Declaration {
                            name: "flex-shrink".to_owned(),
                            value: Value::Number(shrink),
                            important,
                        });
                    } else {
                        declarations.push(Declaration {
                            name: "flex-shrink".to_owned(),
                            value: Value::Number(1.0),
                            important,
                        });
                        declarations.push(Declaration {
                            name: "flex-basis".to_owned(),
                            value: Self::parse_value_from_str(p1),
                            important,
                        });
                        has_basis = true;
                    }
                } else {
                    declarations.push(Declaration {
                        name: "flex-shrink".to_owned(),
                        value: Value::Number(1.0),
                        important,
                    });
                }
                if let Some(p2) = parts.get(2) {
                    declarations.push(Declaration {
                        name: "flex-basis".to_owned(),
                        value: Self::parse_value_from_str(p2),
                        important,
                    });
                } else if !has_basis {
                    declarations.push(Declaration {
                        name: "flex-basis".to_owned(),
                        value: Value::Length(0.0, Unit::Percent),
                        important,
                    });
                }
            } else {
                // `flex: <flex-basis>` -> `1 1 <flex-basis>`
                declarations.push(Declaration {
                    name: "flex-grow".to_owned(),
                    value: Value::Number(1.0),
                    important,
                });
                declarations.push(Declaration {
                    name: "flex-shrink".to_owned(),
                    value: Value::Number(1.0),
                    important,
                });
                declarations.push(Declaration {
                    name: "flex-basis".to_owned(),
                    value: Self::parse_value_from_str(parts[0]),
                    important,
                });
            }
        } else if name == "flex-flow" {
            for part in &parts {
                let p = part.to_ascii_lowercase();
                if matches!(
                    p.as_str(),
                    "row" | "row-reverse" | "column" | "column-reverse"
                ) {
                    declarations.push(Declaration {
                        name: "flex-direction".to_owned(),
                        value: Value::Keyword(p),
                        important,
                    });
                } else if matches!(p.as_str(), "wrap" | "nowrap" | "wrap-reverse") {
                    declarations.push(Declaration {
                        name: "flex-wrap".to_owned(),
                        value: Value::Keyword(p),
                        important,
                    });
                }
            }
        } else if name == "place-items" {
            declarations.push(Declaration {
                name: "align-items".to_owned(),
                value: Value::Keyword(parts[0].to_lowercase()),
                important,
            });
            let j = parts.get(1).copied().unwrap_or(parts[0]).to_lowercase();
            declarations.push(Declaration {
                name: "justify-items".to_owned(),
                value: Value::Keyword(j),
                important,
            });
        } else if name == "place-content" {
            declarations.push(Declaration {
                name: "align-content".to_owned(),
                value: Value::Keyword(parts[0].to_lowercase()),
                important,
            });
            let j = parts.get(1).copied().unwrap_or(parts[0]).to_lowercase();
            declarations.push(Declaration {
                name: "justify-content".to_owned(),
                value: Value::Keyword(j),
                important,
            });
        } else if name == "gap" || name == "grid-gap" {
            if let Some(row_g) = Self::try_parse_length(parts[0]) {
                let col_g = parts
                    .get(1)
                    .and_then(|p| Self::try_parse_length(p))
                    .unwrap_or_else(|| row_g.clone());
                declarations.push(Declaration {
                    name: "row-gap".to_owned(),
                    value: row_g,
                    important,
                });
                declarations.push(Declaration {
                    name: "column-gap".to_owned(),
                    value: col_g,
                    important,
                });
            }
        } else if name == "overflow" {
            let v = Value::Keyword(parts[0].to_lowercase());
            declarations.push(Declaration {
                name: "overflow-x".to_owned(),
                value: v.clone(),
                important,
            });
            declarations.push(Declaration {
                name: "overflow-y".to_owned(),
                value: v,
                important,
            });
        } else if name == "background" {
            let raw_l = raw_val.trim().to_ascii_lowercase();
            if raw_l.contains("linear-gradient(") || raw_l.contains("url(") {
                declarations.push(Declaration {
                    name: "background-image".to_owned(),
                    value: Value::Keyword(raw_val.trim().to_owned()),
                    important,
                });
            }
            let mut found_color = false;
            for part in &parts {
                if let Some(col) = Color::parse(part) {
                    declarations.push(Declaration {
                        name: "background-color".to_owned(),
                        value: Value::ColorValue(col),
                        important,
                    });
                    found_color = true;
                    break;
                }
            }
            if !found_color && (raw_l == "none" || raw_l == "0" || raw_l == "0 0") {
                declarations.push(Declaration {
                    name: "background-color".to_owned(),
                    value: Value::ColorValue(Color::TRANSPARENT),
                    important,
                });
            }
        }
    }

    fn parse_identifier(&mut self) -> String {
        let mut ident = String::new();
        while let Some(c) = self.peek() {
            if c == '\\' {
                self.next();
                if let Some(esc) = self.next() {
                    ident.push(esc);
                }
            } else if c.is_alphanumeric() || c == '-' || c == '_' {
                ident.push(c);
                self.next();
            } else {
                break;
            }
        }
        ident
    }

    pub(crate) fn try_parse_length(s: &str) -> Option<Value> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        const UNIT_SUFFIXES: &[(&str, Unit)] = &[
            ("px", Unit::Px),
            ("pt", Unit::Pt),
            ("rem", Unit::Rem),
            ("em", Unit::Em),
            ("dvmin", Unit::Vmin),
            ("svmin", Unit::Vmin),
            ("lvmin", Unit::Vmin),
            ("dvmax", Unit::Vmax),
            ("svmax", Unit::Vmax),
            ("lvmax", Unit::Vmax),
            ("vmin", Unit::Vmin),
            ("vmax", Unit::Vmax),
            ("dvw", Unit::Vw),
            ("svw", Unit::Vw),
            ("lvw", Unit::Vw),
            ("dvh", Unit::Vh),
            ("svh", Unit::Vh),
            ("lvh", Unit::Vh),
            ("vw", Unit::Vw),
            ("vh", Unit::Vh),
            ("fr", Unit::Fr),
            ("ch", Unit::Ch),
            ("%", Unit::Percent),
        ];
        for &(suffix, unit) in UNIT_SUFFIXES {
            if let Some(rest) = trimmed.strip_suffix(suffix) {
                let num = rest.trim().parse::<f32>().ok()?;
                return Some(Value::Length(num, unit));
            }
        }
        if let Ok(num) = trimmed.parse::<f32>() {
            Some(Value::Number(num))
        } else {
            None
        }
    }
}

fn extract_first_px(s: &str) -> Option<f32> {
    let trimmed = s.trim();
    let mut num = String::new();
    let mut unit = String::new();
    for c in trimmed.chars() {
        if unit.is_empty() && (c.is_ascii_digit() || c == '.') {
            num.push(c);
        } else if !num.is_empty() && c.is_ascii_alphabetic() {
            unit.push(c);
        } else if !num.is_empty() && (!c.is_whitespace() || !unit.is_empty()) {
            break;
        }
    }
    let val = num.parse::<f32>().ok()?;
    if unit.eq_ignore_ascii_case("rem") || unit.eq_ignore_ascii_case("em") {
        Some(val * 16.0)
    } else {
        Some(val)
    }
}

/// Strictly parses a CSS Syntax Level 3 `<an+b>` microsyntax string.
pub fn parse_anb(expr: &str) -> Option<(i32, i32)> {
    let s = expr.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if s == "odd" {
        return Some((2, 1));
    }
    if s == "even" {
        return Some((2, 0));
    }
    if !s.contains('n') {
        let rest = s
            .strip_prefix('+')
            .or_else(|| s.strip_prefix('-'))
            .unwrap_or(&s);
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        return s.parse::<i32>().ok().map(|b| (0, b));
    }
    let n_pos = s.find('n')?;
    let a_raw = &s[..n_pos];
    if a_raw.chars().any(char::is_whitespace) {
        return None;
    }
    let a = match a_raw {
        "" | "+" => 1,
        "-" => -1,
        _ => {
            let digits = a_raw
                .strip_prefix('+')
                .or_else(|| a_raw.strip_prefix('-'))
                .unwrap_or(a_raw);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            a_raw.parse::<i32>().ok()?
        }
    };
    let after_n = &s[n_pos + 1..];
    if after_n.is_empty() {
        return Some((a, 0));
    }
    let after_trim = after_n.trim_start();
    if after_trim.is_empty() {
        return Some((a, 0));
    }
    let (sign, rest) = if let Some(r) = after_trim.strip_prefix('+') {
        if !after_n.starts_with(char::is_whitespace) && r.starts_with(char::is_whitespace) {
            return None;
        }
        (1, r.trim_start())
    } else {
        let r = after_trim.strip_prefix('-')?;
        (-1, r.trim_start())
    };
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mag = rest.parse::<i32>().ok()?;
    Some((a, sign * mag))
}

/// Formats `(a, b)` into canonical CSS `<an+b>` notation (`2n+1`, `2n`, `-n+3`, etc.).
pub fn format_anb(a: i32, b: i32) -> String {
    if a == 0 {
        return format!("{b}");
    }
    let mut out = match a {
        1 => "n".to_owned(),
        -1 => "-n".to_owned(),
        _ => format!("{a}n"),
    };
    if b > 0 {
        out.push_str(&format!("+{b}"));
    } else if b < 0 {
        out.push_str(&format!("{b}"));
    }
    out
}

/// Validates and canonicalizes a CSS selector string (supporting `:nth-child(<an+b>)` CSSOM tests).
pub fn validate_and_canonicalize_selector(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = CssParser::parse_selector_list(trimmed);
    if parsed.is_empty() {
        return None;
    }
    for prefix in [
        ":nth-child(",
        ":nth-last-child(",
        ":nth-of-type(",
        ":nth-last-of-type(",
    ] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if let Some(inner) = rest.strip_suffix(')') {
                let (a, b) = parse_anb(inner)?;
                return Some(format!("{prefix}{})", format_anb(a, b)));
            }
            return None;
        }
    }
    Some(trimmed.to_owned())
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' && depth > 0 {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            parts.push(s[start..i].trim());
            start = i + 1;
        }
    }
    parts.push(s[start..].trim());
    parts
}

fn eval_math_func_ctx(
    s: &str,
    em_px: f32,
    vw_px: f32,
    vh_px: f32,
    percent_basis: f32,
) -> Option<f32> {
    let lower = s.trim();
    if lower.starts_with("calc(") && lower.ends_with(')') {
        let expr = &lower[5..lower.len() - 1];
        return eval_calc_expr_ctx(expr, em_px, vw_px, vh_px, percent_basis);
    }
    if (lower.starts_with("min(") || lower.starts_with("max(")) && lower.ends_with(')') {
        let is_min = lower.starts_with("min(");
        let inner = &lower[4..lower.len() - 1];
        let mut best: Option<f32> = None;
        for arg in split_top_level_commas(inner) {
            let px = eval_calc_expr_ctx(arg, em_px, vw_px, vh_px, percent_basis).or_else(|| {
                CssParser::try_parse_length(arg)
                    .map(|v| v.to_px_with_context(em_px, vw_px, vh_px, percent_basis))
            })?;
            best = Some(match best {
                Some(b) => {
                    if is_min {
                        b.min(px)
                    } else {
                        b.max(px)
                    }
                }
                None => px,
            });
        }
        return best;
    }
    if lower.starts_with("clamp(") && lower.ends_with(')') {
        let inner = &lower[6..lower.len() - 1];
        let args = split_top_level_commas(inner);
        if args.len() == 3 {
            let eval_arg = |a: &str| {
                eval_calc_expr_ctx(a, em_px, vw_px, vh_px, percent_basis).or_else(|| {
                    CssParser::try_parse_length(a)
                        .map(|v| v.to_px_with_context(em_px, vw_px, vh_px, percent_basis))
                })
            };
            let min_v = eval_arg(args[0])?;
            let pref_v = eval_arg(args[1])?;
            let max_v = eval_arg(args[2])?;
            return Some(pref_v.clamp(min_v, max_v));
        }
    }
    None
}

fn split_calc_top_level(expr: &str, ops: (char, char)) -> Vec<(char, &str)> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut pending_op = '+';
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '(' {
            depth += 1;
        } else if ch == ')' && depth > 0 {
            depth -= 1;
        } else if depth == 0 && (ch == ops.0 || ch == ops.1) && i > start {
            // Require whitespace around + / - so hyphenated units or signs aren't split
            let is_add_sub = ops.0 == '+' || ops.0 == '-';
            let spaced = if is_add_sub {
                (bytes[i - 1] as char).is_whitespace()
                    && i + 1 < bytes.len()
                    && (bytes[i + 1] as char).is_whitespace()
            } else {
                true
            };
            if spaced {
                parts.push((pending_op, expr[start..i].trim()));
                pending_op = ch;
                start = i + 1;
            }
        }
        i += 1;
    }
    let tail = expr[start..].trim();
    if !tail.is_empty() {
        parts.push((pending_op, tail));
    }
    parts
}

fn eval_calc_expr_ctx(
    expr: &str,
    em_px: f32,
    vw_px: f32,
    vh_px: f32,
    percent_basis: f32,
) -> Option<f32> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut d = 0i32;
        let mut balanced_outer = true;
        for (i, c) in trimmed.char_indices() {
            if c == '(' {
                d += 1;
            } else if c == ')' {
                d -= 1;
                if d == 0 && i + 1 < trimmed.len() {
                    balanced_outer = false;
                    break;
                }
            }
        }
        if balanced_outer {
            return eval_calc_expr_ctx(inner, em_px, vw_px, vh_px, percent_basis);
        }
    }
    if trimmed.starts_with("calc(")
        || trimmed.starts_with("min(")
        || trimmed.starts_with("max(")
        || trimmed.starts_with("clamp(")
    {
        if let Some(v) = eval_math_func_ctx(trimmed, em_px, vw_px, vh_px, percent_basis) {
            return Some(v);
        }
    }

    let terms = split_calc_top_level(trimmed, ('+', '-'));
    if terms.len() > 1 {
        let mut total = 0.0f32;
        for (op, term) in terms {
            let v = eval_calc_expr_ctx(term, em_px, vw_px, vh_px, percent_basis)?;
            if op == '-' {
                total -= v;
            } else {
                total += v;
            }
        }
        return Some(total);
    }

    let factors = split_calc_top_level(trimmed, ('*', '/'));
    if factors.len() > 1 {
        let mut acc: Option<f32> = None;
        for (op, factor) in factors {
            let v = eval_calc_expr_ctx(factor, em_px, vw_px, vh_px, percent_basis)?;
            acc = Some(match acc {
                None => v,
                Some(prev) => {
                    if op == '*' {
                        prev * v
                    } else if v != 0.0 {
                        prev / v
                    } else {
                        prev
                    }
                }
            });
        }
        return acc;
    }

    eval_math_func_ctx(trimmed, em_px, vw_px, vh_px, percent_basis).or_else(|| {
        CssParser::try_parse_length(trimmed)
            .map(|v| v.to_px_with_context(em_px, vw_px, vh_px, percent_basis))
    })
}

/// Default built-in user agent stylesheet following W3C HTML/CSS standard defaults.
pub fn default_user_agent_stylesheet() -> StyleSheet {
    let css = "
head, title, meta, link, style, script, template, option, optgroup, datalist, [hidden], input[type=\"hidden\"], dialog:not([open]), [popover]:not(:popover-open), details:not([open]) > :not(summary) {
    display: none;
}
slot, aero-shadow-root {
    display: contents;
}
.sr-only, .visually-hidden {
    display: none;
}
html {
    margin: 0;
    padding: 0;
    color: #111827;
    font-size: 16px;
}
body {
    margin: 8px;
    padding: 0;
    color: #111827;
}
nav, header, footer, main, section, article, aside, figure, figcaption, details, summary, form {
    display: block;
}
svg, img, input, button, select, textarea {
    display: inline-block;
}
h1 {
    font-size: 32px;
    font-weight: bold;
    margin: 21px 0;
}
h2 {
    font-size: 24px;
    font-weight: bold;
    margin: 19px 0;
}
h3 {
    font-size: 18.72px;
    font-weight: bold;
    margin: 18px 0;
}
h4, h5, h6 {
    font-size: 16px;
    font-weight: bold;
    margin: 8px 0 4px 0;
}
p {
    margin: 16px 0;
}
ul, ol {
    margin: 1em 0;
    padding-left: 40px;
}
a {
    color: #0969da;
    text-decoration: underline;
}
strong, b {
    font-weight: bold;
}
em, i {
    font-style: italic;
}
button {
    box-sizing: border-box;
    background-color: #f3f4f6;
    color: #111827;
    font-size: 13.333px;
    padding: 2px 6px;
    border-radius: 4px;
    border: 2px solid #9ca3af;
    text-align: center;
    cursor: pointer;
}
input, textarea {
    box-sizing: border-box;
    background-color: #ffffff;
    color: #111827;
    font-size: 13.333px;
    padding: 6px 10px;
    border: 1px solid #d1d5db;
}
input[type=\"submit\"], input[type=\"button\"], input[type=\"reset\"] {
    background-color: #f3f4f6;
    padding: 2px 6px;
    border: 2px solid #9ca3af;
    border-radius: 4px;
    text-align: center;
    cursor: pointer;
}
select {
    box-sizing: border-box;
    background-color: #ffffff;
    color: #111827;
    font-size: 13.333px;
    padding: 2px 6px;
    border: 1px solid #d1d5db;
    border-radius: 2px;
}
code, pre {
    background-color: #f3f4f6;
    color: #111827;
    padding: 4px 8px;
    border-radius: 4px;
    font-family: monospace;
}
hr {
    border: none;
    border-top: 1px solid #9ca3af;
    margin: 8px 0;
}
ul, ol {
    margin: 16px 0;
    padding-left: 40px;
}
table {
    border-collapse: separate;
    border-spacing: 2px;
}
th, td {
    padding: 1px;
    vertical-align: middle;
}
th {
    font-weight: bold;
    text-align: center;
}
center {
    display: block;
    text-align: center;
}
caption {
    display: block;
    text-align: center;
}
";
    let mut sheet = CssParser::parse(css);
    for rule in &mut sheet.rules {
        rule.is_ua = true;
    }
    sheet
}

#[cfg(feature = "std")]
fn parse_color_mix(inner: &str) -> Option<Color> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    if parts.len() != 3 || !parts[0].starts_with("in ") {
        return None;
    }

    let parse_component = |tok: &str| -> Option<(Color, Option<f32>)> {
        let trimmed = tok.trim();
        // Split trailing percentage if present outside parentheses
        let mut pdepth = 0usize;
        let mut last_space = None;
        for (i, c) in trimmed.char_indices() {
            match c {
                '(' => pdepth += 1,
                ')' => pdepth = pdepth.saturating_sub(1),
                ' ' | '\t' if pdepth == 0 => last_space = Some(i),
                _ => {}
            }
        }
        if let Some(sp) = last_space {
            let tail = trimmed[sp + 1..].trim();
            if let Some(pct) = tail.strip_suffix('%') {
                if let Ok(p) = pct.parse::<f32>() {
                    if let Some(col) = Color::parse(&trimmed[..sp]) {
                        return Some((col, Some(p.clamp(0.0, 100.0) / 100.0)));
                    }
                }
            }
        }
        Color::parse(trimmed).map(|c| (c, None))
    };

    let (c1, p1_opt) = parse_component(parts[1])?;
    let (c2, p2_opt) = parse_component(parts[2])?;
    let (p1, p2) = match (p1_opt, p2_opt) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, (1.0 - a).max(0.0)),
        (None, Some(b)) => ((1.0 - b).max(0.0), b),
        (None, None) => (0.5, 0.5),
    };
    let sum = p1 + p2;
    if sum <= 0.0 {
        return None;
    }
    let w1 = p1 / sum;
    let w2 = p2 / sum;
    let alpha_mult = sum.clamp(0.0, 1.0);
    let r = (c1.r as f32 * w1 + c2.r as f32 * w2)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (c1.g as f32 * w1 + c2.g as f32 * w2)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = (c1.b as f32 * w1 + c2.b as f32 * w2)
        .round()
        .clamp(0.0, 255.0) as u8;
    let a = ((c1.a as f32 * w1 + c2.a as f32 * w2) * alpha_mult)
        .round()
        .clamp(0.0, 255.0) as u8;
    Some(Color::rgba(r, g, b, a))
}

fn parse_has_selector_list(input: &str) -> Vec<(Combinator, ComplexSelector)> {
    let mut out = Vec::new();
    for raw in split_top_level_commas(input) {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let (comb, rest) = if let Some(r) = t.strip_prefix('>') {
            (Combinator::Child, r.trim())
        } else if let Some(r) = t.strip_prefix('+') {
            (Combinator::AdjacentSibling, r.trim())
        } else if let Some(r) = t.strip_prefix('~') {
            (Combinator::GeneralSibling, r.trim())
        } else {
            (Combinator::Descendant, t)
        };
        let mut parsed = CssParser::parse_selector_list(rest);
        if let Some(cs) = parsed.pop() {
            out.push((comb, cs));
        }
    }
    out
}

fn matches_has_list<D: DomTreeView>(
    dom: &D,
    anchor_id: usize,
    list: &[(Combinator, ComplexSelector)],
) -> bool {
    fn walk_descendants<D: DomTreeView>(
        dom: &D,
        node_id: usize,
        cs: &ComplexSelector,
    ) -> bool {
        let n = dom.view_children_count(node_id);
        for i in 0..n {
            if let Some(cid) = dom.view_child_at(node_id, i) {
                if dom.view_is_element(cid) {
                    if cs.matches_in_dom(dom, cid) {
                        return true;
                    }
                    if walk_descendants(dom, cid, cs) {
                        return true;
                    }
                }
            }
        }
        false
    }

    for (comb, cs) in list {
        match comb {
            Combinator::Child => {
                let n = dom.view_children_count(anchor_id);
                for i in 0..n {
                    if let Some(cid) = dom.view_child_at(anchor_id, i) {
                        if dom.view_is_element(cid) && cs.matches_in_dom(dom, cid) {
                            return true;
                        }
                    }
                }
            }
            Combinator::AdjacentSibling => {
                if let Some(pid) = dom.view_parent_id(anchor_id) {
                    let n = dom.view_children_count(pid);
                    let mut saw_anchor = false;
                    for i in 0..n {
                        if let Some(cid) = dom.view_child_at(pid, i) {
                            if cid == anchor_id {
                                saw_anchor = true;
                            } else if saw_anchor && dom.view_is_element(cid) {
                                if cs.matches_in_dom(dom, cid) {
                                    return true;
                                }
                                break;
                            }
                        }
                    }
                }
            }
            Combinator::GeneralSibling => {
                if let Some(pid) = dom.view_parent_id(anchor_id) {
                    let n = dom.view_children_count(pid);
                    let mut saw_anchor = false;
                    for i in 0..n {
                        if let Some(cid) = dom.view_child_at(pid, i) {
                            if cid == anchor_id {
                                saw_anchor = true;
                            } else if saw_anchor && dom.view_is_element(cid) && cs.matches_in_dom(dom, cid) {
                                return true;
                            }
                        }
                    }
                }
            }
            Combinator::Descendant => {
                if walk_descendants(dom, anchor_id, cs) {
                    return true;
                }
            }
        }
    }
    false
}

fn eval_supports_condition(cond: &str) -> bool {
    let trimmed = cond.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(rest) = trimmed.strip_prefix("not ") {
        return !eval_supports_condition(rest);
    }
    if trimmed.contains(" or ") {
        return trimmed.split(" or ").any(eval_supports_condition);
    }
    if trimmed.contains(" and ") {
        return trimmed.split(" and ").all(eval_supports_condition);
    }
    let inner = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(&trimmed)
        .trim();
    if let Some(sel) = inner
        .strip_prefix("selector(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return !CssParser::parse_selector_list(sel).is_empty();
    }
    if let Some((prop, val)) = inner.split_once(':') {
        let p = prop.trim();
        let v = val.trim();
        if p.is_empty() || v.is_empty() {
            return false;
        }
        return !matches!(p, "unknown-prop" | "-unsupported-prop");
    }
    true
}

fn parse_keyframes_block(block: &str, viewport_w: f32, viewport_h: f32) -> Vec<KeyframeStep> {
    let mut steps = Vec::new();
    let mut p = CssParser::new_with_viewport(block, viewport_w, viewport_h);
    while p.pos < p.chars.len() {
        p.consume_whitespace();
        if p.pos >= p.chars.len() {
            break;
        }
        let mut sel = String::new();
        while let Some(c) = p.peek() {
            if c == '{' {
                break;
            }
            sel.push(c);
            p.next();
        }
        if p.peek() != Some('{') {
            p.next();
            continue;
        }
        p.next();
        let body = p.consume_balanced_braces();
        let mut dp = CssParser::new_with_viewport(&body, viewport_w, viewport_h);
        let decls = dp.parse_declarations();
        for key in sel.split(',') {
            let k = key.trim().to_ascii_lowercase();
            let offset = if k == "from" {
                0.0
            } else if k == "to" {
                1.0
            } else if let Some(pct) = k.strip_suffix('%') {
                pct.trim().parse::<f32>().unwrap_or(0.0) / 100.0
            } else {
                continue;
            };
            steps.push(KeyframeStep {
                offset: offset.clamp(0.0, 1.0),
                declarations: decls.clone(),
            });
        }
    }
    steps
}
