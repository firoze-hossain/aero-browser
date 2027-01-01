//! # Aero Single-Arena DOM (Document Object Model)
//!
//! Pure-Rust, `no_std + alloc` unified arena DOM (`ArenaDom` indexed by `NodeId(u32)`),
//! shared across HTML5 parsing, CSS selector matching, style resolution, layout,
//! rendering, Reader Mode, and JavaScript live DOM snapshots.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, format, string::String, vec, vec::Vec};

/// Read-only DOM traversal interface implemented by both [`ArenaDom`] and live JS `DomArena`
/// so CSS selector matching runs directly against either without allocating temporary DOM copies.
pub trait DomTreeView {
    fn view_is_element(&self, id: usize) -> bool;
    fn view_tag_name(&self, id: usize) -> Option<&str>;
    fn view_attr(&self, id: usize, name: &str) -> Option<&str>;
    fn view_parent_id(&self, id: usize) -> Option<usize>;
    fn view_children_count(&self, id: usize) -> usize;
    fn view_child_at(&self, id: usize, idx: usize) -> Option<usize>;
    fn view_is_focused(&self, _id: usize) -> bool {
        false
    }
    fn view_is_focus_visible(&self, _id: usize) -> bool {
        false
    }
    fn view_is_focus_within(&self, _id: usize) -> bool {
        false
    }
    fn view_is_hovered(&self, _id: usize) -> bool {
        false
    }
    fn view_is_active(&self, _id: usize) -> bool {
        false
    }
}

/// Type of DOM node in the document tree.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeType {
    /// Root document node containing child elements (html, head, body).
    Document,
    /// HTML element node with tag name and attribute key-value pairs.
    Element(ElementData),
    /// Text node containing plain character data.
    Text(String),
    /// HTML comment node `<!-- comment -->`.
    Comment(String),
}

/// Data payload for an HTML element node.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementData {
    /// Lowercase tag name, e.g. "div", "h1", "p", "a".
    pub tag_name: String,
    /// Attribute list (e.g. `[("class", "btn active"), ("id", "submit")]`).
    pub attributes: Vec<(String, String)>,
}

impl ElementData {
    /// Creates a new element data container with the given tag name and attributes.
    pub fn new(tag_name: String, attributes: Vec<(String, String)>) -> Self {
        ElementData {
            tag_name: tag_name.to_lowercase(),
            attributes,
        }
    }

    /// Looks up an attribute value by name (case-insensitive key).
    pub fn get_attr(&self, name: &str) -> Option<&str> {
        let name_lower = name.to_lowercase();
        for (k, v) in &self.attributes {
            if k.to_lowercase() == name_lower {
                return Some(v.as_str());
            }
        }
        None
    }

    /// Checks whether an attribute is present on this element (case-insensitive).
    pub fn has_attr(&self, name: &str) -> bool {
        self.get_attr(name).is_some()
    }

    /// Sets or updates an attribute value (case-insensitive key).
    pub fn set_attr(&mut self, name: &str, value: &str) {
        let name_lower = name.to_lowercase();
        for (k, v) in &mut self.attributes {
            if k.to_lowercase() == name_lower {
                *v = value.to_owned();
                return;
            }
        }
        self.attributes.push((name_lower, value.to_owned()));
    }

    /// Removes an attribute by name (case-insensitive key).
    pub fn remove_attr(&mut self, name: &str) {
        let name_lower = name.to_lowercase();
        self.attributes
            .retain(|(k, _)| k.to_lowercase() != name_lower);
    }

    /// Returns the `id` attribute if present.
    pub fn id(&self) -> Option<&str> {
        self.get_attr("id")
    }

    /// Returns all whitespace-separated CSS class tokens in the `class` attribute.
    pub fn classes(&self) -> Vec<&str> {
        match self.get_attr("class") {
            Some(c) => c.split_whitespace().collect(),
            None => Vec::new(),
        }
    }

    /// Checks whether this element carries a specific CSS class token.
    pub fn has_class(&self, class_name: &str) -> bool {
        self.classes().into_iter().any(|c| c == class_name)
    }

    /// Adds a CSS class token if not already present.
    pub fn add_class(&mut self, class_name: &str) {
        if !self.has_class(class_name) {
            let new_cls = match self.get_attr("class") {
                Some(existing) if !existing.is_empty() => format!("{} {}", existing, class_name),
                _ => class_name.to_owned(),
            };
            self.set_attr("class", &new_cls);
        }
    }

    /// Removes a CSS class token if present.
    pub fn remove_class(&mut self, class_name: &str) {
        if let Some(existing) = self.get_attr("class") {
            let filtered: Vec<&str> = existing
                .split_whitespace()
                .filter(|&c| c != class_name)
                .collect();
            self.set_attr("class", &filtered.join(" "));
        }
    }

    /// Toggles a CSS class token on or off.
    pub fn toggle_class(&mut self, class_name: &str) {
        if self.has_class(class_name) {
            self.remove_class(class_name);
        } else {
            self.add_class(class_name);
        }
    }

    /// Returns inline style attribute if present.
    pub fn inline_style(&self) -> Option<&str> {
        self.get_attr("style")
    }

    /// Returns the `href` attribute (for links/stylesheets) if present.
    pub fn href(&self) -> Option<&str> {
        self.get_attr("href")
    }

    /// Returns the `src` attribute (for images/scripts/iframes) if present.
    pub fn src(&self) -> Option<&str> {
        self.get_attr("src")
    }
}

/// Returns true if `tag` is an HTML5 void element.
pub fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Compact handle into [`ArenaDom`] (single-arena live DOM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

/// Document quirks mode determined from the DOCTYPE token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuirksMode {
    #[default]
    NoQuirks,
    Quirks,
    LimitedQuirks,
}

/// DOM element namespace (HTML, SVG, or MathML).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Namespace {
    #[default]
    Html,
    Svg,
    MathMl,
}

/// A single slot in [`ArenaDom`].
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub namespace: Namespace,
    pub node_type: NodeType,
}

impl ArenaNode {
    pub fn is_element(&self) -> bool {
        matches!(self.node_type, NodeType::Element(_))
    }

    pub fn is_text(&self) -> bool {
        matches!(self.node_type, NodeType::Text(_))
    }

    pub fn element_data(&self) -> Option<&ElementData> {
        match &self.node_type {
            NodeType::Element(data) => Some(data),
            _ => None,
        }
    }

    pub fn element_data_mut(&mut self) -> Option<&mut ElementData> {
        match &mut self.node_type {
            NodeType::Element(data) => Some(data),
            _ => None,
        }
    }

    pub fn tag_name(&self) -> Option<&str> {
        self.element_data().map(|e| e.tag_name.as_str())
    }
}

/// Single-arena DOM storage indexed by `NodeId(u32)` (`no_std + alloc`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaDom {
    pub nodes: Vec<ArenaNode>,
    pub doc_id: NodeId,
    pub quirks_mode: QuirksMode,
    /// Optional DOCTYPE metadata `(name, public_id, system_id)` and child insertion position.
    pub doctype: Option<(String, Option<String>, Option<String>)>,
    pub doctype_pos: usize,
    pub focused_node: Option<NodeId>,
    pub focus_visible: bool,
    pub hovered_node: Option<NodeId>,
    pub active_node: Option<NodeId>,
}

impl Default for ArenaDom {
    fn default() -> Self {
        Self::new()
    }
}

impl DomTreeView for ArenaDom {
    fn view_is_element(&self, id: usize) -> bool {
        self.nodes.get(id).is_some_and(|n| n.is_element())
    }

    fn view_tag_name(&self, id: usize) -> Option<&str> {
        self.nodes.get(id).and_then(|n| n.tag_name())
    }

    fn view_attr(&self, id: usize, name: &str) -> Option<&str> {
        self.nodes
            .get(id)
            .and_then(|n| n.element_data())
            .and_then(|e| e.get_attr(name))
    }

    fn view_parent_id(&self, id: usize) -> Option<usize> {
        self.nodes
            .get(id)
            .and_then(|n| n.parent.map(|p| p.0 as usize))
    }

    fn view_children_count(&self, id: usize) -> usize {
        self.nodes.get(id).map_or(0, |n| n.children.len())
    }

    fn view_child_at(&self, id: usize, idx: usize) -> Option<usize> {
        self.nodes
            .get(id)
            .and_then(|n| n.children.get(idx).map(|c| c.0 as usize))
    }

    fn view_is_focused(&self, id: usize) -> bool {
        self.focused_node.is_some_and(|f| f.0 as usize == id)
    }

    fn view_is_focus_visible(&self, id: usize) -> bool {
        self.focus_visible && self.focused_node.is_some_and(|f| f.0 as usize == id)
    }

    fn view_is_focus_within(&self, id: usize) -> bool {
        let mut cur = self.focused_node;
        let mut guard = 0usize;
        while let Some(nid) = cur {
            if nid.0 as usize == id {
                return true;
            }
            guard += 1;
            if guard > 4096 {
                break;
            }
            cur = self.nodes.get(nid.0 as usize).and_then(|n| n.parent);
        }
        false
    }

    fn view_is_hovered(&self, id: usize) -> bool {
        let mut cur = self.hovered_node;
        let mut guard = 0usize;
        while let Some(nid) = cur {
            if nid.0 as usize == id {
                return true;
            }
            guard += 1;
            if guard > 4096 {
                break;
            }
            cur = self.nodes.get(nid.0 as usize).and_then(|n| n.parent);
        }
        false
    }

    fn view_is_active(&self, id: usize) -> bool {
        let mut cur = self.active_node;
        let mut guard = 0usize;
        while let Some(nid) = cur {
            if nid.0 as usize == id {
                return true;
            }
            guard += 1;
            if guard > 4096 {
                break;
            }
            cur = self.nodes.get(nid.0 as usize).and_then(|n| n.parent);
        }
        false
    }
}

impl ArenaDom {
    /// Creates a new `ArenaDom` with a root `Document` node at `NodeId(0)`.
    pub fn new() -> Self {
        let root = ArenaNode {
            id: NodeId(0),
            parent: None,
            children: Vec::new(),
            namespace: Namespace::Html,
            node_type: NodeType::Document,
        };
        Self {
            nodes: vec![root],
            doc_id: NodeId(0),
            quirks_mode: QuirksMode::NoQuirks,
            doctype: None,
            doctype_pos: 0,
            focused_node: None,
            focus_visible: false,
            hovered_node: None,
            active_node: None,
        }
    }

    /// Allocates a new node in the arena and returns its `NodeId`.
    pub fn alloc(&mut self, node_type: NodeType, namespace: Namespace) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(ArenaNode {
            id,
            parent: None,
            children: Vec::new(),
            namespace,
            node_type,
        });
        id
    }

    /// Allocates a new element node with tag and attributes.
    pub fn new_element(&mut self, tag: &str, attrs: Vec<(&str, &str)>) -> NodeId {
        let attr_vec = attrs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        self.alloc(
            NodeType::Element(ElementData::new(tag.to_owned(), attr_vec)),
            Namespace::Html,
        )
    }

    /// Allocates a new text node.
    pub fn new_text(&mut self, text: &str) -> NodeId {
        self.alloc(NodeType::Text(text.to_owned()), Namespace::Html)
    }

    /// Allocates a new comment node.
    pub fn new_comment(&mut self, comment: &str) -> NodeId {
        self.alloc(NodeType::Comment(comment.to_owned()), Namespace::Html)
    }

    /// Appends `child` to `parent`, detaching from any previous parent.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(old_parent) = self.nodes.get(child.0 as usize).and_then(|n| n.parent) {
            if let Some(p_node) = self.nodes.get_mut(old_parent.0 as usize) {
                p_node.children.retain(|&c| c != child);
            }
        }
        if let Some(c_node) = self.nodes.get_mut(child.0 as usize) {
            c_node.parent = Some(parent);
        }
        if let Some(p_node) = self.nodes.get_mut(parent.0 as usize) {
            p_node.children.push(child);
        }
    }

    /// Returns a reference to the node for `id`.
    pub fn get(&self, id: NodeId) -> Option<&ArenaNode> {
        self.nodes.get(id.0 as usize)
    }

    /// Returns a mutable reference to the node for `id`.
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut ArenaNode> {
        self.nodes.get_mut(id.0 as usize)
    }

    /// Returns the node for `id` (panics if out of bounds).
    pub fn node(&self, id: NodeId) -> &ArenaNode {
        &self.nodes[id.0 as usize]
    }

    /// Returns element data for `id` if it is an element node.
    pub fn element_data(&self, id: NodeId) -> Option<&ElementData> {
        self.get(id).and_then(|n| n.element_data())
    }

    /// Returns tag name for `id` if it is an element node.
    pub fn tag_name(&self, id: NodeId) -> Option<&str> {
        self.get(id).and_then(|n| n.tag_name())
    }

    /// Replaces all children of `id` with a single text node (or updates text content directly).
    pub fn set_text_content(&mut self, id: NodeId, text: &str) {
        let Some(kind_is_leaf) = self
            .nodes
            .get(id.0 as usize)
            .map(|n| matches!(n.node_type, NodeType::Text(_) | NodeType::Comment(_)))
        else {
            return;
        };
        if kind_is_leaf {
            if let Some(slot) = self.nodes.get_mut(id.0 as usize) {
                match &mut slot.node_type {
                    NodeType::Text(ref mut s) | NodeType::Comment(ref mut s) => {
                        *s = text.to_owned();
                    }
                    _ => {}
                }
            }
        } else {
            if let Some(slot) = self.nodes.get_mut(id.0 as usize) {
                slot.children.clear();
            }
            if !text.is_empty() {
                let tid = self.new_text(text);
                self.append_child(id, tid);
            }
        }
    }

    /// Extracts concatenated text content under `id`.
    pub fn text_content(&self, id: NodeId) -> String {
        if let Some(node) = self.get(id) {
            if let NodeType::Comment(c) = &node.node_type {
                return c.clone();
            }
        }
        let mut out = String::new();
        self.collect_text(id, &mut out);
        out
    }

    fn collect_text(&self, id: NodeId, out: &mut String) {
        let Some(node) = self.get(id) else {
            return;
        };
        match &node.node_type {
            NodeType::Text(s) => out.push_str(s),
            NodeType::Element(_) | NodeType::Document => {
                for &cid in &node.children {
                    self.collect_text(cid, out);
                }
            }
            NodeType::Comment(_) => {}
        }
    }

    /// Extracts the document `<title>` text if present.
    pub fn title(&self) -> Option<String> {
        self.get_elements_by_tag_name("title")
            .first()
            .map(|&nid| self.text_content(nid).trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    /// Collects external stylesheet URLs from `<link rel="stylesheet" href="...">`.
    pub fn collect_stylesheet_urls(&self) -> Vec<String> {
        let mut urls = Vec::new();
        for lid in self.get_elements_by_tag_name("link") {
            if let Some(elem) = self.element_data(lid) {
                let is_css = elem.get_attr("rel").is_some_and(|r| {
                    r.split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("stylesheet"))
                });
                if is_css {
                    if let Some(href) = elem.href() {
                        urls.push(href.to_owned());
                    }
                }
            }
        }
        urls
    }

    /// Collects `<script>` sources in document order: `(Option<src>, inline_code)`.
    pub fn collect_scripts(&self) -> Vec<(Option<String>, String)> {
        let mut scripts = Vec::new();
        for sid in self.get_elements_by_tag_name("script") {
            if let Some(elem) = self.element_data(sid) {
                if let Some(t) = elem.get_attr("type") {
                    let tl = t.trim().to_lowercase();
                    if !tl.is_empty()
                        && tl != "text/javascript"
                        && tl != "application/javascript"
                        && tl != "module"
                    {
                        continue;
                    }
                }
                let src = elem.src().map(|s| s.to_owned());
                let code = self.text_content(sid);
                scripts.push((src, code));
            }
        }
        scripts
    }

    /// Depth-first search for the first element matching `id`.
    pub fn get_element_by_id(&self, target_id: &str) -> Option<NodeId> {
        self.find_by_id_from(self.doc_id, target_id)
    }

    fn find_by_id_from(&self, nid: NodeId, target_id: &str) -> Option<NodeId> {
        let mut stack = vec![nid];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.get(cur) else {
                continue;
            };
            if let Some(elem) = node.element_data() {
                if elem.id() == Some(target_id) {
                    return Some(cur);
                }
            }
            for &cid in node.children.iter().rev() {
                stack.push(cid);
            }
        }
        None
    }

    /// Depth-first collection of all elements matching the specified tag name (`"*"` matches all).
    pub fn get_elements_by_tag_name(&self, tag: &str) -> Vec<NodeId> {
        self.get_elements_by_tag_name_from(self.doc_id, tag)
    }

    /// Depth-first collection of elements under `start` matching the specified tag name.
    pub fn get_elements_by_tag_name_from(&self, start: NodeId, tag: &str) -> Vec<NodeId> {
        let mut results = Vec::new();
        let target_tag = tag.to_lowercase();
        self.collect_by_tag(start, &target_tag, &mut results);
        results
    }

    fn collect_by_tag(&self, nid: NodeId, tag: &str, results: &mut Vec<NodeId>) {
        let mut stack = vec![nid];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.get(cur) else {
                continue;
            };
            if let Some(elem) = node.element_data() {
                if tag == "*" || elem.tag_name == tag {
                    results.push(cur);
                }
            }
            for &cid in node.children.iter().rev() {
                stack.push(cid);
            }
        }
    }

    /// Depth-first collection of all elements containing the given CSS class.
    pub fn get_elements_by_class_name(&self, class: &str) -> Vec<NodeId> {
        let mut results = Vec::new();
        self.collect_by_class(self.doc_id, class, &mut results);
        results
    }

    fn collect_by_class(&self, nid: NodeId, class: &str, results: &mut Vec<NodeId>) {
        let mut stack = vec![nid];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.get(cur) else {
                continue;
            };
            if let Some(elem) = node.element_data() {
                if elem.has_class(class) {
                    results.push(cur);
                }
            }
            for &cid in node.children.iter().rev() {
                stack.push(cid);
            }
        }
    }

    /// Returns the first descendant element matching a CSS selector string.
    pub fn query_selector(&self, selector: &str) -> Option<NodeId> {
        self.query_selector_all(selector).into_iter().next()
    }

    /// Returns all descendant elements matching a CSS selector string.
    pub fn query_selector_all(&self, selector: &str) -> Vec<NodeId> {
        self.query_selector_all_from(self.doc_id, selector)
    }

    fn with_parsed_selectors<R>(
        selector: &str,
        f: impl FnOnce(&[crate::css::ComplexSelector]) -> R,
    ) -> R {
        use std::cell::RefCell;
        use std::collections::HashMap;
        thread_local! {
            static SEL_CACHE: RefCell<HashMap<String, Vec<crate::css::ComplexSelector>>> =
                RefCell::new(HashMap::new());
        }
        SEL_CACHE.with(|cache| {
            let mut map = cache.borrow_mut();
            if let Some(parsed) = map.get(selector) {
                return f(parsed);
            }
            let parsed = crate::css::CssParser::parse_selector_list(selector);
            if map.len() > 2048 {
                map.clear();
            }
            let res = f(&parsed);
            map.insert(selector.to_owned(), parsed);
            res
        })
    }

    pub fn query_selector_all_from(&self, start: NodeId, selector: &str) -> Vec<NodeId> {
        Self::with_parsed_selectors(selector, |parsed| {
            let mut results = Vec::new();
            self.collect_matching_selectors(start, parsed, &mut results, true);
            results
        })
    }

    pub fn matches_selector(&self, nid: NodeId, selector: &str) -> bool {
        let Some(node) = self.get(nid) else {
            return false;
        };
        if !node.is_element() {
            return false;
        }
        Self::with_parsed_selectors(selector, |parsed| {
            parsed
                .iter()
                .any(|sel| sel.matches_in_dom(self, nid.0 as usize))
        })
    }

    fn collect_matching_selectors(
        &self,
        nid: NodeId,
        selectors: &[crate::css::ComplexSelector],
        results: &mut Vec<NodeId>,
        is_root: bool,
    ) {
        let mut stack = vec![(nid, is_root)];
        while let Some((cur, root_flag)) = stack.pop() {
            let Some(node) = self.get(cur) else {
                continue;
            };
            if !root_flag
                && node.is_element()
                && selectors
                    .iter()
                    .any(|sel| sel.matches_in_dom(self, cur.0 as usize))
            {
                results.push(cur);
            }
            for &cid in node.children.iter().rev() {
                stack.push((cid, false));
            }
        }
    }

    /// Serializes the children of `id` back to an HTML string (`innerHTML`).
    pub fn inner_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        if let Some(node) = self.get(id) {
            for &cid in &node.children {
                self.serialize_html(cid, &mut out);
            }
        }
        out
    }

    /// Serializes `id` and its subtree back to an HTML string (`outerHTML`).
    pub fn outer_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.serialize_html(id, &mut out);
        out
    }

    fn serialize_html(&self, id: NodeId, out: &mut String) {
        enum SerStep {
            Enter(NodeId),
            CloseTag(NodeId),
        }
        let mut stack = vec![SerStep::Enter(id)];
        while let Some(step) = stack.pop() {
            match step {
                SerStep::CloseTag(nid) => {
                    if let Some(node) = self.get(nid) {
                        if let NodeType::Element(elem) = &node.node_type {
                            out.push_str("</");
                            out.push_str(&elem.tag_name);
                            out.push('>');
                        }
                    }
                }
                SerStep::Enter(nid) => {
                    let Some(node) = self.get(nid) else {
                        continue;
                    };
                    match &node.node_type {
                        NodeType::Document => {
                            for &cid in node.children.iter().rev() {
                                stack.push(SerStep::Enter(cid));
                            }
                        }
                        NodeType::Text(t) => out.push_str(t),
                        NodeType::Comment(c) => {
                            out.push_str("<!--");
                            out.push_str(c);
                            out.push_str("-->");
                        }
                        NodeType::Element(elem) => {
                            out.push('<');
                            out.push_str(&elem.tag_name);
                            for (k, v) in &elem.attributes {
                                out.push(' ');
                                out.push_str(k);
                                out.push_str("=\"");
                                for ch in v.chars() {
                                    match ch {
                                        '"' => out.push_str("&quot;"),
                                        '&' => out.push_str("&amp;"),
                                        '<' => out.push_str("&lt;"),
                                        '>' => out.push_str("&gt;"),
                                        _ => out.push(ch),
                                    }
                                }
                                out.push('"');
                            }
                            out.push('>');
                            if !is_void_tag(&elem.tag_name) {
                                stack.push(SerStep::CloseTag(nid));
                                for &cid in node.children.iter().rev() {
                                    stack.push(SerStep::Enter(cid));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
