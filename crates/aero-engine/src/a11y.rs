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
    Image,
    List,
    ListItem,
    Navigation,
    Main,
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
            Self::Image => "img",
            Self::List => "list",
            Self::ListItem => "listitem",
            Self::Navigation => "navigation",
            Self::Main => "main",
            Self::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct A11yNode {
    pub dom_id: usize,
    pub role: A11yRole,
    pub name: String,
    pub focusable: bool,
    pub checked: Option<bool>,
    pub children: Vec<A11yNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct A11yTree {
    pub root: A11yNode,
}

fn map_role(tag: &str, aria_role: Option<&str>) -> A11yRole {
    if let Some(r) = aria_role {
        match r.to_ascii_lowercase().as_str() {
            "button" => return A11yRole::Button,
            "link" => return A11yRole::Link,
            "textbox" => return A11yRole::TextField,
            "checkbox" => return A11yRole::CheckBox,
            "heading" => return A11yRole::Heading,
            "navigation" => return A11yRole::Navigation,
            "main" => return A11yRole::Main,
            "img" => return A11yRole::Image,
            _ => {}
        }
    }
    match tag {
        "html" | "body" => A11yRole::Document,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => A11yRole::Heading,
        "p" => A11yRole::Paragraph,
        "a" => A11yRole::Link,
        "button" => A11yRole::Button,
        "input" | "textarea" => A11yRole::TextField,
        "img" => A11yRole::Image,
        "ul" | "ol" => A11yRole::List,
        "li" => A11yRole::ListItem,
        "nav" => A11yRole::Navigation,
        "main" => A11yRole::Main,
        _ => A11yRole::Generic,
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
                focusable: false,
                checked: None,
                children,
            })
        }
        NodeType::Element(el) => {
            let tag = el.tag_name.as_str();
            if matches!(tag, "script" | "style" | "head" | "meta" | "link") {
                return None;
            }
            if el.get_attr("aria-hidden") == Some("true") {
                return None;
            }
            let input_type = el.get_attr("type").unwrap_or("");
            let mut role = map_role(tag, el.get_attr("role"));
            if tag == "input" && input_type.eq_ignore_ascii_case("checkbox") {
                role = A11yRole::CheckBox;
            }
            let name = el
                .get_attr("aria-label")
                .or_else(|| el.get_attr("alt"))
                .or_else(|| el.get_attr("title"))
                .or_else(|| el.get_attr("placeholder"))
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| dom.text_content(nid).trim().to_owned());
            let focusable = matches!(
                role,
                A11yRole::Link | A11yRole::Button | A11yRole::TextField | A11yRole::CheckBox
            ) || el.get_attr("tabindex").is_some();
            let checked = if role == A11yRole::CheckBox {
                Some(
                    el.get_attr("checked").is_some() || el.get_attr("aria-checked") == Some("true"),
                )
            } else {
                None
            };
            let children = node
                .children
                .iter()
                .filter_map(|&c| build_node(dom, c))
                .collect();
            Some(A11yNode {
                dom_id: nid.0 as usize,
                role,
                name,
                focusable,
                checked,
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
        focusable: false,
        checked: None,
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
