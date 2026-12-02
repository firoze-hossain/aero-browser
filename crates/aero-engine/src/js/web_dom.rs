//! WebIDL DOM Arena & Live `boa_engine` Bindings (ES2024 + Angular/React/SPA Compatible).
//!
//! Bridges live JavaScript `Document`, `Node`, `Element`, `HTMLElement`, `Text`,
//! `Comment`, `DocumentFragment`, `EventTarget`, `DOMTokenList`, and CSS selectors
//! to AeroEngine's DOM tree with parent/sibling pointers and wrapper identity preservation.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use boa_engine::object::builtins::JsArray;
use boa_engine::object::FunctionObjectBuilder;
use boa_engine::property::{Attribute, PropertyDescriptor};
use boa_engine::{
    js_string, Context, Finalize, JsData, JsNativeError, JsObject, JsResult, JsValue,
    NativeFunction, Trace,
};

use crate::css::CssParser;
use crate::dom::{ElementData, Node, NodeType};
use crate::html::HtmlParser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveNodeKind {
    Document,
    Element,
    Text,
    Comment,
    DocumentFragment,
}

#[derive(Clone)]
pub struct LiveNode {
    pub id: usize,
    pub kind: LiveNodeKind,
    pub tag_name: String,
    pub namespace_uri: Option<String>,
    pub attributes: Vec<(String, String)>,
    pub text: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub listeners: BTreeMap<String, Vec<(JsObject, u8)>>,
    pub js_wrapper: Option<JsObject>,
}

#[derive(Debug, Clone, Trace, Finalize, JsData)]
pub struct DomNodeData {
    pub id: usize,
}

#[derive(Debug, Clone, Trace, Finalize, JsData)]
pub struct ClassListData {
    pub id: usize,
}

#[derive(Debug, Clone, Trace, Finalize, JsData)]
pub struct StyleData {
    pub id: usize,
}

pub struct DomPrototypes {
    pub event_target: JsObject,
    pub node: JsObject,
    pub element: JsObject,
    pub html_element: JsObject,
    pub html_template: JsObject,
    pub text: JsObject,
    pub comment: JsObject,
    pub fragment: JsObject,
    pub document: JsObject,
    pub class_list: JsObject,
    pub style: JsObject,
}

pub struct DomArena {
    pub nodes: Vec<LiveNode>,
    pub doc_id: usize,
    pub html_id: Option<usize>,
    pub head_id: Option<usize>,
    pub body_id: Option<usize>,
    pub current_script: Option<usize>,
    pub ready_state: String,
    pub document_url: String,
    pub cookie: String,
    pub cookie_jar: Option<std::sync::Arc<std::sync::Mutex<crate::net::CookieJar>>>,
    pub prototypes: Option<DomPrototypes>,
    pub template_contents: BTreeMap<usize, usize>,
    pub shadow_roots: BTreeMap<usize, usize>,
    /// Newly appended `<script>` element node IDs queued during execution.
    pub pending_dynamic_scripts: Vec<usize>,
    pub dom_mutations: usize,
}

impl DomArena {
    pub fn new(document_url: &str) -> Self {
        let doc = LiveNode {
            id: 0,
            kind: LiveNodeKind::Document,
            tag_name: "#document".to_owned(),
            namespace_uri: Some("http://www.w3.org/1999/xhtml".to_owned()),
            attributes: Vec::new(),
            text: String::new(),
            parent: None,
            children: Vec::new(),
            listeners: BTreeMap::new(),
            js_wrapper: None,
        };
        Self {
            nodes: vec![doc],
            doc_id: 0,
            html_id: None,
            head_id: None,
            body_id: None,
            current_script: None,
            ready_state: "loading".to_owned(),
            document_url: document_url.to_owned(),
            cookie: String::new(),
            cookie_jar: None,
            prototypes: None,
            template_contents: BTreeMap::new(),
            shadow_roots: BTreeMap::new(),
            pending_dynamic_scripts: Vec::new(),
            dom_mutations: 0,
        }
    }

    pub fn import_from_parsed(&mut self, root: &Node) {
        self.nodes.truncate(1);
        self.nodes[0].children.clear();
        self.html_id = None;
        self.head_id = None;
        self.body_id = None;

        for child in &root.children {
            let cid = self.import_subtree(child, Some(0));
            self.nodes[0].children.push(cid);
        }
        self.refresh_structural_refs();
    }

    fn import_subtree(&mut self, node: &Node, parent: Option<usize>) -> usize {
        let id = self.nodes.len();
        let (kind, tag_name, attributes, text) = match &node.node_type {
            NodeType::Document => (
                LiveNodeKind::Document,
                "#document".to_owned(),
                Vec::new(),
                String::new(),
            ),
            NodeType::Element(elem) => (
                LiveNodeKind::Element,
                elem.tag_name.to_ascii_lowercase(),
                elem.attributes.clone(),
                String::new(),
            ),
            NodeType::Text(t) => (
                LiveNodeKind::Text,
                "#text".to_owned(),
                Vec::new(),
                t.clone(),
            ),
            NodeType::Comment(c) => (
                LiveNodeKind::Comment,
                "#comment".to_owned(),
                Vec::new(),
                c.clone(),
            ),
        };
        let ns = if kind == LiveNodeKind::Element && tag_name == "svg" {
            Some("http://www.w3.org/2000/svg".to_owned())
        } else {
            Some("http://www.w3.org/1999/xhtml".to_owned())
        };
        self.nodes.push(LiveNode {
            id,
            kind,
            tag_name,
            namespace_uri: ns,
            attributes,
            text,
            parent,
            children: Vec::new(),
            listeners: BTreeMap::new(),
            js_wrapper: None,
        });
        let mut child_ids = Vec::with_capacity(node.children.len());
        for ch in &node.children {
            child_ids.push(self.import_subtree(ch, Some(id)));
        }
        self.nodes[id].children = child_ids;
        id
    }

    pub fn refresh_structural_refs(&mut self) {
        self.html_id = self.find_first_tag_in(0, "html");
        let root_search = self.html_id.unwrap_or(0);
        self.head_id = self.find_first_tag_in(root_search, "head");
        self.body_id = self.find_first_tag_in(root_search, "body");
    }

    fn find_first_tag_in(&self, root_id: usize, tag: &str) -> Option<usize> {
        for &cid in &self.nodes.get(root_id)?.children {
            let n = &self.nodes[cid];
            if n.kind == LiveNodeKind::Element && n.tag_name == tag {
                return Some(cid);
            }
            if let Some(found) = self.find_first_tag_in(cid, tag) {
                return Some(found);
            }
        }
        None
    }

    pub fn create_node(
        &mut self,
        kind: LiveNodeKind,
        tag_name: &str,
        ns: Option<String>,
        text: String,
    ) -> usize {
        let id = self.nodes.len();
        self.nodes.push(LiveNode {
            id,
            kind,
            tag_name: tag_name.to_owned(),
            namespace_uri: ns,
            attributes: Vec::new(),
            text,
            parent: None,
            children: Vec::new(),
            listeners: BTreeMap::new(),
            js_wrapper: None,
        });
        id
    }

    pub fn clone_node_subtree(&mut self, src_id: usize, deep: bool) -> usize {
        let src = self.nodes[src_id].clone();
        let new_id = self.nodes.len();
        self.nodes.push(LiveNode {
            id: new_id,
            kind: src.kind,
            tag_name: src.tag_name,
            namespace_uri: src.namespace_uri,
            attributes: src.attributes,
            text: src.text,
            parent: None,
            children: Vec::new(),
            listeners: BTreeMap::new(),
            js_wrapper: None,
        });
        if deep {
            let mut kids = Vec::with_capacity(src.children.len());
            for ch in src.children {
                let c_clone = self.clone_node_subtree(ch, true);
                self.nodes[c_clone].parent = Some(new_id);
                kids.push(c_clone);
            }
            self.nodes[new_id].children = kids;
        }
        new_id
    }

    pub fn is_connected(&self, mut id: usize) -> bool {
        let mut depth = 0usize;
        while depth < 1024 {
            if id == self.doc_id {
                return true;
            }
            match self.nodes.get(id).and_then(|n| n.parent) {
                Some(p) => {
                    id = p;
                    depth += 1;
                }
                None => return false,
            }
        }
        false
    }

    pub fn contains_node(&self, ancestor: usize, mut target: usize) -> bool {
        let mut depth = 0usize;
        while depth < 1024 {
            if target == ancestor {
                return true;
            }
            match self.nodes.get(target).and_then(|n| n.parent) {
                Some(p) => {
                    target = p;
                    depth += 1;
                }
                None => return false,
            }
        }
        false
    }

    pub fn detach_from_parent(&mut self, child_id: usize) {
        if let Some(old_p) = self.nodes[child_id].parent.take() {
            self.nodes[old_p].children.retain(|&c| c != child_id);
        }
    }

    pub fn insert_before(
        &mut self,
        parent_id: usize,
        new_child_id: usize,
        ref_child_id: Option<usize>,
    ) {
        if new_child_id == parent_id || self.contains_node(new_child_id, parent_id) {
            return;
        }
        let was_connected = self.is_connected(parent_id);

        if self.nodes[new_child_id].kind == LiveNodeKind::DocumentFragment {
            let frag_kids: Vec<usize> = std::mem::take(&mut self.nodes[new_child_id].children);
            for fk in frag_kids {
                self.nodes[fk].parent = None;
                self.insert_before(parent_id, fk, ref_child_id);
            }
            return;
        }

        self.detach_from_parent(new_child_id);
        self.nodes[new_child_id].parent = Some(parent_id);

        let children = &mut self.nodes[parent_id].children;
        if let Some(rid) = ref_child_id {
            if let Some(pos) = children.iter().position(|&c| c == rid) {
                children.insert(pos, new_child_id);
            } else {
                children.push(new_child_id);
            }
        } else {
            children.push(new_child_id);
        }
        self.dom_mutations += 1;

        if was_connected && self.nodes[new_child_id].kind == LiveNodeKind::Element {
            let tag = self.nodes[new_child_id].tag_name.as_str();
            if tag == "script" {
                self.pending_dynamic_scripts.push(new_child_id);
            }
            if tag == "html" || tag == "head" || tag == "body" {
                self.refresh_structural_refs();
            }
        }
    }

    pub fn remove_child(&mut self, parent_id: usize, child_id: usize) -> bool {
        if self.nodes[child_id].parent == Some(parent_id) {
            self.nodes[parent_id].children.retain(|&c| c != child_id);
            self.nodes[child_id].parent = None;
            self.dom_mutations += 1;
            true
        } else {
            false
        }
    }

    pub fn get_text_content(&self, id: usize) -> String {
        match self.nodes[id].kind {
            LiveNodeKind::Text | LiveNodeKind::Comment => self.nodes[id].text.clone(),
            LiveNodeKind::Element | LiveNodeKind::DocumentFragment => {
                let mut out = String::new();
                self.collect_text_recursive(id, &mut out);
                out
            }
            LiveNodeKind::Document => String::new(),
        }
    }

    fn collect_text_recursive(&self, id: usize, out: &mut String) {
        let node = &self.nodes[id];
        match node.kind {
            LiveNodeKind::Text => out.push_str(&node.text),
            LiveNodeKind::Element | LiveNodeKind::DocumentFragment => {
                for &c in &node.children {
                    self.collect_text_recursive(c, out);
                }
            }
            _ => {}
        }
    }

    pub fn set_text_content(&mut self, id: usize, text: &str) {
        match self.nodes[id].kind {
            LiveNodeKind::Text | LiveNodeKind::Comment => {
                self.nodes[id].text = text.to_owned();
                self.dom_mutations += 1;
            }
            LiveNodeKind::Element | LiveNodeKind::DocumentFragment => {
                let old_kids: Vec<usize> = std::mem::take(&mut self.nodes[id].children);
                for ok in old_kids {
                    self.nodes[ok].parent = None;
                }
                if !text.is_empty() {
                    let tid = self.create_node(LiveNodeKind::Text, "#text", None, text.to_owned());
                    self.nodes[tid].parent = Some(id);
                    self.nodes[id].children.push(tid);
                }
                self.dom_mutations += 1;
            }
            LiveNodeKind::Document => {}
        }
    }

    pub fn get_attr(&self, id: usize, name: &str) -> Option<String> {
        let lower = name.to_ascii_lowercase();
        self.nodes[id]
            .attributes
            .iter()
            .find(|(k, _)| k.to_ascii_lowercase() == lower)
            .map(|(_, v)| v.clone())
    }

    pub fn set_attr(&mut self, id: usize, name: &str, val: &str) {
        let lower = name.to_ascii_lowercase();
        if let Some(entry) = self.nodes[id]
            .attributes
            .iter_mut()
            .find(|(k, _)| k.to_ascii_lowercase() == lower)
        {
            entry.1 = val.to_owned();
        } else {
            self.nodes[id].attributes.push((lower, val.to_owned()));
        }
        self.dom_mutations += 1;
    }

    pub fn remove_attr(&mut self, id: usize, name: &str) {
        let lower = name.to_ascii_lowercase();
        let before = self.nodes[id].attributes.len();
        self.nodes[id]
            .attributes
            .retain(|(k, _)| k.to_ascii_lowercase() != lower);
        if self.nodes[id].attributes.len() != before {
            self.dom_mutations += 1;
        }
    }

    pub fn set_inner_html(&mut self, id: usize, html: &str) {
        self.template_contents.remove(&id);
        let old_kids: Vec<usize> = std::mem::take(&mut self.nodes[id].children);
        for ok in old_kids {
            self.nodes[ok].parent = None;
        }
        if html.is_empty() {
            self.dom_mutations += 1;
            return;
        }
        let parsed = HtmlParser::parse(html);
        let top_nodes = Self::extract_fragment_children(&parsed);
        let mut new_ids = Vec::with_capacity(top_nodes.len());
        for child in top_nodes {
            let cid = self.import_subtree(child, Some(id));
            new_ids.push(cid);
        }
        self.nodes[id].children = new_ids;
        self.dom_mutations += 1;
        self.refresh_structural_refs();
    }

    fn extract_fragment_children(doc: &Node) -> Vec<&Node> {
        for ch in &doc.children {
            if let Some(e) = ch.element_data() {
                if e.tag_name == "html" {
                    let mut out = Vec::new();
                    for sub in &ch.children {
                        if let Some(se) = sub.element_data() {
                            if se.tag_name == "body" || se.tag_name == "head" {
                                for k in &sub.children {
                                    out.push(k);
                                }
                            } else {
                                out.push(sub);
                            }
                        } else {
                            out.push(sub);
                        }
                    }
                    return out;
                }
            }
        }
        doc.children.iter().collect()
    }

    pub fn export_node_tree(&self, id: usize) -> Node {
        self.export_node_tree_with_host(id, None)
    }

    fn export_node_tree_with_host(&self, id: usize, shadow_host_id: Option<usize>) -> Node {
        enum Step {
            Enter(usize, Option<usize>),
            Exit(usize, usize), // (node_id, child_count)
        }

        let mut work = vec![Step::Enter(id, shadow_host_id)];
        let mut results: Vec<Node> = Vec::new();

        while let Some(step) = work.pop() {
            match step {
                Step::Enter(nid, host_opt) => {
                    let n = &self.nodes[nid];
                    let child_specs: Vec<(usize, Option<usize>)> =
                        if let Some(&sr_id) = self.shadow_roots.get(&nid) {
                            vec![(sr_id, Some(nid))]
                        } else if n.kind == LiveNodeKind::Element && n.tag_name == "slot" {
                            if let Some(host_id) = host_opt {
                                let slot_name = self.get_attr(nid, "name").unwrap_or_default();
                                let mut projected = Vec::new();
                                for &light_cid in &self.nodes[host_id].children {
                                    let light_node = &self.nodes[light_cid];
                                    let target_slot = if light_node.kind == LiveNodeKind::Element {
                                        self.get_attr(light_cid, "slot").unwrap_or_default()
                                    } else {
                                        String::new()
                                    };
                                    if target_slot == slot_name {
                                        projected.push((light_cid, None));
                                    }
                                }
                                if !projected.is_empty() {
                                    projected
                                } else {
                                    n.children.iter().map(|&cid| (cid, host_opt)).collect()
                                }
                            } else {
                                n.children.iter().map(|&cid| (cid, host_opt)).collect()
                            }
                        } else {
                            n.children.iter().map(|&cid| (cid, host_opt)).collect()
                        };

                    let count = child_specs.len();
                    work.push(Step::Exit(nid, count));
                    for (cid, h) in child_specs.into_iter().rev() {
                        work.push(Step::Enter(cid, h));
                    }
                }
                Step::Exit(nid, count) => {
                    let start = results.len().saturating_sub(count);
                    let children: Vec<Node> = results.drain(start..).collect();
                    let n = &self.nodes[nid];
                    let built = match n.kind {
                        LiveNodeKind::Document | LiveNodeKind::DocumentFragment => {
                            Node::new_document(children)
                        }
                        LiveNodeKind::Element => Node {
                            node_type: NodeType::Element(ElementData::new(
                                n.tag_name.clone(),
                                n.attributes.clone(),
                            )),
                            children,
                        },
                        LiveNodeKind::Text => Node::new_text(&n.text),
                        LiveNodeKind::Comment => Node::new_comment(&n.text),
                    };
                    results.push(built);
                }
            }
        }

        results
            .pop()
            .unwrap_or_else(|| Node::new_document(Vec::new()))
    }

    pub fn export_html(&self) -> String {
        self.export_node_tree(self.doc_id).outer_html()
    }

    pub fn export_node_inner_html(&self, id: usize) -> String {
        let mut out = String::new();
        for &cid in &self.nodes[id].children {
            out.push_str(&self.export_node_tree(cid).outer_html());
        }
        out
    }

    /// Evaluates CSS selector list within `root_id`'s subtree.
    pub fn query_selector_all(
        &self,
        root_id: usize,
        selector_str: &str,
        first_only: bool,
    ) -> Vec<usize> {
        let sels = CssParser::parse_selector_list(selector_str);
        if sels.is_empty() {
            return Vec::new();
        }
        let mut results = Vec::new();
        let mut stack = self.nodes[root_id].children.clone();
        stack.reverse();
        while let Some(cid) = stack.pop() {
            if self.nodes[cid].kind == LiveNodeKind::Element && self.matches_any_complex(cid, &sels)
            {
                results.push(cid);
                if first_only {
                    return results;
                }
            }
            for &sub in self.nodes[cid].children.iter().rev() {
                stack.push(sub);
            }
        }
        results
    }

    pub fn matches_selector_str(&self, id: usize, selector_str: &str) -> bool {
        if self.nodes[id].kind != LiveNodeKind::Element {
            return false;
        }
        let sels = CssParser::parse_selector_list(selector_str);
        !sels.is_empty() && self.matches_any_complex(id, &sels)
    }

    fn matches_any_complex(&self, id: usize, sels: &[crate::css::ComplexSelector]) -> bool {
        // Materialize minimal Node representation of target + ancestor chain for exact CssParser selector matching
        let mut chain_ids = Vec::new();
        let mut cur = Some(id);
        while let Some(nid) = cur {
            chain_ids.push(nid);
            cur = self.nodes[nid].parent;
        }
        chain_ids.reverse();
        // Skip document node
        if chain_ids
            .first()
            .is_some_and(|&r| self.nodes[r].kind == LiveNodeKind::Document)
        {
            chain_ids.remove(0);
        }
        if chain_ids.is_empty() {
            return false;
        }
        let chain_nodes: Vec<Node> = chain_ids
            .iter()
            .map(|&nid| {
                let ln = &self.nodes[nid];
                Node {
                    node_type: NodeType::Element(ElementData::new(
                        ln.tag_name.clone(),
                        ln.attributes.clone(),
                    )),
                    children: Vec::new(),
                }
            })
            .collect();
        let target_node = chain_nodes.last().unwrap();
        let ancestors: Vec<&Node> = chain_nodes[..chain_nodes.len() - 1].iter().collect();

        // Collect element siblings for structural pseudo-classes (:first-child, :nth-child, etc.)
        let (sib_nodes, elem_idx) = if let Some(pid) = self.nodes[id].parent {
            let mut s_nodes = Vec::new();
            let mut idx = 0usize;
            for &sid in &self.nodes[pid].children {
                if self.nodes[sid].kind == LiveNodeKind::Element {
                    if sid == id {
                        idx = s_nodes.len();
                    }
                    let sn = &self.nodes[sid];
                    s_nodes.push(Node {
                        node_type: NodeType::Element(ElementData::new(
                            sn.tag_name.clone(),
                            sn.attributes.clone(),
                        )),
                        children: Vec::new(),
                    });
                }
            }
            (s_nodes, idx)
        } else {
            (vec![target_node.clone()], 0)
        };

        sels.iter()
            .any(|cs| cs.matches_in_tree(target_node, &ancestors, &sib_nodes, elem_idx))
    }

    pub fn collect_by_tag(&self, root_id: usize, tag_lower: &str) -> Vec<usize> {
        let all_tags = tag_lower == "*";
        let mut out = Vec::new();
        let mut stack: Vec<usize> = self.nodes[root_id].children.iter().copied().rev().collect();
        while let Some(cid) = stack.pop() {
            if self.nodes[cid].kind == LiveNodeKind::Element
                && (all_tags || self.nodes[cid].tag_name == tag_lower)
            {
                out.push(cid);
            }
            for &sub in self.nodes[cid].children.iter().rev() {
                stack.push(sub);
            }
        }
        out
    }

    pub fn collect_by_class(&self, root_id: usize, classes: &[&str]) -> Vec<usize> {
        if classes.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut stack: Vec<usize> = self.nodes[root_id].children.iter().copied().rev().collect();
        while let Some(cid) = stack.pop() {
            if self.nodes[cid].kind == LiveNodeKind::Element {
                if let Some(cls_str) = self.get_attr(cid, "class") {
                    let has_all = classes
                        .iter()
                        .all(|want| cls_str.split_whitespace().any(|c| c == *want));
                    if has_all {
                        out.push(cid);
                    }
                }
            }
            for &sub in self.nodes[cid].children.iter().rev() {
                stack.push(sub);
            }
        }
        out
    }

    pub fn get_element_by_id(&self, root_id: usize, want_id: &str) -> Option<usize> {
        let mut stack: Vec<usize> = self.nodes[root_id].children.iter().copied().rev().collect();
        while let Some(cid) = stack.pop() {
            if self.nodes[cid].kind == LiveNodeKind::Element
                && self.get_attr(cid, "id").as_deref() == Some(want_id)
            {
                return Some(cid);
            }
            for &sub in self.nodes[cid].children.iter().rev() {
                stack.push(sub);
            }
        }
        None
    }
}

/// Initializes WebIDL DOM prototypes and binds `document` onto `context`.
pub fn init_dom_globals(arena: Rc<RefCell<DomArena>>, context: &mut Context) -> JsObject {
    let et_proto = JsObject::with_object_proto(context.intrinsics());
    let node_proto =
        JsObject::from_proto_and_data(et_proto.clone(), DomNodeData { id: usize::MAX });
    let elem_proto =
        JsObject::from_proto_and_data(node_proto.clone(), DomNodeData { id: usize::MAX });
    let html_elem_proto =
        JsObject::from_proto_and_data(elem_proto.clone(), DomNodeData { id: usize::MAX });
    let html_template_proto =
        JsObject::from_proto_and_data(html_elem_proto.clone(), DomNodeData { id: usize::MAX });
    let text_proto =
        JsObject::from_proto_and_data(node_proto.clone(), DomNodeData { id: usize::MAX });
    let comment_proto =
        JsObject::from_proto_and_data(node_proto.clone(), DomNodeData { id: usize::MAX });
    let frag_proto =
        JsObject::from_proto_and_data(node_proto.clone(), DomNodeData { id: usize::MAX });
    let doc_proto =
        JsObject::from_proto_and_data(node_proto.clone(), DomNodeData { id: usize::MAX });
    let cl_proto = JsObject::with_object_proto(context.intrinsics());
    let style_proto = JsObject::with_object_proto(context.intrinsics());

    // EventTarget methods
    bind_et_methods(&et_proto, arena.clone(), context);
    // Node properties & methods
    bind_node_proto(&node_proto, arena.clone(), context);
    // ClassList & Style prototypes
    bind_class_list_proto(&cl_proto, arena.clone(), context);
    bind_style_proto(&style_proto, arena.clone(), context);
    // Element & HTMLElement properties & methods
    bind_element_proto(&elem_proto, arena.clone(), context);
    // Text/Comment properties
    bind_char_data_proto(&text_proto, arena.clone(), context);
    bind_char_data_proto(&comment_proto, arena.clone(), context);
    // DocumentFragment queries
    bind_fragment_proto(&frag_proto, arena.clone(), context);
    // Document methods & getters
    bind_document_proto(&doc_proto, arena.clone(), context);
    // HTMLTemplateElement .content
    def_getter_setter(
        &html_template_proto,
        "content",
        arena.clone(),
        |this, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let fid = {
                let mut a = arena.borrow_mut();
                if let Some(&existing) = a.template_contents.get(&id) {
                    existing
                } else {
                    let f = a.create_node(
                        LiveNodeKind::DocumentFragment,
                        "#document-fragment",
                        None,
                        String::new(),
                    );
                    let kids = a.nodes[id].children.clone();
                    for &cid in &kids {
                        let cloned = a.clone_node_subtree(cid, true);
                        a.insert_before(f, cloned, None);
                    }
                    a.template_contents.insert(id, f);
                    f
                }
            };
            Ok(wrap_node(arena, fid, ctx))
        },
        Some(no_setter),
        context,
    );

    // Expose DOM constructors (`Node`, `Element`, `HTMLElement`, `HTML*Element`, `Document`, etc.)
    register_dom_constructor("EventTarget", et_proto.clone(), context);
    let node_ctor = register_dom_constructor("Node", node_proto.clone(), context);
    for (cname, cval) in [
        ("ELEMENT_NODE", 1_i32),
        ("ATTRIBUTE_NODE", 2),
        ("TEXT_NODE", 3),
        ("CDATA_SECTION_NODE", 4),
        ("ENTITY_REFERENCE_NODE", 5),
        ("ENTITY_NODE", 6),
        ("PROCESSING_INSTRUCTION_NODE", 7),
        ("COMMENT_NODE", 8),
        ("DOCUMENT_NODE", 9),
        ("DOCUMENT_TYPE_NODE", 10),
        ("DOCUMENT_FRAGMENT_NODE", 11),
        ("NOTATION_NODE", 12),
        ("DOCUMENT_POSITION_DISCONNECTED", 1),
        ("DOCUMENT_POSITION_PRECEDING", 2),
        ("DOCUMENT_POSITION_FOLLOWING", 4),
        ("DOCUMENT_POSITION_CONTAINS", 8),
        ("DOCUMENT_POSITION_CONTAINED_BY", 16),
        ("DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC", 32),
    ] {
        let _ = node_ctor.set(js_string!(cname), cval, false, context);
    }
    register_dom_constructor("Element", elem_proto.clone(), context);
    register_dom_constructor("HTMLElement", html_elem_proto.clone(), context);
    register_dom_constructor("SVGElement", elem_proto.clone(), context);
    register_dom_constructor("SVGSVGElement", elem_proto.clone(), context);
    register_dom_constructor("SVGPathElement", elem_proto.clone(), context);
    register_dom_constructor("CharacterData", node_proto.clone(), context);
    register_dom_constructor("Text", text_proto.clone(), context);
    register_dom_constructor("Comment", comment_proto.clone(), context);
    register_dom_constructor("DocumentFragment", frag_proto.clone(), context);
    register_dom_constructor("Document", doc_proto.clone(), context);
    register_dom_constructor("HTMLDocument", doc_proto.clone(), context);
    for html_ctor in [
        "HTMLAnchorElement",
        "HTMLAreaElement",
        "HTMLAudioElement",
        "HTMLBRElement",
        "HTMLBaseElement",
        "HTMLBodyElement",
        "HTMLButtonElement",
        "HTMLCanvasElement",
        "HTMLDListElement",
        "HTMLDataElement",
        "HTMLDetailsElement",
        "HTMLDialogElement",
        "HTMLDivElement",
        "HTMLEmbedElement",
        "HTMLFieldSetElement",
        "HTMLFormElement",
        "HTMLHRElement",
        "HTMLHeadElement",
        "HTMLHeadingElement",
        "HTMLHtmlElement",
        "HTMLIFrameElement",
        "HTMLImageElement",
        "HTMLInputElement",
        "HTMLLIElement",
        "HTMLLabelElement",
        "HTMLLegendElement",
        "HTMLLinkElement",
        "HTMLMapElement",
        "HTMLMediaElement",
        "HTMLMenuElement",
        "HTMLMetaElement",
        "HTMLMeterElement",
        "HTMLModElement",
        "HTMLOListElement",
        "HTMLObjectElement",
        "HTMLOptGroupElement",
        "HTMLOptionElement",
        "HTMLOutputElement",
        "HTMLParagraphElement",
        "HTMLPictureElement",
        "HTMLPreElement",
        "HTMLProgressElement",
        "HTMLQuoteElement",
        "HTMLScriptElement",
        "HTMLSelectElement",
        "HTMLSlotElement",
        "HTMLSourceElement",
        "HTMLSpanElement",
        "HTMLStyleElement",
        "HTMLTableCaptionElement",
        "HTMLTableCellElement",
        "HTMLTableColElement",
        "HTMLTableElement",
        "HTMLTableRowElement",
        "HTMLTableSectionElement",
        "HTMLTextAreaElement",
        "HTMLTimeElement",
        "HTMLTitleElement",
        "HTMLTrackElement",
        "HTMLUListElement",
        "HTMLUnknownElement",
        "HTMLVideoElement",
        "ShadowRoot",
    ] {
        register_dom_constructor(html_ctor, html_elem_proto.clone(), context);
    }
    register_dom_constructor("HTMLTemplateElement", html_template_proto.clone(), context);

    {
        let mut a = arena.borrow_mut();
        a.prototypes = Some(DomPrototypes {
            event_target: et_proto.upcast(),
            node: node_proto.upcast(),
            element: elem_proto.upcast(),
            html_element: html_elem_proto.upcast(),
            html_template: html_template_proto.upcast(),
            text: text_proto.upcast(),
            comment: comment_proto.upcast(),
            fragment: frag_proto.upcast(),
            document: doc_proto.upcast(),
            class_list: cl_proto,
            style: style_proto,
        });
    }

    let doc_val = wrap_node(&arena, 0, context);
    let doc_obj = doc_val.as_object().unwrap();
    let _ = context.register_global_property(js_string!("document"), doc_val, Attribute::all());
    doc_obj
}

fn register_dom_constructor<T: boa_engine::NativeObject>(
    name: &str,
    proto: JsObject<T>,
    context: &mut Context,
) -> JsObject {
    let p_up: JsObject = proto.upcast();
    let ctor = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_fn_ptr(|_this, _args, _ctx| Ok(JsValue::undefined())),
    )
    .name(js_string!(name))
    .length(0)
    .constructor(true)
    .build();
    let _ = ctor.set(js_string!("prototype"), p_up.clone(), false, context);
    let _ = p_up.set(js_string!("constructor"), ctor.clone(), false, context);
    let _ = context.register_global_property(js_string!(name), ctor.clone(), Attribute::all());
    ctor.into()
}

pub(crate) fn get_node_id(this: &JsValue) -> Option<usize> {
    let obj = this.as_object()?;
    let data = obj.downcast_ref::<DomNodeData>()?;
    if data.id == usize::MAX {
        None
    } else {
        Some(data.id)
    }
}

pub fn wrap_node(arena: &Rc<RefCell<DomArena>>, id: usize, _context: &mut Context) -> JsValue {
    {
        let a = arena.borrow();
        if let Some(ln) = a.nodes.get(id) {
            if let Some(ref existing) = ln.js_wrapper {
                return existing.clone().into();
            }
        } else {
            return JsValue::null();
        }
    }
    let proto = {
        let a = arena.borrow();
        let protos = a.prototypes.as_ref().unwrap();
        match a.nodes[id].kind {
            LiveNodeKind::Document => protos.document.clone(),
            LiveNodeKind::Element => {
                if a.nodes[id].tag_name == "svg" {
                    protos.element.clone()
                } else if a.nodes[id].tag_name == "template" {
                    protos.html_template.clone()
                } else {
                    protos.html_element.clone()
                }
            }
            LiveNodeKind::Text => protos.text.clone(),
            LiveNodeKind::Comment => protos.comment.clone(),
            LiveNodeKind::DocumentFragment => protos.fragment.clone(),
        }
    };
    let obj: JsObject = JsObject::from_proto_and_data(proto, DomNodeData { id }).upcast();
    arena.borrow_mut().nodes[id].js_wrapper = Some(obj.clone());
    obj.into()
}

fn wrap_node_opt(
    arena: &Rc<RefCell<DomArena>>,
    id: Option<usize>,
    context: &mut Context,
) -> JsValue {
    match id {
        Some(nid) => wrap_node(arena, nid, context),
        None => JsValue::null(),
    }
}

fn wrap_node_list(arena: &Rc<RefCell<DomArena>>, ids: &[usize], context: &mut Context) -> JsValue {
    let Ok(arr) = JsArray::new(context) else {
        return JsValue::undefined();
    };
    for &id in ids {
        let _ = arr.push(wrap_node(arena, id, context), context);
    }
    let _ = arr.set(
        js_string!("item"),
        FunctionObjectBuilder::new(
            context.realm(),
            NativeFunction::from_fn_ptr(|this, args, ctx| {
                let idx = args
                    .first()
                    .map(|v| v.to_number(ctx))
                    .transpose()?
                    .unwrap_or(0.0) as i64;
                if idx < 0 {
                    return Ok(JsValue::null());
                }
                if let Some(o) = this.as_object() {
                    let v = o.get(idx as u32, ctx)?;
                    return Ok(if v.is_undefined() { JsValue::null() } else { v });
                }
                Ok(JsValue::null())
            }),
        )
        .build(),
        false,
        context,
    );
    arr.into()
}

fn def_method<F>(
    target: &JsObject,
    name: &str,
    arena: Rc<RefCell<DomArena>>,
    func: F,
    context: &mut Context,
) where
    F: Fn(&JsValue, &[JsValue], &Rc<RefCell<DomArena>>, &mut Context) -> JsResult<JsValue>
        + 'static,
{
    let f = NativeFunction::from_copy_closure_with_captures(
        |_this, _args, _cap, _ctx| Err(JsNativeError::typ().into()),
        (),
    );
    let _ = f;
    type DomMethodFn =
        Rc<dyn Fn(&JsValue, &[JsValue], &Rc<RefCell<DomArena>>, &mut Context) -> JsResult<JsValue>>;
    let rc_fn: DomMethodFn = Rc::new(func);
    #[derive(Clone, Trace, Finalize)]
    struct Cap {
        #[unsafe_ignore_trace]
        arena: Rc<RefCell<DomArena>>,
        #[unsafe_ignore_trace]
        f: DomMethodFn,
    }
    let nf = NativeFunction::from_copy_closure_with_captures(
        |this, args, cap, ctx| (cap.f)(this, args, &cap.arena, ctx),
        Cap { arena, f: rc_fn },
    );
    let obj = FunctionObjectBuilder::new(context.realm(), nf)
        .name(js_string!(name))
        .build();
    let _ = target.set(js_string!(name), obj, false, context);
}

fn def_getter_setter<G, S>(
    target: &JsObject,
    name: &str,
    arena: Rc<RefCell<DomArena>>,
    getter: G,
    setter: Option<S>,
    context: &mut Context,
) where
    G: Fn(&JsValue, &Rc<RefCell<DomArena>>, &mut Context) -> JsResult<JsValue> + 'static,
    S: Fn(&JsValue, &JsValue, &Rc<RefCell<DomArena>>, &mut Context) -> JsResult<()> + 'static,
{
    type DomGetterFn =
        Rc<dyn Fn(&JsValue, &Rc<RefCell<DomArena>>, &mut Context) -> JsResult<JsValue>>;
    #[derive(Clone, Trace, Finalize)]
    struct GCap {
        #[unsafe_ignore_trace]
        arena: Rc<RefCell<DomArena>>,
        #[unsafe_ignore_trace]
        g: DomGetterFn,
    }
    let g_obj = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |this, _args, cap, ctx| (cap.g)(this, &cap.arena, ctx),
            GCap {
                arena: arena.clone(),
                g: Rc::new(getter),
            },
        ),
    )
    .name(js_string!(format!("get {}", name)))
    .build();

    let mut desc = PropertyDescriptor::builder()
        .get(g_obj)
        .enumerable(true)
        .configurable(true);

    if let Some(s_fn) = setter {
        type DomSetterFn =
            Rc<dyn Fn(&JsValue, &JsValue, &Rc<RefCell<DomArena>>, &mut Context) -> JsResult<()>>;
        #[derive(Clone, Trace, Finalize)]
        struct SCap {
            #[unsafe_ignore_trace]
            arena: Rc<RefCell<DomArena>>,
            #[unsafe_ignore_trace]
            s: DomSetterFn,
        }
        let s_obj = FunctionObjectBuilder::new(
            context.realm(),
            NativeFunction::from_copy_closure_with_captures(
                |this, args, cap, ctx| {
                    let val = args.first().cloned().unwrap_or_else(JsValue::undefined);
                    (cap.s)(this, &val, &cap.arena, ctx)?;
                    Ok(JsValue::undefined())
                },
                SCap {
                    arena,
                    s: Rc::new(s_fn),
                },
            ),
        )
        .name(js_string!(format!("set {}", name)))
        .build();
        desc = desc.set(s_obj);
    }

    let _ = target.define_property_or_throw(js_string!(name), desc.build(), context);
}

fn no_setter(_: &JsValue, _: &JsValue, _: &Rc<RefCell<DomArena>>, _: &mut Context) -> JsResult<()> {
    Ok(())
}

fn bind_et_methods(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_method(
        proto,
        "addEventListener",
        arena.clone(),
        |this, args, arena, ctx| {
            let ev_name = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let Some(cb) = args.get(1).and_then(|v| v.as_object()) else {
                return Ok(JsValue::undefined());
            };
            if ev_name.is_empty() || !cb.is_callable() {
                return Ok(JsValue::undefined());
            }
            if let Some(id) = get_node_id(this) {
                let mut flags = 0u8;
                if let Some(opt_val) = args.get(2) {
                    if let Some(b) = opt_val.as_boolean() {
                        if b {
                            flags |= 2; // capture
                        }
                    } else if let Some(o) = opt_val.as_object() {
                        if o.get(js_string!("once"), ctx)
                            .ok()
                            .is_some_and(|v| v.to_boolean())
                        {
                            flags |= 1;
                        }
                        if o.get(js_string!("capture"), ctx)
                            .ok()
                            .is_some_and(|v| v.to_boolean())
                        {
                            flags |= 2;
                        }
                        if o.get(js_string!("passive"), ctx)
                            .ok()
                            .is_some_and(|v| v.to_boolean())
                        {
                            flags |= 4;
                        }
                    }
                }
                arena.borrow_mut().nodes[id]
                    .listeners
                    .entry(ev_name)
                    .or_default()
                    .push((cb.clone(), flags));
            } else if let Some(obj) = this.as_object() {
                let map = match obj.get(js_string!("__aeroEvMap"), ctx) {
                    Ok(v) if v.is_object() => v.as_object().unwrap(),
                    _ => {
                        let m = JsObject::with_object_proto(ctx.intrinsics());
                        let _ = obj.set(js_string!("__aeroEvMap"), m.clone(), false, ctx);
                        m
                    }
                };
                let arr = match map.get(js_string!(ev_name.as_str()), ctx) {
                    Ok(v) if v.is_object() => v.as_object().unwrap(),
                    _ => {
                        let a = JsArray::new(ctx)?;
                        let _ = map.set(js_string!(ev_name.as_str()), a.clone(), false, ctx);
                        a.into()
                    }
                };
                if let Some(len) = arr
                    .get(js_string!("length"), ctx)
                    .ok()
                    .and_then(|v| v.to_u32(ctx).ok())
                {
                    let _ = arr.set(len, cb.clone(), false, ctx);
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "removeEventListener",
        arena.clone(),
        |this, args, arena, ctx| {
            let ev_name = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let Some(cb) = args.get(1).and_then(|v| v.as_object()) else {
                return Ok(JsValue::undefined());
            };
            if let Some(id) = get_node_id(this) {
                if let Some(vec) = arena.borrow_mut().nodes[id].listeners.get_mut(&ev_name) {
                    vec.retain(|(f, _)| !JsObject::equals(f, &cb));
                }
            } else if let Some(obj) = this.as_object() {
                if let Ok(map_val) = obj.get(js_string!("__aeroEvMap"), ctx) {
                    if let Some(map) = map_val.as_object() {
                        if let Ok(arr_val) = map.get(js_string!(ev_name.as_str()), ctx) {
                            if let Some(arr) = arr_val.as_object() {
                                let len = arr
                                    .get(js_string!("length"), ctx)
                                    .ok()
                                    .and_then(|v| v.to_u32(ctx).ok())
                                    .unwrap_or(0);
                                if let Ok(new_arr) = JsArray::new(ctx) {
                                    for i in 0..len {
                                        if let Ok(item) = arr.get(i, ctx) {
                                            if item
                                                .as_object()
                                                .is_none_or(|o| !JsObject::equals(&o, &cb))
                                            {
                                                let _ = new_arr.push(item, ctx);
                                            }
                                        }
                                    }
                                    let _ =
                                        map.set(js_string!(ev_name.as_str()), new_arr, false, ctx);
                                }
                            }
                        }
                    }
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "dispatchEvent",
        arena,
        |this, args, arena, ctx| {
            let Some(ev_obj) = args.first().and_then(|v| v.as_object()) else {
                return Ok(JsValue::from(true));
            };
            let ev_type = ev_obj
                .get(js_string!("type"), ctx)?
                .to_string(ctx)?
                .to_std_string_escaped();
            let _ = ev_obj.set(js_string!("target"), this.clone(), false, ctx);
            let _ = ev_obj.set(js_string!("currentTarget"), this.clone(), false, ctx);
            if let Some(id) = get_node_id(this) {
                let bubbles = ev_obj
                    .get(js_string!("bubbles"), ctx)
                    .ok()
                    .is_some_and(|v| v.to_boolean());
                // Collect ancestor chain [root, ..., parent]
                let mut ancestors = Vec::new();
                {
                    let a = arena.borrow();
                    let mut cur = a.nodes.get(id).and_then(|n| n.parent);
                    while let Some(pid) = cur {
                        ancestors.push(pid);
                        cur = a.nodes.get(pid).and_then(|n| n.parent);
                    }
                }
                ancestors.reverse();

                let fire_on_node = |nid: usize,
                                    want_capture: Option<bool>,
                                    ctx: &mut Context|
                 -> bool {
                    let cbs = arena
                        .borrow()
                        .nodes
                        .get(nid)
                        .and_then(|n| n.listeners.get(&ev_type).cloned())
                        .unwrap_or_default();
                    if cbs.iter().any(|(_, f)| (f & 1) != 0) {
                        if let Some(vec) = arena.borrow_mut().nodes[nid].listeners.get_mut(&ev_type)
                        {
                            vec.retain(|(_, f)| {
                                let is_once = (f & 1) != 0;
                                let is_cap = (f & 2) != 0;
                                !(is_once && want_capture.is_none_or(|wc| wc == is_cap))
                            });
                        }
                    }
                    let cur_target = wrap_node(arena, nid, ctx);
                    let _ = ev_obj.set(js_string!("currentTarget"), cur_target.clone(), false, ctx);
                    for (cb, flags) in cbs {
                        let is_cap = (flags & 2) != 0;
                        if let Some(wc) = want_capture {
                            if is_cap != wc {
                                continue;
                            }
                        }
                        let is_passive = (flags & 4) != 0;
                        let _ = ev_obj.set(js_string!("_passive"), is_passive, false, ctx);
                        let _ = cb.call(&cur_target, &[ev_obj.clone().into()], ctx);
                        let _ = ev_obj.set(js_string!("_passive"), false, false, ctx);
                        if ev_obj
                            .get(js_string!("_immediateStopped"), ctx)
                            .ok()
                            .is_some_and(|v| v.to_boolean())
                        {
                            return true;
                        }
                    }
                    ev_obj
                        .get(js_string!("_stopped"), ctx)
                        .ok()
                        .is_some_and(|v| v.to_boolean())
                };

                // 1. Capture phase (root -> parent)
                let mut stopped = false;
                for &aid in &ancestors {
                    if fire_on_node(aid, Some(true), ctx) {
                        stopped = true;
                        break;
                    }
                }
                // 2. Target phase (all listeners on target)
                if !stopped {
                    stopped = fire_on_node(id, None, ctx);
                }
                // 3. Bubble phase (parent -> root)
                if !stopped && bubbles {
                    for &aid in ancestors.iter().rev() {
                        if fire_on_node(aid, Some(false), ctx) {
                            break;
                        }
                    }
                }
                let prevented = ev_obj
                    .get(js_string!("defaultPrevented"), ctx)
                    .ok()
                    .is_some_and(|v| v.to_boolean());
                return Ok(JsValue::from(!prevented));
            } else if let Some(obj) = this.as_object() {
                if let Ok(map_val) = obj.get(js_string!("__aeroEvMap"), ctx) {
                    if let Some(map) = map_val.as_object() {
                        if let Ok(arr_val) = map.get(js_string!(ev_type.as_str()), ctx) {
                            if let Some(arr) = arr_val.as_object() {
                                let len = arr
                                    .get(js_string!("length"), ctx)
                                    .ok()
                                    .and_then(|v| v.to_u32(ctx).ok())
                                    .unwrap_or(0);
                                let mut snapshot = Vec::with_capacity(len as usize);
                                for i in 0..len {
                                    if let Ok(item) = arr.get(i, ctx) {
                                        if let Some(cb) = item.as_object() {
                                            if cb.is_callable() {
                                                snapshot.push(cb);
                                            }
                                        }
                                    }
                                }
                                for cb in snapshot {
                                    let _ = cb.call(this, &[ev_obj.clone().into()], ctx);
                                }
                            }
                        }
                    }
                }
            }
            Ok(JsValue::from(true))
        },
        ctx,
    );
}

fn bind_node_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    // Constant Node types
    for (cname, cval) in [
        ("ELEMENT_NODE", 1),
        ("TEXT_NODE", 3),
        ("COMMENT_NODE", 8),
        ("DOCUMENT_NODE", 9),
        ("DOCUMENT_FRAGMENT_NODE", 11),
    ] {
        let _ = proto.set(js_string!(cname), cval, false, ctx);
    }

    def_getter_setter(
        proto,
        "nodeType",
        arena.clone(),
        |this, arena, _| {
            let id = get_node_id(this).unwrap_or(0);
            let code = match arena.borrow().nodes[id].kind {
                LiveNodeKind::Element => 1,
                LiveNodeKind::Text => 3,
                LiveNodeKind::Comment => 8,
                LiveNodeKind::Document => 9,
                LiveNodeKind::DocumentFragment => 11,
            };
            Ok(JsValue::from(code))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "nodeName",
        arena.clone(),
        |this, arena, _| {
            let id = get_node_id(this).unwrap_or(0);
            let a = arena.borrow();
            let n = &a.nodes[id];
            let s = match n.kind {
                LiveNodeKind::Element => n.tag_name.to_ascii_uppercase(),
                LiveNodeKind::Text => "#text".to_owned(),
                LiveNodeKind::Comment => "#comment".to_owned(),
                LiveNodeKind::Document => "#document".to_owned(),
                LiveNodeKind::DocumentFragment => "#document-fragment".to_owned(),
            };
            Ok(JsValue::from(js_string!(s)))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "nodeValue",
        arena.clone(),
        |this, arena, _| {
            let id = get_node_id(this).unwrap_or(0);
            let a = arena.borrow();
            let n = &a.nodes[id];
            match n.kind {
                LiveNodeKind::Text | LiveNodeKind::Comment => {
                    Ok(JsValue::from(js_string!(n.text.as_str())))
                }
                _ => Ok(JsValue::null()),
            }
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    let mut a = arena.borrow_mut();
                    if matches!(a.nodes[id].kind, LiveNodeKind::Text | LiveNodeKind::Comment) {
                        a.nodes[id].text = s;
                        a.dom_mutations += 1;
                    }
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "textContent",
        arena.clone(),
        |this, arena, _| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::from(js_string!("")));
            };
            let txt = arena.borrow().get_text_content(id);
            Ok(JsValue::from(js_string!(txt)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let txt = if val.is_null() || val.is_undefined() {
                        String::new()
                    } else {
                        val.to_string(ctx)?.to_std_string_escaped()
                    };
                    arena.borrow_mut().set_text_content(id, &txt);
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "parentNode",
        arena.clone(),
        |this, arena, ctx| {
            let p = get_node_id(this).and_then(|id| arena.borrow().nodes[id].parent);
            Ok(wrap_node_opt(arena, p, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "parentElement",
        arena.clone(),
        |this, arena, ctx| {
            let p = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                a.nodes[id]
                    .parent
                    .filter(|&pid| a.nodes[pid].kind == LiveNodeKind::Element)
            });
            Ok(wrap_node_opt(arena, p, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "ownerDocument",
        arena.clone(),
        |this, arena, ctx| {
            let id = get_node_id(this);
            if id == Some(0) {
                Ok(JsValue::null())
            } else {
                Ok(wrap_node(arena, 0, ctx))
            }
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "baseURI",
        arena.clone(),
        |_, arena, _| {
            Ok(JsValue::from(js_string!(arena
                .borrow()
                .document_url
                .as_str())))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "isConnected",
        arena.clone(),
        |this, arena, _| {
            let conn = get_node_id(this).is_some_and(|id| arena.borrow().is_connected(id));
            Ok(JsValue::from(conn))
        },
        Some(no_setter),
        ctx,
    );
    def_method(
        proto,
        "getRootNode",
        arena.clone(),
        |this, _, arena, ctx| {
            let root = get_node_id(this).map(|mut id| {
                let a = arena.borrow();
                while let Some(p) = a.nodes[id].parent {
                    id = p;
                }
                id
            });
            Ok(wrap_node_opt(arena, root, ctx))
        },
        ctx,
    );
    def_getter_setter(
        proto,
        "childNodes",
        arena.clone(),
        |this, arena, ctx| {
            let kids = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].children.clone())
                .unwrap_or_default();
            Ok(wrap_node_list(arena, &kids, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "firstChild",
        arena.clone(),
        |this, arena, ctx| {
            let f =
                get_node_id(this).and_then(|id| arena.borrow().nodes[id].children.first().copied());
            Ok(wrap_node_opt(arena, f, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "lastChild",
        arena.clone(),
        |this, arena, ctx| {
            let l =
                get_node_id(this).and_then(|id| arena.borrow().nodes[id].children.last().copied());
            Ok(wrap_node_opt(arena, l, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "nextSibling",
        arena.clone(),
        |this, arena, ctx| {
            let nxt = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                let pid = a.nodes[id].parent?;
                let ch = &a.nodes[pid].children;
                let pos = ch.iter().position(|&c| c == id)?;
                ch.get(pos + 1).copied()
            });
            Ok(wrap_node_opt(arena, nxt, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "previousSibling",
        arena.clone(),
        |this, arena, ctx| {
            let prev = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                let pid = a.nodes[id].parent?;
                let ch = &a.nodes[pid].children;
                let pos = ch.iter().position(|&c| c == id)?;
                if pos > 0 {
                    ch.get(pos - 1).copied()
                } else {
                    None
                }
            });
            Ok(wrap_node_opt(arena, prev, ctx))
        },
        Some(no_setter),
        ctx,
    );

    def_method(
        proto,
        "appendChild",
        arena.clone(),
        |this, args, arena, _| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let child_val = args.first().cloned().unwrap_or_else(JsValue::null);
            if let Some(cid) = get_node_id(&child_val) {
                arena.borrow_mut().insert_before(pid, cid, None);
            }
            Ok(child_val)
        },
        ctx,
    );
    def_method(
        proto,
        "insertBefore",
        arena.clone(),
        |this, args, arena, _| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let child_val = args.first().cloned().unwrap_or_else(JsValue::null);
            let ref_id = args.get(1).and_then(get_node_id);
            if let Some(cid) = get_node_id(&child_val) {
                arena.borrow_mut().insert_before(pid, cid, ref_id);
            }
            Ok(child_val)
        },
        ctx,
    );
    def_method(
        proto,
        "removeChild",
        arena.clone(),
        |this, args, arena, _| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let child_val = args.first().cloned().unwrap_or_else(JsValue::null);
            if let Some(cid) = get_node_id(&child_val) {
                arena.borrow_mut().remove_child(pid, cid);
            }
            Ok(child_val)
        },
        ctx,
    );
    def_method(
        proto,
        "replaceChild",
        arena.clone(),
        |this, args, arena, _| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let new_val = args.first().cloned().unwrap_or_else(JsValue::null);
            let old_val = args.get(1).cloned().unwrap_or_else(JsValue::null);
            if let (Some(nid), Some(oid)) = (get_node_id(&new_val), get_node_id(&old_val)) {
                let mut a = arena.borrow_mut();
                a.insert_before(pid, nid, Some(oid));
                a.remove_child(pid, oid);
            }
            Ok(old_val)
        },
        ctx,
    );
    def_method(
        proto,
        "cloneNode",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let deep = args.first().is_some_and(|v| v.to_boolean());
            let new_id = arena.borrow_mut().clone_node_subtree(id, deep);
            Ok(wrap_node(arena, new_id, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "contains",
        arena.clone(),
        |this, args, arena, _| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::from(false));
            };
            let Some(cid) = args.first().and_then(get_node_id) else {
                return Ok(JsValue::from(false));
            };
            Ok(JsValue::from(arena.borrow().contains_node(pid, cid)))
        },
        ctx,
    );
    def_method(
        proto,
        "hasChildNodes",
        arena.clone(),
        |this, _, arena, _| {
            let has =
                get_node_id(this).is_some_and(|id| !arena.borrow().nodes[id].children.is_empty());
            Ok(JsValue::from(has))
        },
        ctx,
    );
    def_method(
        proto,
        "append",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            for a in args {
                if let Some(cid) = get_node_id(a) {
                    arena.borrow_mut().insert_before(pid, cid, None);
                } else {
                    let s = a.to_string(ctx)?.to_std_string_escaped();
                    let tid = arena
                        .borrow_mut()
                        .create_node(LiveNodeKind::Text, "#text", None, s);
                    arena.borrow_mut().insert_before(pid, tid, None);
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "prepend",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let first = arena.borrow().nodes[pid].children.first().copied();
            for a in args {
                if let Some(cid) = get_node_id(a) {
                    arena.borrow_mut().insert_before(pid, cid, first);
                } else {
                    let s = a.to_string(ctx)?.to_std_string_escaped();
                    let tid = arena
                        .borrow_mut()
                        .create_node(LiveNodeKind::Text, "#text", None, s);
                    arena.borrow_mut().insert_before(pid, tid, first);
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "remove",
        arena.clone(),
        |this, _, arena, _| {
            if let Some(id) = get_node_id(this) {
                arena.borrow_mut().detach_from_parent(id);
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "after",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let (parent_opt, next_sib) = {
                let a = arena.borrow();
                if let Some(pid) = a.nodes[id].parent {
                    let pos = a.nodes[pid].children.iter().position(|&c| c == id);
                    let nxt = pos.and_then(|p| a.nodes[pid].children.get(p + 1).copied());
                    (Some(pid), nxt)
                } else {
                    (None, None)
                }
            };
            if let Some(pid) = parent_opt {
                for a_val in args {
                    if let Some(cid) = get_node_id(a_val) {
                        arena.borrow_mut().insert_before(pid, cid, next_sib);
                    } else {
                        let s = a_val.to_string(ctx)?.to_std_string_escaped();
                        let tid =
                            arena
                                .borrow_mut()
                                .create_node(LiveNodeKind::Text, "#text", None, s);
                        arena.borrow_mut().insert_before(pid, tid, next_sib);
                    }
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "before",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let parent_opt = arena.borrow().nodes[id].parent;
            if let Some(pid) = parent_opt {
                for a_val in args {
                    if let Some(cid) = get_node_id(a_val) {
                        arena.borrow_mut().insert_before(pid, cid, Some(id));
                    } else {
                        let s = a_val.to_string(ctx)?.to_std_string_escaped();
                        let tid =
                            arena
                                .borrow_mut()
                                .create_node(LiveNodeKind::Text, "#text", None, s);
                        arena.borrow_mut().insert_before(pid, tid, Some(id));
                    }
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "replaceWith",
        arena,
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let parent_opt = arena.borrow().nodes[id].parent;
            if let Some(pid) = parent_opt {
                for a_val in args {
                    if let Some(cid) = get_node_id(a_val) {
                        arena.borrow_mut().insert_before(pid, cid, Some(id));
                    } else {
                        let s = a_val.to_string(ctx)?.to_std_string_escaped();
                        let tid =
                            arena
                                .borrow_mut()
                                .create_node(LiveNodeKind::Text, "#text", None, s);
                        arena.borrow_mut().insert_before(pid, tid, Some(id));
                    }
                }
                arena.borrow_mut().detach_from_parent(id);
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
}

fn bind_class_list_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_method(
        proto,
        "add",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::undefined());
            };
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            let mut classes: Vec<String> = cur.split_whitespace().map(|s| s.to_owned()).collect();
            for a in args {
                let c = a.to_string(ctx)?.to_std_string_escaped();
                if !c.is_empty() && !classes.iter().any(|x| x == &c) {
                    classes.push(c);
                }
            }
            arena.borrow_mut().set_attr(id, "class", &classes.join(" "));
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "remove",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::undefined());
            };
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            let mut classes: Vec<String> = cur.split_whitespace().map(|s| s.to_owned()).collect();
            for a in args {
                let c = a.to_string(ctx)?.to_std_string_escaped();
                classes.retain(|x| x != &c);
            }
            arena.borrow_mut().set_attr(id, "class", &classes.join(" "));
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "contains",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(false));
            };
            let c = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            Ok(JsValue::from(cur.split_whitespace().any(|x| x == c)))
        },
        ctx,
    );
    def_method(
        proto,
        "toggle",
        arena,
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(false));
            };
            let c = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            if c.is_empty() {
                return Ok(JsValue::from(false));
            }
            let force = args.get(1).and_then(|v| {
                if v.is_undefined() {
                    None
                } else {
                    Some(v.to_boolean())
                }
            });
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            let mut classes: Vec<String> = cur.split_whitespace().map(|s| s.to_owned()).collect();
            let exists = classes.iter().any(|x| x == &c);
            let now_present = match force {
                Some(true) => {
                    if !exists {
                        classes.push(c);
                    }
                    true
                }
                Some(false) => {
                    classes.retain(|x| x != &c);
                    false
                }
                None => {
                    if exists {
                        classes.retain(|x| x != &c);
                        false
                    } else {
                        classes.push(c);
                        true
                    }
                }
            };
            arena.borrow_mut().set_attr(id, "class", &classes.join(" "));
            Ok(JsValue::from(now_present))
        },
        ctx,
    );
}

fn camel_to_kebab(s: &str) -> String {
    if s.starts_with("--") {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len() + 4);
    for ch in s.chars() {
        if ch.is_ascii_uppercase() {
            out.push('-');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn bind_style_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_method(
        proto,
        "setProperty",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<StyleData>().map(|d| d.id))
            else {
                return Ok(JsValue::undefined());
            };
            let prop = camel_to_kebab(
                &args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default(),
            );
            let val = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            if prop.is_empty() {
                return Ok(JsValue::undefined());
            }
            let cur = arena.borrow().get_attr(id, "style").unwrap_or_default();
            let mut pairs: Vec<(String, String)> = cur
                .split(';')
                .filter_map(|decl| {
                    let (k, v) = decl.split_once(':')?;
                    let kt = k.trim();
                    if kt.is_empty() {
                        None
                    } else {
                        Some((kt.to_owned(), v.trim().to_owned()))
                    }
                })
                .collect();
            pairs.retain(|(k, _)| !k.eq_ignore_ascii_case(&prop));
            if !val.is_empty() {
                pairs.push((prop, val));
            }
            let joined: String = pairs
                .into_iter()
                .map(|(k, v)| format!("{}:{};", k, v))
                .collect();
            arena.borrow_mut().set_attr(id, "style", &joined);
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "getPropertyValue",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<StyleData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(js_string!("")));
            };
            let prop = camel_to_kebab(
                &args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default(),
            );
            let cur = arena.borrow().get_attr(id, "style").unwrap_or_default();
            for decl in cur.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    if k.trim().eq_ignore_ascii_case(&prop) {
                        return Ok(JsValue::from(js_string!(v.trim())));
                    }
                }
            }
            Ok(JsValue::from(js_string!("")))
        },
        ctx,
    );
    def_method(
        proto,
        "removeProperty",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<StyleData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(js_string!("")));
            };
            let prop = camel_to_kebab(
                &args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default(),
            );
            let cur = arena.borrow().get_attr(id, "style").unwrap_or_default();
            let mut removed = String::new();
            let mut kept = Vec::new();
            for decl in cur.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    if k.trim().eq_ignore_ascii_case(&prop) {
                        removed = v.trim().to_owned();
                    } else if !k.trim().is_empty() {
                        kept.push(format!("{}:{};", k.trim(), v.trim()));
                    }
                }
            }
            arena.borrow_mut().set_attr(id, "style", &kept.concat());
            Ok(JsValue::from(js_string!(removed)))
        },
        ctx,
    );
    def_getter_setter(
        proto,
        "cssText",
        arena,
        |this, arena, _| {
            let id = this
                .as_object()
                .and_then(|o| o.downcast_ref::<StyleData>().map(|d| d.id));
            let s = id
                .and_then(|i| arena.borrow().get_attr(i, "style"))
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = this
                    .as_object()
                    .and_then(|o| o.downcast_ref::<StyleData>().map(|d| d.id))
                {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    arena.borrow_mut().set_attr(id, "style", &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
}

fn bind_element_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_getter_setter(
        proto,
        "tagName",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].tag_name.to_ascii_uppercase())
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "localName",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].tag_name.clone())
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "namespaceURI",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this).and_then(|id| arena.borrow().nodes[id].namespace_uri.clone());
            Ok(match s {
                Some(ns) => JsValue::from(js_string!(ns)),
                None => JsValue::null(),
            })
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "id",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .and_then(|id| arena.borrow().get_attr(id, "id"))
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    arena.borrow_mut().set_attr(id, "id", &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "className",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .and_then(|id| arena.borrow().get_attr(id, "class"))
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    arena.borrow_mut().set_attr(id, "class", &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "classList",
        arena.clone(),
        |this, arena, _| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let proto = arena
                .borrow()
                .prototypes
                .as_ref()
                .unwrap()
                .class_list
                .clone();
            let obj: JsObject = JsObject::from_proto_and_data(proto, ClassListData { id }).upcast();
            Ok(obj.into())
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "style",
        arena.clone(),
        |this, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let proto = arena.borrow().prototypes.as_ref().unwrap().style.clone();
            let raw_style: JsObject =
                JsObject::from_proto_and_data(proto, StyleData { id }).upcast();
            if let Ok(wrap_fn) = ctx.global_object().get(js_string!("__aeroWrapStyle"), ctx) {
                if let Some(f) = wrap_fn.as_callable() {
                    if let Ok(proxied) =
                        f.call(&JsValue::undefined(), &[raw_style.clone().into()], ctx)
                    {
                        return Ok(proxied);
                    }
                }
            }
            Ok(raw_style.into())
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    arena.borrow_mut().set_attr(id, "style", &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "dataset",
        arena.clone(),
        |this, _, ctx| {
            if let Ok(wrap_fn) = ctx
                .global_object()
                .get(js_string!("__aeroWrapDataset"), ctx)
            {
                if let Some(f) = wrap_fn.as_callable() {
                    if let Ok(proxied) =
                        f.call(&JsValue::undefined(), std::slice::from_ref(this), ctx)
                    {
                        return Ok(proxied);
                    }
                }
            }
            Ok(JsObject::with_object_proto(ctx.intrinsics()).into())
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "children",
        arena.clone(),
        |this, arena, ctx| {
            let kids = get_node_id(this)
                .map(|id| {
                    let a = arena.borrow();
                    a.nodes[id]
                        .children
                        .iter()
                        .copied()
                        .filter(|&c| a.nodes[c].kind == LiveNodeKind::Element)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(wrap_node_list(arena, &kids, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "firstElementChild",
        arena.clone(),
        |this, arena, ctx| {
            let f = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                a.nodes[id]
                    .children
                    .iter()
                    .copied()
                    .find(|&c| a.nodes[c].kind == LiveNodeKind::Element)
            });
            Ok(wrap_node_opt(arena, f, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "nextElementSibling",
        arena.clone(),
        |this, arena, ctx| {
            let nxt = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                let pid = a.nodes[id].parent?;
                let ch = &a.nodes[pid].children;
                let pos = ch.iter().position(|&c| c == id)?;
                ch[pos + 1..]
                    .iter()
                    .copied()
                    .find(|&c| a.nodes[c].kind == LiveNodeKind::Element)
            });
            Ok(wrap_node_opt(arena, nxt, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "innerHTML",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .map(|id| arena.borrow().export_node_inner_html(id))
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = if val.is_null() || val.is_undefined() {
                        String::new()
                    } else {
                        val.to_string(ctx)?.to_std_string_escaped()
                    };
                    arena.borrow_mut().set_inner_html(id, &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "outerHTML",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .map(|id| arena.borrow().export_node_tree(id).outer_html())
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "attributes",
        arena.clone(),
        |this, arena, ctx| {
            let arr = JsArray::new(ctx)?;
            if let Some(id) = get_node_id(this) {
                let attrs = arena.borrow().nodes[id].attributes.clone();
                for (k, v) in attrs {
                    let item = JsObject::with_object_proto(ctx.intrinsics());
                    let _ = item.set(js_string!("name"), js_string!(k.as_str()), false, ctx);
                    let _ = item.set(js_string!("value"), js_string!(v.as_str()), false, ctx);
                    let _ = arr.push(item, ctx);
                }
            }
            Ok(arr.into())
        },
        Some(no_setter),
        ctx,
    );

    // Common reflected element attributes & properties
    for attr in [
        "src",
        "href",
        "type",
        "value",
        "rel",
        "alt",
        "title",
        "name",
        "placeholder",
        "media",
        "as",
        "crossOrigin",
        "integrity",
        "lang",
        "dir",
        "role",
    ] {
        let attr_name = attr.to_owned();
        let attr_set = attr_name.clone();
        def_getter_setter(
            proto,
            attr,
            arena.clone(),
            move |this, arena, _| {
                let s = get_node_id(this)
                    .and_then(|id| arena.borrow().get_attr(id, &attr_name))
                    .unwrap_or_default();
                Ok(JsValue::from(js_string!(s)))
            },
            Some(
                move |this: &JsValue,
                      val: &JsValue,
                      arena: &Rc<RefCell<DomArena>>,
                      ctx: &mut Context| {
                    if let Some(id) = get_node_id(this) {
                        let s = val.to_string(ctx)?.to_std_string_escaped();
                        arena.borrow_mut().set_attr(id, &attr_set, &s);
                    }
                    Ok(())
                },
            ),
            ctx,
        );
    }
    for prop in ["offsetWidth", "clientWidth", "scrollWidth"] {
        def_getter_setter(
            proto,
            prop,
            arena.clone(),
            |_, _, _| Ok(JsValue::from(800_i32)),
            Some(no_setter),
            ctx,
        );
    }
    for prop in ["offsetHeight", "clientHeight", "scrollHeight"] {
        def_getter_setter(
            proto,
            prop,
            arena.clone(),
            |_, _, _| Ok(JsValue::from(40_i32)),
            Some(no_setter),
            ctx,
        );
    }
    def_getter_setter(
        proto,
        "offsetParent",
        arena.clone(),
        |_, arena, ctx| {
            let bid = arena.borrow().body_id;
            Ok(wrap_node_opt(arena, bid, ctx))
        },
        Some(no_setter),
        ctx,
    );

    def_method(
        proto,
        "getAttribute",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let name = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            Ok(match arena.borrow().get_attr(id, &name) {
                Some(v) => JsValue::from(js_string!(v)),
                None => JsValue::null(),
            })
        },
        ctx,
    );
    def_method(
        proto,
        "setAttribute",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let name = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let val = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            if !name.is_empty() {
                arena.borrow_mut().set_attr(id, &name, &val);
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "setAttributeNS",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let name = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let val = args
                .get(2)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            if !name.is_empty() {
                arena.borrow_mut().set_attr(id, &name, &val);
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "removeAttribute",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let name = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            arena.borrow_mut().remove_attr(id, &name);
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "hasAttribute",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::from(false));
            };
            let name = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            Ok(JsValue::from(arena.borrow().get_attr(id, &name).is_some()))
        },
        ctx,
    );
    def_method(
        proto,
        "getAttributeNames",
        arena.clone(),
        |this, _, arena, ctx| {
            let arr = JsArray::new(ctx)?;
            if let Some(id) = get_node_id(this) {
                let attrs = arena.borrow().nodes[id].attributes.clone();
                for (k, _) in attrs {
                    let _ = arr.push(JsValue::from(js_string!(k)), ctx);
                }
            }
            Ok(arr.into())
        },
        ctx,
    );

    // ChildNode / ParentNode helpers (`append`, `prepend`, `remove`, `after`, `before`, `replaceWith`) inherited from `Node.prototype`
    def_method(
        proto,
        "insertAdjacentHTML",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::undefined());
            };
            let pos = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let html = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let parsed = HtmlParser::parse(&html);
            let mut a = arena.borrow_mut();
            let kids = DomArena::extract_fragment_children(&parsed);
            let temp_frag = a.create_node(
                LiveNodeKind::DocumentFragment,
                "#document-fragment",
                None,
                String::new(),
            );
            for ch in kids {
                let cid = a.import_subtree(ch, Some(temp_frag));
                a.nodes[temp_frag].children.push(cid);
            }
            match pos.as_str() {
                "beforeend" => a.insert_before(id, temp_frag, None),
                "afterbegin" => {
                    let first = a.nodes[id].children.first().copied();
                    a.insert_before(id, temp_frag, first);
                }
                "beforebegin" => {
                    if let Some(pid) = a.nodes[id].parent {
                        a.insert_before(pid, temp_frag, Some(id));
                    }
                }
                "afterend" => {
                    if let Some(pid) = a.nodes[id].parent {
                        let next_sib = a.nodes[pid]
                            .children
                            .iter()
                            .position(|&c| c == id)
                            .and_then(|p| a.nodes[pid].children.get(p + 1).copied());
                        a.insert_before(pid, temp_frag, next_sib);
                    }
                }
                _ => {}
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );

    def_method(
        proto,
        "querySelector",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena
                .borrow()
                .query_selector_all(id, &sel, true)
                .first()
                .copied();
            Ok(wrap_node_opt(arena, found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "querySelectorAll",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(wrap_node_list(arena, &[], ctx));
            };
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena.borrow().query_selector_all(id, &sel, false);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "matches",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::from(false));
            };
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            Ok(JsValue::from(arena.borrow().matches_selector_str(id, &sel)))
        },
        ctx,
    );
    def_method(
        proto,
        "closest",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(mut cur) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            loop {
                if arena.borrow().matches_selector_str(cur, &sel) {
                    return Ok(wrap_node(arena, cur, ctx));
                }
                let parent = arena.borrow().nodes[cur].parent;
                match parent {
                    Some(p) => cur = p,
                    None => return Ok(JsValue::null()),
                }
            }
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByTagName",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(wrap_node_list(arena, &[], ctx));
            };
            let tag = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let found = arena.borrow().collect_by_tag(id, &tag);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByTagNameNS",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(wrap_node_list(arena, &[], ctx));
            };
            let tag = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let found = arena.borrow().collect_by_tag(id, &tag);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByClassName",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(wrap_node_list(arena, &[], ctx));
            };
            let raw = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let parts: Vec<&str> = raw.split_whitespace().collect();
            let found = arena.borrow().collect_by_class(id, &parts);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getBoundingClientRect",
        arena.clone(),
        |this, _, arena, ctx| {
            let mut x = 0.0f64;
            let mut y = 0.0f64;
            let mut w = 120.0f64;
            let mut h = 32.0f64;
            if let Some(id) = get_node_id(this) {
                let a = arena.borrow();
                if let Some(n) = a.nodes.get(id) {
                    if let Some(style_str) = n
                        .attributes
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("style"))
                        .map(|(_, v)| v.as_str())
                    {
                        for decl in style_str.split(';') {
                            if let Some((k, v)) = decl.split_once(':') {
                                let key = k.trim().to_ascii_lowercase();
                                if let Ok(px) = v.trim().trim_end_matches("px").parse::<f64>() {
                                    match key.as_str() {
                                        "left" => x = px,
                                        "top" => y = px,
                                        "width" => w = px,
                                        "height" => h = px,
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let o = JsObject::with_object_proto(ctx.intrinsics());
            for (k, v) in [
                ("x", x),
                ("y", y),
                ("top", y),
                ("left", x),
                ("width", w),
                ("height", h),
                ("right", x + w),
                ("bottom", y + h),
            ] {
                let _ = o.set(js_string!(k), v, false, ctx);
            }
            Ok(o.into())
        },
        ctx,
    );
    for noop in [
        "focus",
        "blur",
        "click",
        "scrollIntoView",
        "scroll",
        "scrollTo",
        "animate",
    ] {
        def_method(
            proto,
            noop,
            arena.clone(),
            |_, _, _, _| Ok(JsValue::undefined()),
            ctx,
        );
    }
    def_method(
        proto,
        "attachShadow",
        arena,
        |this, _, _, _| Ok(this.clone()),
        ctx,
    );
}

fn bind_char_data_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_getter_setter(
        proto,
        "data",
        arena.clone(),
        |this, arena, _| {
            let s = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].text.clone())
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    let mut a = arena.borrow_mut();
                    a.nodes[id].text = s;
                    a.dom_mutations += 1;
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "length",
        arena,
        |this, arena, _| {
            let len = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].text.encode_utf16().count())
                .unwrap_or(0);
            Ok(JsValue::from(len as u32))
        },
        Some(no_setter),
        ctx,
    );
}

fn bind_fragment_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_method(
        proto,
        "querySelector",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena
                .borrow()
                .query_selector_all(id, &sel, true)
                .first()
                .copied();
            Ok(wrap_node_opt(arena, found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "querySelectorAll",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(wrap_node_list(arena, &[], ctx));
            };
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena.borrow().query_selector_all(id, &sel, false);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_getter_setter(
        proto,
        "children",
        arena.clone(),
        |this, arena, ctx| {
            let kids = get_node_id(this)
                .map(|id| {
                    let a = arena.borrow();
                    a.nodes[id]
                        .children
                        .iter()
                        .copied()
                        .filter(|&c| a.nodes[c].kind == LiveNodeKind::Element)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(wrap_node_list(arena, &kids, ctx))
        },
        Some(no_setter),
        ctx,
    );
}

fn bind_document_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_getter_setter(
        proto,
        "documentElement",
        arena.clone(),
        |_, arena, ctx| {
            let hid = arena.borrow().html_id;
            Ok(wrap_node_opt(arena, hid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "head",
        arena.clone(),
        |_, arena, ctx| {
            let hid = arena.borrow().head_id;
            Ok(wrap_node_opt(arena, hid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "body",
        arena.clone(),
        |_, arena, ctx| {
            let bid = arena.borrow().body_id;
            Ok(wrap_node_opt(arena, bid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    for (prop, tag) in [
        ("scripts", "script"),
        ("images", "img"),
        ("links", "a"),
        ("forms", "form"),
    ] {
        let tag_owned = tag.to_owned();
        def_getter_setter(
            proto,
            prop,
            arena.clone(),
            move |_, arena, ctx| {
                let ids = arena.borrow().collect_by_tag(0, &tag_owned);
                Ok(wrap_node_list(arena, &ids, ctx))
            },
            Some(no_setter),
            ctx,
        );
    }
    def_getter_setter(
        proto,
        "title",
        arena.clone(),
        |_, arena, _| {
            let title = {
                let a = arena.borrow();
                a.find_first_tag_in(0, "title")
                    .map(|tid| a.get_text_content(tid))
                    .unwrap_or_default()
            };
            Ok(JsValue::from(js_string!(title)))
        },
        Some(
            |_: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                let s = val.to_string(ctx)?.to_std_string_escaped();
                let mut a = arena.borrow_mut();
                if let Some(tid) = a.find_first_tag_in(0, "title") {
                    a.set_text_content(tid, &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "readyState",
        arena.clone(),
        |_, arena, _| {
            Ok(JsValue::from(js_string!(arena
                .borrow()
                .ready_state
                .as_str())))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "visibilityState",
        arena.clone(),
        |_, _, _| Ok(JsValue::from(js_string!("visible"))),
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "hidden",
        arena.clone(),
        |_, _, _| Ok(JsValue::from(false)),
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "compatMode",
        arena.clone(),
        |_, _, _| Ok(JsValue::from(js_string!("CSS1Compat"))),
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "URL",
        arena.clone(),
        |_, arena, _| {
            Ok(JsValue::from(js_string!(arena
                .borrow()
                .document_url
                .as_str())))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "documentURI",
        arena.clone(),
        |_, arena, _| {
            Ok(JsValue::from(js_string!(arena
                .borrow()
                .document_url
                .as_str())))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "cookie",
        arena.clone(),
        |_, arena, _| {
            let a = arena.borrow();
            if let (Some(ref jar_arc), Some(url)) =
                (&a.cookie_jar, crate::net::Url::parse(&a.document_url))
            {
                if let Ok(jar) = jar_arc.lock() {
                    return Ok(JsValue::from(js_string!(jar
                        .document_cookie_for_url(&url)
                        .as_str())));
                }
            }
            Ok(JsValue::from(js_string!(a.cookie.as_str())))
        },
        Some(
            |_: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                let s = val.to_string(ctx)?.to_std_string_escaped();
                // RFC 6265: non-HTTP APIs (document.cookie) must ignore Set-Cookie strings with HttpOnly
                if s.to_ascii_lowercase().contains("httponly") {
                    return Ok(());
                }
                let mut a = arena.borrow_mut();
                if let (Some(jar_arc), Some(url)) = (
                    a.cookie_jar.clone(),
                    crate::net::Url::parse(&a.document_url),
                ) {
                    if let Ok(mut jar) = jar_arc.lock() {
                        let now = crate::net::CookieJar::current_epoch_secs();
                        jar.set_from_header_for_url(&s, &url, now, false, false);
                        return Ok(());
                    }
                }
                if !a.cookie.is_empty() {
                    a.cookie.push_str("; ");
                }
                a.cookie.push_str(s.split(';').next().unwrap_or(&s).trim());
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "currentScript",
        arena.clone(),
        |_, arena, ctx| {
            let cur = arena.borrow().current_script;
            Ok(wrap_node_opt(arena, cur, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "defaultView",
        arena.clone(),
        |_, _, ctx| Ok(ctx.global_object().into()),
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "activeElement",
        arena.clone(),
        |_, arena, ctx| {
            let bid = arena.borrow().body_id;
            Ok(wrap_node_opt(arena, bid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "styleSheets",
        arena.clone(),
        |_, _, ctx| Ok(JsArray::new(ctx)?.into()),
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "children",
        arena.clone(),
        |_, arena, ctx| {
            let hid = arena.borrow().html_id;
            let list = if let Some(h) = hid {
                vec![h]
            } else {
                Vec::new()
            };
            Ok(wrap_node_list(arena, &list, ctx))
        },
        Some(no_setter),
        ctx,
    );

    def_method(
        proto,
        "createElement",
        arena.clone(),
        |_, args, arena, ctx| {
            let tag = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|| "div".to_owned())
                .to_ascii_lowercase();
            let id = arena.borrow_mut().create_node(
                LiveNodeKind::Element,
                &tag,
                Some("http://www.w3.org/1999/xhtml".to_owned()),
                String::new(),
            );
            Ok(wrap_node(arena, id, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "createElementNS",
        arena.clone(),
        |_, args, arena, ctx| {
            let ns = args.first().and_then(|v| {
                if v.is_null() || v.is_undefined() {
                    None
                } else {
                    Some(v.to_string(ctx).ok()?.to_std_string_escaped())
                }
            });
            let tag = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|| "div".to_owned())
                .to_ascii_lowercase();
            let id = arena
                .borrow_mut()
                .create_node(LiveNodeKind::Element, &tag, ns, String::new());
            Ok(wrap_node(arena, id, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "createTextNode",
        arena.clone(),
        |_, args, arena, ctx| {
            let txt = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let id = arena
                .borrow_mut()
                .create_node(LiveNodeKind::Text, "#text", None, txt);
            Ok(wrap_node(arena, id, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "createComment",
        arena.clone(),
        |_, args, arena, ctx| {
            let txt = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let id = arena
                .borrow_mut()
                .create_node(LiveNodeKind::Comment, "#comment", None, txt);
            Ok(wrap_node(arena, id, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "createDocumentFragment",
        arena.clone(),
        |_, _, arena, ctx| {
            let id = arena.borrow_mut().create_node(
                LiveNodeKind::DocumentFragment,
                "#document-fragment",
                None,
                String::new(),
            );
            Ok(wrap_node(arena, id, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "importNode",
        arena.clone(),
        |_, args, arena, ctx| {
            let Some(src_id) = args.first().and_then(get_node_id) else {
                return Ok(JsValue::null());
            };
            let deep = args.get(1).is_some_and(|v| v.to_boolean());
            let nid = arena.borrow_mut().clone_node_subtree(src_id, deep);
            Ok(wrap_node(arena, nid, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "adoptNode",
        arena.clone(),
        |_, args, arena, _| {
            let arg = args.first().cloned().unwrap_or_else(JsValue::null);
            if let Some(id) = get_node_id(&arg) {
                arena.borrow_mut().detach_from_parent(id);
            }
            Ok(arg)
        },
        ctx,
    );
    def_method(
        proto,
        "getElementById",
        arena.clone(),
        |_, args, arena, ctx| {
            let id_str = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena.borrow().get_element_by_id(0, &id_str);
            Ok(wrap_node_opt(arena, found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "querySelector",
        arena.clone(),
        |_, args, arena, ctx| {
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena
                .borrow()
                .query_selector_all(0, &sel, true)
                .first()
                .copied();
            Ok(wrap_node_opt(arena, found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "querySelectorAll",
        arena.clone(),
        |_, args, arena, ctx| {
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena.borrow().query_selector_all(0, &sel, false);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByTagName",
        arena.clone(),
        |_, args, arena, ctx| {
            let tag = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let found = arena.borrow().collect_by_tag(0, &tag);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByTagNameNS",
        arena.clone(),
        |_, args, arena, ctx| {
            let tag = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let found = arena.borrow().collect_by_tag(0, &tag);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByClassName",
        arena.clone(),
        |_, args, arena, ctx| {
            let raw = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let parts: Vec<&str> = raw.split_whitespace().collect();
            let found = arena.borrow().collect_by_class(0, &parts);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "createEvent",
        arena,
        |_, _, _, ctx| {
            let ev = JsObject::with_object_proto(ctx.intrinsics());
            let init_ev = FunctionObjectBuilder::new(
                ctx.realm(),
                NativeFunction::from_fn_ptr(|this, args, ctx| {
                    if let Some(o) = this.as_object() {
                        if let Some(t) = args.first() {
                            let _ = o.set(js_string!("type"), t.clone(), false, ctx);
                        }
                    }
                    Ok(JsValue::undefined())
                }),
            )
            .build();
            let noop = FunctionObjectBuilder::new(
                ctx.realm(),
                NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())),
            )
            .build();
            let _ = ev.set(js_string!("initEvent"), init_ev.clone(), false, ctx);
            let _ = ev.set(js_string!("initCustomEvent"), init_ev, false, ctx);
            let _ = ev.set(js_string!("preventDefault"), noop.clone(), false, ctx);
            let _ = ev.set(js_string!("stopPropagation"), noop, false, ctx);
            Ok(ev.into())
        },
        ctx,
    );
}
