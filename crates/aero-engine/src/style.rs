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

/// A node in the computed style tree.
#[derive(Debug, Clone)]
pub struct StyledNode<'a> {
    pub arena: &'a ArenaDom,
    pub id: NodeId,
    pub node: &'a ArenaNode,
    pub specified_values: Vec<(String, Value)>,
    pub custom_props: Rc<BTreeMap<String, String>>,
    pub children: Vec<StyledNode<'a>>,
}

impl<'a> StyledNode<'a> {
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
                        "head" | "title" | "meta" | "link" | "style" | "script" | "template" | "noscript" => {
                            Display::None
                        }
                        "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header"
                        | "footer" | "section" | "article" | "nav" | "main" | "aside" | "ul"
                        | "ol" | "li" | "dl" | "dt" | "dd" | "form" | "fieldset" | "figure"
                        | "figcaption" | "pre" | "blockquote" | "hr" | "html" | "body"
                        | "address" | "details" | "summary" => Display::Block,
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
    universal: Vec<usize>,
    container_rules: Vec<usize>,
}

impl<'a> RuleIndex<'a> {
    fn new(stylesheet: &'a StyleSheet) -> Self {
        let mut by_id = RuleMap::default();
        let mut by_class = RuleMap::default();
        let mut by_tag = RuleMap::default();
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
                        } else if let Some(ref tag) = rm.tag_name {
                            if tag != "*" {
                                by_tag.entry(tag.clone()).or_default().push(order);
                            } else if !added_univ {
                                universal.push(order);
                                added_univ = true;
                            }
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
                    } else if let Some(ref tag) = sel.tag_name {
                        if tag != "*" {
                            by_tag.entry(tag.clone()).or_default().push(order);
                        } else if !added_univ {
                            universal.push(order);
                            added_univ = true;
                        }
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
            universal,
            container_rules,
        }
    }

    fn candidate_orders(&self, elem: &crate::dom::ElementData) -> Vec<usize> {
        let mut cand_orders: Vec<usize> = Vec::with_capacity(64);
        cand_orders.extend_from_slice(&self.universal);
        if let Some(list) = self.by_tag.get(&elem.tag_name.to_lowercase()) {
            cand_orders.extend_from_slice(list);
        }
        if let Some(id) = elem.id() {
            if let Some(list) = self.by_id.get(id) {
                cand_orders.extend_from_slice(list);
            }
        }
        if !self.by_class.is_empty() {
            for cls in elem.classes() {
                if let Some(list) = self.by_class.get(cls) {
                    cand_orders.extend_from_slice(list);
                }
            }
        }
        cand_orders.sort_unstable();
        cand_orders.dedup();
        cand_orders
    }
}

/// Builds a styled tree from an `ArenaDom` and a stylesheet with full cascade & inheritance.
pub fn build_style_tree<'a>(
    arena: &'a ArenaDom,
    stylesheet: &StyleSheet,
    parent_style: Option<&StyledNode<'a>>,
) -> StyledNode<'a> {
    let index = RuleIndex::new(stylesheet);
    build_style_tree_inner(arena, arena.doc_id, &index, parent_style)
}

fn build_style_tree_inner<'a>(
    arena: &'a ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
    parent_style: Option<&StyledNode<'a>>,
) -> StyledNode<'a> {
    let node = arena.node(node_id);
    let mut specified_values = match &node.node_type {
        NodeType::Element(_) => match_rules_in_tree(arena, node_id, index),
        _ => Vec::new(),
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

    // Inherit standard inheritable properties
    if let Some(parent) = parent_style {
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
            "letter-spacing",
            "white-space",
            "visibility",
            "cursor",
            "list-style-type",
        ];
        for prop in INHERITED {
            inherit_property(&mut specified_values, parent, prop);
        }
    }

    // Inherit ALL CSS custom properties (`--*`) across the entire ancestor chain via copy-on-write Rc
    let has_local_vars = specified_values.iter().any(|(k, _)| k.starts_with("--"));
    let custom_props = if has_local_vars {
        let mut map = parent_style
            .map(|p| (*p.custom_props).clone())
            .unwrap_or_default();
        for (k, v) in &specified_values {
            if k.starts_with("--") {
                map.insert(k.clone(), value_to_css_string(v));
            }
        }
        Rc::new(map)
    } else if let Some(parent) = parent_style {
        parent.custom_props.clone()
    } else {
        Rc::new(BTreeMap::new())
    };

    // Resolve `var(--name, fallback)`, `inherit`, and `currentColor`
    let has_var_or_kw = specified_values.iter().any(|(_, v)| {
        matches!(v, Value::Keyword(kw) if kw.contains("var(") || kw.eq_ignore_ascii_case("inherit") || kw.eq_ignore_ascii_case("currentcolor"))
    });
    if has_var_or_kw {
        resolve_variables_and_keywords(&mut specified_values, &custom_props, parent_style);
    }

    let mut current_styled = StyledNode {
        arena,
        id: node_id,
        node,
        specified_values,
        custom_props,
        children: Vec::new(),
    };

    let mut children = Vec::with_capacity(node.children.len());
    for &cid in &node.children {
        children.push(build_style_tree_inner(
            arena,
            cid,
            index,
            Some(&current_styled),
        ));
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
    custom_props: &BTreeMap<String, String>,
    parent_style: Option<&StyledNode>,
) {
    let color_val = values
        .iter()
        .find(|(sk, _)| sk == "color")
        .map(|(_, v)| v.clone());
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
                if let Some(ref cv) = color_val {
                    *v = cv.clone();
                }
            } else if kw.contains("var(") {
                if let Some(resolved) = resolve_var_expr_recursive(kw, custom_props, 0) {
                    let res_trim = resolved.trim();
                    if res_trim.eq_ignore_ascii_case("inherit") {
                        unresolved_vars.push(k.clone());
                    } else if res_trim.eq_ignore_ascii_case("currentcolor") {
                        if let Some(ref cv) = color_val {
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
    vars: &BTreeMap<String, String>,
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

fn match_rules_in_tree(
    arena: &ArenaDom,
    node_id: NodeId,
    index: &RuleIndex<'_>,
) -> Vec<(String, Value)> {
    let Some(elem) = arena.element_data(node_id) else {
        return Vec::new();
    };

    let cand_orders = index.candidate_orders(elem);

    let mut matched_rules: Vec<MatchedRule> = Vec::new();

    for order in cand_orders {
        let rule = &index.stylesheet.rules[order];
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
        let mut best_spec: Option<Specificity> = None;
        if !rule.complex_selectors.is_empty() {
            for sel in &rule.complex_selectors {
                if let Some((rightmost, _)) = sel.parts.last() {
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
                }
                if sel.matches_in_dom(arena, node_id.0 as usize) {
                    let spec = sel.specificity();
                    if best_spec.is_none_or(|b| spec > b) {
                        best_spec = Some(spec);
                    }
                }
            }
        } else {
            for sel in &rule.selectors {
                if sel.matches(elem) {
                    let spec = sel.specificity();
                    if best_spec.is_none_or(|b| spec > b) {
                        best_spec = Some(spec);
                    }
                }
            }
        }
        if let Some(specificity) = best_spec {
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

    for matched in matched_rules {
        let mut has_important = false;
        for decl in &matched.rule.declarations {
            if decl.important {
                has_important = true;
            } else {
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
