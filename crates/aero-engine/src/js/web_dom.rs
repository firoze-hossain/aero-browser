//! WebIDL DOM Arena & Live `boa_engine` Bindings (ES2024 + Angular/React/SPA Compatible).
//!
//! Bridges live JavaScript `Document`, `Node`, `Element`, `HTMLElement`, `Text`,
//! `Comment`, `DocumentFragment`, `EventTarget`, `DOMTokenList`, and CSS selectors
//! to AeroEngine's DOM tree with parent/sibling pointers and wrapper identity preservation.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use boa_engine::object::builtins::{JsArray, JsPromise};
use boa_engine::object::FunctionObjectBuilder;
use boa_engine::property::{Attribute, PropertyDescriptor};
use boa_engine::{
    js_string, Context, Finalize, JsData, JsNativeError, JsObject, JsResult, JsValue,
    NativeFunction, Trace,
};

use crate::css::CssParser;
use crate::dom::{ArenaDom, DomTreeView, ElementData, Namespace, NodeId, NodeType};
use crate::html::HtmlParser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveNodeKind {
    Document,
    DocumentType,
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
    pub character_data: JsObject,
    pub text: JsObject,
    pub comment: JsObject,
    pub doctype: JsObject,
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
    pub active_element: Option<usize>,
    pub scroll_offsets: BTreeMap<usize, (f64, f64)>,
    pub viewport_w: usize,
    pub viewport_h: usize,
    pub cached_layout_gen: usize,
    pub(crate) cached_rects: BTreeMap<usize, crate::ComputedLayoutRect>,
    pub cached_computed_styles: BTreeMap<usize, BTreeMap<String, String>>,
}

impl DomTreeView for DomArena {
    fn view_is_element(&self, id: usize) -> bool {
        self.nodes
            .get(id)
            .is_some_and(|n| n.kind == LiveNodeKind::Element)
    }

    fn view_tag_name(&self, id: usize) -> Option<&str> {
        let n = self.nodes.get(id)?;
        if n.kind == LiveNodeKind::Element {
            Some(n.tag_name.as_str())
        } else {
            None
        }
    }

    fn view_attr(&self, id: usize, name: &str) -> Option<&str> {
        let n = self.nodes.get(id)?;
        if n.kind != LiveNodeKind::Element {
            return None;
        }
        n.attributes
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn view_parent_id(&self, id: usize) -> Option<usize> {
        self.nodes.get(id).and_then(|n| n.parent)
    }

    fn view_children_count(&self, id: usize) -> usize {
        self.nodes.get(id).map_or(0, |n| n.children.len())
    }

    fn view_child_at(&self, id: usize, idx: usize) -> Option<usize> {
        self.nodes
            .get(id)
            .and_then(|n| n.children.get(idx).copied())
    }

    fn view_is_focused(&self, id: usize) -> bool {
        if self.active_element != Some(id) {
            return false;
        }
        let mut cur = Some(id);
        while let Some(nid) = cur {
            if let Some(st) = self.nodes.get(nid).and_then(|n| {
                n.attributes
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("style"))
                    .map(|(_, v)| v.as_str())
            }) {
                if st
                    .replace(' ', "")
                    .to_ascii_lowercase()
                    .contains("display:none")
                {
                    return false;
                }
            }
            cur = self.nodes.get(nid).and_then(|n| n.parent);
        }
        true
    }

    fn view_is_focus_within(&self, id: usize) -> bool {
        let Some(mut cur) = self.active_element else {
            return false;
        };
        if !self.view_is_focused(cur) {
            return false;
        }
        loop {
            if cur == id {
                return true;
            }
            match self.nodes.get(cur).and_then(|n| n.parent) {
                Some(p) => cur = p,
                None => return false,
            }
        }
    }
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
            active_element: None,
            scroll_offsets: BTreeMap::new(),
            viewport_w: 800,
            viewport_h: 600,
            cached_layout_gen: usize::MAX,
            cached_rects: BTreeMap::new(),
            cached_computed_styles: BTreeMap::new(),
        }
    }

    pub fn import_from_parsed(&mut self, root: &ArenaDom) {
        self.nodes.truncate(1);
        self.nodes[0].children.clear();
        self.html_id = None;
        self.head_id = None;
        self.body_id = None;
        self.active_element = None;
        self.scroll_offsets.clear();

        let doc_children = root
            .get(root.doc_id)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        for cid_src in doc_children {
            let cid = self.import_subtree(root, cid_src, Some(0));
            self.nodes[0].children.push(cid);
        }
        self.refresh_structural_refs();
    }

    fn alloc_imported_node(
        &mut self,
        src: &ArenaDom,
        src_id: NodeId,
        parent: Option<usize>,
    ) -> usize {
        let node = src.node(src_id);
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
        id
    }

    fn import_subtree(&mut self, src: &ArenaDom, src_id: NodeId, parent: Option<usize>) -> usize {
        let root_id = self.alloc_imported_node(src, src_id, parent);
        let mut stack = vec![(src_id, root_id)];
        while let Some((cur_src, cur_dst)) = stack.pop() {
            let src_children = &src.node(cur_src).children;
            if src_children.is_empty() {
                continue;
            }
            let mut child_ids = Vec::with_capacity(src_children.len());
            let mut next = Vec::with_capacity(src_children.len());
            for &ch_src in src_children {
                let ch_dst = self.alloc_imported_node(src, ch_src, Some(cur_dst));
                child_ids.push(ch_dst);
                if !src.node(ch_src).children.is_empty() {
                    next.push((ch_src, ch_dst));
                }
            }
            self.nodes[cur_dst].children = child_ids;
            for pair in next.into_iter().rev() {
                stack.push(pair);
            }
        }
        root_id
    }

    pub fn refresh_structural_refs(&mut self) {
        self.html_id = self.find_first_tag_in(0, "html");
        let root_search = self.html_id.unwrap_or(0);
        self.head_id = self.find_first_tag_in(root_search, "head");
        self.body_id = self.find_first_tag_in(root_search, "body");
    }

    fn find_first_tag_in(&self, root_id: usize, tag: &str) -> Option<usize> {
        let mut stack: Vec<usize> = self
            .nodes
            .get(root_id)?
            .children
            .iter()
            .copied()
            .rev()
            .collect();
        while let Some(cid) = stack.pop() {
            let Some(n) = self.nodes.get(cid) else {
                continue;
            };
            if n.kind == LiveNodeKind::Element && n.tag_name == tag {
                return Some(cid);
            }
            for &gc in n.children.iter().rev() {
                stack.push(gc);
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

    fn alloc_cloned_node(&mut self, src_id: usize, parent: Option<usize>) -> usize {
        let src = self.nodes[src_id].clone();
        let new_id = self.nodes.len();
        self.nodes.push(LiveNode {
            id: new_id,
            kind: src.kind,
            tag_name: src.tag_name,
            namespace_uri: src.namespace_uri,
            attributes: src.attributes,
            text: src.text,
            parent,
            children: Vec::new(),
            listeners: BTreeMap::new(),
            js_wrapper: None,
        });
        new_id
    }

    pub fn clone_node_subtree(&mut self, src_id: usize, deep: bool) -> usize {
        let root_clone = self.alloc_cloned_node(src_id, None);
        if !deep {
            return root_clone;
        }
        let mut stack = vec![(src_id, root_clone)];
        while let Some((cur_src, cur_dst)) = stack.pop() {
            let src_children = self.nodes[cur_src].children.clone();
            if src_children.is_empty() {
                continue;
            }
            let mut kids = Vec::with_capacity(src_children.len());
            let mut next = Vec::with_capacity(src_children.len());
            for ch in src_children {
                let c_clone = self.alloc_cloned_node(ch, Some(cur_dst));
                kids.push(c_clone);
                if !self.nodes[ch].children.is_empty() {
                    next.push((ch, c_clone));
                }
            }
            self.nodes[cur_dst].children = kids;
            for pair in next.into_iter().rev() {
                stack.push(pair);
            }
        }
        root_clone
    }

    pub fn is_connected(&self, mut id: usize) -> bool {
        let mut depth = 0usize;
        while depth < 1024 {
            if id == self.doc_id
                || self
                    .nodes
                    .get(id)
                    .is_some_and(|n| n.kind == LiveNodeKind::Document)
            {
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
            LiveNodeKind::Document | LiveNodeKind::DocumentType => String::new(),
        }
    }

    fn collect_text_recursive(&self, id: usize, out: &mut String) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.nodes.get(cur) else {
                continue;
            };
            match node.kind {
                LiveNodeKind::Text => out.push_str(&node.text),
                LiveNodeKind::Element | LiveNodeKind::DocumentFragment => {
                    for &c in node.children.iter().rev() {
                        stack.push(c);
                    }
                }
                _ => {}
            }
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
            LiveNodeKind::Document | LiveNodeKind::DocumentType => {}
        }
    }

    pub fn nodes_equal(&self, a: usize, b: usize) -> bool {
        let mut stack = vec![(a, b)];
        while let Some((ca, cb)) = stack.pop() {
            let (Some(na), Some(nb)) = (self.nodes.get(ca), self.nodes.get(cb)) else {
                return false;
            };
            if na.kind != nb.kind || na.children.len() != nb.children.len() {
                return false;
            }
            let same_head = match na.kind {
                LiveNodeKind::Document | LiveNodeKind::DocumentFragment => true,
                LiveNodeKind::DocumentType => {
                    na.tag_name == nb.tag_name && na.attributes == nb.attributes
                }
                LiveNodeKind::Text | LiveNodeKind::Comment => na.text == nb.text,
                LiveNodeKind::Element => {
                    if na.tag_name != nb.tag_name
                        || na.namespace_uri != nb.namespace_uri
                        || na.attributes.len() != nb.attributes.len()
                    {
                        return false;
                    }
                    let mut aa = na.attributes.clone();
                    let mut ab = nb.attributes.clone();
                    aa.sort();
                    ab.sort();
                    aa == ab
                }
            };
            if !same_head {
                return false;
            }
            for (&child_a, &child_b) in na.children.iter().zip(&nb.children) {
                stack.push((child_a, child_b));
            }
        }
        true
    }

    fn ancestor_path(&self, mut id: usize) -> Vec<usize> {
        let mut path = Vec::new();
        let mut guard = 0usize;
        while guard < 1024 {
            path.push(id);
            match self.nodes.get(id).and_then(|n| n.parent) {
                Some(p) => {
                    id = p;
                    guard += 1;
                }
                None => break,
            }
        }
        path.reverse();
        path
    }

    pub fn compare_document_position(&self, this_id: usize, other_id: usize) -> u16 {
        if this_id == other_id {
            return 0;
        }
        let path_a = self.ancestor_path(this_id);
        let path_b = self.ancestor_path(other_id);
        if path_a.first() != path_b.first() {
            let dir = if this_id < other_id { 4 } else { 2 };
            return 1 | 32 | dir;
        }
        if self.contains_node(other_id, this_id) {
            return 8 | 2;
        }
        if self.contains_node(this_id, other_id) {
            return 16 | 4;
        }
        let lca_depth = path_a
            .iter()
            .zip(&path_b)
            .take_while(|(a, b)| a == b)
            .count();
        if lca_depth > 0 && lca_depth < path_a.len() && lca_depth < path_b.len() {
            let lca = path_a[lca_depth - 1];
            let kids = &self.nodes[lca].children;
            let pos_a = kids.iter().position(|&c| c == path_a[lca_depth]);
            let pos_b = kids.iter().position(|&c| c == path_b[lca_depth]);
            if let (Some(pa), Some(pb)) = (pos_a, pos_b) {
                return if pa < pb { 4 } else { 2 };
            }
        }
        1 | 32 | 4
    }

    pub fn normalize(&mut self, id: usize) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let kids = self.nodes[cur].children.clone();
            let mut kept: Vec<usize> = Vec::with_capacity(kids.len());
            for cid in kids {
                match self.nodes[cid].kind {
                    LiveNodeKind::Text => {
                        if self.nodes[cid].text.is_empty() {
                            self.nodes[cid].parent = None;
                        } else if let Some(&prev_id) = kept.last() {
                            if self.nodes[prev_id].kind == LiveNodeKind::Text {
                                let extra = self.nodes[cid].text.clone();
                                self.nodes[prev_id].text.push_str(&extra);
                                self.nodes[cid].parent = None;
                            } else {
                                kept.push(cid);
                            }
                        } else {
                            kept.push(cid);
                        }
                    }
                    LiveNodeKind::Element
                    | LiveNodeKind::Document
                    | LiveNodeKind::DocumentFragment => {
                        stack.push(cid);
                        kept.push(cid);
                    }
                    LiveNodeKind::Comment | LiveNodeKind::DocumentType => kept.push(cid),
                }
            }
            self.nodes[cur].children = kept;
            self.dom_mutations += 1;
        }
    }

    pub fn document_root_of(&self, id: usize) -> usize {
        let mut cur = id;
        let mut guard = 0usize;
        while guard < 1024 {
            if self
                .nodes
                .get(cur)
                .is_some_and(|n| n.kind == LiveNodeKind::Document)
            {
                return cur;
            }
            match self.nodes.get(cur).and_then(|n| n.parent) {
                Some(p) => {
                    cur = p;
                    guard += 1;
                }
                None => return self.doc_id,
            }
        }
        self.doc_id
    }

    pub fn subdoc_html(&self, root_id: usize) -> Option<usize> {
        if root_id == self.doc_id {
            return self.html_id;
        }
        self.nodes.get(root_id).and_then(|d| {
            d.children.iter().copied().find(|&cid| {
                self.nodes[cid].kind == LiveNodeKind::Element && self.nodes[cid].tag_name == "html"
            })
        })
    }

    pub fn subdoc_structural_tag(&self, root_id: usize, tag: &str) -> Option<usize> {
        if root_id == self.doc_id {
            return match tag {
                "html" => self.html_id,
                "head" => self.head_id,
                "body" => self.body_id,
                _ => None,
            };
        }
        let html_id = self.subdoc_html(root_id)?;
        if tag == "html" {
            return Some(html_id);
        }
        self.nodes[html_id].children.iter().copied().find(|&cid| {
            self.nodes[cid].kind == LiveNodeKind::Element && self.nodes[cid].tag_name == tag
        })
    }

    pub fn create_html_document(&mut self, title: Option<&str>) -> usize {
        let doc_id = self.create_node(LiveNodeKind::Document, "#document", None, String::new());
        let dt_id = self.create_node(LiveNodeKind::DocumentType, "html", None, String::new());
        self.insert_before(doc_id, dt_id, None);
        let html_id = self.create_node(LiveNodeKind::Element, "html", None, String::new());
        self.insert_before(doc_id, html_id, None);
        let head_id = self.create_node(LiveNodeKind::Element, "head", None, String::new());
        self.insert_before(html_id, head_id, None);
        if let Some(t) = title {
            let title_id = self.create_node(LiveNodeKind::Element, "title", None, String::new());
            self.insert_before(head_id, title_id, None);
            if !t.is_empty() {
                let txt = self.create_node(LiveNodeKind::Text, "#text", None, t.to_owned());
                self.insert_before(title_id, txt, None);
            }
        }
        let body_id = self.create_node(LiveNodeKind::Element, "body", None, String::new());
        self.insert_before(html_id, body_id, None);
        doc_id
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
        let ctx_tag = self
            .nodes
            .get(id)
            .filter(|n| n.kind == LiveNodeKind::Element)
            .map(|n| n.tag_name.clone())
            .unwrap_or_else(|| "body".to_owned());
        let arena_frag = crate::html_spec::HtmlTreeBuilder::parse_fragment(
            html,
            Some(&ctx_tag),
            Namespace::Html,
        );
        let frag_children = arena_frag
            .get(arena_frag.doc_id)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let mut new_ids = Vec::with_capacity(frag_children.len());
        for child_id in frag_children {
            let cid = self.import_subtree(&arena_frag, child_id, Some(id));
            new_ids.push(cid);
        }
        self.nodes[id].children = new_ids;
        self.dom_mutations += 1;
        self.refresh_structural_refs();
    }

    fn extract_fragment_children(doc: &ArenaDom) -> Vec<NodeId> {
        let Some(root) = doc.get(doc.doc_id) else {
            return Vec::new();
        };
        for &cid in &root.children {
            if doc.tag_name(cid) == Some("html") {
                let mut out = Vec::new();
                for &sub in &doc.node(cid).children {
                    if matches!(doc.tag_name(sub), Some("body" | "head")) {
                        out.extend_from_slice(&doc.node(sub).children);
                    } else {
                        out.push(sub);
                    }
                }
                return out;
            }
        }
        root.children.clone()
    }

    pub fn export_node_tree(&self, id: usize) -> ArenaDom {
        self.export_node_tree_mapped(id, None).0
    }

    fn export_node_tree_mapped(
        &self,
        id: usize,
        shadow_host_id: Option<usize>,
    ) -> (ArenaDom, Vec<(NodeId, usize)>) {
        let mut out = ArenaDom::new();
        let mut id_map: Vec<(NodeId, usize)> = Vec::new();
        let root_children_only = matches!(
            self.nodes.get(id).map(|n| n.kind),
            Some(LiveNodeKind::Document | LiveNodeKind::DocumentFragment)
        );

        let mut stack: Vec<(usize, Option<usize>, NodeId)> = Vec::new();
        if root_children_only {
            for &cid in self.nodes[id].children.iter().rev() {
                stack.push((cid, shadow_host_id, out.doc_id));
            }
        } else {
            stack.push((id, shadow_host_id, out.doc_id));
        }

        while let Some((nid, host_opt, parent_dst)) = stack.pop() {
            let n = &self.nodes[nid];
            let node_type = match n.kind {
                LiveNodeKind::Document
                | LiveNodeKind::DocumentFragment
                | LiveNodeKind::DocumentType => {
                    for &cid in n.children.iter().rev() {
                        stack.push((cid, host_opt, parent_dst));
                    }
                    continue;
                }
                LiveNodeKind::Element => {
                    NodeType::Element(ElementData::new(n.tag_name.clone(), n.attributes.clone()))
                }
                LiveNodeKind::Text => NodeType::Text(n.text.clone()),
                LiveNodeKind::Comment => NodeType::Comment(n.text.clone()),
            };
            let ns = if n.namespace_uri.as_deref() == Some("http://www.w3.org/2000/svg") {
                Namespace::Svg
            } else if n.namespace_uri.as_deref() == Some("http://www.w3.org/1998/Math/MathML") {
                Namespace::MathMl
            } else {
                Namespace::Html
            };
            let dst_id = out.alloc(node_type, ns);
            out.append_child(parent_dst, dst_id);
            id_map.push((dst_id, nid));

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

            for (cid, h) in child_specs.into_iter().rev() {
                stack.push((cid, h, dst_id));
            }
        }
        (out, id_map)
    }

    pub fn offset_parent(&self, id: usize) -> Option<usize> {
        if Some(id) == self.body_id || Some(id) == self.html_id || id == self.doc_id {
            return None;
        }
        let mut cur = self.nodes.get(id)?.parent;
        while let Some(pid) = cur {
            if pid == self.doc_id || Some(pid) == self.html_id {
                break;
            }
            if Some(pid) == self.body_id {
                return Some(pid);
            }
            let pos = self
                .cached_computed_styles
                .get(&pid)
                .and_then(|m| m.get("position"))
                .map(|s| s.as_str())
                .unwrap_or("static");
            let tag = self.nodes[pid].tag_name.as_str();
            if pos != "static" || matches!(tag, "td" | "th" | "table") {
                return Some(pid);
            }
            cur = self.nodes[pid].parent;
        }
        None
    }

    pub fn ensure_layout_cache(&mut self) {
        if self.cached_layout_gen == self.dom_mutations {
            return;
        }
        let (exported, id_map) = self.export_node_tree_mapped(self.doc_id, None);
        let (rects_by_arena, styles_by_arena) =
            crate::compute_dom_layout_and_styles(&exported, self.viewport_w, self.viewport_h);
        self.cached_rects.clear();
        self.cached_computed_styles.clear();
        for (arena_id, live_id) in id_map {
            if let Some(r) = rects_by_arena.get(&arena_id) {
                self.cached_rects.insert(live_id, *r);
            }
            if let Some(st) = styles_by_arena.get(&arena_id) {
                self.cached_computed_styles.insert(live_id, st.clone());
            }
        }
        self.cached_layout_gen = self.dom_mutations;
    }

    pub fn computed_style_prop(&mut self, id: usize, prop: &str) -> String {
        self.ensure_layout_cache();
        let key = if prop.starts_with("--") {
            prop.to_owned()
        } else {
            camel_to_kebab(prop)
        };
        if let Some(val) = self
            .cached_computed_styles
            .get(&id)
            .and_then(|m| m.get(&key))
        {
            return val.clone();
        }
        String::new()
    }

    pub fn export_html(&self) -> String {
        let arena = self.export_node_tree(self.doc_id);
        arena.outer_html(arena.doc_id)
    }

    pub fn export_node_inner_html(&self, id: usize) -> String {
        let mut out = String::new();
        for &cid in &self.nodes[id].children {
            let sub = self.export_node_tree(cid);
            out.push_str(&sub.outer_html(sub.doc_id));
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
        if self
            .nodes
            .get(id)
            .is_none_or(|n| n.kind != LiveNodeKind::Element)
        {
            return false;
        }
        sels.iter().any(|cs| cs.matches_in_dom(self, id))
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
    let char_data_proto =
        JsObject::from_proto_and_data(node_proto.clone(), DomNodeData { id: usize::MAX });
    let text_proto =
        JsObject::from_proto_and_data(char_data_proto.clone(), DomNodeData { id: usize::MAX });
    let comment_proto =
        JsObject::from_proto_and_data(char_data_proto.clone(), DomNodeData { id: usize::MAX });
    let doctype_proto =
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
    // CharacterData, Text, Comment & DocumentType properties/methods
    bind_char_data_proto(&char_data_proto, arena.clone(), context);
    bind_text_proto(&text_proto, arena.clone(), context);
    bind_doctype_proto(&doctype_proto, arena.clone(), context);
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
    register_dom_constructor("CharacterData", char_data_proto.clone(), context);
    let cdata_proto = JsObject::from_proto_and_data(Some(text_proto.clone()), ());
    register_dom_constructor("CDATASection", cdata_proto, context);
    let pi_proto = JsObject::from_proto_and_data(Some(char_data_proto.clone()), ());
    register_dom_constructor("ProcessingInstruction", pi_proto, context);
    register_char_data_constructor(
        "Text",
        LiveNodeKind::Text,
        "#text",
        text_proto.clone(),
        arena.clone(),
        context,
    );
    register_char_data_constructor(
        "Comment",
        LiveNodeKind::Comment,
        "#comment",
        comment_proto.clone(),
        arena.clone(),
        context,
    );
    register_dom_constructor("DocumentType", doctype_proto.clone(), context);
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
            character_data: char_data_proto.upcast(),
            text: text_proto.upcast(),
            comment: comment_proto.upcast(),
            doctype: doctype_proto.upcast(),
            fragment: frag_proto.upcast(),
            document: doc_proto.upcast(),
            class_list: cl_proto,
            style: style_proto,
        });
    }

    let arena_comp = arena.clone();
    let comp_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let Some(id) = args.first().and_then(get_node_id) else {
                return Ok(JsValue::from(js_string!("")));
            };
            let prop = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let val = arena_comp.borrow_mut().computed_style_prop(id, &prop);
            Ok(JsValue::from(js_string!(val)))
        })
    };
    let _ = context.register_global_callable(js_string!("__aeroComputedProp"), 2, comp_fn);

    let supports_fn = NativeFunction::from_fn_ptr(|_this, args, ctx| {
        let a = args
            .first()
            .map(|v| v.to_string(ctx))
            .transpose()?
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let supported = if let Some(b) = args.get(1).filter(|v| !v.is_undefined()) {
            let val_str = b.to_string(ctx)?.to_std_string_escaped();
            !a.trim().is_empty() && !val_str.trim().is_empty()
        } else if let Some(rest) = a.trim().strip_prefix("selector(") {
            if let Some(inner) = rest.strip_suffix(')') {
                crate::css::validate_and_canonicalize_selector(inner).is_some()
            } else {
                false
            }
        } else {
            let trimmed = a.trim();
            if let Some((k, v)) = trimmed
                .trim_matches(|c| c == '(' || c == ')')
                .split_once(':')
            {
                !k.trim().is_empty() && !v.trim().is_empty()
            } else {
                false
            }
        };
        Ok(JsValue::from(supported))
    });
    let _ = context.register_global_callable(js_string!("__aeroCssSupports"), 2, supports_fn);

    let doc_val = wrap_node(&arena, 0, context);
    let doc_obj = doc_val.as_object().unwrap();
    let _ = context.register_global_property(js_string!("document"), doc_val, Attribute::all());
    let id_nodes: Vec<(String, usize)> = {
        let a = arena.borrow();
        a.nodes
            .iter()
            .filter_map(|n| {
                n.attributes
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("id"))
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(_, v)| (v.clone(), n.id))
            })
            .collect()
    };
    for (id_name, nid) in id_nodes {
        let w = wrap_node(&arena, nid, context);
        let _ = context.register_global_property(js_string!(id_name), w, Attribute::all());
    }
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

fn register_char_data_constructor<T: boa_engine::NativeObject>(
    name: &str,
    kind: LiveNodeKind,
    tag_name: &'static str,
    proto: JsObject<T>,
    arena: Rc<RefCell<DomArena>>,
    context: &mut Context,
) {
    let p_up: JsObject = proto.upcast();
    let ctor = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let txt = args
                .first()
                .filter(|v| !v.is_undefined())
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let id = arena.borrow_mut().create_node(kind, tag_name, None, txt);
            Ok(wrap_node(&arena, id, ctx))
        })
    };
    let ctor_obj = FunctionObjectBuilder::new(context.realm(), ctor)
        .name(js_string!(name))
        .length(0)
        .constructor(true)
        .build();
    let _ = ctor_obj.set(js_string!("prototype"), p_up.clone(), false, context);
    let _ = p_up.set(js_string!("constructor"), ctor_obj.clone(), false, context);
    let _ = context.register_global_property(js_string!(name), ctor_obj, Attribute::all());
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
            LiveNodeKind::DocumentType => protos.doctype.clone(),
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
    let item_fn = FunctionObjectBuilder::new(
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
    .build();
    let _ = arr.define_property_or_throw(
        js_string!("item"),
        PropertyDescriptor::builder()
            .value(item_fn)
            .writable(true)
            .enumerable(false)
            .configurable(true)
            .build(),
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

fn create_dom_event_object(
    ev_type: &str,
    bubbles: bool,
    cancelable: bool,
    ctx: &mut Context,
) -> JsObject {
    let proto_opt = ctx
        .global_object()
        .get(js_string!("Event"), ctx)
        .ok()
        .and_then(|ctor| ctor.as_object())
        .and_then(|ctor| ctor.get(js_string!("prototype"), ctx).ok())
        .and_then(|p| p.as_object());
    let ev = JsObject::with_object_proto(ctx.intrinsics());
    if let Some(proto) = proto_opt {
        ev.set_prototype(Some(proto));
    }
    let _ = ev.set(js_string!("type"), js_string!(ev_type), false, ctx);
    let _ = ev.set(js_string!("bubbles"), bubbles, false, ctx);
    let _ = ev.set(js_string!("cancelable"), cancelable, false, ctx);
    let _ = ev.set(js_string!("defaultPrevented"), false, false, ctx);
    let _ = ev.set(js_string!("cancelBubble"), false, false, ctx);
    let _ = ev.set(js_string!("_stopped"), false, false, ctx);
    let _ = ev.set(js_string!("_immediateStopped"), false, false, ctx);
    let _ = ev.set(js_string!("_passive"), false, false, ctx);
    let _ = ev.set(js_string!("target"), JsValue::null(), false, ctx);
    let _ = ev.set(js_string!("currentTarget"), JsValue::null(), false, ctx);
    let _ = ev.set(js_string!("detail"), JsValue::null(), false, ctx);

    let init_ev = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_fn_ptr(|this, args, ctx| {
            if let Some(o) = this.as_object() {
                let t = args
                    .first()
                    .and_then(|v| v.to_string(ctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let b = args.get(1).is_some_and(|v| v.to_boolean());
                let c = args.get(2).is_some_and(|v| v.to_boolean());
                let _ = o.set(js_string!("type"), js_string!(t), false, ctx);
                let _ = o.set(js_string!("bubbles"), b, false, ctx);
                let _ = o.set(js_string!("cancelable"), c, false, ctx);
                let _ = o.set(js_string!("defaultPrevented"), false, false, ctx);
                let _ = o.set(js_string!("cancelBubble"), false, false, ctx);
                let _ = o.set(js_string!("_stopped"), false, false, ctx);
                let _ = o.set(js_string!("_immediateStopped"), false, false, ctx);
                if let Some(detail) = args.get(3) {
                    let _ = o.set(js_string!("detail"), detail.clone(), false, ctx);
                }
            }
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let prevent_fn = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_fn_ptr(|this, _, ctx| {
            if let Some(o) = this.as_object() {
                let cancelable = o
                    .get(js_string!("cancelable"), ctx)
                    .ok()
                    .is_some_and(|v| v.to_boolean());
                let passive = o
                    .get(js_string!("_passive"), ctx)
                    .ok()
                    .is_some_and(|v| v.to_boolean());
                if cancelable && !passive {
                    let _ = o.set(js_string!("defaultPrevented"), true, false, ctx);
                }
            }
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let stop_prop_fn = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_fn_ptr(|this, _, ctx| {
            if let Some(o) = this.as_object() {
                let _ = o.set(js_string!("cancelBubble"), true, false, ctx);
                let _ = o.set(js_string!("_stopped"), true, false, ctx);
            }
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let stop_imm_fn = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_fn_ptr(|this, _, ctx| {
            if let Some(o) = this.as_object() {
                let _ = o.set(js_string!("cancelBubble"), true, false, ctx);
                let _ = o.set(js_string!("_stopped"), true, false, ctx);
                let _ = o.set(js_string!("_immediateStopped"), true, false, ctx);
            }
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let _ = ev.set(js_string!("initEvent"), init_ev.clone(), false, ctx);
    let _ = ev.set(js_string!("initCustomEvent"), init_ev, false, ctx);
    let _ = ev.set(js_string!("preventDefault"), prevent_fn, false, ctx);
    let _ = ev.set(js_string!("stopPropagation"), stop_prop_fn, false, ctx);
    let _ = ev.set(
        js_string!("stopImmediatePropagation"),
        stop_imm_fn,
        false,
        ctx,
    );
    ev
}

fn dispatch_event_on_node(
    arena: &Rc<RefCell<DomArena>>,
    id: usize,
    target_val: &JsValue,
    ev_obj: &JsObject,
    ctx: &mut Context,
) -> bool {
    let ev_type = ev_obj
        .get(js_string!("type"), ctx)
        .ok()
        .and_then(|v| v.to_string(ctx).ok())
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();
    let _ = ev_obj.set(js_string!("target"), target_val.clone(), false, ctx);
    let _ = ev_obj.set(js_string!("srcElement"), target_val.clone(), false, ctx);
    let _ = ev_obj.set(js_string!("currentTarget"), target_val.clone(), false, ctx);

    let bubbles = ev_obj
        .get(js_string!("bubbles"), ctx)
        .ok()
        .is_some_and(|v| v.to_boolean());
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

    let fire_on_node = |nid: usize, want_capture: Option<bool>, ctx: &mut Context| -> bool {
        let cbs = arena
            .borrow()
            .nodes
            .get(nid)
            .and_then(|n| n.listeners.get(&ev_type).cloned())
            .unwrap_or_default();
        if cbs.iter().any(|(_, f)| (f & 1) != 0) {
            if let Some(vec) = arena.borrow_mut().nodes[nid].listeners.get_mut(&ev_type) {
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
            || ev_obj
                .get(js_string!("cancelBubble"), ctx)
                .ok()
                .is_some_and(|v| v.to_boolean())
    };

    let mut stopped = false;
    for &aid in &ancestors {
        if fire_on_node(aid, Some(true), ctx) {
            stopped = true;
            break;
        }
    }
    if !stopped {
        stopped = fire_on_node(id, None, ctx);
    }
    if !stopped && bubbles {
        for &aid in ancestors.iter().rev() {
            if fire_on_node(aid, Some(false), ctx) {
                break;
            }
        }
    }
    let _ = ev_obj.set(js_string!("currentTarget"), JsValue::null(), false, ctx);
    !ev_obj
        .get(js_string!("defaultPrevented"), ctx)
        .ok()
        .is_some_and(|v| v.to_boolean())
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
                return Ok(JsValue::from(dispatch_event_on_node(
                    arena, id, this, &ev_obj, ctx,
                )));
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
    // Constant Node types and document position masks
    for (cname, cval) in [
        ("ELEMENT_NODE", 1_i32),
        ("TEXT_NODE", 3),
        ("COMMENT_NODE", 8),
        ("DOCUMENT_NODE", 9),
        ("DOCUMENT_TYPE_NODE", 10),
        ("DOCUMENT_FRAGMENT_NODE", 11),
        ("DOCUMENT_POSITION_DISCONNECTED", 1),
        ("DOCUMENT_POSITION_PRECEDING", 2),
        ("DOCUMENT_POSITION_FOLLOWING", 4),
        ("DOCUMENT_POSITION_CONTAINS", 8),
        ("DOCUMENT_POSITION_CONTAINED_BY", 16),
        ("DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC", 32),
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
                LiveNodeKind::DocumentType => 10,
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
                LiveNodeKind::DocumentType => n.tag_name.clone(),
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
        "innerText",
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
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let doc_id = {
                let a = arena.borrow();
                if a.nodes
                    .get(id)
                    .is_some_and(|n| n.kind == LiveNodeKind::Document)
                {
                    return Ok(JsValue::null());
                }
                a.document_root_of(id)
            };
            Ok(wrap_node(arena, doc_id, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "baseURI",
        arena.clone(),
        |_, arena, _| {
            let a = arena.borrow();
            let base_href = a
                .collect_by_tag(0, "base")
                .into_iter()
                .find_map(|bid| a.get_attr(bid, "href").map(|s| s.to_owned()));
            if let Some(href) = base_href {
                if href.contains("://") {
                    return Ok(JsValue::from(js_string!(href.as_str())));
                }
            }
            Ok(JsValue::from(js_string!(a.document_url.as_str())))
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
        |this, args, arena, ctx| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let child_val = args.first().cloned().unwrap_or_else(JsValue::null);
            let Some(cid) = get_node_id(&child_val) else {
                return Err(boa_engine::JsError::from_native(
                    boa_engine::JsNativeError::typ().with_message(
                        "Failed to execute 'appendChild': parameter 1 is not of type 'Node'.",
                    ),
                ));
            };
            validate_insert_preconditions(arena, pid, cid, None, ctx)?;
            arena.borrow_mut().insert_before(pid, cid, None);
            Ok(child_val)
        },
        ctx,
    );
    def_method(
        proto,
        "insertBefore",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let child_val = args.first().cloned().unwrap_or_else(JsValue::null);
            let Some(cid) = get_node_id(&child_val) else {
                return Err(boa_engine::JsError::from_native(
                    boa_engine::JsNativeError::typ().with_message(
                        "Failed to execute 'insertBefore': parameter 1 is not of type 'Node'.",
                    ),
                ));
            };
            let ref_arg = args.get(1);
            let ref_id = if let Some(rv) = ref_arg.filter(|v| !v.is_null() && !v.is_undefined()) {
                let Some(rid) = get_node_id(rv) else {
                    return Err(boa_engine::JsError::from_native(
                        boa_engine::JsNativeError::typ().with_message(
                            "Failed to execute 'insertBefore': parameter 2 is not of type 'Node'.",
                        ),
                    ));
                };
                Some(rid)
            } else {
                None
            };
            validate_insert_preconditions(arena, pid, cid, ref_id, ctx)?;
            arena.borrow_mut().insert_before(pid, cid, ref_id);
            Ok(child_val)
        },
        ctx,
    );
    def_method(
        proto,
        "removeChild",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let child_val = args.first().cloned().unwrap_or_else(JsValue::null);
            let Some(cid) = get_node_id(&child_val) else {
                return Err(boa_engine::JsError::from_native(
                    boa_engine::JsNativeError::typ().with_message(
                        "Failed to execute 'removeChild': parameter 1 is not of type 'Node'.",
                    ),
                ));
            };
            if arena.borrow().nodes.get(cid).and_then(|n| n.parent) != Some(pid) {
                return Err(dom_exception_err(
                    "NotFoundError",
                    "The node to be removed is not a child of this node.",
                    ctx,
                ));
            }
            arena.borrow_mut().remove_child(pid, cid);
            Ok(child_val)
        },
        ctx,
    );
    def_method(
        proto,
        "replaceChild",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(pid) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let new_val = args.first().cloned().unwrap_or_else(JsValue::null);
            let old_val = args.get(1).cloned().unwrap_or_else(JsValue::null);
            let (Some(nid), Some(oid)) = (get_node_id(&new_val), get_node_id(&old_val)) else {
                return Err(boa_engine::JsError::from_native(
                    boa_engine::JsNativeError::typ()
                        .with_message("Failed to execute 'replaceChild': invalid Node argument."),
                ));
            };
            validate_insert_preconditions(arena, pid, nid, Some(oid), ctx)?;
            let mut a = arena.borrow_mut();
            a.insert_before(pid, nid, Some(oid));
            a.remove_child(pid, oid);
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
        "isSameNode",
        arena.clone(),
        |this, args, _, _| {
            let same = match (get_node_id(this), args.first().and_then(get_node_id)) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            };
            Ok(JsValue::from(same))
        },
        ctx,
    );
    def_method(
        proto,
        "isEqualNode",
        arena.clone(),
        |this, args, arena, _| {
            let eq = match (get_node_id(this), args.first().and_then(get_node_id)) {
                (Some(a), Some(b)) => arena.borrow().nodes_equal(a, b),
                _ => false,
            };
            Ok(JsValue::from(eq))
        },
        ctx,
    );
    def_method(
        proto,
        "compareDocumentPosition",
        arena.clone(),
        |this, args, arena, _| {
            let pos = match (get_node_id(this), args.first().and_then(get_node_id)) {
                (Some(a), Some(b)) => arena.borrow().compare_document_position(a, b),
                _ => 1 | 32,
            };
            Ok(JsValue::from(pos))
        },
        ctx,
    );
    def_method(
        proto,
        "normalize",
        arena.clone(),
        |this, _, arena, _| {
            if let Some(id) = get_node_id(this) {
                arena.borrow_mut().normalize(id);
            }
            Ok(JsValue::undefined())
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
    def_method(
        proto,
        "item",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::null());
            };
            let idx = args
                .first()
                .and_then(|v| v.to_number(ctx).ok())
                .map(|n| n as usize)
                .unwrap_or(usize::MAX);
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            match cur.split_whitespace().nth(idx) {
                Some(tok) => Ok(JsValue::from(js_string!(tok))),
                None => Ok(JsValue::null()),
            }
        },
        ctx,
    );
    def_method(
        proto,
        "toString",
        arena.clone(),
        |this, _, arena, _| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(js_string!("")));
            };
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            Ok(JsValue::from(js_string!(cur.as_str())))
        },
        ctx,
    );
    def_getter_setter(
        proto,
        "value",
        arena.clone(),
        |this, arena, _| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(js_string!("")));
            };
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            Ok(JsValue::from(js_string!(cur.as_str())))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = this
                    .as_object()
                    .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
                {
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
        "length",
        arena,
        |this, arena, _| {
            let Some(id) = this
                .as_object()
                .and_then(|o| o.downcast_ref::<ClassListData>().map(|d| d.id))
            else {
                return Ok(JsValue::from(0));
            };
            let cur = arena.borrow().get_attr(id, "class").unwrap_or_default();
            Ok(JsValue::from(cur.split_whitespace().count() as i32))
        },
        Some(no_setter),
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

fn bind_parent_node_element_props(
    proto: &JsObject,
    arena: Rc<RefCell<DomArena>>,
    ctx: &mut Context,
) {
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
        "lastElementChild",
        arena.clone(),
        |this, arena, ctx| {
            let f = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                a.nodes[id]
                    .children
                    .iter()
                    .rev()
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
        "childElementCount",
        arena,
        |this, arena, _| {
            let cnt = get_node_id(this)
                .map(|id| {
                    let a = arena.borrow();
                    a.nodes[id]
                        .children
                        .iter()
                        .filter(|&&c| a.nodes[c].kind == LiveNodeKind::Element)
                        .count()
                })
                .unwrap_or(0);
            Ok(JsValue::from(cnt as i32))
        },
        Some(no_setter),
        ctx,
    );
}

fn bind_element_sibling_props(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_getter_setter(
        proto,
        "previousElementSibling",
        arena.clone(),
        |this, arena, ctx| {
            let prev = get_node_id(this).and_then(|id| {
                let a = arena.borrow();
                let pid = a.nodes[id].parent?;
                let ch = &a.nodes[pid].children;
                let pos = ch.iter().position(|&c| c == id)?;
                ch[..pos]
                    .iter()
                    .rev()
                    .copied()
                    .find(|&c| a.nodes[c].kind == LiveNodeKind::Element)
            });
            Ok(wrap_node_opt(arena, prev, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "nextElementSibling",
        arena,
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
}

fn bind_element_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_getter_setter(
        proto,
        "sheet",
        arena.clone(),
        |this, arena, ctx| {
            let id = get_node_id(this).unwrap_or(0);
            let is_style = arena
                .borrow()
                .nodes
                .get(id)
                .is_some_and(|n| n.tag_name.eq_ignore_ascii_case("style"));
            if is_style {
                Ok(build_css_stylesheet_wrapper(arena.clone(), id, ctx))
            } else {
                Ok(JsValue::null())
            }
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "csp",
        arena.clone(),
        |this, arena, _| {
            let val = get_node_id(this)
                .and_then(|id| arena.borrow().get_attr(id, "csp").map(|s| s.to_owned()))
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(val)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let s = val.to_string(ctx)?.to_std_string_escaped();
                    arena.borrow_mut().set_attr(id, "csp", &s);
                }
                Ok(())
            },
        ),
        ctx,
    );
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
    bind_parent_node_element_props(proto, arena.clone(), ctx);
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
    bind_parent_node_element_props(proto, arena.clone(), ctx);
    bind_element_sibling_props(proto, arena.clone(), ctx);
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
                .map(|id| {
                    let sub = arena.borrow().export_node_tree(id);
                    sub.outer_html(sub.doc_id)
                })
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
    for prop in ["offsetWidth", "scrollWidth"] {
        def_getter_setter(
            proto,
            prop,
            arena.clone(),
            |this, arena, _| {
                let w = get_node_id(this)
                    .map(|id| {
                        let mut a = arena.borrow_mut();
                        a.ensure_layout_cache();
                        a.cached_rects.get(&id).map_or(0.0, |r| r.border.2).round() as i32
                    })
                    .unwrap_or(0);
                Ok(JsValue::from(w))
            },
            Some(no_setter),
            ctx,
        );
    }
    def_getter_setter(
        proto,
        "clientWidth",
        arena.clone(),
        |this, arena, _| {
            let w = get_node_id(this)
                .map(|id| {
                    let mut a = arena.borrow_mut();
                    a.ensure_layout_cache();
                    a.cached_rects
                        .get(&id)
                        .map_or(0.0, |r| r.padding_wh.0)
                        .round() as i32
                })
                .unwrap_or(0);
            Ok(JsValue::from(w))
        },
        Some(no_setter),
        ctx,
    );
    for prop in ["offsetHeight", "scrollHeight"] {
        def_getter_setter(
            proto,
            prop,
            arena.clone(),
            |this, arena, _| {
                let h = get_node_id(this)
                    .map(|id| {
                        let mut a = arena.borrow_mut();
                        a.ensure_layout_cache();
                        a.cached_rects.get(&id).map_or(0.0, |r| r.border.3).round() as i32
                    })
                    .unwrap_or(0);
                Ok(JsValue::from(h))
            },
            Some(no_setter),
            ctx,
        );
    }
    def_getter_setter(
        proto,
        "clientHeight",
        arena.clone(),
        |this, arena, _| {
            let h = get_node_id(this)
                .map(|id| {
                    let mut a = arena.borrow_mut();
                    a.ensure_layout_cache();
                    a.cached_rects
                        .get(&id)
                        .map_or(0.0, |r| r.padding_wh.1)
                        .round() as i32
                })
                .unwrap_or(0);
            Ok(JsValue::from(h))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "offsetLeft",
        arena.clone(),
        |this, arena, _| {
            let x = get_node_id(this)
                .map(|id| {
                    let mut a = arena.borrow_mut();
                    a.ensure_layout_cache();
                    let child_x = a.cached_rects.get(&id).map_or(0.0, |r| r.border.0);
                    let op_x = a
                        .offset_parent(id)
                        .filter(|&op| {
                            Some(op) != a.body_id || {
                                a.cached_computed_styles
                                    .get(&op)
                                    .and_then(|m| m.get("position"))
                                    .is_some_and(|p| p != "static")
                            }
                        })
                        .and_then(|op| {
                            let bx = a.cached_rects.get(&op)?.border.0;
                            let bl = a
                                .cached_computed_styles
                                .get(&op)
                                .and_then(|m| m.get("border-left-width"))
                                .and_then(|s| s.trim_end_matches("px").parse::<f64>().ok())
                                .unwrap_or(0.0);
                            Some(bx + bl)
                        })
                        .unwrap_or(0.0);
                    (child_x - op_x).round() as i32
                })
                .unwrap_or(0);
            Ok(JsValue::from(x))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "offsetTop",
        arena.clone(),
        |this, arena, _| {
            let y = get_node_id(this)
                .map(|id| {
                    let mut a = arena.borrow_mut();
                    a.ensure_layout_cache();
                    let child_y = a.cached_rects.get(&id).map_or(0.0, |r| r.border.1);
                    let op_y = a
                        .offset_parent(id)
                        .filter(|&op| {
                            Some(op) != a.body_id || {
                                a.cached_computed_styles
                                    .get(&op)
                                    .and_then(|m| m.get("position"))
                                    .is_some_and(|p| p != "static")
                            }
                        })
                        .and_then(|op| {
                            let by = a.cached_rects.get(&op)?.border.1;
                            let bt = a
                                .cached_computed_styles
                                .get(&op)
                                .and_then(|m| m.get("border-top-width"))
                                .and_then(|s| s.trim_end_matches("px").parse::<f64>().ok())
                                .unwrap_or(0.0);
                            Some(by + bt)
                        })
                        .unwrap_or(0.0);
                    (child_y - op_y).round() as i32
                })
                .unwrap_or(0);
            Ok(JsValue::from(y))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "offsetParent",
        arena.clone(),
        |this, arena, ctx| {
            let op = get_node_id(this).and_then(|id| {
                let mut a = arena.borrow_mut();
                a.ensure_layout_cache();
                a.offset_parent(id)
            });
            Ok(wrap_node_opt(arena, op, ctx))
        },
        Some(no_setter),
        ctx,
    );

    def_getter_setter(
        proto,
        "attributes",
        arena.clone(),
        |this, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let attrs = arena.borrow().nodes[id].attributes.clone();
            let map = JsObject::with_object_proto(ctx.intrinsics());
            let arr = JsArray::new(ctx)?;
            for (i, (k, v)) in attrs.iter().enumerate() {
                let attr_obj = JsObject::with_object_proto(ctx.intrinsics());
                let _ = attr_obj.set(js_string!("name"), js_string!(k.as_str()), false, ctx);
                let _ = attr_obj.set(js_string!("localName"), js_string!(k.as_str()), false, ctx);
                let _ = attr_obj.set(js_string!("value"), js_string!(v.as_str()), false, ctx);
                let _ = attr_obj.set(js_string!("specified"), true, false, ctx);
                let _ = attr_obj.set(js_string!("ownerElement"), this.clone(), false, ctx);
                let _ = map.set(i as u32, attr_obj.clone(), false, ctx);
                let _ = map.set(js_string!(k.as_str()), attr_obj.clone(), false, ctx);
                let _ = arr.push(attr_obj, ctx);
            }
            let _ = map.set(js_string!("length"), attrs.len() as u32, false, ctx);
            let arr_val: JsValue = arr.clone().into();
            let item_fn = unsafe {
                let arr_c = arr_val.clone();
                NativeFunction::from_closure(move |_, args, ctx| {
                    let idx = args
                        .first()
                        .map(|v| v.to_u32(ctx))
                        .transpose()?
                        .unwrap_or(0);
                    if let Some(o) = arr_c.as_object() {
                        let v = o.get(idx, ctx)?;
                        return Ok(if v.is_undefined() { JsValue::null() } else { v });
                    }
                    Ok(JsValue::null())
                })
            };
            let _ = map.set(
                js_string!("item"),
                FunctionObjectBuilder::new(ctx.realm(), item_fn).build(),
                false,
                ctx,
            );
            let get_named_fn = unsafe {
                let arr_c = arr_val;
                NativeFunction::from_closure(move |_, args, ctx| {
                    let name = args
                        .first()
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    if let Some(o) = arr_c.as_object() {
                        let len = o.get(js_string!("length"), ctx)?.to_u32(ctx).unwrap_or(0);
                        for i in 0..len {
                            let av = o.get(i, ctx)?;
                            if let Some(ao) = av.as_object() {
                                let an = ao
                                    .get(js_string!("name"), ctx)?
                                    .to_string(ctx)?
                                    .to_std_string_escaped();
                                if an.eq_ignore_ascii_case(&name) {
                                    return Ok(av);
                                }
                            }
                        }
                    }
                    Ok(JsValue::null())
                })
            };
            let _ = map.set(
                js_string!("getNamedItem"),
                FunctionObjectBuilder::new(ctx.realm(), get_named_fn).build(),
                false,
                ctx,
            );
            let iter_sym = boa_engine::JsSymbol::iterator();
            if let Ok(arr_obj) = JsValue::from(arr).as_object().ok_or(()) {
                if let Ok(iter_fn) = arr_obj.get(iter_sym.clone(), ctx) {
                    let _ = map.set(iter_sym, iter_fn, false, ctx);
                }
            }
            Ok(map.into())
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
        "hasAttributes",
        arena.clone(),
        |this, _args, arena, _ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::from(false));
            };
            let has = arena
                .borrow()
                .nodes
                .get(id)
                .is_some_and(|n| !n.attributes.is_empty());
            Ok(JsValue::from(has))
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
            for ch_id in kids {
                let cid = a.import_subtree(&parsed, ch_id, Some(temp_frag));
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
            let mut w = 0.0f64;
            let mut h = 0.0f64;
            if let Some(id) = get_node_id(this) {
                let mut a = arena.borrow_mut();
                a.ensure_layout_cache();
                if let Some(r) = a.cached_rects.get(&id).copied() {
                    x = r.border.0;
                    y = r.border.1;
                    w = r.border.2;
                    h = r.border.3;
                } else if let Some(n) = a.nodes.get(id) {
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
    def_getter_setter(
        proto,
        "scrollTop",
        arena.clone(),
        |this, arena, _| {
            let y = get_node_id(this)
                .and_then(|id| arena.borrow().scroll_offsets.get(&id).map(|p| p.1))
                .unwrap_or(0.0);
            Ok(JsValue::from(y))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let y = val.to_number(ctx).unwrap_or(0.0).max(0.0);
                    let mut a = arena.borrow_mut();
                    let entry = a.scroll_offsets.entry(id).or_insert((0.0, 0.0));
                    entry.1 = y;
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_getter_setter(
        proto,
        "scrollLeft",
        arena.clone(),
        |this, arena, _| {
            let x = get_node_id(this)
                .and_then(|id| arena.borrow().scroll_offsets.get(&id).map(|p| p.0))
                .unwrap_or(0.0);
            Ok(JsValue::from(x))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                if let Some(id) = get_node_id(this) {
                    let x = val.to_number(ctx).unwrap_or(0.0).max(0.0);
                    let mut a = arena.borrow_mut();
                    let entry = a.scroll_offsets.entry(id).or_insert((0.0, 0.0));
                    entry.0 = x;
                }
                Ok(())
            },
        ),
        ctx,
    );
    def_method(
        proto,
        "focus",
        arena.clone(),
        |this, _, arena, ctx| {
            if let Some(id) = get_node_id(this) {
                let prev = arena.borrow().active_element;
                if prev != Some(id) {
                    arena.borrow_mut().active_element = Some(id);
                    if let Some(pid) = prev {
                        let p_val = wrap_node(arena, pid, ctx);
                        let ev_blur = create_dom_event_object("blur", false, false, ctx);
                        let _ = dispatch_event_on_node(arena, pid, &p_val, &ev_blur, ctx);
                        let ev_out = create_dom_event_object("focusout", true, false, ctx);
                        let _ = dispatch_event_on_node(arena, pid, &p_val, &ev_out, ctx);
                    }
                    let ev_focus = create_dom_event_object("focus", false, false, ctx);
                    let _ = dispatch_event_on_node(arena, id, this, &ev_focus, ctx);
                    let ev_in = create_dom_event_object("focusin", true, false, ctx);
                    let _ = dispatch_event_on_node(arena, id, this, &ev_in, ctx);
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "blur",
        arena.clone(),
        |this, _, arena, ctx| {
            if let Some(id) = get_node_id(this) {
                let is_active = arena.borrow().active_element == Some(id);
                if is_active {
                    let body = arena.borrow().body_id;
                    arena.borrow_mut().active_element = body;
                    let ev_blur = create_dom_event_object("blur", false, false, ctx);
                    let _ = dispatch_event_on_node(arena, id, this, &ev_blur, ctx);
                    let ev_out = create_dom_event_object("focusout", true, false, ctx);
                    let _ = dispatch_event_on_node(arena, id, this, &ev_out, ctx);
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "click",
        arena.clone(),
        |this, _, arena, ctx| {
            if let Some(id) = get_node_id(this) {
                let (is_input, input_type, was_checked, form_id, is_submit) = {
                    let a = arena.borrow();
                    let n = &a.nodes[id];
                    let tag = n.tag_name.as_str();
                    let itype = n
                        .attributes
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("type"))
                        .map(|(_, v)| v.to_ascii_lowercase())
                        .unwrap_or_default();
                    let checked = n
                        .attributes
                        .iter()
                        .any(|(k, _)| k.eq_ignore_ascii_case("checked"));
                    let mut cur = n.parent;
                    let mut fid = None;
                    while let Some(p) = cur {
                        if a.nodes[p].tag_name == "form" {
                            fid = Some(p);
                            break;
                        }
                        cur = a.nodes[p].parent;
                    }
                    let is_sub = (tag == "button" && itype != "button" && itype != "reset")
                        || (tag == "input" && itype == "submit");
                    (tag == "input", itype, checked, fid, is_sub)
                };
                if is_input && (input_type == "checkbox" || input_type == "radio") {
                    let mut a = arena.borrow_mut();
                    let attrs = &mut a.nodes[id].attributes;
                    if was_checked && input_type == "checkbox" {
                        attrs.retain(|(k, _)| !k.eq_ignore_ascii_case("checked"));
                    } else if !attrs.iter().any(|(k, _)| k.eq_ignore_ascii_case("checked")) {
                        attrs.push(("checked".to_owned(), String::new()));
                    }
                    a.dom_mutations += 1;
                }
                let ev_click = create_dom_event_object("click", true, true, ctx);
                let not_canceled = dispatch_event_on_node(arena, id, this, &ev_click, ctx);
                if not_canceled && is_submit {
                    if let Some(fid) = form_id {
                        let f_val = wrap_node(arena, fid, ctx);
                        let ev_sub = create_dom_event_object("submit", true, true, ctx);
                        let _ = dispatch_event_on_node(arena, fid, &f_val, &ev_sub, ctx);
                    }
                }
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "scrollIntoView",
        arena.clone(),
        |this, args, arena, ctx| {
            if let Some(id) = get_node_id(this) {
                let mut align_mode = 0i8; // 0 = start, 1 = center, 2 = end
                if let Some(arg) = args.first() {
                    if let Some(b) = arg.as_boolean() {
                        if !b {
                            align_mode = 2;
                        }
                    } else if let Some(obj) = arg.as_object() {
                        if let Ok(blk) = obj.get(js_string!("block"), ctx) {
                            if let Ok(s) = blk.to_string(ctx) {
                                match s.to_std_string_escaped().as_str() {
                                    "center" => align_mode = 1,
                                    "end" => align_mode = 2,
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                let mut a = arena.borrow_mut();
                a.ensure_layout_cache();
                let vh = a.viewport_h.max(1) as f64;
                let mut offset_top = if let Some(r) = a.cached_rects.get(&id).copied() {
                    match align_mode {
                        1 => (r.border.1 + r.border.3 * 0.5 - vh * 0.5).max(0.0),
                        2 => (r.border.1 + r.border.3 - vh).max(0.0),
                        _ => r.border.1.max(0.0),
                    }
                } else {
                    0.0
                };
                if offset_top == 0.0 {
                    if let Some(st) = a.nodes.get(id).and_then(|n| {
                        n.attributes
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("style"))
                            .map(|(_, v)| v.clone())
                    }) {
                        for decl in st.split(';') {
                            if let Some((k, v)) = decl.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("top") {
                                    if let Ok(px) = v.trim().trim_end_matches("px").parse::<f64>() {
                                        offset_top = px.max(0.0);
                                    }
                                }
                            }
                        }
                    }
                }
                let root = a.html_id.or(a.body_id).unwrap_or(0);
                a.scroll_offsets.insert(root, (0.0, offset_top));
                drop(a);
                let ev = create_dom_event_object("scroll", false, false, ctx);
                let _ = dispatch_event_on_node(arena, root, this, &ev, ctx);
            }
            Ok(JsValue::undefined())
        },
        ctx,
    );
    for scroll_name in ["scroll", "scrollTo"] {
        def_method(
            proto,
            scroll_name,
            arena.clone(),
            |this, args, arena, ctx| {
                if let Some(id) = get_node_id(this) {
                    let (mut x, mut y) = (0.0f64, 0.0f64);
                    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
                        if let Ok(lv) = obj.get(js_string!("left"), ctx) {
                            x = lv.to_number(ctx).unwrap_or(0.0);
                        }
                        if let Ok(tv) = obj.get(js_string!("top"), ctx) {
                            y = tv.to_number(ctx).unwrap_or(0.0);
                        }
                    } else {
                        x = args
                            .first()
                            .and_then(|v| v.to_number(ctx).ok())
                            .unwrap_or(0.0);
                        y = args
                            .get(1)
                            .and_then(|v| v.to_number(ctx).ok())
                            .unwrap_or(0.0);
                    }
                    arena
                        .borrow_mut()
                        .scroll_offsets
                        .insert(id, (x.max(0.0), y.max(0.0)));
                    let ev = create_dom_event_object("scroll", false, false, ctx);
                    let _ = dispatch_event_on_node(arena, id, this, &ev, ctx);
                }
                Ok(JsValue::undefined())
            },
            ctx,
        );
    }
    def_method(
        proto,
        "animate",
        arena.clone(),
        |_this, _args, _arena, ctx| {
            let anim = JsObject::with_object_proto(ctx.intrinsics());
            let _ = anim.set(js_string!("playState"), js_string!("running"), false, ctx);
            let _ = anim.set(
                js_string!("cancel"),
                FunctionObjectBuilder::new(
                    ctx.realm(),
                    NativeFunction::from_fn_ptr(|this, _, ctx| {
                        if let Some(o) = this.as_object() {
                            let _ = o.set(js_string!("playState"), js_string!("idle"), false, ctx);
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .build(),
                false,
                ctx,
            );
            let _ = anim.set(
                js_string!("finish"),
                FunctionObjectBuilder::new(
                    ctx.realm(),
                    NativeFunction::from_fn_ptr(|this, _, ctx| {
                        if let Some(o) = this.as_object() {
                            let _ =
                                o.set(js_string!("playState"), js_string!("finished"), false, ctx);
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .build(),
                false,
                ctx,
            );
            let _ = anim.set(
                js_string!("pause"),
                FunctionObjectBuilder::new(
                    ctx.realm(),
                    NativeFunction::from_fn_ptr(|this, _, ctx| {
                        if let Some(o) = this.as_object() {
                            let _ =
                                o.set(js_string!("playState"), js_string!("paused"), false, ctx);
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .build(),
                false,
                ctx,
            );
            let _ = anim.set(
                js_string!("play"),
                FunctionObjectBuilder::new(
                    ctx.realm(),
                    NativeFunction::from_fn_ptr(|this, _, ctx| {
                        if let Some(o) = this.as_object() {
                            let _ =
                                o.set(js_string!("playState"), js_string!("running"), false, ctx);
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .build(),
                false,
                ctx,
            );
            let (promise, resolvers) = JsPromise::new_pending(ctx);
            let _ = resolvers
                .resolve
                .call(&JsValue::undefined(), &[anim.clone().into()], ctx);
            let _ = anim.set(js_string!("finished"), promise, false, ctx);
            let noop = FunctionObjectBuilder::new(
                ctx.realm(),
                NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())),
            )
            .build();
            let _ = anim.set(js_string!("addEventListener"), noop, false, ctx);
            Ok(anim.into())
        },
        ctx,
    );
    def_method(
        proto,
        "attachShadow",
        arena,
        |this, _, _, _| Ok(this.clone()),
        ctx,
    );
}

fn validate_insert_preconditions(
    arena: &Rc<RefCell<DomArena>>,
    pid: usize,
    cid: usize,
    ref_id: Option<usize>,
    ctx: &mut Context,
) -> boa_engine::JsResult<()> {
    let a = arena.borrow();
    if matches!(
        a.nodes.get(pid).map(|n| n.kind),
        Some(LiveNodeKind::Text | LiveNodeKind::Comment | LiveNodeKind::DocumentType)
    ) {
        drop(a);
        return Err(dom_exception_err(
            "HierarchyRequestError",
            "This node type does not support children.",
            ctx,
        ));
    }
    if cid == pid || a.contains_node(cid, pid) {
        drop(a);
        return Err(dom_exception_err(
            "HierarchyRequestError",
            "The new child element contains the parent.",
            ctx,
        ));
    }
    if let Some(rid) = ref_id {
        if a.nodes.get(rid).and_then(|n| n.parent) != Some(pid) {
            drop(a);
            return Err(dom_exception_err(
                "NotFoundError",
                "The node before which the new node is to be inserted is not a child of this node.",
                ctx,
            ));
        }
    }
    Ok(())
}

fn dom_exception_err(name: &str, msg: &str, ctx: &mut Context) -> boa_engine::JsError {
    if let Ok(ctor_val) = ctx.global_object().get(js_string!("DOMException"), ctx) {
        if let Some(ctor) = ctor_val.as_object().filter(|o| o.is_constructor()) {
            if let Ok(err_obj) = ctor.construct(
                &[
                    JsValue::from(js_string!(msg)),
                    JsValue::from(js_string!(name)),
                ],
                None,
                ctx,
            ) {
                return boa_engine::JsError::from_opaque(err_obj.into());
            }
        }
    }
    boa_engine::JsError::from_native(
        boa_engine::JsNativeError::range().with_message(format!("{name}: {msg}")),
    )
}

fn char_data_splice(
    this: &JsValue,
    arena: &Rc<RefCell<DomArena>>,
    offset: usize,
    count: usize,
    replacement: Option<&str>,
    ctx: &mut Context,
) -> boa_engine::JsResult<String> {
    let Some(id) = get_node_id(this) else {
        return Ok(String::new());
    };
    let mut a = arena.borrow_mut();
    let utf16: Vec<u16> = a.nodes[id].text.encode_utf16().collect();
    if offset > utf16.len() {
        drop(a);
        return Err(dom_exception_err(
            "IndexSizeError",
            "The offset is larger than the node length.",
            ctx,
        ));
    }
    let end = offset.saturating_add(count).min(utf16.len());
    let sliced = String::from_utf16_lossy(&utf16[offset..end]);
    if let Some(rep) = replacement {
        let mut next = Vec::with_capacity(utf16.len() - (end - offset) + rep.len());
        next.extend_from_slice(&utf16[..offset]);
        next.extend(rep.encode_utf16());
        next.extend_from_slice(&utf16[end..]);
        a.nodes[id].text = String::from_utf16_lossy(&next);
        a.dom_mutations += 1;
    }
    Ok(sliced)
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
                    let s = if val.is_null() {
                        String::new()
                    } else {
                        val.to_string(ctx)?.to_std_string_escaped()
                    };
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
        arena.clone(),
        |this, arena, _| {
            let len = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].text.encode_utf16().count())
                .unwrap_or(0);
            Ok(JsValue::from(len as u32))
        },
        Some(no_setter),
        ctx,
    );
    def_method(
        proto,
        "substringData",
        arena.clone(),
        |this, args, arena, ctx| {
            let offset = args
                .first()
                .map(|v| v.to_u32(ctx))
                .transpose()?
                .unwrap_or(0) as usize;
            let count = args.get(1).map(|v| v.to_u32(ctx)).transpose()?.unwrap_or(0) as usize;
            let s = char_data_splice(this, arena, offset, count, None, ctx)?;
            Ok(JsValue::from(js_string!(s)))
        },
        ctx,
    );
    def_method(
        proto,
        "appendData",
        arena.clone(),
        |this, args, arena, ctx| {
            if args.is_empty() {
                return Err(JsNativeError::typ()
                    .with_message("Failed to execute 'appendData': 1 argument required")
                    .into());
            }
            let data = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let offset = get_node_id(this)
                .map(|id| arena.borrow().nodes[id].text.encode_utf16().count())
                .unwrap_or(0);
            let _ = char_data_splice(this, arena, offset, 0, Some(&data), ctx)?;
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "insertData",
        arena.clone(),
        |this, args, arena, ctx| {
            let offset = args
                .first()
                .map(|v| v.to_u32(ctx))
                .transpose()?
                .unwrap_or(0) as usize;
            let data = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let _ = char_data_splice(this, arena, offset, 0, Some(&data), ctx)?;
            Ok(JsValue::undefined())
        },
        ctx,
    );
    def_method(
        proto,
        "deleteData",
        arena.clone(),
        |this, args, arena, ctx| {
            let offset = args
                .first()
                .map(|v| v.to_u32(ctx))
                .transpose()?
                .unwrap_or(0) as usize;
            let count = args.get(1).map(|v| v.to_u32(ctx)).transpose()?.unwrap_or(0) as usize;
            let _ = char_data_splice(this, arena, offset, count, Some(""), ctx)?;
            Ok(JsValue::undefined())
        },
        ctx,
    );
    bind_element_sibling_props(proto, arena.clone(), ctx);
    def_method(
        proto,
        "replaceData",
        arena,
        |this, args, arena, ctx| {
            let offset = args
                .first()
                .map(|v| v.to_u32(ctx))
                .transpose()?
                .unwrap_or(0) as usize;
            let count = args.get(1).map(|v| v.to_u32(ctx)).transpose()?.unwrap_or(0) as usize;
            let data = args
                .get(2)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let _ = char_data_splice(this, arena, offset, count, Some(&data), ctx)?;
            Ok(JsValue::undefined())
        },
        ctx,
    );
}

fn bind_text_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_method(
        proto,
        "splitText",
        arena.clone(),
        |this, args, arena, ctx| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::null());
            };
            let offset = args
                .first()
                .map(|v| v.to_u32(ctx))
                .transpose()?
                .unwrap_or(0) as usize;
            let tail = {
                let a = arena.borrow();
                let utf16: Vec<u16> = a.nodes[id].text.encode_utf16().collect();
                if offset > utf16.len() {
                    drop(a);
                    return Err(dom_exception_err(
                        "IndexSizeError",
                        "splitText offset exceeds length",
                        ctx,
                    ));
                }
                String::from_utf16_lossy(&utf16[offset..])
            };
            let new_id = {
                let mut a = arena.borrow_mut();
                let new_id = a.create_node(LiveNodeKind::Text, "#text", None, tail.clone());
                if let Some(pid) = a.nodes[id].parent {
                    let next_sib = a.nodes[pid]
                        .children
                        .iter()
                        .position(|&c| c == id)
                        .and_then(|pos| a.nodes[pid].children.get(pos + 1).copied());
                    a.insert_before(pid, new_id, next_sib);
                }
                let head = {
                    let utf16: Vec<u16> = a.nodes[id].text.encode_utf16().collect();
                    String::from_utf16_lossy(&utf16[..offset])
                };
                a.nodes[id].text = head;
                a.dom_mutations += 1;
                new_id
            };
            Ok(wrap_node(arena, new_id, ctx))
        },
        ctx,
    );
    def_getter_setter(
        proto,
        "wholeText",
        arena,
        |this, arena, _| {
            let Some(id) = get_node_id(this) else {
                return Ok(JsValue::from(js_string!("")));
            };
            let a = arena.borrow();
            let Some(pid) = a.nodes[id].parent else {
                return Ok(JsValue::from(js_string!(a.nodes[id].text.as_str())));
            };
            let ch = &a.nodes[pid].children;
            let Some(pos) = ch.iter().position(|&c| c == id) else {
                return Ok(JsValue::from(js_string!(a.nodes[id].text.as_str())));
            };
            let mut start = pos;
            while start > 0 && a.nodes[ch[start - 1]].kind == LiveNodeKind::Text {
                start -= 1;
            }
            let mut end = pos + 1;
            while end < ch.len() && a.nodes[ch[end]].kind == LiveNodeKind::Text {
                end += 1;
            }
            let mut whole = String::new();
            for &c in &ch[start..end] {
                whole.push_str(&a.nodes[c].text);
            }
            Ok(JsValue::from(js_string!(whole)))
        },
        Some(no_setter),
        ctx,
    );
}

fn bind_doctype_proto(proto: &JsObject, arena: Rc<RefCell<DomArena>>, ctx: &mut Context) {
    def_getter_setter(
        proto,
        "name",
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
    for attr_name in ["publicId", "systemId"] {
        let key = attr_name.to_owned();
        def_getter_setter(
            proto,
            attr_name,
            arena.clone(),
            move |this, arena, _| {
                let val = get_node_id(this)
                    .and_then(|id| arena.borrow().get_attr(id, &key))
                    .unwrap_or_default();
                Ok(JsValue::from(js_string!(val)))
            },
            Some(no_setter),
            ctx,
        );
    }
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
    bind_parent_node_element_props(proto, arena.clone(), ctx);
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
        |this, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let hid = arena.borrow().subdoc_structural_tag(root_id, "html");
            Ok(wrap_node_opt(arena, hid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "head",
        arena.clone(),
        |this, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let hid = arena.borrow().subdoc_structural_tag(root_id, "head");
            Ok(wrap_node_opt(arena, hid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "body",
        arena.clone(),
        |this, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let bid = arena.borrow().subdoc_structural_tag(root_id, "body");
            Ok(wrap_node_opt(arena, bid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "doctype",
        arena.clone(),
        |this, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let dt = arena.borrow().nodes.get(root_id).and_then(|d| {
                d.children
                    .iter()
                    .copied()
                    .find(|&cid| arena.borrow().nodes[cid].kind == LiveNodeKind::DocumentType)
            });
            Ok(wrap_node_opt(arena, dt, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "domain",
        arena.clone(),
        |_this, arena, _| {
            let a = arena.borrow();
            let host = crate::net::Url::parse(&a.document_url)
                .map(|u| u.host)
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(host.as_str())))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "referrer",
        arena.clone(),
        |_this, _arena, _| Ok(JsValue::from(js_string!(""))),
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "implementation",
        arena.clone(),
        |_, arena, ctx| {
            let imp = JsObject::with_object_proto(ctx.intrinsics());
            def_method(
                &imp,
                "hasFeature",
                arena.clone(),
                |_, _, _, _| Ok(JsValue::from(true)),
                ctx,
            );
            def_method(
                &imp,
                "createDocumentType",
                arena.clone(),
                |_, args, arena, ctx| {
                    let qname = args
                        .first()
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    let pub_id = args
                        .get(1)
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    let sys_id = args
                        .get(2)
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    let mut a = arena.borrow_mut();
                    let id = a.create_node(LiveNodeKind::DocumentType, &qname, None, String::new());
                    a.nodes[id].attributes.push(("publicId".to_owned(), pub_id));
                    a.nodes[id].attributes.push(("systemId".to_owned(), sys_id));
                    drop(a);
                    Ok(wrap_node(arena, id, ctx))
                },
                ctx,
            );
            def_method(
                &imp,
                "createHTMLDocument",
                arena.clone(),
                |_, args, arena, ctx| {
                    let title = match args.first() {
                        Some(v) if !v.is_undefined() => {
                            Some(v.to_string(ctx)?.to_std_string_escaped())
                        }
                        _ => None,
                    };
                    let doc_id = arena.borrow_mut().create_html_document(title.as_deref());
                    Ok(wrap_node(arena, doc_id, ctx))
                },
                ctx,
            );
            def_method(
                &imp,
                "createDocument",
                arena.clone(),
                |_, args, arena, ctx| {
                    let ns = args
                        .first()
                        .filter(|v| !v.is_null() && !v.is_undefined())
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|s| s.to_std_string_escaped());
                    let qname = args
                        .get(1)
                        .filter(|v| !v.is_null() && !v.is_undefined())
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    let dt_id = args.get(2).and_then(get_node_id);
                    let mut a = arena.borrow_mut();
                    let doc_id =
                        a.create_node(LiveNodeKind::Document, "#document", None, String::new());
                    if let Some(dt) = dt_id {
                        a.insert_before(doc_id, dt, None);
                    }
                    if !qname.is_empty() {
                        let root_el =
                            a.create_node(LiveNodeKind::Element, &qname, ns, String::new());
                        a.insert_before(doc_id, root_el, None);
                    }
                    drop(a);
                    Ok(wrap_node(arena, doc_id, ctx))
                },
                ctx,
            );
            Ok(imp.into())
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
            move |this, arena, ctx| {
                let root_id = get_node_id(this).unwrap_or(0);
                let ids = arena.borrow().collect_by_tag(root_id, &tag_owned);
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
        |this, arena, _| {
            let root_id = get_node_id(this).unwrap_or(0);
            let title = {
                let a = arena.borrow();
                a.find_first_tag_in(root_id, "title")
                    .map(|tid| a.get_text_content(tid))
                    .unwrap_or_default()
            };
            Ok(JsValue::from(js_string!(title)))
        },
        Some(
            |this: &JsValue, val: &JsValue, arena: &Rc<RefCell<DomArena>>, ctx: &mut Context| {
                let s = val.to_string(ctx)?.to_std_string_escaped();
                let root_id = get_node_id(this).unwrap_or(0);
                let mut a = arena.borrow_mut();
                if let Some(tid) = a.find_first_tag_in(root_id, "title") {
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
        |this, arena, _| {
            let root_id = get_node_id(this).unwrap_or(0);
            let a = arena.borrow();
            let u = if root_id == a.doc_id {
                a.document_url.as_str()
            } else {
                "about:blank"
            };
            Ok(JsValue::from(js_string!(u)))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "documentURI",
        arena.clone(),
        |this, arena, _| {
            let root_id = get_node_id(this).unwrap_or(0);
            let a = arena.borrow();
            let u = if root_id == a.doc_id {
                a.document_url.as_str()
            } else {
                "about:blank"
            };
            Ok(JsValue::from(js_string!(u)))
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
            let aid = {
                let a = arena.borrow();
                a.active_element.or(a.body_id)
            };
            Ok(wrap_node_opt(arena, aid, ctx))
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "styleSheets",
        arena.clone(),
        |this, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let style_ids = arena.borrow().collect_by_tag(root_id, "style");
            let sheets_arr = JsArray::new(ctx)?;
            for sid in style_ids {
                let sheet_obj = build_css_stylesheet_wrapper(arena.clone(), sid, ctx);
                let _ = sheets_arr.push(sheet_obj, ctx);
            }
            Ok(sheets_arr.into())
        },
        Some(no_setter),
        ctx,
    );
    def_getter_setter(
        proto,
        "sheet",
        arena.clone(),
        |this, arena, ctx| {
            let id = get_node_id(this).unwrap_or(0);
            let is_style = arena
                .borrow()
                .nodes
                .get(id)
                .is_some_and(|n| n.tag_name.eq_ignore_ascii_case("style"));
            if is_style {
                Ok(build_css_stylesheet_wrapper(arena.clone(), id, ctx))
            } else {
                Ok(JsValue::null())
            }
        },
        Some(no_setter),
        ctx,
    );
    bind_parent_node_element_props(proto, arena.clone(), ctx);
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
        "createProcessingInstruction",
        arena.clone(),
        |_, args, arena, ctx| {
            let target = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let data = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let id = arena
                .borrow_mut()
                .create_node(LiveNodeKind::Comment, &target, None, data);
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
        |this, args, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let id_str = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena.borrow().get_element_by_id(root_id, &id_str);
            Ok(wrap_node_opt(arena, found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "querySelector",
        arena.clone(),
        |this, args, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena
                .borrow()
                .query_selector_all(root_id, &sel, true)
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
            let root_id = get_node_id(this).unwrap_or(0);
            let sel = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let found = arena.borrow().query_selector_all(root_id, &sel, false);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByTagName",
        arena.clone(),
        |this, args, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let tag = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let found = arena.borrow().collect_by_tag(root_id, &tag);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByTagNameNS",
        arena.clone(),
        |this, args, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let tag = args
                .get(1)
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let found = arena.borrow().collect_by_tag(root_id, &tag);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "getElementsByClassName",
        arena.clone(),
        |this, args, arena, ctx| {
            let root_id = get_node_id(this).unwrap_or(0);
            let raw = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let parts: Vec<&str> = raw.split_whitespace().collect();
            let found = arena.borrow().collect_by_class(root_id, &parts);
            Ok(wrap_node_list(arena, &found, ctx))
        },
        ctx,
    );
    def_method(
        proto,
        "createEvent",
        arena,
        |_, args, _, ctx| {
            let iface = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let ctor_name = match iface.to_ascii_lowercase().as_str() {
                "event" | "events" | "htmlevents" => "Event",
                "customevent" => "CustomEvent",
                "uievent" | "uievents" => "UIEvent",
                "mouseevent" | "mouseevents" => "MouseEvent",
                "keyboardevent" | "keyevents" => "KeyboardEvent",
                "focusevent" => "FocusEvent",
                "messageevent" => "MessageEvent",
                "" => "Event",
                _ => {
                    return Err(dom_exception_err(
                        "NotSupportedError",
                        "createEvent interface is not supported.",
                        ctx,
                    ));
                }
            };
            if let Ok(ctor_val) = ctx.global_object().get(js_string!(ctor_name), ctx) {
                if let Some(ctor) = ctor_val.as_object().filter(|o| o.is_constructor()) {
                    if let Ok(ev) = ctor.construct(&[JsValue::from(js_string!(""))], None, ctx) {
                        return Ok(ev.into());
                    }
                }
            }
            Ok(create_dom_event_object("", false, false, ctx).into())
        },
        ctx,
    );
}

fn split_raw_css_rules(css_text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = css_text.as_bytes();
    let mut i = 0usize;
    let mut sel_start = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            if let Some(end) = css_text[i + 2..].find("*/") {
                i = i + 2 + end + 2;
                continue;
            }
            break;
        }
        if bytes[i] == b'{' {
            let sel = css_text[sel_start..i].trim().to_owned();
            let body_start = i + 1;
            let mut depth = 1usize;
            i += 1;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'{' {
                    depth += 1;
                } else if bytes[i] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                i += 1;
            }
            let body = css_text[body_start..i.min(bytes.len())].trim().to_owned();
            if !sel.is_empty() {
                out.push((sel, body));
            }
            sel_start = (i + 1).min(bytes.len());
        }
        i += 1;
    }
    out
}

fn sync_stylesheet_to_dom(
    arena: &Rc<RefCell<DomArena>>,
    style_id: usize,
    rules: &[(String, String)],
) {
    let mut text = String::new();
    for (sel, body) in rules {
        text.push_str(sel);
        text.push_str(" { ");
        text.push_str(body);
        text.push_str(" }\n");
    }
    arena.borrow_mut().set_text_content(style_id, &text);
}

fn build_css_rule_wrapper(
    arena: Rc<RefCell<DomArena>>,
    style_id: usize,
    rules_rc: Rc<RefCell<Vec<(String, String)>>>,
    idx: usize,
    ctx: &mut Context,
) -> JsValue {
    let rule_obj = JsObject::with_object_proto(ctx.intrinsics());
    let rules_get = rules_rc.clone();
    let get_sel = unsafe {
        NativeFunction::from_closure(move |_, _, _| {
            let s = rules_get
                .borrow()
                .get(idx)
                .map(|r| r.0.clone())
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        })
    };
    let rules_set = rules_rc.clone();
    let arena_set = arena.clone();
    let set_sel = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let raw = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            if let Some(canon) = crate::css::validate_and_canonicalize_selector(&raw) {
                let mut vec = rules_set.borrow_mut();
                if let Some(entry) = vec.get_mut(idx) {
                    entry.0 = canon;
                    sync_stylesheet_to_dom(&arena_set, style_id, &vec);
                }
            }
            Ok(JsValue::undefined())
        })
    };
    let _ = rule_obj.define_property_or_throw(
        js_string!("selectorText"),
        boa_engine::property::PropertyDescriptor::builder()
            .get(FunctionObjectBuilder::new(ctx.realm(), get_sel).build())
            .set(FunctionObjectBuilder::new(ctx.realm(), set_sel).build())
            .configurable(true)
            .build(),
        ctx,
    );

    let rules_css = rules_rc.clone();
    let get_css = unsafe {
        NativeFunction::from_closure(move |_, _, _| {
            let s = rules_css
                .borrow()
                .get(idx)
                .map(|(sel, body)| format!("{sel} {{ {body} }}"))
                .unwrap_or_default();
            Ok(JsValue::from(js_string!(s)))
        })
    };
    let _ = rule_obj.define_property_or_throw(
        js_string!("cssText"),
        boa_engine::property::PropertyDescriptor::builder()
            .get(FunctionObjectBuilder::new(ctx.realm(), get_css).build())
            .configurable(true)
            .build(),
        ctx,
    );

    let style_obj = JsObject::with_object_proto(ctx.intrinsics());
    let rules_prop = rules_rc;
    let get_prop_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let prop = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let body = rules_prop
                .borrow()
                .get(idx)
                .map(|r| r.1.clone())
                .unwrap_or_default();
            for decl in body.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    if k.trim().eq_ignore_ascii_case(&prop) {
                        return Ok(JsValue::from(js_string!(v.trim())));
                    }
                }
            }
            Ok(JsValue::from(js_string!("")))
        })
    };
    let _ = style_obj.set(
        js_string!("getPropertyValue"),
        FunctionObjectBuilder::new(ctx.realm(), get_prop_fn)
            .length(1)
            .build(),
        false,
        ctx,
    );
    let _ = rule_obj.set(js_string!("style"), style_obj, false, ctx);
    let _ = rule_obj.set(js_string!("type"), 1_i32, false, ctx);
    rule_obj.into()
}

fn build_css_stylesheet_wrapper(
    arena: Rc<RefCell<DomArena>>,
    style_id: usize,
    ctx: &mut Context,
) -> JsValue {
    let raw = arena.borrow().get_text_content(style_id);
    let parsed_rules = split_raw_css_rules(&raw);
    let rules_rc = Rc::new(RefCell::new(parsed_rules));

    let sheet_obj = JsObject::with_object_proto(ctx.intrinsics());
    let _ = sheet_obj.set(
        js_string!("ownerNode"),
        wrap_node(&arena, style_id, ctx),
        false,
        ctx,
    );

    let build_rules_arr = move |arena: &Rc<RefCell<DomArena>>,
                                rules_rc: &Rc<RefCell<Vec<(String, String)>>>,
                                ctx: &mut Context|
          -> JsValue {
        let len = rules_rc.borrow().len();
        let Ok(arr) = JsArray::new(ctx) else {
            return JsValue::undefined();
        };
        for i in 0..len {
            let r = build_css_rule_wrapper(arena.clone(), style_id, rules_rc.clone(), i, ctx);
            let _ = arr.push(r, ctx);
        }
        arr.into()
    };

    let rules_get = rules_rc.clone();
    let arena_get = arena.clone();
    let get_css_rules = unsafe {
        NativeFunction::from_closure(move |_, _, ctx| {
            Ok(build_rules_arr(&arena_get, &rules_get, ctx))
        })
    };
    let rules_desc = boa_engine::property::PropertyDescriptor::builder()
        .get(FunctionObjectBuilder::new(ctx.realm(), get_css_rules).build())
        .configurable(true)
        .build();
    let _ = sheet_obj.define_property_or_throw(js_string!("cssRules"), rules_desc.clone(), ctx);
    let _ = sheet_obj.define_property_or_throw(js_string!("rules"), rules_desc, ctx);

    let rules_ins = rules_rc.clone();
    let arena_ins = arena.clone();
    let insert_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let text = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let idx = args.get(1).map(|v| v.to_u32(ctx)).transpose()?.unwrap_or(0) as usize;
            let new_rules = split_raw_css_rules(&text);
            let mut vec = rules_ins.borrow_mut();
            let ins_at = idx.min(vec.len());
            if let Some((sel, body)) = new_rules.into_iter().next() {
                vec.insert(ins_at, (sel, body));
                sync_stylesheet_to_dom(&arena_ins, style_id, &vec);
            }
            Ok(JsValue::from(ins_at as u32))
        })
    };
    let _ = sheet_obj.set(
        js_string!("insertRule"),
        FunctionObjectBuilder::new(ctx.realm(), insert_fn)
            .length(2)
            .build(),
        false,
        ctx,
    );

    let delete_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let idx = args
                .first()
                .map(|v| v.to_u32(ctx))
                .transpose()?
                .unwrap_or(0) as usize;
            let mut vec = rules_rc.borrow_mut();
            if idx < vec.len() {
                vec.remove(idx);
                sync_stylesheet_to_dom(&arena, style_id, &vec);
            }
            Ok(JsValue::undefined())
        })
    };
    let _ = sheet_obj.set(
        js_string!("deleteRule"),
        FunctionObjectBuilder::new(ctx.realm(), delete_fn)
            .length(1)
            .build(),
        false,
        ctx,
    );

    sheet_obj.into()
}
