//! Mark-and-Sweep Cycle Collector (`GcHeap`) & Lightweight DOM Host for `AeroJsVm` (`no_std + alloc`).

#[cfg(not(feature = "std"))]
use alloc as alloc_crate;
#[cfg(feature = "std")]
use std as alloc_crate;

use alloc_crate::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc_crate::rc::{Rc, Weak};
use alloc_crate::string::{String, ToString};
use alloc_crate::vec::Vec;
use core::cell::RefCell;

use super::builtins::Microtask;
use super::{Closure, Env, JsVal, PromiseInner};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GcStats {
    pub tracked_before: usize,
    pub collected: usize,
    pub live_after: usize,
}

#[derive(Clone)]
enum TrackedNode {
    Obj(Weak<RefCell<BTreeMap<String, JsVal>>>),
    Arr(Weak<RefCell<Vec<JsVal>>>),
    Env(Weak<RefCell<Env>>),
    Map(Weak<RefCell<Vec<(JsVal, JsVal)>>>),
    Set(Weak<RefCell<Vec<JsVal>>>),
}

impl TrackedNode {
    fn is_dead(&self) -> bool {
        match self {
            Self::Obj(w) => w.strong_count() == 0,
            Self::Arr(w) => w.strong_count() == 0,
            Self::Env(w) => w.strong_count() == 0,
            Self::Map(w) => w.strong_count() == 0,
            Self::Set(w) => w.strong_count() == 0,
        }
    }
}

#[derive(Default)]
pub struct GcHeap {
    tracked: Vec<TrackedNode>,
}

impl GcHeap {
    pub fn new() -> Self {
        Self {
            tracked: Vec::new(),
        }
    }

    pub fn track_obj(&mut self, obj: &Rc<RefCell<BTreeMap<String, JsVal>>>) {
        self.tracked.push(TrackedNode::Obj(Rc::downgrade(obj)));
    }

    pub fn track_arr(&mut self, arr: &Rc<RefCell<Vec<JsVal>>>) {
        self.tracked.push(TrackedNode::Arr(Rc::downgrade(arr)));
    }

    pub fn track_env(&mut self, env: &Rc<RefCell<Env>>) {
        self.tracked.push(TrackedNode::Env(Rc::downgrade(env)));
    }

    pub fn track_map(&mut self, map: &Rc<RefCell<Vec<(JsVal, JsVal)>>>) {
        self.tracked.push(TrackedNode::Map(Rc::downgrade(map)));
    }

    pub fn track_set(&mut self, set: &Rc<RefCell<Vec<JsVal>>>) {
        self.tracked.push(TrackedNode::Set(Rc::downgrade(set)));
    }

    pub fn collect(
        &mut self,
        global_env: &Rc<RefCell<Env>>,
        modules: &BTreeMap<String, BTreeMap<String, JsVal>>,
        microtasks: &VecDeque<Microtask>,
    ) -> GcStats {
        self.tracked.retain(|n| !n.is_dead());
        let tracked_before = self.tracked.len();

        let mut marked = BTreeSet::new();
        mark_env(global_env, &mut marked);
        for mod_map in modules.values() {
            for v in mod_map.values() {
                mark_val(v, &mut marked);
            }
        }
        for mt in microtasks {
            match mt {
                Microtask::Settle {
                    value, reaction, ..
                } => {
                    mark_val(value, &mut marked);
                    if let Some(ref f) = reaction.on_fulfilled {
                        mark_val(f, &mut marked);
                    }
                    if let Some(ref r) = reaction.on_rejected {
                        mark_val(r, &mut marked);
                    }
                    mark_promise(&reaction.child, &mut marked);
                }
            }
        }

        let mut collected = 0usize;
        for node in &self.tracked {
            match node {
                TrackedNode::Obj(w) => {
                    if let Some(rc) = w.upgrade() {
                        let ptr = Rc::as_ptr(&rc) as usize;
                        if !marked.contains(&ptr) {
                            rc.borrow_mut().clear();
                            collected += 1;
                        }
                    }
                }
                TrackedNode::Arr(w) => {
                    if let Some(rc) = w.upgrade() {
                        let ptr = Rc::as_ptr(&rc) as usize;
                        if !marked.contains(&ptr) {
                            rc.borrow_mut().clear();
                            collected += 1;
                        }
                    }
                }
                TrackedNode::Env(w) => {
                    if let Some(rc) = w.upgrade() {
                        let ptr = Rc::as_ptr(&rc) as usize;
                        if !marked.contains(&ptr) {
                            let mut eb = rc.borrow_mut();
                            eb.vars.clear();
                            eb.parent = None;
                            collected += 1;
                        }
                    }
                }
                TrackedNode::Map(w) => {
                    if let Some(rc) = w.upgrade() {
                        let ptr = Rc::as_ptr(&rc) as usize;
                        if !marked.contains(&ptr) {
                            rc.borrow_mut().clear();
                            collected += 1;
                        }
                    }
                }
                TrackedNode::Set(w) => {
                    if let Some(rc) = w.upgrade() {
                        let ptr = Rc::as_ptr(&rc) as usize;
                        if !marked.contains(&ptr) {
                            rc.borrow_mut().clear();
                            collected += 1;
                        }
                    }
                }
            }
        }

        self.tracked.retain(|n| !n.is_dead());
        GcStats {
            tracked_before,
            collected,
            live_after: self.tracked.len(),
        }
    }
}

fn mark_env(env: &Rc<RefCell<Env>>, marked: &mut BTreeSet<usize>) {
    let ptr = Rc::as_ptr(env) as usize;
    if !marked.insert(ptr) {
        return;
    }
    let eb = env.borrow();
    for v in eb.vars.values() {
        mark_val(v, marked);
    }
    if let Some(ref p) = eb.parent {
        mark_env(p, marked);
    }
}

fn mark_closure(cl: &Rc<Closure>, marked: &mut BTreeSet<usize>) {
    let ptr = Rc::as_ptr(cl) as usize;
    if !marked.insert(ptr) {
        return;
    }
    if let Some(ref e) = cl.env {
        mark_env(e, marked);
    }
}

fn mark_promise(p: &Rc<RefCell<PromiseInner>>, marked: &mut BTreeSet<usize>) {
    let ptr = Rc::as_ptr(p) as usize;
    if !marked.insert(ptr) {
        return;
    }
    let pb = p.borrow();
    match &pb.state {
        super::PromiseState::Fulfilled(v) | super::PromiseState::Rejected(v) => mark_val(v, marked),
        super::PromiseState::Pending => {}
    }
    for r in &pb.reactions {
        if let Some(ref f) = r.on_fulfilled {
            mark_val(f, marked);
        }
        if let Some(ref rej) = r.on_rejected {
            mark_val(rej, marked);
        }
        mark_promise(&r.child, marked);
    }
}

fn mark_val(val: &JsVal, marked: &mut BTreeSet<usize>) {
    match val {
        JsVal::Obj(rc) => {
            let ptr = Rc::as_ptr(rc) as usize;
            if marked.insert(ptr) {
                for v in rc.borrow().values() {
                    mark_val(v, marked);
                }
            }
        }
        JsVal::Arr(rc) => {
            let ptr = Rc::as_ptr(rc) as usize;
            if marked.insert(ptr) {
                for v in rc.borrow().iter() {
                    mark_val(v, marked);
                }
            }
        }
        JsVal::Fn(cl) => mark_closure(cl, marked),
        JsVal::Class(cls) => {
            let ptr = Rc::as_ptr(cls) as usize;
            if marked.insert(ptr) {
                if let Some(ref c) = cls.ctor {
                    mark_closure(c, marked);
                }
                for m in cls.methods.values() {
                    mark_closure(m, marked);
                }
            }
        }
        JsVal::Promise(p) => mark_promise(p, marked),
        JsVal::Proxy(px) => {
            let ptr = Rc::as_ptr(px) as usize;
            if marked.insert(ptr) {
                mark_val(&px.target, marked);
                mark_val(&px.handler, marked);
            }
        }
        JsVal::Map(m) => {
            let ptr = Rc::as_ptr(m) as usize;
            if marked.insert(ptr) {
                for (k, v) in m.borrow().iter() {
                    mark_val(k, marked);
                    mark_val(v, marked);
                }
            }
        }
        JsVal::Set(s) => {
            let ptr = Rc::as_ptr(s) as usize;
            if marked.insert(ptr) {
                for v in s.borrow().iter() {
                    mark_val(v, marked);
                }
            }
        }
        _ => {}
    }
}

/// Lightweight in-VM DOM host so `AeroJsVm` supports `document.*` and
/// `JsEngineBackend::dispatch_dom_event` in both `std` and `no_std + alloc`.
#[derive(Default)]
pub struct AeroDomHost {
    pub elements_by_id: BTreeMap<String, JsVal>,
    pub listeners: BTreeMap<(String, String), Vec<JsVal>>,
}

impl AeroDomHost {
    pub fn register_element(&mut self, id: &str, el: JsVal) {
        self.elements_by_id.insert(id.to_string(), el);
    }

    pub fn add_listener(&mut self, id: &str, event_type: &str, cb: JsVal) {
        self.listeners
            .entry((id.to_string(), event_type.to_string()))
            .or_default()
            .push(cb);
    }
}
