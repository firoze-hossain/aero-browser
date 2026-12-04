//! `html5ever` `TreeSink` adapter building Aero's [`ArenaDom`] directly (100% WHATWG HTML5 spec).

use std::borrow::Cow;
use std::cell::{Ref, RefCell};

use html5ever::interface::{ElemName, ElementFlags, NodeOrText, QuirksMode as H5Quirks, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{ns, Attribute, LocalName, Namespace as H5Namespace, QualName};

use crate::dom::{ArenaDom, ElementData, Namespace, NodeId, NodeType, QuirksMode};

#[derive(Debug)]
pub struct ArenaElemName<'a>(Ref<'a, QualName>);

impl<'a> ElemName for ArenaElemName<'a> {
    fn ns(&self) -> &H5Namespace {
        &self.0.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}

pub struct ArenaDomSink {
    dom: RefCell<ArenaDom>,
    qual_names: RefCell<Vec<Option<QualName>>>,
}

impl ArenaDomSink {
    pub fn new() -> Self {
        Self {
            dom: RefCell::new(ArenaDom::new()),
            qual_names: RefCell::new(vec![None]), // NodeId(0) = Document
        }
    }

    fn map_ns(ns: &H5Namespace) -> Namespace {
        if *ns == ns!(svg) {
            Namespace::Svg
        } else if *ns == ns!(mathml) {
            Namespace::MathMl
        } else {
            Namespace::Html
        }
    }

    fn alloc_node(
        &self,
        node_type: NodeType,
        namespace: Namespace,
        qname: Option<QualName>,
    ) -> NodeId {
        let id = self.dom.borrow_mut().alloc(node_type, namespace);
        let mut qn = self.qual_names.borrow_mut();
        while qn.len() <= id.0 as usize {
            qn.push(None);
        }
        qn[id.0 as usize] = qname;
        id
    }

    fn detach(&self, child: NodeId) {
        let mut dom = self.dom.borrow_mut();
        if let Some(old_parent) = dom.nodes[child.0 as usize].parent.take() {
            dom.nodes[old_parent.0 as usize]
                .children
                .retain(|&c| c != child);
        }
    }

    fn append_node_id(&self, parent: NodeId, child: NodeId) {
        self.detach(child);
        let mut dom = self.dom.borrow_mut();
        dom.nodes[child.0 as usize].parent = Some(parent);
        dom.nodes[parent.0 as usize].children.push(child);
    }

    fn map_attrs(attrs: Vec<Attribute>) -> Vec<(String, String)> {
        attrs
            .into_iter()
            .map(|a| {
                let name = if a.name.ns == ns!(xlink) {
                    format!("xlink {}", a.name.local)
                } else if a.name.ns == ns!(xml) {
                    format!("xml {}", a.name.local)
                } else if a.name.ns == ns!(xmlns) {
                    if &*a.name.local == "xmlns" {
                        "xmlns".to_owned()
                    } else {
                        format!("xmlns {}", a.name.local)
                    }
                } else {
                    a.name.local.to_string()
                };
                (name, a.value.to_string())
            })
            .collect()
    }
}

impl TreeSink for ArenaDomSink {
    type Handle = NodeId;
    type Output = ArenaDom;
    type ElemName<'a>
        = ArenaElemName<'a>
    where
        Self: 'a;

    fn finish(self) -> Self::Output {
        self.dom.into_inner()
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> Self::Handle {
        NodeId(0)
    }

    fn elem_name<'a>(&'a self, target: &'a Self::Handle) -> Self::ElemName<'a> {
        let idx = target.0 as usize;
        let r = Ref::map(self.qual_names.borrow(), |vec| {
            vec[idx]
                .as_ref()
                .expect("elem_name called on non-element node")
        });
        ArenaElemName(r)
    }

    fn create_element(
        &self,
        name: QualName,
        attrs: Vec<Attribute>,
        _flags: ElementFlags,
    ) -> Self::Handle {
        let aero_ns = Self::map_ns(&name.ns);
        let tag = name.local.to_string();
        let attr_vec = Self::map_attrs(attrs);
        self.alloc_node(
            NodeType::Element(ElementData::new(tag, attr_vec)),
            aero_ns,
            Some(name),
        )
    }

    fn create_comment(&self, text: StrTendril) -> Self::Handle {
        self.alloc_node(NodeType::Comment(text.to_string()), Namespace::Html, None)
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> Self::Handle {
        let c = format!("?{target} {data}?");
        self.alloc_node(NodeType::Comment(c), Namespace::Html, None)
    }

    fn append(&self, parent: &Self::Handle, child: NodeOrText<Self::Handle>) {
        match child {
            NodeOrText::AppendNode(cid) => self.append_node_id(*parent, cid),
            NodeOrText::AppendText(txt) => {
                let mut dom = self.dom.borrow_mut();
                if let Some(&last_id) = dom.nodes[parent.0 as usize].children.last() {
                    if let NodeType::Text(ref mut existing) =
                        dom.nodes[last_id.0 as usize].node_type
                    {
                        existing.push_str(&txt);
                        return;
                    }
                }
                drop(dom);
                let tid = self.alloc_node(NodeType::Text(txt.to_string()), Namespace::Html, None);
                self.append_node_id(*parent, tid);
            }
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Self::Handle,
        prev_element: &Self::Handle,
        child: NodeOrText<Self::Handle>,
    ) {
        let has_parent = self.dom.borrow().nodes[element.0 as usize].parent.is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        public_id: StrTendril,
        system_id: StrTendril,
    ) {
        let mut dom = self.dom.borrow_mut();
        let pub_opt = if public_id.is_empty() && system_id.is_empty() {
            None
        } else {
            Some(public_id.to_string())
        };
        let sys_opt = if public_id.is_empty() && system_id.is_empty() {
            None
        } else {
            Some(system_id.to_string())
        };
        dom.doctype_pos = dom.nodes[0].children.len();
        dom.doctype = Some((name.to_string(), pub_opt, sys_opt));
    }

    fn get_template_contents(&self, target: &Self::Handle) -> Self::Handle {
        *target
    }

    fn same_node(&self, x: &Self::Handle, y: &Self::Handle) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, mode: H5Quirks) {
        self.dom.borrow_mut().quirks_mode = match mode {
            H5Quirks::Quirks => QuirksMode::Quirks,
            H5Quirks::LimitedQuirks => QuirksMode::LimitedQuirks,
            H5Quirks::NoQuirks => QuirksMode::NoQuirks,
        };
    }

    fn append_before_sibling(&self, sibling: &Self::Handle, new_node: NodeOrText<Self::Handle>) {
        let parent = {
            let dom = self.dom.borrow();
            let Some(p) = dom.nodes[sibling.0 as usize].parent else {
                return;
            };
            p
        };
        let pos_in_parent = {
            let dom = self.dom.borrow();
            dom.nodes[parent.0 as usize]
                .children
                .iter()
                .position(|c| c == sibling)
                .unwrap_or(0)
        };
        match new_node {
            NodeOrText::AppendNode(nid) => {
                self.detach(nid);
                let mut dom = self.dom.borrow_mut();
                let pos = dom.nodes[parent.0 as usize]
                    .children
                    .iter()
                    .position(|c| c == sibling)
                    .unwrap_or(pos_in_parent);
                dom.nodes[nid.0 as usize].parent = Some(parent);
                dom.nodes[parent.0 as usize].children.insert(pos, nid);
            }
            NodeOrText::AppendText(txt) => {
                let mut dom = self.dom.borrow_mut();
                if pos_in_parent > 0 {
                    let prev_id = dom.nodes[parent.0 as usize].children[pos_in_parent - 1];
                    if let NodeType::Text(ref mut existing) =
                        dom.nodes[prev_id.0 as usize].node_type
                    {
                        existing.push_str(&txt);
                        return;
                    }
                }
                drop(dom);
                let tid = self.alloc_node(NodeType::Text(txt.to_string()), Namespace::Html, None);
                let mut dom = self.dom.borrow_mut();
                let pos = dom.nodes[parent.0 as usize]
                    .children
                    .iter()
                    .position(|c| c == sibling)
                    .unwrap_or(pos_in_parent);
                dom.nodes[tid.0 as usize].parent = Some(parent);
                dom.nodes[parent.0 as usize].children.insert(pos, tid);
            }
        }
    }

    fn add_attrs_if_missing(&self, target: &Self::Handle, attrs: Vec<Attribute>) {
        let mut dom = self.dom.borrow_mut();
        if let Some(elem) = dom.nodes[target.0 as usize].element_data_mut() {
            for (k, v) in Self::map_attrs(attrs) {
                if !elem.attributes.iter().any(|(ek, _)| ek == &k) {
                    elem.attributes.push((k, v));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &Self::Handle) {
        self.detach(*target);
    }

    fn reparent_children(&self, node: &Self::Handle, new_parent: &Self::Handle) {
        let children = {
            let mut dom = self.dom.borrow_mut();
            core::mem::take(&mut dom.nodes[node.0 as usize].children)
        };
        let mut dom = self.dom.borrow_mut();
        for cid in children {
            dom.nodes[cid.0 as usize].parent = Some(*new_parent);
            dom.nodes[new_parent.0 as usize].children.push(cid);
        }
    }
}

pub fn parse_document_html5ever_opts(html: &str, scripting_enabled: bool) -> ArenaDom {
    let mut opts = html5ever::ParseOpts::default();
    opts.tree_builder.scripting_enabled = scripting_enabled;
    html5ever::parse_document(ArenaDomSink::new(), opts).one(html)
}

pub fn parse_fragment_html5ever_opts(
    html: &str,
    context_tag: Option<&str>,
    context_ns: Namespace,
    scripting_enabled: bool,
) -> ArenaDom {
    let mut opts = html5ever::ParseOpts::default();
    opts.tree_builder.scripting_enabled = scripting_enabled;
    let ctx_name = match context_tag {
        Some(tag) => {
            let ns = match context_ns {
                Namespace::Svg => ns!(svg),
                Namespace::MathMl => ns!(mathml),
                Namespace::Html => ns!(html),
            };
            QualName::new(None, ns, LocalName::from(tag))
        }
        None => QualName::new(None, ns!(html), LocalName::from("body")),
    };
    let mut dom =
        html5ever::parse_fragment(ArenaDomSink::new(), opts, ctx_name, Vec::new(), false).one(html);
    // html5ever's parse_fragment puts parsed fragment nodes directly under an auto-created <html> root;
    // unwrap <html> so children sit directly under doc_id (matching html5lib-tests fragment output).
    if dom.nodes[0].children.len() == 1 {
        let html_id = dom.nodes[0].children[0];
        if dom.nodes[html_id.0 as usize].tag_name() == Some("html") {
            let inner = core::mem::take(&mut dom.nodes[html_id.0 as usize].children);
            for &cid in &inner {
                dom.nodes[cid.0 as usize].parent = Some(NodeId(0));
            }
            dom.nodes[0].children = inner;
        }
    }
    dom
}
