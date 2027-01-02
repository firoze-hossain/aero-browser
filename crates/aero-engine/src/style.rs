//! # Aero Style Tree & Property Resolution
//!
//! Maps DOM nodes to cascading CSS3 rules (with combinators, specificity,
//! `!important`, CSS custom properties `--var`/`var()`, and property inheritance)
//! to produce a fully resolved `StyledNode` tree.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
#[cfg(feature = "std")]
use std::{collections::BTreeMap, rc::Rc};

use crate::css::{Color, CssParser, Rule, Specificity, StyleSheet, Value};
use crate::dom::{ArenaDom, ArenaNode, NodeId, NodeType};

/// Computed display mode for layout generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Inline,
    Block,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Table,
    TableRowGroup,
    TableRow,
    TableCell,
    Contents,
    None,
}

/// CSS positioning scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

/// CSS overflow behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Scroll,
    Auto,
}

/// Persistent parent-linked map of CSS custom properties (`--*`) for O(1) inheritance.
#[derive(Debug, Clone, Default)]
pub struct CustomPropsChain {
    pub local: BTreeMap<String, String>,
    pub parent: Option<Rc<CustomPropsChain>>,
}

impl CustomPropsChain {
    pub fn get(&self, key: &str) -> Option<&str> {
        let mut cur = Some(self);
        while let Some(c) = cur {
            if let Some(v) = c.local.get(key) {
                return Some(v.as_str());
            }
            cur = c.parent.as_deref();
        }
        None
    }

    pub fn collect_into(&self, out: &mut BTreeMap<String, String>) {
        if let Some(ref p) = self.parent {
            p.collect_into(out);
        }
        for (k, v) in &self.local {
            out.insert(k.clone(), v.clone());
        }
    }
}

/// A node in the computed style tree.
#[derive(Debug, Clone)]
pub struct StyledNode<'a> {
    pub arena: &'a ArenaDom,
    pub id: NodeId,
    pub node: &'a ArenaNode,
    pub specified_values: Vec<(String, Value)>,
    pub custom_props: Rc<CustomPropsChain>,
    pub pseudo_aspect_ratio: Option<f32>,
    pub is_pseudo: bool,
    pub pseudo_text: Option<String>,
    pub children: Vec<StyledNode<'a>>,
}

impl<'a> StyledNode<'a> {
    /// Returns the text string for a `NodeType::Text` or pseudo-element node.
    pub fn text_str(&self) -> Option<&str> {
        if let Some(ref pt) = self.pseudo_text {
            return Some(pt.as_str());
        }
        if let NodeType::Text(ref t) = self.node.node_type {
            return Some(t.as_str());
        }
        None
    }

    pub fn value(&self, name: &str) -> Option<&Value> {
        for (k, v) in &self.specified_values {
            if k == name {
                return Some(v);
            }
        }
        None
    }

    pub fn display(&self) -> Display {
        if self
            .node
            .tag_name()
            .is_some_and(|t| t.eq_ignore_ascii_case("input"))
            && self
                .node
                .element_data()
                .and_then(|e| e.get_attr("type"))
                .is_some_and(|t| t.eq_ignore_ascii_case("hidden"))
        {
            return Display::None;
        }
        match self.value("display") {
            Some(Value::Keyword(k)) => match k.to_lowercase().as_str() {
                "block" | "list-item" => Display::Block,
                "-webkit-box" => {
                    if matches!(
                        self.value("-webkit-box-orient"),
                        Some(Value::Keyword(o)) if o.eq_ignore_ascii_case("horizontal")
                    ) {
                        Display::Flex
                    } else {
                        Display::Block
                    }
                }
                "-webkit-inline-box" => Display::InlineBlock,
                "inline-block" => Display::InlineBlock,
                "flex" => Display::Flex,
                "inline-flex" => Display::InlineFlex,
                "grid" => Display::Grid,
                "inline-grid" => Display::InlineGrid,
                "table" => Display::Table,
                "table-row-group" | "table-header-group" | "table-footer-group" => {
                    Display::TableRowGroup
                }
                "table-row" => Display::TableRow,
                "table-cell" => Display::TableCell,
                "contents" => Display::Contents,
                "none" => Display::None,
                _ => Display::Inline,
            },
            _ => {
                if let Some(tag) = self.node.tag_name() {
                    match tag.to_lowercase().as_str() {
                        "head" | "title" | "meta" | "link" | "style" | "script" | "template" | "noscript" | "col" | "colgroup" => {
                            Display::None
                        }
                        "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header"
                        | "footer" | "section" | "article" | "nav" | "main" | "aside" | "ul"
                        | "ol" | "li" | "dl" | "dt" | "dd" | "form" | "fieldset" | "figure"
                        | "figcaption" | "pre" | "blockquote" | "hr" | "html" | "body"
                        | "address" | "details" | "summary" | "center" | "caption" => Display::Block,
                        "table" => Display::Table,
                        "tbody" | "thead" | "tfoot" => Display::TableRowGroup,
                        "tr" => Display::TableRow,
                        "td" | "th" => Display::TableCell,
                        "button" | "input" | "select" | "textarea" | "img" | "video" | "canvas"
                        | "svg" => Display::InlineBlock,
                        _ => Display::Inline,
                    }
                } else if matches!(self.node.node_type, NodeType::Document) {
                    Display::Block
                } else if matches!(self.node.node_type, NodeType::Comment(_)) {
                    Display::None
                } else {
                    Display::Inline
                }
            }
        }
    }

    pub fn position(&self) -> Position {
        match self.value("position") {
            Some(Value::Keyword(k)) => match k.to_lowercase().as_str() {
                "relative" => Position::Relative,
                "absolute" => Position::Absolute,
                "fixed" => Position::Fixed,
                "sticky" => Position::Sticky,
                _ => Position::Static,
            },
            _ => Position::Static,
        }
    }

    pub fn overflow(&self) -> Overflow {
        match self.value("overflow").or_else(|| self.value("overflow-y")) {
            Some(Value::Keyword(k)) => match k.to_lowercase().as_str() {
                "hidden" => Overflow::Hidden,
                "scroll" => Overflow::Scroll,
                "auto" => Overflow::Auto,
                _ => Overflow::Visible,
            },
            _ => Overflow::Visible,
        }
    }

    pub fn z_index(&self) -> i32 {
        match self.value("z-index") {
            Some(Value::Number(n)) => *n as i32,
            Some(Value::Length(n, crate::css::Unit::Px)) if *n == 0.0 => 0,
            _ => 0,
        }
    }

    pub fn opacity(&self) -> f32 {
        match self.value("opacity") {
            Some(Value::Number(n)) => n.clamp(0.0, 1.0),
            Some(Value::Length(n, crate::css::Unit::Px)) if *n == 0.0 => 0.0,
            Some(Value::Length(pct, crate::css::Unit::Percent)) => (*pct / 100.0).clamp(0.0, 1.0),
            Some(Value::Keyword(k)) => k.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    pub fn visibility_hidden(&self) -> bool {
        matches!(
            self.value("visibility"),
            Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("hidden") || k.eq_ignore_ascii_case("collapse")
        )
    }

    /// Resolves CSS `line-height` to pixels when explicitly specified (returns `None` for `normal` / unset).
    pub fn explicit_line_height(&self, font_size: f32) -> Option<f32> {
        let v = self.value("line-height")?;
        match v {
            Value::Number(mult) => Some((font_size * *mult).max(0.0)),
            Value::Length(pct, crate::css::Unit::Percent) => {
                Some((font_size * (*pct / 100.0)).max(0.0))
            }
            Value::Length(em, crate::css::Unit::Em) => Some((font_size * *em).max(0.0)),
            Value::Length(_, _) => Some(
                v.to_px_with_context(font_size, 1280.0, 720.0, font_size)
                    .max(0.0),
            ),
            Value::Keyword(k) => {
                let kt = k.trim();
                if kt.eq_ignore_ascii_case("normal") || kt.is_empty() {
                    None
                } else if let Ok(mult) = kt.parse::<f32>() {
                    Some((font_size * mult).max(0.0))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub fn lookup(&self, name: &str, fallback: &str) -> Value {
        self.value(name)
            .cloned()
            .unwrap_or_else(|| Value::Keyword(fallback.to_owned()))
    }

    pub fn color(&self) -> Color {
        self.value("color")
            .and_then(|v| v.to_color())
            .unwrap_or(Color::rgb(17, 24, 39))
    }

    pub fn background_color(&self) -> Option<Color> {
        self.value("background-color")
            .and_then(|v| v.to_color())
            .or_else(|| self.value("background").and_then(|v| v.to_color()))
    }
}

#[cfg(feature = "std")]
type RuleMap = std::collections::HashMap<String, Vec<usize>>;
#[cfg(not(feature = "std"))]
type RuleMap = BTreeMap<String, Vec<usize>>;

struct RuleIndex<'a> {
    stylesheet: &'a StyleSheet,
    by_id: RuleMap,
    by_class: RuleMap,
    by_tag: RuleMap,
    by_attr: RuleMap,
    universal: Vec<usize>,
    container_rules: Vec<usize>,
}

impl<'a> RuleIndex<'a> {
    fn new(stylesheet: &'a StyleSheet) -> Self {
        let mut by_id = RuleMap::default();
        let mut by_class = RuleMap::default();
        let mut by_tag = RuleMap::default();
        let mut by_attr = RuleMap::default();
        let mut universal: Vec<usize> = Vec::new();
        let mut container_rules: Vec<usize> = Vec::new();

        for (order, rule) in stylesheet.rules.iter().enumerate() {
            if rule.container_query.is_none()
                && rule
                    .declarations
                    .iter()
                    .any(|d| d.name == "container-type" || d.name == "container")
            {
                container_rules.push(order);
            }
            if !rule.complex_selectors.is_empty() {
                // If a rule has multiple selectors, index each unique bucket
                let mut added_univ = false;
                for sel in &rule.complex_selectors {
                    if let Some((rm, _)) = sel.parts.last() {
                        if let Some(ref id) = rm.id {
                            by_id.entry(id.clone()).or_default().push(order);
                        } else if let Some(cls) = rm.classes.first() {
                            by_class.entry(cls.clone()).or_default().push(order);
                        } else if let Some(ref tag) = rm.tag_name.as_ref().filter(|t| *t != "*") {
                            by_tag.entry((*tag).clone()).or_default().push(order);
                        } else if let Some(attr) = rm.attributes.first() {
                            by_attr.entry(attr.attr_name().to_ascii_lowercase()).or_default().push(order);
                        } else if !added_univ {
                            universal.push(order);
                            added_univ = true;
                        }
                    } else if !added_univ {
                        universal.push(order);
                        added_univ = true;
                    }
                }
            } else {
                let mut added_univ = false;
                for sel in &rule.selectors {
                    if let Some(ref id) = sel.id {
                        by_id.entry(id.clone()).or_default().push(order);
                    } else if let Some(cls) = sel.classes.first() {
                        by_class.entry(cls.clone()).or_default().push(order);
                    } else if let Some(ref tag) = sel.tag_name.as_ref().filter(|t| *t != "*") {
                        by_tag.entry((*tag).clone()).or_default().push(order);
                    } else if let Some(attr) = sel.attributes.first() {
                        by_attr.entry(attr.attr_name().to_ascii_lowercase()).or_default().push(order);
                    } else if !added_univ {
                        universal.push(order);
                        added_univ = true;
                    }
                }
            }
        }

        RuleIndex {
            stylesheet,
            by_id,
            by_class,
            by_tag,
            by_attr,
            universal,
            container_rules,
        }
    }

    fn candidate_orders(&self, elem: &crate::dom::ElementData) -> Vec<usize> {
        let mut cand_orders: Vec<usize> = Vec::with_capacity(64);
        cand_orders.extend_from_slice(&self.universal);
        if let Some(list) = self.by_tag.get(&elem.tag_name) {
            cand_orders.extend_from_slice(list);
        }
        if let Some(id) = elem.id() {
            if let Some(list) = self.by_id.get(id) {
                cand_orders.extend_from_slice(list);
            }
        }
        if !self.by_class.is_empty() {
            if let Some(cls_attr) = elem.get_attr("class") {
                for cls in cls_attr.split_ascii_whitespace() {
                    if let Some(list) = self.by_class.get(cls) {
                        cand_orders.extend_from_slice(list);
                    }
                }
            }
        }
        if !self.by_attr.is_empty() {
            for (k, _) in &elem.attributes {
                if let Some(list) = self.by_attr.get(k) {
                    cand_orders.extend_from_slice(list);
                } else if k.bytes().any(|b| b.is_ascii_uppercase()) {
                    if let Some(list) = self.by_attr.get(&k.to_ascii_lowercase()) {
                        cand_orders.extend_from_slice(list);
                    }
                }
            }
        }
        cand_orders.sort_unstable();
        cand_orders.dedup();
        cand_orders
    }
}

/// Returns the lowercase set of attribute names referenced by `[attr]` selectors in `stylesheet`.
pub fn stylesheet_attr_names(stylesheet: &StyleSheet) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for rule in &stylesheet.rules {
        for sel in &rule.complex_selectors {
            for (part, _) in &sel.parts {
                for attr in &part.attributes {
                    out.insert(attr.attr_name().to_ascii_lowercase());
                }
            }
        }
        for sel in &rule.selectors {
            for attr in &sel.attributes {
                out.insert(attr.attr_name().to_ascii_lowercase());
            }
        }
    }
    out
}

/// Builds a styled tree from an `ArenaDom` and a stylesheet with full cascade & inheritance.
pub fn build_style_tree<'a>(
    arena: &'a ArenaDom,
    stylesheet: &StyleSheet,
    parent_style: Option<&StyledNode<'a>>,
) -> StyledNode<'a> {
    let prof = std::env::var_os("AERO_PROFILE_RENDER").is_some();
    let t0 = std::time::Instant::now();
    let index = RuleIndex::new(stylesheet);
    if prof {
        eprintln!(
            "[prof] RuleIndex: {:.1}ms (rules={} univ={} id={} cls={} tag={} attr={})",
            t0.elapsed().as_secs_f64() * 1000.0,
            stylesheet.rules.len(),
            index.universal.len(),
            index.by_id.len(),
            index.by_class.len(),
            index.by_tag.len(),
            index.by_attr.len(),
        );
    }
    let init_fs = parent_style
        .and_then(|p| p.value("font-size"))
        .map(|v| v.to_px())
        .filter(|&v| v > 0.0)
        .unwrap_or(16.0);
    build_style_tree_inner(arena, arena.doc_id, &index, parent_style, init_fs, init_fs)
}

fn resolve_rem_in_value(val: &mut Value, root_fs: f32) {
    if let Value::Length(n, crate::css::Unit::Rem) = val {
        *val = Value::Length(*n * root_fs, crate::css::Unit::Px);
    }
}

fn build_style_tree_inner<'a>(
    arena: &'a ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
    parent_style: Option<&StyledNode<'a>>,
    root_font_size: f32,
    parent_font_size: f32,
) -> StyledNode<'a> {
    let node = arena.node(node_id);
    let is_inert_tag = node.element_data().is_some_and(|e| {
        e.tag_name.eq_ignore_ascii_case("script")
            || e.tag_name.eq_ignore_ascii_case("style")
            || e.tag_name.eq_ignore_ascii_case("meta")
            || e.tag_name.eq_ignore_ascii_case("link")
            || e.tag_name.eq_ignore_ascii_case("title")
            || e.tag_name.eq_ignore_ascii_case("base")
            || e.tag_name.eq_ignore_ascii_case("noscript")
            || e.tag_name.eq_ignore_ascii_case("template")
    });
    let mut specified_values = if is_inert_tag {
        vec![("display".to_owned(), Value::Keyword("none".to_owned()))]
    } else {
        match &node.node_type {
            NodeType::Element(_) => match_rules_in_tree(arena, node_id, index),
            _ => Vec::new(),
        }
    };

    // Presentational hints + inline style="..." attribute (beats normal author rules)
    if let Some(elem) = node.element_data() {
        if let Some(dir_attr) = elem.get_attr("dir") {
            let d = dir_attr.trim().to_ascii_lowercase();
            if d == "rtl" || d == "ltr" {
                set_property(
                    &mut specified_values,
                    "direction".to_owned(),
                    Value::Keyword(d),
                );
            }
        }
        if let Some(inline_css) = elem.get_attr("style") {
            let inline_decls = CssParser::parse_inline_declarations(inline_css);
            for decl in inline_decls {
                set_property(&mut specified_values, decl.name, decl.value);
            }
        }
    }

    // Inherit standard inheritable properties (with Quirks Mode table font reset)
    if let Some(parent) = parent_style {
        let is_quirks_table = arena.quirks_mode == crate::dom::QuirksMode::Quirks
            && node
                .tag_name()
                .is_some_and(|t| t.eq_ignore_ascii_case("table"));
        const INHERITED: &[&str] = &[
            "color",
            "direction",
            "font-size",
            "font-weight",
            "font-family",
            "font-style",
            "line-height",
            "text-align",
            "text-decoration",
            "text-overflow",
            "text-transform",
            "-webkit-line-clamp",
            "line-clamp",
            "letter-spacing",
            "white-space",
            "visibility",
            "cursor",
            "list-style-type",
            "fill",
            "stroke",
            "stroke-width",
        ];
        for prop in INHERITED {
            if is_quirks_table
                && matches!(
                    *prop,
                    "font-size"
                        | "font-weight"
                        | "font-family"
                        | "font-style"
                        | "line-height"
                        | "text-align"
                )
            {
                continue;
            }
            inherit_property(&mut specified_values, parent, prop);
        }
        if is_quirks_table {
            if !specified_values.iter().any(|(k, _)| k == "font-size") {
                set_property(
                    &mut specified_values,
                    "font-size".to_owned(),
                    Value::Length(16.0, crate::css::Unit::Px),
                );
            }
            if !specified_values.iter().any(|(k, _)| k == "line-height") {
                set_property(
                    &mut specified_values,
                    "line-height".to_owned(),
                    Value::Number(1.2),
                );
            }
        }
    }

    // Inherit ALL CSS custom properties (`--*`) across the entire ancestor chain via O(1) persistent Rc chain
    let has_local_vars = specified_values.iter().any(|(k, _)| k.starts_with("--"));
    let custom_props = if has_local_vars {
        let mut local = BTreeMap::new();
        for (k, v) in &specified_values {
            if k.starts_with("--") {
                local.insert(k.clone(), value_to_css_string(v));
            }
        }
        Rc::new(CustomPropsChain {
            local,
            parent: parent_style.map(|p| p.custom_props.clone()),
        })
    } else if let Some(parent) = parent_style {
        parent.custom_props.clone()
    } else {
        Rc::new(CustomPropsChain::default())
    };

    // Resolve `var(--name, fallback)`, `inherit`, and `currentColor`
    let has_var_or_kw = specified_values.iter().any(|(_, v)| {
        matches!(v, Value::Keyword(kw) if kw.contains("var(") || kw.eq_ignore_ascii_case("inherit") || kw.eq_ignore_ascii_case("currentcolor"))
    });
    if has_var_or_kw {
        resolve_variables_and_keywords(&mut specified_values, &custom_props, parent_style);
    }

    let is_html = node
        .tag_name()
        .is_some_and(|t| t.eq_ignore_ascii_case("html"));
    let mut elem_font_size = parent_font_size;
    if let Some((_, fs_val)) = specified_values.iter_mut().find(|(k, _)| k == "font-size") {
        let resolved_opt = match fs_val {
            Value::Length(n, crate::css::Unit::Px) => Some(*n),
            Value::Length(n, crate::css::Unit::Pt) => Some(*n * 1.3333334),
            Value::Length(n, crate::css::Unit::Em) => Some(*n * parent_font_size),
            Value::Length(n, crate::css::Unit::Percent) => Some(parent_font_size * (*n / 100.0)),
            Value::Length(n, crate::css::Unit::Rem) => {
                Some(*n * if is_html { 16.0 } else { root_font_size })
            }
            Value::Keyword(k) if k.eq_ignore_ascii_case("initial") => Some(16.0),
            Value::Keyword(k) if k.eq_ignore_ascii_case("unset") => Some(parent_font_size),
            _ => None,
        };
        if let Some(px) = resolved_opt {
            if px > 0.0 {
                elem_font_size = px;
                *fs_val = Value::Length(px, crate::css::Unit::Px);
            }
        }
    }
    let next_root_font_size = if is_html { elem_font_size } else { root_font_size };
    if (next_root_font_size - 16.0).abs() > f32::EPSILON {
        for (k, v) in specified_values.iter_mut() {
            if k != "font-size" {
                resolve_rem_in_value(v, next_root_font_size);
            }
        }
    }

    let pseudo_aspect_ratio = match &node.node_type {
        NodeType::Element(_) => match_pseudo_aspect_ratio(arena, node_id, index),
        _ => None,
    };

    let mut current_styled = StyledNode {
        arena,
        id: node_id,
        node,
        specified_values,
        custom_props,
        pseudo_aspect_ratio,
        is_pseudo: false,
        pseudo_text: None,
        children: Vec::new(),
    };

    let mut children = Vec::with_capacity(node.children.len() + 2);
    if matches!(node.node_type, NodeType::Element(_)) {
        if let Some(before) = build_pseudo_node(
            arena,
            node_id,
            node,
            &current_styled,
            index,
            "before",
            next_root_font_size,
            elem_font_size,
        ) {
            children.push(before);
        }
    }
    for &cid in &node.children {
        children.push(build_style_tree_inner(
            arena,
            cid,
            index,
            Some(&current_styled),
            next_root_font_size,
            elem_font_size,
        ));
    }
    if matches!(node.node_type, NodeType::Element(_)) {
        if let Some(after) = build_pseudo_node(
            arena,
            node_id,
            node,
            &current_styled,
            index,
            "after",
            next_root_font_size,
            elem_font_size,
        ) {
            children.push(after);
        }
    }

    current_styled.children = children;
    current_styled
}

fn set_property(values: &mut Vec<(String, Value)>, name: String, value: Value) {
    if let Some(pos) = values.iter().position(|(k, _)| k == &name) {
        values[pos] = (name, value);
    } else {
        values.push((name, value));
    }
}

fn inherit_property(values: &mut Vec<(String, Value)>, parent: &StyledNode, name: &str) {
    if !values.iter().any(|(k, _)| k == name) {
        if let Some(parent_val) = parent.value(name) {
            values.push((name.to_owned(), parent_val.clone()));
        }
    }
}

pub fn value_to_css_string(val: &Value) -> String {
    match val {
        Value::Keyword(s) | Value::Text(s) => s.clone(),
        Value::Number(n) => format!("{}", n),
        Value::Length(n, u) => match u {
            crate::css::Unit::Px => format!("{}px", n),
            crate::css::Unit::Percent => format!("{}%", n),
            crate::css::Unit::Rem => format!("{}rem", n),
            crate::css::Unit::Em => format!("{}em", n),
            _ => format!("{}px", val.to_px()),
        },
        Value::ColorValue(c) => {
            if c.a == 255 {
                format!("rgb({}, {}, {})", c.r, c.g, c.b)
            } else {
                format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, c.a as f32 / 255.0)
            }
        }
    }
}

fn resolve_variables_and_keywords(
    values: &mut Vec<(String, Value)>,
    custom_props: &CustomPropsChain,
    parent_style: Option<&StyledNode>,
) {
    let color_val = values
        .iter()
        .find(|(sk, _)| sk == "color")
        .map(|(_, v)| v.clone());
    let parent_color = parent_style.and_then(|p| p.value("color")).cloned();
    let mut unresolved_vars: Vec<String> = Vec::new();
    let mut extra_expanded: Vec<(String, Value)> = Vec::new();

    for (k, v) in values.iter_mut() {
        if let Value::Keyword(ref kw) = v {
            if kw.eq_ignore_ascii_case("inherit") {
                if let Some(parent) = parent_style {
                    if let Some(pv) = parent.value(k) {
                        *v = pv.clone();
                    }
                }
            } else if kw.eq_ignore_ascii_case("currentcolor") {
                let target = if k == "color" { &parent_color } else { &color_val };
                if let Some(ref cv) = target {
                    *v = cv.clone();
                }
            } else if kw.contains("var(") {
                if let Some(resolved) = resolve_var_expr_recursive(kw, custom_props, 0) {
                    let res_trim = resolved.trim();
                    if res_trim.eq_ignore_ascii_case("inherit") {
                        unresolved_vars.push(k.clone());
                    } else if res_trim.eq_ignore_ascii_case("currentcolor") {
                        let target = if k == "color" { &parent_color } else { &color_val };
                        if let Some(ref cv) = target {
                            *v = cv.clone();
                        } else {
                            unresolved_vars.push(k.clone());
                        }
                    } else {
                        *v = CssParser::parse_value_from_str(res_trim);
                        // Re-expand shorthands that originally contained var(...)
                        if matches!(
                            k.as_str(),
                            "padding"
                                | "margin"
                                | "inset"
                                | "margin-inline"
                                | "padding-inline"
                                | "margin-block"
                                | "padding-block"
                                | "border"
                                | "border-top"
                                | "border-right"
                                | "border-bottom"
                                | "border-left"
                                | "border-radius"
                                | "gap"
                                | "grid-gap"
                                | "background"
                                | "flex"
                                | "font"
                        ) {
                            let mut decls = Vec::new();
                            CssParser::expand_shorthands(k, res_trim, false, &mut decls);
                            for d in decls {
                                extra_expanded.push((d.name, d.value));
                            }
                        }
                    }
                } else {
                    // CSS Custom Properties §3.2: invalid at computed-value time ->
                    // unset this declaration so inherited properties inherit and others use initial.
                    unresolved_vars.push(k.clone());
                }
            }
        }
    }
    for (ek, ev) in extra_expanded {
        set_property(values, ek, ev);
    }
    if !unresolved_vars.is_empty() {
        values.retain(|(k, _)| !unresolved_vars.iter().any(|u| u == k));
        if let Some(parent) = parent_style {
            const INHERITED_SET: &[&str] = &[
                "color",
                "direction",
                "font-size",
                "font-weight",
                "font-family",
                "font-style",
                "line-height",
                "text-align",
                "text-decoration",
                "text-overflow",
                "text-transform",
                "letter-spacing",
                "white-space",
                "visibility",
                "cursor",
                "list-style-type",
            ];
            for u in &unresolved_vars {
                if INHERITED_SET.contains(&u.as_str()) {
                    inherit_property(values, parent, u);
                }
            }
        }
    }
}

fn resolve_var_expr_recursive(
    expr: &str,
    vars: &CustomPropsChain,
    depth: u8,
) -> Option<String> {
    if depth > 8 {
        return None;
    }
    if !expr.contains("var(") {
        return Some(expr.to_owned());
    }
    let mut out = String::with_capacity(expr.len());
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if expr[i..].starts_with("var(") {
            let start = i + 4;
            let mut pdepth = 1usize;
            let mut j = start;
            while j < bytes.len() && pdepth > 0 {
                if bytes[j] == b'(' {
                    pdepth += 1;
                } else if bytes[j] == b')' {
                    pdepth -= 1;
                    if pdepth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            if pdepth != 0 {
                return None;
            }
            let inner = &expr[start..j];
            // Split on first top-level comma
            let mut cdepth = 0usize;
            let mut comma_pos = None;
            for (ci, cb) in inner.bytes().enumerate() {
                if cb == b'(' {
                    cdepth += 1;
                } else if cb == b')' && cdepth > 0 {
                    cdepth -= 1;
                } else if cb == b',' && cdepth == 0 {
                    comma_pos = Some(ci);
                    break;
                }
            }
            let (var_name, fallback) = match comma_pos {
                Some(cp) => (inner[..cp].trim(), Some(inner[cp + 1..].trim())),
                None => (inner.trim(), None),
            };
            let replacement = if let Some(raw_val) = vars.get(var_name) {
                resolve_var_expr_recursive(raw_val, vars, depth + 1)?
            } else {
                let fb = fallback?;
                resolve_var_expr_recursive(fb, vars, depth + 1)?
            };
            out.push_str(&replacement);
            i = j + 1;
        } else {
            let ch = expr[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Some(out)
}

fn match_pseudo_aspect_ratio(
    arena: &ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
) -> Option<f32> {
    let elem = arena.element_data(node_id)?;
    let cand_orders = index.candidate_orders(elem);
    let mut best_spec: Option<Specificity> = None;
    let mut best_ar: Option<f32> = None;
    for order in cand_orders {
        let rule = &index.stylesheet.rules[order];
        let mut matched_spec: Option<Specificity> = None;
        if !rule.complex_selectors.is_empty() {
            for sel in &rule.complex_selectors {
                if let Some((rightmost, _)) = sel.parts.last() {
                    if !matches!(rightmost.pseudo_element.as_deref(), Some("before" | "after")) {
                        continue;
                    }
                    let mut stripped = rightmost.clone();
                    stripped.pseudo_element = None;
                    if stripped.matches(elem) {
                        let spec = sel.specificity();
                        if matched_spec.is_none_or(|b| spec > b) {
                            matched_spec = Some(spec);
                        }
                    }
                }
            }
        } else {
            for sel in &rule.selectors {
                if !matches!(sel.pseudo_element.as_deref(), Some("before" | "after")) {
                    continue;
                }
                let mut stripped = sel.clone();
                stripped.pseudo_element = None;
                if stripped.matches(elem) {
                    let spec = sel.specificity();
                    if matched_spec.is_none_or(|b| spec > b) {
                        matched_spec = Some(spec);
                    }
                }
            }
        }
        if let Some(spec) = matched_spec {
            let mut pad_pct: Option<f32> = None;
            for decl in &rule.declarations {
                if matches!(decl.name.as_str(), "padding-top" | "padding-bottom") {
                    if let Value::Length(pct, crate::css::Unit::Percent) = decl.value {
                        if pct > 0.0 {
                            pad_pct = Some(pct);
                        }
                    }
                }
            }
            if let Some(pct) = pad_pct {
                if best_spec.is_none_or(|b| spec >= b) {
                    best_spec = Some(spec);
                    best_ar = Some(100.0 / pct);
                }
            }
        }
    }
    best_ar
}

fn extract_pseudo_content(val: &Value, elem: Option<&crate::dom::ElementData>) -> Option<String> {
    let raw = match val {
        Value::Text(s) => return Some(s.clone()),
        Value::Keyword(s) => s.trim(),
        _ => return None,
    };
    if raw.eq_ignore_ascii_case("none") || raw.eq_ignore_ascii_case("normal") {
        return None;
    }
    if let Some(attr_name) = raw
        .strip_prefix("attr(")
        .and_then(|s| s.strip_suffix(')'))
        .map(str::trim)
    {
        return Some(
            elem.and_then(|e| e.get_attr(attr_name))
                .unwrap_or("")
                .to_owned(),
        );
    }
    let unquoted = if (raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2)
        || (raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2)
    {
        &raw[1..raw.len() - 1]
    } else {
        raw
    };
    // Decode common CSS string escapes (e.g. \00b7, \2022, \A)
    let mut out = String::with_capacity(unquoted.len());
    let mut chars = unquoted.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let mut hex = String::new();
            while hex.len() < 6 {
                if let Some(&nc) = chars.peek() {
                    if nc.is_ascii_hexdigit() {
                        hex.push(nc);
                        chars.next();
                        continue;
                    }
                }
                break;
            }
            if !hex.is_empty() {
                if matches!(chars.peek(), Some(&' ')) {
                    chars.next();
                }
                if let Some(decoded) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(decoded);
                    continue;
                }
            }
            if let Some(nc) = chars.next() {
                out.push(nc);
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn build_pseudo_node<'a>(
    arena: &'a ArenaDom,
    node_id: NodeId,
    node: &'a ArenaNode,
    parent_styled: &StyledNode<'a>,
    index: &RuleIndex<'_>,
    which: &str,
    root_font_size: f32,
    parent_font_size: f32,
) -> Option<StyledNode<'a>> {
    let mut specified_values = match_rules_in_tree_impl(arena, node_id, index, Some(which));
    if specified_values.is_empty() {
        return None;
    }
    resolve_variables_and_keywords(
        &mut specified_values,
        &parent_styled.custom_props,
        Some(parent_styled),
    );
    let content_val = specified_values
        .iter()
        .find(|(k, _)| k == "content")
        .map(|(_, v)| v)?;
    let text = extract_pseudo_content(content_val, node.element_data())?;

    const INHERITED: &[&str] = &[
        "color",
        "direction",
        "font-size",
        "font-weight",
        "font-family",
        "font-style",
        "line-height",
        "text-align",
        "text-decoration",
        "text-transform",
        "letter-spacing",
        "white-space",
        "visibility",
        "cursor",
    ];
    for prop in INHERITED {
        inherit_property(&mut specified_values, parent_styled, prop);
    }
    let mut elem_font_size = parent_font_size;
    if let Some((_, fs_val)) = specified_values.iter_mut().find(|(k, _)| k == "font-size") {
        let resolved_opt = match fs_val {
            Value::Length(n, crate::css::Unit::Px) => Some(*n),
            Value::Length(n, crate::css::Unit::Em) => Some(*n * parent_font_size),
            Value::Length(n, crate::css::Unit::Percent) => Some(parent_font_size * (*n / 100.0)),
            Value::Length(n, crate::css::Unit::Rem) => Some(*n * root_font_size),
            _ => None,
        };
        if let Some(px) = resolved_opt {
            if px > 0.0 {
                elem_font_size = px;
                *fs_val = Value::Length(px, crate::css::Unit::Px);
            }
        }
    }
    if (root_font_size - 16.0).abs() > f32::EPSILON {
        for (k, v) in specified_values.iter_mut() {
            if k != "font-size" {
                resolve_rem_in_value(v, root_font_size);
            }
        }
    }
    let _ = elem_font_size;

    Some(StyledNode {
        arena,
        id: node_id,
        node,
        specified_values,
        custom_props: Rc::clone(&parent_styled.custom_props),
        pseudo_aspect_ratio: None,
        is_pseudo: true,
        pseudo_text: Some(text),
        children: Vec::new(),
    })
}

fn match_rules_in_tree(
    arena: &ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
) -> Vec<(String, Value)> {
    match_rules_in_tree_impl(arena, node_id, index, None)
}

fn match_rules_in_tree_impl(
    arena: &ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
    pseudo_target: Option<&str>,
) -> Vec<(String, Value)> {
    let Some(elem) = arena.element_data(node_id) else {
        return Vec::new();
    };

    let cand_orders = index.candidate_orders(elem);

    let mut matched_rules: Vec<MatchedRule> = Vec::new();

    for order in cand_orders {
        let rule = &index.stylesheet.rules[order];
        let mut best_spec: Option<Specificity> = None;
        if !rule.complex_selectors.is_empty() {
            for sel in &rule.complex_selectors {
                if let Some((rightmost, _)) = sel.parts.last() {
                    if rightmost.pseudo_element.as_deref() != pseudo_target {
                        continue;
                    }
                    if let Some(ref tag) = rightmost.tag_name {
                        if tag != "*" && !elem.tag_name.eq_ignore_ascii_case(tag) {
                            continue;
                        }
                    }
                    if let Some(ref id) = rightmost.id {
                        if elem.id() != Some(id.as_str()) {
                            continue;
                        }
                    }
                    if let Some(cls) = rightmost.classes.first() {
                        if !elem.classes().iter().any(|&c| c == cls) {
                            continue;
                        }
                    }
                } else if pseudo_target.is_some() {
                    continue;
                }
                let matched = if pseudo_target.is_some() {
                    let mut stripped = sel.clone();
                    if let Some((rm, _)) = stripped.parts.last_mut() {
                        rm.pseudo_element = None;
                    }
                    stripped.matches_in_dom(arena, node_id.0 as usize)
                } else {
                    sel.matches_in_dom(arena, node_id.0 as usize)
                };
                if matched {
                    let spec = sel.specificity();
                    if best_spec.is_none_or(|b| spec > b) {
                        best_spec = Some(spec);
                    }
                }
            }
        } else {
            for sel in &rule.selectors {
                if sel.pseudo_element.as_deref() != pseudo_target {
                    continue;
                }
                let matched = if pseudo_target.is_some() {
                    let mut stripped = sel.clone();
                    stripped.pseudo_element = None;
                    stripped.matches(elem)
                } else {
                    sel.matches(elem)
                };
                if matched {
                    let spec = sel.specificity();
                    if best_spec.is_none_or(|b| spec > b) {
                        best_spec = Some(spec);
                    }
                }
            }
        }
        if let Some(specificity) = best_spec {
            if let Some((ref req_name, ref cquery)) = rule.container_query {
                if !eval_container_query_for_node(arena, node_id, index, req_name.as_deref(), cquery) {
                    continue;
                }
            }
            let scope_prox = if let Some((ref root_sels, ref limit_sels)) = rule.scope {
                match match_scope_proximity(arena, node_id.0 as usize, root_sels, limit_sels.as_deref()) {
                    Some(dist) => dist,
                    None => continue,
                }
            } else {
                usize::MAX
            };
            let layer_rank = match rule.layer.as_deref() {
                None => usize::MAX,
                Some(name) => index
                    .stylesheet
                    .layer_order
                    .iter()
                    .position(|l| l == name)
                    .unwrap_or(index.stylesheet.layer_order.len()),
            };
            matched_rules.push(MatchedRule {
                layer_rank,
                specificity,
                scope_proximity: scope_prox,
                order,
                rule,
            });
        }
    }

    // Sort normal rules by (layer_rank, specificity, closer scope_proximity, source order)
    matched_rules.sort_by(|a, b| {
        a.layer_rank
            .cmp(&b.layer_rank)
            .then(a.specificity.cmp(&b.specificity))
            .then(b.scope_proximity.cmp(&a.scope_proximity))
            .then(a.order.cmp(&b.order))
    });

    let mut normal_values: Vec<(String, Value)> = Vec::new();
    let mut important_rules: Vec<MatchedRule<'_>> = Vec::new();

    // Cascade order:
    // 1. User-Agent normal rules
    for matched in &matched_rules {
        if !matched.rule.is_ua {
            continue;
        }
        for decl in &matched.rule.declarations {
            if !decl.important {
                set_property(&mut normal_values, decl.name.clone(), decl.value.clone());
            }
        }
    }

    // 2. HTML Standard §15 presentational hints (beat UA defaults, lose to author CSS)
    if pseudo_target.is_none() {
        apply_presentational_hints(arena, node_id, elem, &mut normal_values);
    }

    // 3. Author normal rules (and collect all `!important` rules)
    for matched in matched_rules {
        let mut has_important = false;
        for decl in &matched.rule.declarations {
            if decl.important {
                has_important = true;
            } else if !matched.rule.is_ua {
                set_property(&mut normal_values, decl.name.clone(), decl.value.clone());
            }
        }
        if has_important {
            important_rules.push(matched);
        }
    }

    // `!important` reverses layer priority (earlier layers beat later layers & unlayered)
    important_rules.sort_by(|a, b| {
        b.layer_rank
            .cmp(&a.layer_rank)
            .then(a.specificity.cmp(&b.specificity))
            .then(a.order.cmp(&b.order))
    });
    for matched in important_rules {
        for decl in &matched.rule.declarations {
            if decl.important {
                set_property(&mut normal_values, decl.name.clone(), decl.value.clone());
            }
        }
    }

    normal_values
}

fn match_scope_proximity(
    arena: &ArenaDom,
    node_idx: usize,
    root_sels: &[crate::css::ComplexSelector],
    limit_sels: Option<&[crate::css::ComplexSelector]>,
) -> Option<usize> {
    let mut cur = Some(node_idx);
    let mut dist = 0usize;
    let mut chain = Vec::new();
    while let Some(nid) = cur {
        if root_sels.iter().any(|s| s.matches_in_dom(arena, nid)) {
            if let Some(limits) = limit_sels {
                // Ensure no node strictly inside the scope root (and up to elem) matches the limit.
                let hit_limit = chain
                    .iter()
                    .any(|&inner_id| limits.iter().any(|ls| ls.matches_in_dom(arena, inner_id)));
                if hit_limit {
                    return None;
                }
            }
            return Some(dist);
        }
        chain.push(nid);
        dist += 1;
        cur = arena.nodes.get(nid).and_then(|n| n.parent).map(|p| p.0 as usize);
    }
    None
}

struct MatchedRule<'a> {
    layer_rank: usize,
    specificity: Specificity,
    scope_proximity: usize,
    order: usize,
    rule: &'a Rule,
}

fn eval_container_query_for_node(
    arena: &ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
    req_name: Option<&str>,
    query: &str,
) -> bool {
    let mut cur = arena.get(node_id).and_then(|n| n.parent);
    while let Some(anc_id) = cur {
        let Some(anc_node) = arena.get(anc_id) else {
            break;
        };
        if let NodeType::Element(ref anc_el) = anc_node.node_type {
            let inline_has_container = anc_el
                .get_attr("style")
                .is_some_and(|s| s.contains("container"));
            if index.container_rules.is_empty() && !inline_has_container {
                cur = anc_node.parent;
                continue;
            }

            let mut ctype: Option<String> = None;
            let mut cname: Option<String> = None;
            let mut width_px: Option<f32> = None;
            let mut max_width_px: Option<f32> = None;
            let mut height_px: Option<f32> = None;

            let rule_matches_anc = |rule: &crate::css::Rule| -> bool {
                if !rule.complex_selectors.is_empty() {
                    rule.complex_selectors
                        .iter()
                        .any(|s| s.matches_in_dom(arena, anc_id.0 as usize))
                } else {
                    rule.selectors.iter().any(|s| s.matches(anc_el))
                }
            };

            let mut maybe_container = inline_has_container;
            if !index.container_rules.is_empty() {
                for &order in &index.container_rules {
                    let rule = &index.stylesheet.rules[order];
                    if rule_matches_anc(rule) {
                        maybe_container = true;
                        break;
                    }
                }
            }
            if !maybe_container {
                cur = anc_node.parent;
                continue;
            }

            let mut apply_decl = |d: &crate::css::Declaration| {
                let prop = d.name.as_str();
                match prop {
                    "container-type" => {
                        if let Value::Keyword(ref k) = d.value {
                            ctype = Some(k.clone());
                        }
                    }
                    "container-name" => {
                        if let Value::Keyword(ref k) | Value::Text(ref k) = d.value {
                            cname = Some(k.clone());
                        }
                    }
                    "container" => {
                        if let Value::Keyword(ref k) | Value::Text(ref k) = d.value {
                            if let Some((n, t)) = k.split_once('/') {
                                cname = Some(n.trim().to_owned());
                                ctype = Some(t.trim().to_owned());
                            } else {
                                ctype = Some(k.trim().to_owned());
                            }
                        }
                    }
                    "width" => {
                        if let Value::Length(v, crate::css::Unit::Px) = d.value {
                            width_px = Some(v);
                        }
                    }
                    "max-width" => {
                        if let Value::Length(v, crate::css::Unit::Px) = d.value {
                            max_width_px = Some(v);
                        }
                    }
                    "height" => {
                        if let Value::Length(v, crate::css::Unit::Px) = d.value {
                            height_px = Some(v);
                        }
                    }
                    _ => {}
                }
            };

            for order in index.candidate_orders(anc_el) {
                let rule = &index.stylesheet.rules[order];
                if rule.container_query.is_some() {
                    continue;
                }
                if rule_matches_anc(rule) {
                    for d in &rule.declarations {
                        apply_decl(d);
                    }
                }
            }
            if let Some(style_attr) = anc_el.get_attr("style") {
                for d in CssParser::new(style_attr).parse_declarations() {
                    apply_decl(&d);
                }
            }

            let is_container = ctype.as_deref().is_some_and(|t| {
                let tl = t.trim().to_ascii_lowercase();
                tl == "inline-size" || tl == "size"
            });
            if is_container {
                let name_ok = match req_name {
                    None => true,
                    Some(req) => cname
                        .as_deref()
                        .is_some_and(|cn| cn.split_whitespace().any(|tok| tok == req)),
                };
                if name_ok {
                    let cw = width_px.or(max_width_px).unwrap_or(800.0);
                    let ch = height_px.unwrap_or(600.0);
                    return eval_container_cond(query, cw, ch);
                }
            }
        }
        cur = anc_node.parent;
    }
    false
}

fn eval_container_cond(query: &str, cw: f32, ch: f32) -> bool {
    let parse_px = |s: &str| -> Option<f32> {
        let t = s.trim().trim_end_matches("px").trim();
        t.parse::<f32>().ok()
    };
    for part in query.split(" and ") {
        let p = part.trim().trim_start_matches('(').trim_end_matches(')').trim();
        if let Some((k, v)) = p.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let Some(px) = parse_px(v) else { return false; };
            let ok = match kl.as_str() {
                "min-width" | "min-inline-size" => cw >= px,
                "max-width" | "max-inline-size" => cw <= px,
                "min-height" | "min-block-size" => ch >= px,
                "max-height" | "max-block-size" => ch <= px,
                "width" | "inline-size" => (cw - px).abs() < 0.5,
                _ => true,
            };
            if !ok {
                return false;
            }
        } else if let Some((k, v)) = p.split_once(">=") {
            let kl = k.trim().to_ascii_lowercase();
            let Some(px) = parse_px(v) else { return false; };
            let val = if kl.contains("height") || kl.contains("block") { ch } else { cw };
            if val < px {
                return false;
            }
        } else if let Some((k, v)) = p.split_once("<=") {
            let kl = k.trim().to_ascii_lowercase();
            let Some(px) = parse_px(v) else { return false; };
            let val = if kl.contains("height") || kl.contains("block") { ch } else { cw };
            if val > px {
                return false;
            }
        }
    }
    true
}

fn parse_html_dimension(raw: &str, allow_zero: bool) -> Option<Value> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(pct_str) = s.strip_suffix('%') {
        let val = pct_str.trim().parse::<f32>().ok()?;
        if val > 0.0 || (allow_zero && val >= 0.0) {
            return Some(Value::Length(val, crate::css::Unit::Percent));
        }
        return None;
    }
    let num_str = s.trim_end_matches("px").trim();
    let val = num_str.parse::<f32>().ok()?;
    if val > 0.0 || (allow_zero && val >= 0.0) {
        Some(Value::Length(val, crate::css::Unit::Px))
    } else {
        None
    }
}

fn parse_legacy_html_color(raw: &str) -> Option<crate::css::Color> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(c) = crate::css::Color::parse(s) {
        return Some(c);
    }
    // Legacy HTML allows bare 6-digit hex without `#`
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        return crate::css::Color::parse(&format!("#{s}"));
    }
    None
}

fn find_ancestor_table<'a>(
    arena: &'a ArenaDom,
    node_id: NodeId,
) -> Option<&'a crate::dom::ElementData> {
    let mut cur = arena.get(node_id).and_then(|n| n.parent);
    for _ in 0..4 {
        let nid = cur?;
        let n = arena.get(nid)?;
        if let Some(el) = n.element_data() {
            if el.tag_name.eq_ignore_ascii_case("table") {
                return Some(el);
            }
            if !matches!(
                el.tag_name.to_ascii_lowercase().as_str(),
                "tr" | "tbody" | "thead" | "tfoot"
            ) {
                return None;
            }
        }
        cur = n.parent;
    }
    None
}

fn find_ancestor_body<'a>(
    arena: &'a ArenaDom,
    node_id: NodeId,
) -> Option<&'a crate::dom::ElementData> {
    let mut cur = arena.get(node_id).and_then(|n| n.parent);
    while let Some(nid) = cur {
        let n = arena.get(nid)?;
        if let Some(el) = n.element_data() {
            if el.tag_name.eq_ignore_ascii_case("body") {
                return Some(el);
            }
        }
        cur = n.parent;
    }
    None
}

/// Applies HTML Standard §15 presentational hints at specificity 0 (after UA rules, before author CSS).
fn apply_presentational_hints(
    arena: &ArenaDom,
    node_id: NodeId,
    elem: &crate::dom::ElementData,
    normal_values: &mut Vec<(String, Value)>,
) {
    let tag = elem.tag_name.to_ascii_lowercase();

    // `bgcolor` on body, table, tr, td, th
    if matches!(tag.as_str(), "body" | "table" | "tr" | "td" | "th") {
        if let Some(bg) = elem.get_attr("bgcolor").and_then(parse_legacy_html_color) {
            set_property(normal_values, "background-color".to_owned(), Value::ColorValue(bg));
        }
    }

    // `background` attribute on body, table, td, th
    if matches!(tag.as_str(), "body" | "table" | "td" | "th") {
        if let Some(bg_url) = elem.get_attr("background").map(str::trim).filter(|s| !s.is_empty()) {
            set_property(
                normal_values,
                "background-image".to_owned(),
                Value::Keyword(format!("url({bg_url})")),
            );
        }
    }

    // `text` on body -> color; `link` on body -> inherited by `<a>`
    if tag == "body" {
        if let Some(c) = elem.get_attr("text").and_then(parse_legacy_html_color) {
            set_property(normal_values, "color".to_owned(), Value::ColorValue(c));
        }
    } else if tag == "a" {
        if let Some(body) = find_ancestor_body(arena, node_id) {
            if let Some(c) = body.get_attr("link").and_then(parse_legacy_html_color) {
                set_property(normal_values, "color".to_owned(), Value::ColorValue(c));
            }
        }
    }

    // `<font color size face>`
    if tag == "font" {
        if let Some(c) = elem.get_attr("color").and_then(parse_legacy_html_color) {
            set_property(normal_values, "color".to_owned(), Value::ColorValue(c));
        }
        if let Some(face) = elem.get_attr("face").map(str::trim).filter(|s| !s.is_empty()) {
            set_property(
                normal_values,
                "font-family".to_owned(),
                Value::Keyword(face.to_owned()),
            );
        }
        if let Some(size_raw) = elem.get_attr("size").map(str::trim) {
            let level: i32 = if let Some(rel) = size_raw.strip_prefix('+') {
                3 + rel.trim().parse::<i32>().unwrap_or(0)
            } else if let Some(rel) = size_raw.strip_prefix('-') {
                3 - rel.trim().parse::<i32>().unwrap_or(0)
            } else {
                size_raw.parse::<i32>().unwrap_or(3)
            };
            let px = match level.clamp(1, 7) {
                1 => 10.0,
                2 => 13.0,
                3 => 16.0,
                4 => 18.0,
                5 => 24.0,
                6 => 32.0,
                _ => 48.0,
            };
            set_property(
                normal_values,
                "font-size".to_owned(),
                Value::Length(px, crate::css::Unit::Px),
            );
        }
    }

    // `<hr color size width align>`
    if tag == "hr" {
        if let Some(c) = elem.get_attr("color").and_then(parse_legacy_html_color) {
            set_property(normal_values, "border-color".to_owned(), Value::ColorValue(c));
            set_property(normal_values, "background-color".to_owned(), Value::ColorValue(c));
        }
        if let Some(sz) = elem.get_attr("size").and_then(|s| s.trim().parse::<f32>().ok()) {
            if sz > 0.0 {
                set_property(
                    normal_values,
                    "height".to_owned(),
                    Value::Length(sz, crate::css::Unit::Px),
                );
            }
        }
    }

    // `<br clear="left|right|all|both">`
    if tag == "br" {
        if let Some(cl) = elem.get_attr("clear").map(|s| s.trim().to_ascii_lowercase()) {
            let mapped = match cl.as_str() {
                "left" => Some("left"),
                "right" => Some("right"),
                "all" | "both" => Some("both"),
                _ => None,
            };
            if let Some(m) = mapped {
                set_property(normal_values, "clear".to_owned(), Value::Keyword(m.to_owned()));
            }
        }
    }

    // `width` & `height` attributes on replaced/table/hr elements
    if matches!(
        tag.as_str(),
        "table" | "td" | "th" | "tr" | "col" | "colgroup" | "img" | "video" | "canvas" | "iframe" | "hr"
    ) {
        if let Some(w) = elem.get_attr("width").and_then(|s| parse_html_dimension(s, false)) {
            set_property(normal_values, "width".to_owned(), w);
        }
    }
    if matches!(
        tag.as_str(),
        "table" | "td" | "th" | "tr" | "img" | "video" | "canvas" | "iframe"
    ) {
        if let Some(h) = elem.get_attr("height").and_then(|s| parse_html_dimension(s, false)) {
            set_property(normal_values, "height".to_owned(), h);
        }
    }

    // `hspace` / `vspace` on img, table, iframe, object
    if matches!(tag.as_str(), "img" | "table" | "iframe" | "object") {
        if let Some(hs) = elem.get_attr("hspace").and_then(|s| parse_html_dimension(s, true)) {
            set_property(normal_values, "margin-left".to_owned(), hs.clone());
            set_property(normal_values, "margin-right".to_owned(), hs);
        }
        if let Some(vs) = elem.get_attr("vspace").and_then(|s| parse_html_dimension(s, true)) {
            set_property(normal_values, "margin-top".to_owned(), vs.clone());
            set_property(normal_values, "margin-bottom".to_owned(), vs);
        }
    }

    // `align` attribute
    if let Some(align) = elem.get_attr("align").map(|s| s.trim().to_ascii_lowercase()) {
        match tag.as_str() {
            "table" => match align.as_str() {
                "center" => {
                    set_property(normal_values, "margin-left".to_owned(), Value::Keyword("auto".to_owned()));
                    set_property(normal_values, "margin-right".to_owned(), Value::Keyword("auto".to_owned()));
                }
                "left" => {
                    set_property(normal_values, "float".to_owned(), Value::Keyword("left".to_owned()));
                }
                "right" => {
                    set_property(normal_values, "float".to_owned(), Value::Keyword("right".to_owned()));
                }
                _ => {}
            },
            "img" | "iframe" => match align.as_str() {
                "left" => {
                    set_property(normal_values, "float".to_owned(), Value::Keyword("left".to_owned()));
                }
                "right" => {
                    set_property(normal_values, "float".to_owned(), Value::Keyword("right".to_owned()));
                }
                "top" | "middle" | "bottom" => {
                    set_property(normal_values, "vertical-align".to_owned(), Value::Keyword(align));
                }
                _ => {}
            },
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "td" | "th" | "tr"
            | "thead" | "tbody" | "tfoot" | "caption" => {
                if matches!(align.as_str(), "left" | "right" | "center" | "justify") {
                    set_property(normal_values, "text-align".to_owned(), Value::Keyword(align));
                }
            }
            _ => {}
        }
    }

    // `valign` on table parts
    if matches!(tag.as_str(), "tr" | "td" | "th" | "thead" | "tbody" | "tfoot") {
        if let Some(valign) = elem.get_attr("valign").map(|s| s.trim().to_ascii_lowercase()) {
            if matches!(valign.as_str(), "top" | "middle" | "bottom" | "baseline") {
                set_property(normal_values, "vertical-align".to_owned(), Value::Keyword(valign));
            }
        }
    }

    // `nowrap` on td/th
    if matches!(tag.as_str(), "td" | "th") && elem.get_attr("nowrap").is_some() {
        set_property(
            normal_values,
            "white-space".to_owned(),
            Value::Keyword("nowrap".to_owned()),
        );
    }

    // `cellspacing` & `border` on `table`
    if tag == "table" {
        if let Some(cs) = elem.get_attr("cellspacing").and_then(|s| parse_html_dimension(s, true)) {
            set_property(normal_values, "border-spacing".to_owned(), cs);
        }
        if let Some(b_raw) = elem.get_attr("border") {
            let b_px = if b_raw.trim().is_empty() {
                1.0
            } else {
                b_raw.trim().parse::<f32>().unwrap_or(0.0)
            };
            if b_px > 0.0 {
                let len = Value::Length(b_px, crate::css::Unit::Px);
                for side in ["border-top-width", "border-right-width", "border-bottom-width", "border-left-width"] {
                    set_property(normal_values, side.to_owned(), len.clone());
                }
                for side in ["border-top-style", "border-right-style", "border-bottom-style", "border-left-style"] {
                    set_property(normal_values, side.to_owned(), Value::Keyword("outset".to_owned()));
                }
            }
        }
    }

    // `cellpadding` & `border` inherited from ancestor `table` onto `td`/`th`
    if matches!(tag.as_str(), "td" | "th") {
        if let Some(table_el) = find_ancestor_table(arena, node_id) {
            if let Some(cp) = table_el
                .get_attr("cellpadding")
                .and_then(|s| parse_html_dimension(s, true))
            {
                for side in ["padding-top", "padding-right", "padding-bottom", "padding-left"] {
                    set_property(normal_values, side.to_owned(), cp.clone());
                }
            }
            if let Some(b_raw) = table_el.get_attr("border") {
                let b_px = if b_raw.trim().is_empty() {
                    1.0
                } else {
                    b_raw.trim().parse::<f32>().unwrap_or(0.0)
                };
                if b_px > 0.0 {
                    let len = Value::Length(1.0, crate::css::Unit::Px);
                    for side in ["border-top-width", "border-right-width", "border-bottom-width", "border-left-width"] {
                        set_property(normal_values, side.to_owned(), len.clone());
                    }
                    for side in ["border-top-style", "border-right-style", "border-bottom-style", "border-left-style"] {
                        set_property(normal_values, side.to_owned(), Value::Keyword("inset".to_owned()));
                    }
                }
            }
        }
    }
}
