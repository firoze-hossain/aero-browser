//! Phase 1: Live `aero_engine::dom::ArenaDom` + Layout Sync Bridge for `AeroJS`.

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::css::StyleSheet;
use aero_engine::dom::{ArenaDom, NodeId};
use aero_engine::html::HtmlParser;
use aero_engine::layout::build_layout_tree;
use aero_engine::style::build_style_tree;
use aero_js_api::{Runtime, Value};

pub struct LiveArenaState {
    pub dom: ArenaDom,
    pub body_id: NodeId,
    pub dirty: bool,
}

impl LiveArenaState {
    pub fn from_html(html: &str) -> Self {
        let dom = if html.is_empty() {
            ArenaDom::new()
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
        Ok(Value::from_i32(id.0 as i32))
    });

    let s2 = state.clone();
    rt.register_host_fn("__aeroLiveAppendChild", move |args| {
        let pid = NodeId(args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let cid = NodeId(args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32);
        let mut st = s2.borrow_mut();
        st.dom.append_child(pid, cid);
        st.dirty = true;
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
        if let Some(el) = st.dom.get_mut(nid).and_then(|n| n.element_data_mut()) {
            el.set_attr(&k, &v);
            st.dirty = true;
        }
        Ok(Value::UNDEFINED)
    });

    let s4 = state;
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
}
