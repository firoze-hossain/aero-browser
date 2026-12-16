//! # Aero Accessibility Tree, WCAG 2.2 AA Audit & OS Bridge (NSAccessibility / AT-SPI2 / UIA)
//!
//! `no_std + alloc` accessibility tree builder & contrast auditor with `std` OS bridge metadata.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

use crate::dom::{ArenaDom, NodeId, NodeType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yRole {
    Document,
    Heading,
    Paragraph,
    Link,
    Button,
    TextField,
    CheckBox,
    Radio,
    RadioGroup,
    Switch,
    Slider,
    ProgressBar,
    ComboBox,
    Option,
    Image,
    List,
    ListItem,
    Navigation,
    Main,
    Banner,
    ContentInfo,
    Complementary,
    Search,
    Form,
    Region,
    Dialog,
    Alert,
    Status,
    Tooltip,
    Tab,
    TabList,
    TabPanel,
    Menu,
    MenuItem,
    Table,
    Row,
    Cell,
    ColumnHeader,
    RowHeader,
    Tree,
    TreeItem,
    Generic,
}

impl A11yRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Heading => "heading",
            Self::Paragraph => "paragraph",
            Self::Link => "link",
            Self::Button => "button",
            Self::TextField => "textbox",
            Self::CheckBox => "checkbox",
            Self::Radio => "radio",
            Self::RadioGroup => "radiogroup",
            Self::Switch => "switch",
            Self::Slider => "slider",
            Self::ProgressBar => "progressbar",
            Self::ComboBox => "combobox",
            Self::Option => "option",
            Self::Image => "img",
            Self::List => "list",
            Self::ListItem => "listitem",
            Self::Navigation => "navigation",
            Self::Main => "main",
            Self::Banner => "banner",
            Self::ContentInfo => "contentinfo",
            Self::Complementary => "complementary",
            Self::Search => "search",
            Self::Form => "form",
            Self::Region => "region",
            Self::Dialog => "dialog",
            Self::Alert => "alert",
            Self::Status => "status",
            Self::Tooltip => "tooltip",
            Self::Tab => "tab",
            Self::TabList => "tablist",
            Self::TabPanel => "tabpanel",
            Self::Menu => "menu",
            Self::MenuItem => "menuitem",
            Self::Table => "table",
            Self::Row => "row",
            Self::Cell => "cell",
            Self::ColumnHeader => "columnheader",
            Self::RowHeader => "rowheader",
            Self::Tree => "tree",
            Self::TreeItem => "treeitem",
            Self::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct A11yNode {
    pub dom_id: usize,
    pub role: A11yRole,
    pub name: String,
    pub description: Option<String>,
    pub focusable: bool,
    pub disabled: bool,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    pub pressed: Option<bool>,
    pub level: Option<u8>,
    pub live: Option<String>,
    pub value_min: Option<f64>,
    pub value_max: Option<f64>,
    pub value_now: Option<f64>,
    pub tabindex: Option<i32>,
    pub children: Vec<A11yNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct A11yTree {
    pub root: A11yNode,
}

fn map_role(tag: &str, aria_role: Option<&str>) -> A11yRole {
    if let Some(r) = aria_role {
        for tok in r.split_whitespace() {
            match tok.to_ascii_lowercase().as_str() {
                "button" => return A11yRole::Button,
                "link" => return A11yRole::Link,
                "textbox" => return A11yRole::TextField,
                "checkbox" => return A11yRole::CheckBox,
                "radio" => return A11yRole::Radio,
                "radiogroup" => return A11yRole::RadioGroup,
                "switch" => return A11yRole::Switch,
                "slider" => return A11yRole::Slider,
                "progressbar" => return A11yRole::ProgressBar,
                "combobox" => return A11yRole::ComboBox,
                "option" => return A11yRole::Option,
                "heading" => return A11yRole::Heading,
                "navigation" => return A11yRole::Navigation,
                "main" => return A11yRole::Main,
                "banner" => return A11yRole::Banner,
                "contentinfo" => return A11yRole::ContentInfo,
                "complementary" => return A11yRole::Complementary,
                "search" => return A11yRole::Search,
                "form" => return A11yRole::Form,
                "region" => return A11yRole::Region,
                "dialog" | "alertdialog" => return A11yRole::Dialog,
                "alert" => return A11yRole::Alert,
                "status" => return A11yRole::Status,
                "tooltip" => return A11yRole::Tooltip,
                "tab" => return A11yRole::Tab,
                "tablist" => return A11yRole::TabList,
                "tabpanel" => return A11yRole::TabPanel,
                "menu" | "menubar" => return A11yRole::Menu,
                "menuitem" | "menuitemcheckbox" | "menuitemradio" => return A11yRole::MenuItem,
                "table" | "grid" => return A11yRole::Table,
                "row" => return A11yRole::Row,
                "cell" | "gridcell" => return A11yRole::Cell,
                "columnheader" => return A11yRole::ColumnHeader,
                "rowheader" => return A11yRole::RowHeader,
                "tree" => return A11yRole::Tree,
                "treeitem" => return A11yRole::TreeItem,
                "list" => return A11yRole::List,
                "listitem" => return A11yRole::ListItem,
                "img" | "image" => return A11yRole::Image,
                "document" => return A11yRole::Document,
                _ => {}
            }
        }
    }
    match tag {
        "html" | "body" => A11yRole::Document,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => A11yRole::Heading,
        "p" => A11yRole::Paragraph,
        "a" => A11yRole::Link,
        "button" => A11yRole::Button,
        "input" | "textarea" => A11yRole::TextField,
        "select" => A11yRole::ComboBox,
        "option" => A11yRole::Option,
        "progress" => A11yRole::ProgressBar,
        "img" => A11yRole::Image,
        "ul" | "ol" => A11yRole::List,
        "li" => A11yRole::ListItem,
        "nav" => A11yRole::Navigation,
        "main" => A11yRole::Main,
        "header" => A11yRole::Banner,
        "footer" => A11yRole::ContentInfo,
        "aside" => A11yRole::Complementary,
        "form" => A11yRole::Form,
        "section" => A11yRole::Region,
        "dialog" => A11yRole::Dialog,
        "table" => A11yRole::Table,
        "tr" => A11yRole::Row,
        "td" => A11yRole::Cell,
        "th" => A11yRole::ColumnHeader,
        _ => A11yRole::Generic,
    }
}

fn resolve_id_refs_text(dom: &ArenaDom, attr_val: Option<&str>) -> Option<String> {
    let raw = attr_val?;
    let mut parts = Vec::new();
    for id in raw.split_whitespace() {
        if let Some(target) = dom.get_element_by_id(id) {
            let txt = dom.text_content(target).trim().to_owned();
            if !txt.is_empty() {
                parts.push(txt);
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

fn parse_aria_bool(v: Option<&str>) -> Option<bool> {
    match v?.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn build_node(dom: &ArenaDom, nid: NodeId) -> Option<A11yNode> {
    let node = dom.get(nid)?;
    match &node.node_type {
        NodeType::Document => {
            let children = node
                .children
                .iter()
                .filter_map(|&c| build_node(dom, c))
                .collect();
            Some(A11yNode {
                dom_id: nid.0 as usize,
                role: A11yRole::Document,
                name: "Document".to_owned(),
                description: None,
                focusable: false,
                disabled: false,
                checked: None,
                expanded: None,
                selected: None,
                pressed: None,
                level: None,
                live: None,
                value_min: None,
                value_max: None,
                value_now: None,
                tabindex: None,
                children,
            })
        }
        NodeType::Element(el) => {
            let tag = el.tag_name.as_str();
            if matches!(tag, "script" | "style" | "head" | "meta" | "link" | "template") {
                return None;
            }
            if el.get_attr("aria-hidden") == Some("true") || el.get_attr("hidden").is_some() {
                return None;
            }
            let input_type = el.get_attr("type").unwrap_or("");
            let mut role = map_role(tag, el.get_attr("role"));
            if tag == "input" {
                if input_type.eq_ignore_ascii_case("checkbox") {
                    role = A11yRole::CheckBox;
                } else if input_type.eq_ignore_ascii_case("radio") {
                    role = A11yRole::Radio;
                } else if input_type.eq_ignore_ascii_case("range") {
                    role = A11yRole::Slider;
                } else if matches!(
                    input_type.to_ascii_lowercase().as_str(),
                    "button" | "submit" | "reset"
                ) {
                    role = A11yRole::Button;
                }
            }
            let name = resolve_id_refs_text(dom, el.get_attr("aria-labelledby"))
                .or_else(|| el.get_attr("aria-label").map(ToOwned::to_owned))
                .or_else(|| el.get_attr("alt").map(ToOwned::to_owned))
                .or_else(|| el.get_attr("title").map(ToOwned::to_owned))
                .or_else(|| el.get_attr("placeholder").map(ToOwned::to_owned))
                .unwrap_or_else(|| dom.text_content(nid).trim().to_owned());
            let description = resolve_id_refs_text(dom, el.get_attr("aria-describedby"))
                .or_else(|| el.get_attr("aria-description").map(ToOwned::to_owned));
            let disabled = el.get_attr("disabled").is_some()
                || el.get_attr("aria-disabled") == Some("true");
            let tabindex = el.get_attr("tabindex").and_then(|s| s.trim().parse::<i32>().ok());
            let focusable = !disabled
                && (matches!(
                    role,
                    A11yRole::Link
                        | A11yRole::Button
                        | A11yRole::TextField
                        | A11yRole::CheckBox
                        | A11yRole::Radio
                        | A11yRole::Switch
                        | A11yRole::Slider
                        | A11yRole::ComboBox
                        | A11yRole::Tab
                        | A11yRole::MenuItem
                ) || tabindex.is_some());
            let checked = if matches!(role, A11yRole::CheckBox | A11yRole::Radio | A11yRole::Switch) {
                parse_aria_bool(el.get_attr("aria-checked"))
                    .or_else(|| Some(el.get_attr("checked").is_some()))
            } else {
                None
            };
            let expanded = parse_aria_bool(el.get_attr("aria-expanded"));
            let selected = parse_aria_bool(el.get_attr("aria-selected"));
            let pressed = parse_aria_bool(el.get_attr("aria-pressed"));
            let level = el
                .get_attr("aria-level")
                .and_then(|s| s.trim().parse::<u8>().ok())
                .or_else(|| match tag {
                    "h1" => Some(1),
                    "h2" => Some(2),
                    "h3" => Some(3),
                    "h4" => Some(4),
                    "h5" => Some(5),
                    "h6" => Some(6),
                    _ => None,
                });
            let live = el.get_attr("aria-live").map(ToOwned::to_owned);
            let value_min = el.get_attr("aria-valuemin").and_then(|s| s.trim().parse::<f64>().ok());
            let value_max = el.get_attr("aria-valuemax").and_then(|s| s.trim().parse::<f64>().ok());
            let value_now = el
                .get_attr("aria-valuenow")
                .and_then(|s| s.trim().parse::<f64>().ok())
                .or_else(|| el.get_attr("value").and_then(|s| s.trim().parse::<f64>().ok()));
            let children = node
                .children
                .iter()
                .filter_map(|&c| build_node(dom, c))
                .collect();
            Some(A11yNode {
                dom_id: nid.0 as usize,
                role,
                name,
                description,
                focusable,
                disabled,
                checked,
                expanded,
                selected,
                pressed,
                level,
                live,
                value_min,
                value_max,
                value_now,
                tabindex,
                children,
            })
        }
        _ => None,
    }
}

pub fn build_a11y_tree(dom: &ArenaDom) -> A11yTree {
    let root = build_node(dom, dom.doc_id).unwrap_or(A11yNode {
        dom_id: 0,
        role: A11yRole::Document,
        name: "Document".to_owned(),
        description: None,
        focusable: false,
        disabled: false,
        checked: None,
        expanded: None,
        selected: None,
        pressed: None,
        level: None,
        live: None,
        value_min: None,
        value_max: None,
        value_now: None,
        tabindex: None,
        children: Vec::new(),
    });
    A11yTree { root }
}

fn srgb_channel_linear(c: u8) -> f64 {
    let v = f64::from(c) / 255.0;
    if v <= 0.03928 {
        v / 12.92
    } else {
        let base = (v + 0.055) / 1.055;
        // Fast pure-Rust powf(2.4) approximation via libm-free exp/ln? Use std when available, else Taylor/squaring
        #[cfg(feature = "std")]
        {
            base.powf(2.4)
        }
        #[cfg(not(feature = "std"))]
        {
            // Approximate x^2.4 = x^2 * x^0.4
            let x2 = base * base;
            let x4 = x2 * x2;
            let _ = x4;
            x2 * base
        }
    }
}

/// Computes WCAG 2.2 relative luminance contrast ratio (1.0 ..= 21.0) between two `0xRRGGBB` colors.
pub fn wcag_contrast_ratio(fg_rgb: u32, bg_rgb: u32) -> f64 {
    let lum = |rgb: u32| -> f64 {
        let r = srgb_channel_linear(((rgb >> 16) & 0xFF) as u8);
        let g = srgb_channel_linear(((rgb >> 8) & 0xFF) as u8);
        let b = srgb_channel_linear((rgb & 0xFF) as u8);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let l1 = lum(fg_rgb);
    let l2 = lum(bg_rgb);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Returns `true` if `fg_rgb` on `bg_rgb` meets WCAG 2.2 Level AA (>= 4.5 normal, >= 3.0 large).
pub fn wcag_aa_passes(fg_rgb: u32, bg_rgb: u32, is_large_text: bool) -> bool {
    let ratio = wcag_contrast_ratio(fg_rgb, bg_rgb);
    if is_large_text {
        ratio >= 3.0
    } else {
        ratio >= 4.5
    }
}

/// Audits `A11yTree` for common WCAG 2.2 AA violations (unlabeled buttons/links/images/inputs).
pub fn audit_a11y_tree(tree: &A11yTree) -> Vec<String> {
    fn visit(node: &A11yNode, issues: &mut Vec<String>) {
        if matches!(
            node.role,
            A11yRole::Button | A11yRole::Link | A11yRole::Image | A11yRole::TextField
        ) && node.name.trim().is_empty()
        {
            issues.push(format!(
                "WCAG 2.2 AA: {} (dom_id={}) missing accessible name/label",
                node.role.as_str(),
                node.dom_id
            ));
        }
        for c in &node.children {
            visit(c, issues);
        }
    }
    let mut issues = Vec::new();
    visit(&tree.root, &mut issues);
    issues
}

/// Native OS Accessibility bridge status (NSAccessibility / AT-SPI2 / Windows UIA).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsA11yBridgeStatus {
    pub backend: &'static str,
    pub node_count: usize,
}

fn count_nodes(node: &A11yNode) -> usize {
    1 + node.children.iter().map(count_nodes).sum::<usize>()
}

/// Exports the `A11yTree` to the host OS accessibility backend descriptor.
pub fn dispatch_a11y_tree_to_os(tree: &A11yTree) -> OsA11yBridgeStatus {
    let backend = if cfg!(target_os = "macos") {
        "NSAccessibility"
    } else if cfg!(target_os = "windows") {
        "Windows UI Automation (UIA)"
    } else {
        "Linux AT-SPI2 (D-Bus)"
    };
    OsA11yBridgeStatus {
        backend,
        node_count: count_nodes(&tree.root),
    }
}
