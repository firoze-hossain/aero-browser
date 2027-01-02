//! Phase 1: Live `aero_engine::dom::ArenaDom` + Layout Sync Bridge for `AeroJS`.

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::css::StyleSheet;
use aero_engine::dom::{ArenaDom, Namespace, NodeId, NodeType};
use aero_engine::html::HtmlParser;
use aero_engine::layout::build_layout_tree;
use aero_engine::style::build_style_tree;
use aero_js_api::{Runtime, Value};

fn clone_subtree_into(src: &ArenaDom, src_id: NodeId, dst: &mut ArenaDom) -> NodeId {
    let Some(node) = src.get(src_id) else {
        return dst.new_text("");
    };
    let new_id = dst.alloc(node.node_type.clone(), node.namespace);
    let children = node.children.clone();
    for cid in children {
        let new_c = clone_subtree_into(src, cid, dst);
        dst.append_child(new_id, new_c);
    }
    new_id
}

fn move_or_append(dom: &mut ArenaDom, pid: NodeId, cid: NodeId, ref_id: Option<NodeId>) {
    if pid == cid {
        return;
    }
    let mut anc = dom.get(pid).and_then(|n| n.parent);
    while let Some(a) = anc {
        if a == cid {
            return;
        }
        anc = dom.get(a).and_then(|n| n.parent);
    }
    let is_frag = cid != dom.doc_id
        && dom
            .get(cid)
            .is_some_and(|n| matches!(n.node_type, NodeType::Document));
    if is_frag {
        let kids = dom.get(cid).map(|n| n.children.clone()).unwrap_or_default();
        for k in kids {
            move_or_append(dom, pid, k, ref_id);
        }
        return;
    }
    if let Some(old_parent) = dom.get(cid).and_then(|n| n.parent)
        && let Some(op) = dom.get_mut(old_parent)
    {
        op.children.retain(|&c| c != cid);
    }
    if let Some(cn) = dom.get_mut(cid) {
        cn.parent = Some(pid);
    }
    if let Some(pn) = dom.get_mut(pid) {
        if let Some(rid) = ref_id
            && let Some(pos) = pn.children.iter().position(|&c| c == rid)
        {
            pn.children.insert(pos, cid);
        } else {
            pn.children.push(cid);
        }
    }
}

pub struct LiveArenaState {
    pub dom: ArenaDom,
    pub body_id: NodeId,
    pub dirty: bool,
    pub mutations: usize,
    pub style_mutations: usize,
    pub layout_mutations: usize,
    pub pending_dynamic_scripts: Vec<(String, Option<String>, String)>,
    pub stylesheet_cache: Option<(usize, usize, usize, StyleSheet, std::collections::HashSet<String>)>,
    pub layout_cache: Option<(
        usize,
        usize,
        usize,
        usize,
        std::collections::BTreeMap<NodeId, aero_engine::ComputedLayoutRect>,
    )>,
    pub styles_cache: Option<(
        usize,
        usize,
        usize,
        std::collections::BTreeMap<NodeId, std::collections::BTreeMap<String, String>>,
    )>,
}

fn is_connected_node(dom: &ArenaDom, nid: NodeId) -> bool {
    let mut cur = Some(nid);
    while let Some(id) = cur {
        if id == dom.doc_id {
            return true;
        }
        cur = dom.get(id).and_then(|n| n.parent);
    }
    false
}

fn attr_affects_layout(
    k: &str,
    cache: &Option<(usize, usize, usize, StyleSheet, std::collections::HashSet<String>)>,
) -> bool {
    let kl = k.to_ascii_lowercase();
    if matches!(
        kl.as_str(),
        "style"
            | "class"
            | "id"
            | "hidden"
            | "dir"
            | "slot"
            | "open"
            | "disabled"
            | "checked"
            | "selected"
            | "multiple"
            | "rows"
            | "cols"
            | "size"
            | "width"
            | "height"
            | "colspan"
            | "rowspan"
            | "align"
            | "valign"
            | "border"
            | "cellpadding"
            | "cellspacing"
            | "type"
            | "value"
            | "placeholder"
            | "is"
            | "part"
    ) {
        return true;
    }
    cache
        .as_ref()
        .is_none_or(|(_, _, _, _, attrs)| attrs.contains(&kl))
}

fn is_style_node(dom: &ArenaDom, id: NodeId) -> bool {
    let mut cur = Some(id);
    for _ in 0..3 {
        let Some(nid) = cur else { break };
        if let Some(n) = dom.get(nid) {
            if let Some(el) = n.element_data() {
                if el.tag_name.eq_ignore_ascii_case("style")
                    || el.tag_name.eq_ignore_ascii_case("link")
                {
                    return true;
                }
            }
            cur = n.parent;
        } else {
            break;
        }
    }
    false
}

impl LiveArenaState {
    pub fn from_html(html: &str) -> Self {
        let dom = if html.is_empty() {
            HtmlParser::parse("<!doctype html><html><head></head><body></body></html>")
        } else {
            HtmlParser::parse(html)
        };
        let body_id = dom
            .get_elements_by_tag_name("body")
            .first()
            .copied()
            .unwrap_or(dom.doc_id);
        Self {
            dom,
            body_id,
            dirty: true,
            mutations: 0,
            style_mutations: 0,
            layout_mutations: 0,
            pending_dynamic_scripts: Vec::new(),
            stylesheet_cache: None,
            layout_cache: None,
            styles_cache: None,
        }
    }

    pub fn build_layout_box_count(&self) -> usize {
        let sheet = StyleSheet::new();
        let styled = build_style_tree(&self.dom, &sheet, None);
        let layout = build_layout_tree(&styled);
        1 + layout.children.len()
    }
}

pub fn install_live_arena(rt: &mut Runtime, state: Rc<RefCell<LiveArenaState>>) {
    let s1 = state.clone();
    rt.register_host_fn("__aeroLiveCreateElement", move |args| {
        let tag = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string().to_ascii_lowercase())
            .unwrap_or_else(|| "div".to_string());
        let mut st = s1.borrow_mut();
        let id = st.dom.new_element(&tag, vec![]);
        st.dirty = true;
        st.mutations += 1;
        Ok(Value::from_i32(id.0 as i32))
    });

    let s2 = state.clone();
    rt.register_host_fn("__aeroLiveAppendChild", move |args| {
        let pid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let cid = NodeId(args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let mut st = s2.borrow_mut();
        move_or_append(&mut st.dom, pid, cid, None);
        st.dirty = true;
        st.mutations += 1;
        Ok(Value::from_i32(cid.0 as i32))
    });

    let s3 = state.clone();
    rt.register_host_fn("__aeroLiveSetAttr", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let k = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let v = args
            .get(2)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let mut st = s3.borrow_mut();
        let connected = is_connected_node(&st.dom, nid);
        let style_node = connected && is_style_node(&st.dom, nid);
        let changed = if let Some(el) = st.dom.get_mut(nid).and_then(|n| n.element_data_mut()) {
            if el.get_attr(&k) == Some(v.as_str()) {
                false
            } else {
                el.set_attr(&k, &v);
                true
            }
        } else {
            false
        };
        if changed && connected {
            if style_node {
                st.style_mutations += 1;
            }
            if style_node || attr_affects_layout(&k, &st.stylesheet_cache) {
                st.mutations += 1;
                st.dirty = true;
                st.layout_mutations += 1;
            }
        }
        Ok(Value::UNDEFINED)
    });

    let s4 = state.clone();
    rt.register_host_fn("__aeroLiveGetById", move |args| {
        let id_str = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        match s4.borrow().dom.get_element_by_id(&id_str) {
            Some(nid) => Ok(Value::from_i32(nid.0 as i32)),
            None => Ok(Value::NULL),
        }
    });

    let s5 = state.clone();
    rt.register_host_fn("__aeroLiveSetText", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let text = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let mut st = s5.borrow_mut();
        st.dom.set_text_content(nid, &text);
        st.dirty = true;
        st.mutations += 1;
        Ok(Value::UNDEFINED)
    });

    let s6 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetTitle", move |_args| {
        Ok(s6.borrow().dom.title().unwrap_or_default())
    });

    let s7 = state.clone();
    rt.register_host_fn("__aeroLiveSetTitle", move |args| {
        let title = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let mut st = s7.borrow_mut();
        if let Some(&tid) = st.dom.get_elements_by_tag_name("title").first() {
            st.dom.set_text_content(tid, &title);
        } else {
            let tid = st.dom.new_element("title", vec![]);
            let head = st
                .dom
                .get_elements_by_tag_name("head")
                .first()
                .copied()
                .unwrap_or(st.dom.doc_id);
            st.dom.append_child(head, tid);
            st.dom.set_text_content(tid, &title);
        }
        st.dirty = true;
        st.mutations += 1;
        Ok(Value::UNDEFINED)
    });

    let s8 = state.clone();
    rt.register_host_fn("__aeroLiveCreateTextNode", move |args| {
        let txt = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let mut st = s8.borrow_mut();
        let id = st.dom.new_text(&txt);
        st.dirty = true;
        Ok(Value::from_i32(id.0 as i32))
    });

    let s9 = state.clone();
    rt.register_host_fn("__aeroLiveCreateComment", move |args| {
        let txt = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let mut st = s9.borrow_mut();
        let id = st.dom.new_comment(&txt);
        st.dirty = true;
        Ok(Value::from_i32(id.0 as i32))
    });

    let s10 = state.clone();
    rt.register_host_fn("__aeroLiveCreateFragment", move |_args| {
        let mut st = s10.borrow_mut();
        let id = st.dom.alloc(NodeType::Document, Namespace::Html);
        Ok(Value::from_i32(id.0 as i32))
    });

    let s11 = state.clone();
    rt.register_host_fn("__aeroLiveInsertBefore", move |args| {
        let pid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let cid = NodeId(args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let rid = args
            .get(2)
            .and_then(|v| v.as_i32())
            .filter(|&x| x >= 0)
            .map(|x| NodeId(x as u32));
        let mut st = s11.borrow_mut();
        move_or_append(&mut st.dom, pid, cid, rid);
        st.dirty = true;
        st.mutations += 1;
        Ok(Value::from_i32(cid.0 as i32))
    });

    let s12 = state.clone();
    rt.register_host_fn("__aeroLiveRemoveChild", move |args| {
        let pid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let cid = NodeId(args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let mut st = s12.borrow_mut();
        if let Some(pn) = st.dom.get_mut(pid) {
            pn.children.retain(|&c| c != cid);
        }
        if let Some(cn) = st.dom.get_mut(cid) {
            cn.parent = None;
        }
        st.dirty = true;
        st.mutations += 1;
        Ok(Value::from_i32(cid.0 as i32))
    });

    let s13 = state.clone();
    rt.register_host_fn("__aeroLiveCloneNode", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let deep = args.get(1).is_some_and(|v| v.to_boolean());
        let mut st = s13.borrow_mut();
        let Some(node) = st.dom.get(nid).cloned() else {
            return Ok(Value::NULL);
        };
        let new_id = st.dom.alloc(node.node_type.clone(), node.namespace);
        if deep {
            let snapshot = st.dom.clone();
            for cid in node.children {
                let nc = clone_subtree_into(&snapshot, cid, &mut st.dom);
                st.dom.append_child(new_id, nc);
            }
        }
        Ok(Value::from_i32(new_id.0 as i32))
    });

    let s_fc = state.clone();
    rt.register_host_fn("__aeroLiveGetFirstChild", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s_fc.borrow();
        let id = st.dom.get(nid).and_then(|n| n.children.first().copied());
        Ok(Value::from_i32(id.map(|c| c.0 as i32).unwrap_or(-1)))
    });

    let s_lc = state.clone();
    rt.register_host_fn("__aeroLiveGetLastChild", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s_lc.borrow();
        let id = st.dom.get(nid).and_then(|n| n.children.last().copied());
        Ok(Value::from_i32(id.map(|c| c.0 as i32).unwrap_or(-1)))
    });

    let s_ns = state.clone();
    rt.register_host_fn("__aeroLiveGetNextSibling", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s_ns.borrow();
        let next = st
            .dom
            .get(nid)
            .and_then(|n| n.parent)
            .and_then(|pid| st.dom.get(pid))
            .and_then(|p| {
                p.children
                    .iter()
                    .position(|&c| c == nid)
                    .and_then(|idx| p.children.get(idx + 1).copied())
            });
        Ok(Value::from_i32(next.map(|c| c.0 as i32).unwrap_or(-1)))
    });

    let s_ps = state.clone();
    rt.register_host_fn("__aeroLiveGetPrevSibling", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s_ps.borrow();
        let prev = st
            .dom
            .get(nid)
            .and_then(|n| n.parent)
            .and_then(|pid| st.dom.get(pid))
            .and_then(|p| {
                p.children
                    .iter()
                    .position(|&c| c == nid)
                    .and_then(|idx| idx.checked_sub(1).and_then(|pi| p.children.get(pi).copied()))
            });
        Ok(Value::from_i32(prev.map(|c| c.0 as i32).unwrap_or(-1)))
    });

    let s14 = state.clone();
    rt.register_host_str_fn("__aeroLiveNodeInfo", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s14.borrow();
        let Some(node) = st.dom.get(nid) else {
            return Ok(String::new());
        };
        let doc_id = st.dom.doc_id;
        let info = match &node.node_type {
            NodeType::Document if nid == doc_id => "9|#document".to_string(),
            NodeType::Document => "11|#document-fragment".to_string(),
            NodeType::Element(e) => format!("1|{}", e.tag_name.to_ascii_uppercase()),
            NodeType::Text(_) => "3|#text".to_string(),
            NodeType::Comment(_) => "8|#comment".to_string(),
        };
        Ok(info)
    });

    let s15 = state.clone();
    rt.register_host_fn("__aeroLiveGetParent", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s15.borrow();
        match st.dom.get(nid).and_then(|n| n.parent) {
            Some(pid) => Ok(Value::from_i32(pid.0 as i32)),
            None => Ok(Value::NULL),
        }
    });

    let s15c = state.clone();
    rt.register_host_fn("__aeroLiveIsConnected", move |args| {
        let mut cur = match args.first().and_then(|v| v.as_i32()) {
            Some(i) if i >= 0 => NodeId(i as u32),
            _ => return Ok(Value::from_bool(false)),
        };
        let st = s15c.borrow();
        let doc_id = st.dom.doc_id;
        for _ in 0..512 {
            if cur == doc_id {
                return Ok(Value::from_bool(true));
            }
            let Some(p) = st.dom.get(cur).and_then(|n| n.parent) else {
                return Ok(Value::from_bool(false));
            };
            cur = p;
        }
        Ok(Value::from_bool(false))
    });

    let s16 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetChildren", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s16.borrow();
        let out = st
            .dom
            .get(nid)
            .map(|n| {
                n.children
                    .iter()
                    .filter(|&&c| {
                        !st.dom
                            .get(c)
                            .and_then(|cn| cn.element_data())
                            .is_some_and(|e| e.tag_name.eq_ignore_ascii_case("aero-shadow-root"))
                    })
                    .map(|c| c.0.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        Ok(out)
    });

    let s17 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetText", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        Ok(s17.borrow().dom.text_content(nid))
    });

    let s18 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetAttr", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let k = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let st = s18.borrow();
        if let Some(val) = st
            .dom
            .get(nid)
            .and_then(|n| n.element_data())
            .and_then(|e| e.get_attr(&k))
        {
            Ok(val.to_string())
        } else {
            Ok("\x00NULL".to_string())
        }
    });

    let s19 = state.clone();
    rt.register_host_fn("__aeroLiveRemoveAttr", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let k = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let mut st = s19.borrow_mut();
        let connected = is_connected_node(&st.dom, nid);
        let style_node = connected && is_style_node(&st.dom, nid);
        let changed = if let Some(el) = st.dom.get_mut(nid).and_then(|n| n.element_data_mut()) {
            if el.get_attr(&k).is_some() {
                el.remove_attr(&k);
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed && connected {
            if style_node {
                st.style_mutations += 1;
            }
            if style_node || attr_affects_layout(&k, &st.stylesheet_cache) {
                st.mutations += 1;
                st.dirty = true;
                st.layout_mutations += 1;
            }
        }
        Ok(Value::UNDEFINED)
    });

    let s20 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetInnerHtml", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        Ok(s20.borrow().dom.inner_html(nid))
    });

    let s21 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetOuterHtml", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        Ok(s21.borrow().dom.outer_html(nid))
    });

    let s22 = state.clone();
    rt.register_host_fn("__aeroLiveSetInnerHtml", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let html = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let parsed = HtmlParser::parse(&format!("<!doctype html><html><body>{html}</body></html>"));
        let body_kids = parsed
            .get_elements_by_tag_name("body")
            .first()
            .and_then(|&bid| parsed.get(bid))
            .map(|b| b.children.clone())
            .unwrap_or_default();
        let mut st = s22.borrow_mut();
        let preserved_shadows: Vec<NodeId> = st
            .dom
            .get(nid)
            .map(|pn| {
                pn.children
                    .iter()
                    .copied()
                    .filter(|&c| {
                        st.dom
                            .get(c)
                            .and_then(|cn| cn.element_data())
                            .is_some_and(|e| e.tag_name.eq_ignore_ascii_case("aero-shadow-root"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(pn) = st.dom.get_mut(nid) {
            pn.children = preserved_shadows;
        }
        for cid in body_kids {
            let imported = clone_subtree_into(&parsed, cid, &mut st.dom);
            st.dom.append_child(nid, imported);
        }
        st.dirty = true;
        st.mutations += 1;
        if html.to_ascii_lowercase().contains("<style") {
            st.style_mutations += 1;
        }
        st.layout_mutations += 1;
        Ok(Value::UNDEFINED)
    });

    let s23 = state.clone();
    rt.register_host_fn("__aeroLiveQuerySelector", move |args| {
        let sel = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        match s23.borrow().dom.query_selector(&sel) {
            Some(nid) => Ok(Value::from_i32(nid.0 as i32)),
            None => Ok(Value::NULL),
        }
    });

    let s23c = state.clone();
    rt.register_host_fn("__aeroLiveContains", move |args| {
        let Some(p) = args.first().and_then(|v| v.as_i32()).filter(|&i| i >= 0) else {
            return Ok(Value::from_bool(false));
        };
        let Some(c) = args.get(1).and_then(|v| v.as_i32()).filter(|&i| i >= 0) else {
            return Ok(Value::from_bool(false));
        };
        let target = NodeId(p as u32);
        let mut cur = Some(NodeId(c as u32));
        let st = s23c.borrow();
        let mut guard = 0usize;
        while let Some(nid) = cur {
            if nid == target {
                return Ok(Value::from_bool(true));
            }
            guard += 1;
            if guard > 4096 {
                break;
            }
            cur = st.dom.get(nid).and_then(|n| n.parent);
        }
        Ok(Value::from_bool(false))
    });

    let s24 = state.clone();
    rt.register_host_str_fn("__aeroLiveQuerySelectorAll", move |args| {
        let sel = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let start_nid = args
            .get(1)
            .and_then(|v| v.as_i32())
            .map(|i| NodeId(i.max(0) as u32));
        let st = s24.borrow();
        let list = match start_nid {
            Some(nid) => st.dom.query_selector_all_from(nid, &sel),
            None => st.dom.query_selector_all(&sel),
        };
        let ids = list
            .into_iter()
            .map(|n| n.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        Ok(ids)
    });

    let s25 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetByTag", move |args| {
        let start = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let tag = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let ids = s25
            .borrow()
            .dom
            .get_elements_by_tag_name_from(start, &tag)
            .into_iter()
            .map(|n| n.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        Ok(ids)
    });

    let s25m = state.clone();
    rt.register_host_fn("__aeroLiveMatches", move |args| {
        let nid = match args.first().and_then(|v| v.as_i32()) {
            Some(i) if i >= 0 => NodeId(i as u32),
            _ => return Ok(Value::from_bool(false)),
        };
        let sel = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let matched = s25m.borrow().dom.matches_selector(nid, &sel);
        Ok(Value::from_bool(matched))
    });

    let s27 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetAttrs", move |args| {
        let nid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let st = s27.borrow();
        let Some(el) = st.dom.get(nid).and_then(|n| n.element_data()) else {
            return Ok("[]".to_string());
        };
        let mut out = String::from("[");
        for (idx, (k, v)) in el.attributes.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let ek = k.replace('\\', "\\\\").replace('"', "\\\"");
            let ev = v.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!("{{\"name\":\"{ek}\",\"value\":\"{ev}\"}}"));
        }
        out.push(']');
        Ok(out)
    });

    let s28 = state.clone();
    rt.register_host_fn("__aeroLiveQueueScript", move |args| {
        let stype = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string().to_ascii_lowercase())
            .unwrap_or_else(|| "text/javascript".to_string());
        let src = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .filter(|s| !s.is_empty());
        let code = args
            .get(2)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        s28.borrow_mut()
            .pending_dynamic_scripts
            .push((stype, src, code));
        Ok(Value::UNDEFINED)
    });

    let s29 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetLayoutRect", move |args| {
        let Some(nid) = args.first().and_then(|v| v.as_i32()).filter(|&n| n >= 0) else {
            return Ok(String::new());
        };
        let vp_w = args
            .get(1)
            .and_then(|v| v.as_i32())
            .filter(|&w| w > 0)
            .map(|w| w as usize)
            .unwrap_or(1280);
        let vp_h = args
            .get(2)
            .and_then(|v| v.as_i32())
            .filter(|&h| h > 0)
            .map(|h| h as usize)
            .unwrap_or(720);
        let mut st = s29.borrow_mut();
        let key_id = NodeId(nid as u32);
        // Connected check: disconnected nodes have 0x0 rect and must not invalidate layout cache.
        if !is_connected_node(&st.dom, key_id) {
            return Ok(String::new());
        }
        let rev = st.layout_mutations.wrapping_add(st.style_mutations);
        let need_recompute = match &st.layout_cache {
            Some((m, sm, cw, ch, rects)) => {
                *sm != rev
                    || *cw != vp_w
                    || *ch != vp_h
                    || (!rects.contains_key(&key_id) && *m != st.mutations)
            }
            None => true,
        };
        if need_recompute {
            let need_sheet = match &st.stylesheet_cache {
                Some((sm, cw, ch, _, _)) => *sm != st.style_mutations || *cw != vp_w || *ch != vp_h,
                None => true,
            };
            if need_sheet {
                let mut sheet = aero_engine::css::default_user_agent_stylesheet();
                aero_engine::extract_embedded_styles_with_viewport(
                    &st.dom,
                    &mut sheet,
                    vp_w as f32,
                    vp_h as f32,
                );
                let attrs = aero_engine::style::stylesheet_attr_names(&sheet);
                st.stylesheet_cache = Some((st.style_mutations, vp_w, vp_h, sheet, attrs));
            }
            if let Some((_, _, _, ref sheet, _)) = st.stylesheet_cache {
                let (rects, styles_map) =
                    aero_engine::compute_dom_layout_and_styles_with_sheet(&st.dom, vp_w, vp_h, sheet);
                st.layout_cache = Some((st.mutations, rev, vp_w, vp_h, rects));
                st.styles_cache = Some((rev, vp_w, vp_h, styles_map));
            }
        }
        if let Some((_, _, _, _, ref rects)) = st.layout_cache {
            if let Some(r) = rects.get(&key_id) {
                return Ok(format!(
                    "{},{},{},{},{},{},{},{}",
                    r.border.0,
                    r.border.1,
                    r.border.2,
                    r.border.3,
                    r.padding_wh.0,
                    r.padding_wh.1,
                    r.scroll_wh.0,
                    r.scroll_wh.1
                ));
            }
        }
        Ok(String::new())
    });

    let s30 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetComputedStyle", move |args| {
        let Some(nid) = args.first().and_then(|v| v.as_i32()).filter(|&n| n >= 0) else {
            return Ok(String::new());
        };
        let vp_w = args
            .get(1)
            .and_then(|v| v.as_i32())
            .filter(|&w| w > 0)
            .map(|w| w as usize)
            .unwrap_or(1280);
        let vp_h = args
            .get(2)
            .and_then(|v| v.as_i32())
            .filter(|&h| h > 0)
            .map(|h| h as usize)
            .unwrap_or(720);
        let mut st = s30.borrow_mut();
        let key_id = NodeId(nid as u32);
        let rev = st.layout_mutations.wrapping_add(st.style_mutations);
        let need_styles = match &st.styles_cache {
            Some((lm, cw, ch, _)) => *lm != rev || *cw != vp_w || *ch != vp_h,
            None => true,
        };
        if need_styles {
            let need_sheet = match &st.stylesheet_cache {
                Some((sm, cw, ch, _, _)) => *sm != st.style_mutations || *cw != vp_w || *ch != vp_h,
                None => true,
            };
            if need_sheet {
                let mut sheet = aero_engine::css::default_user_agent_stylesheet();
                aero_engine::extract_embedded_styles_with_viewport(
                    &st.dom,
                    &mut sheet,
                    vp_w as f32,
                    vp_h as f32,
                );
                let attrs = aero_engine::style::stylesheet_attr_names(&sheet);
                st.stylesheet_cache = Some((st.style_mutations, vp_w, vp_h, sheet, attrs));
            }
            let Some((_, _, _, ref sheet, _)) = st.stylesheet_cache else {
                return Ok(String::new());
            };
            let (rects, styles_map) =
                aero_engine::compute_dom_layout_and_styles_with_sheet(&st.dom, vp_w, vp_h, sheet);
            st.layout_cache = Some((st.mutations, rev, vp_w, vp_h, rects));
            st.styles_cache = Some((rev, vp_w, vp_h, styles_map));
        }
        let Some((_, _, _, ref styles_map)) = st.styles_cache else {
            return Ok(String::new());
        };
        let Some(props) = styles_map.get(&key_id) else {
            return Ok(String::new());
        };
        let mut out = String::from("{");
        let mut first = true;
        for (k, v) in props {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!("{:?}:{:?}", k, v));
        }
        out.push('}');
        Ok(out)
    });

    let s31 = state.clone();
    rt.register_host_fn("__aeroLiveLayoutRev", move |_args| {
        let st = s31.borrow();
        let rev = st
            .mutations
            .wrapping_add(st.layout_mutations)
            .wrapping_add(st.style_mutations);
        Ok(Value::from_i32((rev & 0x7fff_ffff) as i32))
    });

    let s26 = state.clone();
    rt.register_host_str_fn("__aeroLiveGetRootIds", move |_args| {
        let st = s26.borrow();
        let doc = st.dom.doc_id.0;
        let html = st
            .dom
            .get_elements_by_tag_name("html")
            .first()
            .map_or(doc, |n| n.0);
        let head = st
            .dom
            .get_elements_by_tag_name("head")
            .first()
            .map_or(doc, |n| n.0);
        let body = st.body_id.0;
        Ok(format!("{doc},{html},{head},{body}"))
    });

    let s27 = state.clone();
    rt.register_host_fn("__aeroLiveSetFocused", move |args| {
        let nid = args
            .first()
            .and_then(|v| v.as_i32())
            .filter(|&i| i >= 0)
            .map(|i| NodeId(i as u32));
        let vis = args.get(1).is_some_and(|v| v.as_bool().unwrap_or(false));
        let mut st = s27.borrow_mut();
        if st.dom.focused_node != nid || st.dom.focus_visible != vis {
            st.dom.focused_node = nid;
            st.dom.focus_visible = vis;
            st.dirty = true;
        }
        Ok(Value::UNDEFINED)
    });

    let s28 = state.clone();
    rt.register_host_fn("__aeroLiveSetHovered", move |args| {
        let nid = args
            .first()
            .and_then(|v| v.as_i32())
            .filter(|&i| i >= 0)
            .map(|i| NodeId(i as u32));
        let mut st = s28.borrow_mut();
        if st.dom.hovered_node != nid {
            st.dom.hovered_node = nid;
            st.dirty = true;
        }
        Ok(Value::UNDEFINED)
    });

    let s29 = state;
    rt.register_host_fn("__aeroLiveSetActive", move |args| {
        let nid = args
            .first()
            .and_then(|v| v.as_i32())
            .filter(|&i| i >= 0)
            .map(|i| NodeId(i as u32));
        let mut st = s29.borrow_mut();
        if st.dom.active_node != nid {
            st.dom.active_node = nid;
            st.dirty = true;
        }
        Ok(Value::UNDEFINED)
    });
}
