//! # Aero DOM (Document Object Model)
//!
//! Pure-Rust, `no_std + alloc` compatible representation of HTML5 nodes, elements,
//! attributes, and hierarchy trees with CSS selector querying (`querySelector`,
//! `querySelectorAll`), DOM mutation, and HTML serialization.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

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

    /// Removes an attribute by name (case-insensitive).
    pub fn remove_attr(&mut self, name: &str) -> bool {
        let name_lower = name.to_lowercase();
        let before = self.attributes.len();
        self.attributes
            .retain(|(k, _)| k.to_lowercase() != name_lower);
        self.attributes.len() != before
    }

    /// Returns the element's `id` attribute if set.
    pub fn id(&self) -> Option<&str> {
        self.get_attr("id")
    }

    /// Returns all CSS class names listed in the `class` attribute.
    pub fn classes(&self) -> Vec<&str> {
        match self.get_attr("class") {
            Some(classes) => classes.split_whitespace().collect(),
            None => Vec::new(),
        }
    }

    /// Checks if this element possesses the specified CSS class.
    pub fn has_class(&self, class_name: &str) -> bool {
        self.classes().contains(&class_name)
    }

    /// Adds a CSS class if not already present.
    pub fn add_class(&mut self, class_name: &str) {
        if class_name.is_empty() || self.has_class(class_name) {
            return;
        }
        let mut updated = self.get_attr("class").unwrap_or("").trim().to_owned();
        if !updated.is_empty() {
            updated.push(' ');
        }
        updated.push_str(class_name);
        self.set_attr("class", &updated);
    }

    /// Removes a CSS class if present.
    pub fn remove_class(&mut self, class_name: &str) {
        if let Some(existing) = self.get_attr("class") {
            let filtered: Vec<&str> = existing
                .split_whitespace()
                .filter(|&c| c != class_name)
                .collect();
            self.set_attr("class", &filtered.join(" "));
        }
    }

    /// Toggles a CSS class and returns true if it is now present.
    pub fn toggle_class(&mut self, class_name: &str) -> bool {
        if self.has_class(class_name) {
            self.remove_class(class_name);
            false
        } else {
            self.add_class(class_name);
            true
        }
    }

    /// Returns the hyperlink destination `href` if this element has one.
    pub fn href(&self) -> Option<&str> {
        self.get_attr("href")
    }

    /// Returns the image source `src` if this element has one.
    pub fn src(&self) -> Option<&str> {
        self.get_attr("src")
    }
}

/// A node in the Aero DOM tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Node discriminator and specific payload.
    pub node_type: NodeType,
    /// Ordered child nodes nested under this node.
    pub children: Vec<Node>,
}

impl Node {
    /// Constructs a new element node with specified tag, attributes, and children.
    pub fn new_element(tag: &str, attrs: Vec<(&str, &str)>, children: Vec<Node>) -> Self {
        let attr_vec = attrs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        Node {
            node_type: NodeType::Element(ElementData::new(tag.to_owned(), attr_vec)),
            children,
        }
    }

    /// Constructs a text node.
    pub fn new_text(text: &str) -> Self {
        Node {
            node_type: NodeType::Text(text.to_owned()),
            children: Vec::new(),
        }
    }

    /// Constructs a document root node.
    pub fn new_document(children: Vec<Node>) -> Self {
        Node {
            node_type: NodeType::Document,
            children,
        }
    }

    /// Constructs a comment node.
    pub fn new_comment(comment: &str) -> Self {
        Node {
            node_type: NodeType::Comment(comment.to_owned()),
            children: Vec::new(),
        }
    }

    /// Convenience check if node is an element.
    pub fn is_element(&self) -> bool {
        matches!(self.node_type, NodeType::Element(_))
    }

    /// Convenience check if node is text.
    pub fn is_text(&self) -> bool {
        matches!(self.node_type, NodeType::Text(_))
    }

    /// Returns element data reference if this node is an element.
    pub fn element_data(&self) -> Option<&ElementData> {
        match &self.node_type {
            NodeType::Element(data) => Some(data),
            _ => None,
        }
    }

    /// Returns mutable element data reference if this node is an element.
    pub fn element_data_mut(&mut self) -> Option<&mut ElementData> {
        match &mut self.node_type {
            NodeType::Element(data) => Some(data),
            _ => None,
        }
    }

    /// Returns tag name if this is an element node.
    pub fn tag_name(&self) -> Option<&str> {
        self.element_data().map(|e| e.tag_name.as_str())
    }

    /// Appends a child node to this node's children list.
    pub fn append_child(&mut self, child: Node) {
        self.children.push(child);
    }

    /// Inserts a child node at `index` (clamped to `children.len()`).
    pub fn insert_at(&mut self, index: usize, child: Node) {
        let idx = index.min(self.children.len());
        self.children.insert(idx, child);
    }

    /// Removes and returns the child node at `index`, if valid.
    pub fn remove_child_at(&mut self, index: usize) -> Option<Node> {
        if index < self.children.len() {
            Some(self.children.remove(index))
        } else {
            None
        }
    }

    /// Replaces all children with a single text node (or updates text content directly).
    pub fn set_text_content(&mut self, text: &str) {
        match &mut self.node_type {
            NodeType::Text(ref mut s) | NodeType::Comment(ref mut s) => {
                *s = text.to_owned();
            }
            NodeType::Element(_) | NodeType::Document => {
                self.children.clear();
                if !text.is_empty() {
                    self.children.push(Node::new_text(text));
                }
            }
        }
    }

    /// Extracts the document `<title>` text if present.
    pub fn title(&self) -> Option<String> {
        self.get_elements_by_tag_name("title")
            .first()
            .map(|n| n.text_content().trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    /// Collects external stylesheet URLs from `<link rel="stylesheet" href="...">`.
    pub fn collect_stylesheet_urls(&self) -> Vec<String> {
        let mut urls = Vec::new();
        for link in self.get_elements_by_tag_name("link") {
            if let Some(elem) = link.element_data() {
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
        for script in self.get_elements_by_tag_name("script") {
            if let Some(elem) = script.element_data() {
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
                let code = script.text_content();
                scripts.push((src, code));
            }
        }
        scripts
    }

    /// Recursive search for the first element matching `id`.
    pub fn get_element_by_id(&self, id: &str) -> Option<&Node> {
        if let Some(elem) = self.element_data() {
            if elem.id() == Some(id) {
                return Some(self);
            }
        }
        for child in &self.children {
            if let Some(found) = child.get_element_by_id(id) {
                return Some(found);
            }
        }
        None
    }

    /// Mutable recursive search for the first element matching `id`.
    pub fn get_element_by_id_mut(&mut self, id: &str) -> Option<&mut Node> {
        if let Some(elem) = self.element_data() {
            if elem.id() == Some(id) {
                return Some(self);
            }
        }
        for child in &mut self.children {
            if let Some(found) = child.get_element_by_id_mut(id) {
                return Some(found);
            }
        }
        None
    }

    /// Recursive collection of all elements matching the specified tag name.
    pub fn get_elements_by_tag_name<'a>(&'a self, tag: &str) -> Vec<&'a Node> {
        let mut results = Vec::new();
        let target_tag = tag.to_lowercase();
        self.collect_by_tag(&target_tag, &mut results);
        results
    }

    fn collect_by_tag<'a>(&'a self, tag: &str, results: &mut Vec<&'a Node>) {
        if let Some(elem) = self.element_data() {
            if tag == "*" || elem.tag_name == tag {
                results.push(self);
            }
        }
        for child in &self.children {
            child.collect_by_tag(tag, results);
        }
    }

    /// Recursive collection of all elements containing the given CSS class.
    pub fn get_elements_by_class_name<'a>(&'a self, class: &str) -> Vec<&'a Node> {
        let mut results = Vec::new();
        self.collect_by_class(class, &mut results);
        results
    }

    fn collect_by_class<'a>(&'a self, class: &str, results: &mut Vec<&'a Node>) {
        if let Some(elem) = self.element_data() {
            if elem.has_class(class) {
                results.push(self);
            }
        }
        for child in &self.children {
            child.collect_by_class(class, results);
        }
    }

    /// Returns the first descendant element matching a CSS selector string.
    pub fn query_selector<'a>(&'a self, selector: &str) -> Option<&'a Node> {
        self.query_selector_all(selector).into_iter().next()
    }

    /// Returns all descendant elements matching a CSS selector string.
    pub fn query_selector_all<'a>(&'a self, selector: &str) -> Vec<&'a Node> {
        let parsed = crate::css::CssParser::parse_selector_list(selector);
        let mut results = Vec::new();
        let mut ancestors: Vec<&'a Node> = Vec::new();
        self.collect_matching_selectors(&parsed, &mut ancestors, &mut results, true);
        results
    }

    fn collect_matching_selectors<'a>(
        &'a self,
        selectors: &[crate::css::ComplexSelector],
        ancestors: &mut Vec<&'a Node>,
        results: &mut Vec<&'a Node>,
        is_root: bool,
    ) {
        if !is_root && self.is_element() {
            let parent = ancestors.last().copied();
            let siblings = parent.map(|p| p.children.as_slice()).unwrap_or(&[]);
            let elem_idx = siblings
                .iter()
                .position(|c| core::ptr::eq(c, self))
                .unwrap_or(0);
            if selectors
                .iter()
                .any(|sel| sel.matches_in_tree(self, ancestors, siblings, elem_idx))
            {
                results.push(self);
            }
        }
        ancestors.push(self);
        for child in &self.children {
            child.collect_matching_selectors(selectors, ancestors, results, false);
        }
        ancestors.pop();
    }

    /// Extracts all concatenated plain text contained within this node and its descendants.
    pub fn text_content(&self) -> String {
        let mut text = String::new();
        self.collect_text(&mut text);
        text
    }

    fn collect_text(&self, out: &mut String) {
        match &self.node_type {
            NodeType::Text(s) => out.push_str(s),
            NodeType::Element(_) | NodeType::Document => {
                for child in &self.children {
                    child.collect_text(out);
                }
            }
            NodeType::Comment(_) => {}
        }
    }

    /// Serializes the children of this node back to an HTML string (`innerHTML`).
    pub fn inner_html(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            child.serialize_html(&mut out);
        }
        out
    }

    /// Serializes this node and its subtree back to an HTML string (`outerHTML`).
    pub fn outer_html(&self) -> String {
        let mut out = String::new();
        self.serialize_html(&mut out);
        out
    }

    fn serialize_html(&self, out: &mut String) {
        match &self.node_type {
            NodeType::Document => {
                for child in &self.children {
                    child.serialize_html(out);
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
                    for child in &self.children {
                        child.serialize_html(out);
                    }
                    out.push_str("</");
                    out.push_str(&elem.tag_name);
                    out.push('>');
                }
            }
        }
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

/// Compact handle into `ArenaDom` (Phase 2.1 single-arena live DOM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

/// A single slot in `ArenaDom`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub namespace: Namespace,
    pub node_type: NodeType,
}

/// Single-arena DOM storage indexed by `NodeId(u32)` (`no_std + alloc`).
#[derive(Debug, Clone)]
pub struct ArenaDom {
    pub nodes: Vec<ArenaNode>,
    pub doc_id: NodeId,
    pub quirks_mode: QuirksMode,
}

impl Default for ArenaDom {
    fn default() -> Self {
        Self::new()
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

    /// Imports an existing `Node` tree into this arena under `parent`.
    pub fn import_node_tree(&mut self, node: &Node, parent: NodeId) -> NodeId {
        let id = self.alloc(node.node_type.clone(), Namespace::Html);
        self.append_child(parent, id);
        for child in &node.children {
            self.import_node_tree(child, id);
        }
        id
    }

    /// Materializes a `Node` view from `id` without HTML string serialization.
    pub fn to_node_tree(&self, id: NodeId) -> Node {
        let Some(slot) = self.get(id) else {
            return Node::new_text("");
        };
        let mut children = Vec::with_capacity(slot.children.len());
        for &cid in &slot.children {
            children.push(self.to_node_tree(cid));
        }
        Node {
            node_type: slot.node_type.clone(),
            children,
        }
    }
}
