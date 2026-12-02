//! # AeroJS Virtual Machine & Web APIs
//!
//! Pure-Rust, `no_std + alloc` ECMAScript interpreter with lexical scopes,
//! closures, classes, Promises, JSON, Math, Array/String/Object built-ins,
//! timers, console, storage, and live DOM bindings (`document`, `window`, `Element`).

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    boxed::Box,
    collections::BTreeMap,
    format,
    rc::Rc,
    string::{String, ToString},
    vec,
    vec::Vec,
};
#[cfg(feature = "std")]
use std::{collections::BTreeMap, rc::Rc};

use core::cell::RefCell;

use crate::dom::Node;
use crate::html::HtmlParser;
use crate::js::ast::{BinOp, Expr, Stmt, UnaryOp};

pub type NativeJsFn = Rc<dyn Fn(&mut JsRuntime, JsValue, Vec<JsValue>) -> Result<JsValue, String>>;

/// Runtime JavaScript value.
#[derive(Clone)]
pub enum JsValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Rc<RefCell<Vec<JsValue>>>),
    Object(Rc<RefCell<JsObject>>),
    Function(Rc<JsFunction>),
    NativeFunc(NativeJsFn),
}

impl core::fmt::Debug for JsValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            JsValue::Undefined => write!(f, "undefined"),
            JsValue::Null => write!(f, "null"),
            JsValue::Bool(b) => write!(f, "{}", b),
            JsValue::Number(n) => write!(f, "{}", n),
            JsValue::String(s) => write!(f, "{:?}", s),
            JsValue::Array(a) => write!(f, "Array({})", a.borrow().len()),
            JsValue::Object(o) => write!(f, "Object({} keys)", o.borrow().props.len()),
            JsValue::Function(fn_) => write!(f, "[Function {:?}]", fn_.name),
            JsValue::NativeFunc(_) => write!(f, "[NativeFunction]"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct JsObject {
    pub props: BTreeMap<String, JsValue>,
    pub dom_id: Option<String>,
    pub dom_tag: Option<String>,
}

#[derive(Debug, Clone)]
pub struct JsFunction {
    pub name: Option<String>,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
    pub env: Rc<RefCell<Env>>,
}

#[derive(Debug, Clone, Default)]
pub struct Env {
    pub vars: BTreeMap<String, JsValue>,
    pub parent: Option<Rc<RefCell<Env>>>,
}

impl Env {
    pub fn new(parent: Option<Rc<RefCell<Env>>>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Env {
            vars: BTreeMap::new(),
            parent,
        }))
    }

    pub fn get(&self, name: &str) -> Option<JsValue> {
        if let Some(v) = self.vars.get(name) {
            return Some(v.clone());
        }
        if let Some(ref p) = self.parent {
            return p.borrow().get(name);
        }
        None
    }

    pub fn set(&mut self, name: &str, val: JsValue) {
        if self.vars.contains_key(name) {
            self.vars.insert(name.to_owned(), val);
            return;
        }
        if let Some(ref p) = self.parent {
            if p.borrow().get(name).is_some() {
                p.borrow_mut().set(name, val);
                return;
            }
        }
        self.vars.insert(name.to_owned(), val);
    }

    pub fn define(&mut self, name: &str, val: JsValue) {
        self.vars.insert(name.to_owned(), val);
    }
}

enum ControlFlow {
    None,
    Return(JsValue),
    Break,
    Continue,
    Throw(JsValue),
}

/// Queued timer callback (`setTimeout` / `requestAnimationFrame`).
#[derive(Clone)]
pub struct TimerTask {
    pub id: u64,
    pub delay_ms: u64,
    pub callback: JsValue,
}

/// Pure-Rust AeroJS execution runtime with live DOM & Web APIs.
pub struct JsRuntime {
    pub global: Rc<RefCell<Env>>,
    pub dom: Rc<RefCell<Node>>,
    pub console_logs: Vec<String>,
    pub timers: Vec<TimerTask>,
    pub next_timer_id: u64,
    pub storage: BTreeMap<String, String>,
    pub event_listeners: BTreeMap<String, Vec<JsValue>>,
    pub steps: usize,
    pub max_steps: usize,
}

impl JsRuntime {
    pub fn new(dom: Rc<RefCell<Node>>) -> Self {
        let global = Env::new(None);
        let mut rt = JsRuntime {
            global,
            dom,
            console_logs: Vec::new(),
            timers: Vec::new(),
            next_timer_id: 1,
            storage: BTreeMap::new(),
            event_listeners: BTreeMap::new(),
            steps: 0,
            max_steps: 250_000,
        };
        rt.install_builtins();
        rt
    }

    pub fn eval(&mut self, code: &str) -> Result<JsValue, String> {
        self.steps = 0;
        let tokens = crate::js::lexer::tokenize(code);
        let mut parser = crate::js::parser::Parser::new(tokens);
        let stmts = parser.parse_program()?;
        let env = self.global.clone();
        let mut last = JsValue::Undefined;
        for stmt in &stmts {
            match self.exec_stmt(stmt, &env, JsValue::Undefined)? {
                (ControlFlow::Return(v), _) => return Ok(v),
                (ControlFlow::Throw(v), _) => return Err(format!("Uncaught {}", v.to_js_string())),
                (ControlFlow::None, val) => last = val,
                _ => {}
            }
        }
        Ok(last)
    }

    /// Runs all queued timers/microtasks.
    pub fn flush_timers(&mut self) {
        let tasks = core::mem::take(&mut self.timers);
        for task in tasks {
            let _ = self.call_value(task.callback, JsValue::Undefined, Vec::new());
        }
    }

    /// Dispatches a DOM event by name (e.g. `"click"`, `"DOMContentLoaded"`).
    pub fn dispatch_event(&mut self, event_name: &str) {
        if let Some(listeners) = self.event_listeners.get(event_name).cloned() {
            let mut evt = JsObject::default();
            evt.props
                .insert("type".to_owned(), JsValue::String(event_name.to_owned()));
            let evt_val = JsValue::Object(Rc::new(RefCell::new(evt)));
            for cb in listeners {
                let _ = self.call_value(cb, JsValue::Undefined, vec![evt_val.clone()]);
            }
        }
    }

    fn install_builtins(&mut self) {
        // console.log / warn / error
        let mut console_obj = JsObject::default();
        let log_fn = JsValue::NativeFunc(Rc::new(|rt, _this, args| {
            let line: Vec<String> = args.iter().map(|a| a.to_js_string()).collect();
            rt.console_logs.push(line.join(" "));
            Ok(JsValue::Undefined)
        }));
        console_obj.props.insert("log".to_owned(), log_fn.clone());
        console_obj.props.insert("warn".to_owned(), log_fn.clone());
        console_obj.props.insert("error".to_owned(), log_fn.clone());
        console_obj.props.insert("info".to_owned(), log_fn);
        self.global.borrow_mut().define(
            "console",
            JsValue::Object(Rc::new(RefCell::new(console_obj))),
        );

        // Math
        let mut math_obj = JsObject::default();
        math_obj
            .props
            .insert("PI".to_owned(), JsValue::Number(core::f64::consts::PI));
        math_obj
            .props
            .insert("E".to_owned(), JsValue::Number(core::f64::consts::E));
        math_obj.props.insert(
            "floor".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, a| {
                let x = a.first().map(|v| v.to_number()).unwrap_or(f64::NAN);
                Ok(JsValue::Number(floor_f64(x)))
            })),
        );
        math_obj.props.insert(
            "ceil".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, a| {
                let x = a.first().map(|v| v.to_number()).unwrap_or(f64::NAN);
                Ok(JsValue::Number(ceil_f64(x)))
            })),
        );
        math_obj.props.insert(
            "round".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, a| {
                let x = a.first().map(|v| v.to_number()).unwrap_or(f64::NAN);
                Ok(JsValue::Number(floor_f64(x + 0.5)))
            })),
        );
        math_obj.props.insert(
            "abs".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, a| {
                let x = a.first().map(|v| v.to_number()).unwrap_or(f64::NAN);
                Ok(JsValue::Number(if x < 0.0 { -x } else { x }))
            })),
        );
        math_obj.props.insert(
            "max".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let mut m = f64::NEG_INFINITY;
                for a in args {
                    let n = a.to_number();
                    if n > m {
                        m = n;
                    }
                }
                Ok(JsValue::Number(m))
            })),
        );
        math_obj.props.insert(
            "min".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let mut m = f64::INFINITY;
                for a in args {
                    let n = a.to_number();
                    if n < m {
                        m = n;
                    }
                }
                Ok(JsValue::Number(m))
            })),
        );
        self.global
            .borrow_mut()
            .define("Math", JsValue::Object(Rc::new(RefCell::new(math_obj))));

        // JSON.stringify / JSON.parse
        let mut json_obj = JsObject::default();
        json_obj.props.insert(
            "stringify".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let v = args.first().cloned().unwrap_or(JsValue::Undefined);
                Ok(JsValue::String(v.to_json_string()))
            })),
        );
        json_obj.props.insert(
            "parse".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let s = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                parse_json_str(&s).ok_or_else(|| "SyntaxError: Invalid JSON".to_owned())
            })),
        );
        self.global
            .borrow_mut()
            .define("JSON", JsValue::Object(Rc::new(RefCell::new(json_obj))));

        // Object.keys / values / entries / assign
        let mut object_cls = JsObject::default();
        object_cls.props.insert(
            "keys".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                if let Some(JsValue::Object(o)) = args.first() {
                    let keys: Vec<JsValue> = o
                        .borrow()
                        .props
                        .keys()
                        .map(|k| JsValue::String(k.clone()))
                        .collect();
                    Ok(JsValue::Array(Rc::new(RefCell::new(keys))))
                } else {
                    Ok(JsValue::Array(Rc::new(RefCell::new(Vec::new()))))
                }
            })),
        );
        object_cls.props.insert(
            "values".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                if let Some(JsValue::Object(o)) = args.first() {
                    let vals: Vec<JsValue> = o.borrow().props.values().cloned().collect();
                    Ok(JsValue::Array(Rc::new(RefCell::new(vals))))
                } else {
                    Ok(JsValue::Array(Rc::new(RefCell::new(Vec::new()))))
                }
            })),
        );
        object_cls.props.insert(
            "entries".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                if let Some(JsValue::Object(o)) = args.first() {
                    let entries: Vec<JsValue> = o
                        .borrow()
                        .props
                        .iter()
                        .map(|(k, v)| {
                            JsValue::Array(Rc::new(RefCell::new(vec![
                                JsValue::String(k.clone()),
                                v.clone(),
                            ])))
                        })
                        .collect();
                    Ok(JsValue::Array(Rc::new(RefCell::new(entries))))
                } else {
                    Ok(JsValue::Array(Rc::new(RefCell::new(Vec::new()))))
                }
            })),
        );
        object_cls.props.insert(
            "assign".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let target = args.first().cloned().unwrap_or(JsValue::Undefined);
                if let JsValue::Object(ref to) = target {
                    for src in args.iter().skip(1) {
                        if let JsValue::Object(so) = src {
                            for (k, v) in &so.borrow().props {
                                to.borrow_mut().props.insert(k.clone(), v.clone());
                            }
                        }
                    }
                }
                Ok(target)
            })),
        );
        self.global
            .borrow_mut()
            .define("Object", JsValue::Object(Rc::new(RefCell::new(object_cls))));

        // Promise.resolve / Promise.reject
        let mut promise_cls = JsObject::default();
        promise_cls.props.insert(
            "resolve".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let val = args.first().cloned().unwrap_or(JsValue::Undefined);
                Ok(make_resolved_promise(val, true))
            })),
        );
        promise_cls.props.insert(
            "reject".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let val = args.first().cloned().unwrap_or(JsValue::Undefined);
                Ok(make_resolved_promise(val, false))
            })),
        );
        self.global.borrow_mut().define(
            "Promise",
            JsValue::Object(Rc::new(RefCell::new(promise_cls))),
        );

        // URL constructor
        let mut url_cls = JsObject::default();
        url_cls.props.insert(
            "__ctor__".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, this, args| {
                let raw = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                if let (JsValue::Object(o), Some(parsed)) = (this, crate::net::Url::parse(&raw)) {
                    let mut b = o.borrow_mut();
                    b.props
                        .insert("href".to_owned(), JsValue::String(parsed.display_string()));
                    b.props.insert(
                        "protocol".to_owned(),
                        JsValue::String(format!("{}:", parsed.scheme)),
                    );
                    b.props
                        .insert("hostname".to_owned(), JsValue::String(parsed.host));
                    b.props.insert(
                        "port".to_owned(),
                        JsValue::String(format!("{}", parsed.port)),
                    );
                    b.props
                        .insert("pathname".to_owned(), JsValue::String(parsed.path));
                    b.props.insert(
                        "search".to_owned(),
                        JsValue::String(
                            parsed.query.map(|q| format!("?{}", q)).unwrap_or_default(),
                        ),
                    );
                }
                Ok(JsValue::Undefined)
            })),
        );
        self.global
            .borrow_mut()
            .define("URL", JsValue::Object(Rc::new(RefCell::new(url_cls))));

        // parseInt / parseFloat / isNaN
        self.global.borrow_mut().define(
            "parseInt",
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let s = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let n = s
                    .trim()
                    .parse::<i64>()
                    .map(|i| i as f64)
                    .unwrap_or(f64::NAN);
                Ok(JsValue::Number(n))
            })),
        );
        self.global.borrow_mut().define(
            "parseFloat",
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let s = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let n = s.trim().parse::<f64>().unwrap_or(f64::NAN);
                Ok(JsValue::Number(n))
            })),
        );

        // setTimeout / requestAnimationFrame
        self.global.borrow_mut().define(
            "setTimeout",
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                let delay = args
                    .get(1)
                    .map(|v| v.to_number().max(0.0) as u64)
                    .unwrap_or(0);
                let id = rt.next_timer_id;
                rt.next_timer_id += 1;
                rt.timers.push(TimerTask {
                    id,
                    delay_ms: delay,
                    callback: cb,
                });
                Ok(JsValue::Number(id as f64))
            })),
        );
        self.global.borrow_mut().define(
            "requestAnimationFrame",
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                let id = rt.next_timer_id;
                rt.next_timer_id += 1;
                rt.timers.push(TimerTask {
                    id,
                    delay_ms: 16,
                    callback: cb,
                });
                Ok(JsValue::Number(id as f64))
            })),
        );

        // localStorage
        let mut ls = JsObject::default();
        ls.props.insert(
            "getItem".to_owned(),
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let k = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                Ok(rt
                    .storage
                    .get(&k)
                    .map(|v| JsValue::String(v.clone()))
                    .unwrap_or(JsValue::Null))
            })),
        );
        ls.props.insert(
            "setItem".to_owned(),
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let k = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let v = args.get(1).map(|v| v.to_js_string()).unwrap_or_default();
                rt.storage.insert(k, v);
                Ok(JsValue::Undefined)
            })),
        );
        let ls_val = JsValue::Object(Rc::new(RefCell::new(ls)));
        self.global
            .borrow_mut()
            .define("localStorage", ls_val.clone());
        self.global.borrow_mut().define("sessionStorage", ls_val);

        // document
        let mut doc = JsObject::default();
        doc.props.insert(
            "getElementById".to_owned(),
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let id = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let dom = rt.dom.borrow();
                if let Some(node) = dom.get_element_by_id(&id) {
                    Ok(wrap_dom_node(node))
                } else {
                    Ok(JsValue::Null)
                }
            })),
        );
        doc.props.insert(
            "querySelector".to_owned(),
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let sel = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let dom = rt.dom.borrow();
                if let Some(node) = dom.query_selector(&sel) {
                    Ok(wrap_dom_node(node))
                } else {
                    Ok(JsValue::Null)
                }
            })),
        );
        doc.props.insert(
            "querySelectorAll".to_owned(),
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let sel = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let dom = rt.dom.borrow();
                let list: Vec<JsValue> = dom
                    .query_selector_all(&sel)
                    .into_iter()
                    .map(wrap_dom_node)
                    .collect();
                Ok(JsValue::Array(Rc::new(RefCell::new(list))))
            })),
        );
        doc.props.insert(
            "createElement".to_owned(),
            JsValue::NativeFunc(Rc::new(|_, _, args| {
                let tag = args
                    .first()
                    .map(|v| v.to_js_string())
                    .unwrap_or_else(|| "div".to_owned());
                let node = Node::new_element(&tag, Vec::new(), Vec::new());
                Ok(wrap_dom_node(&node))
            })),
        );
        doc.props.insert(
            "addEventListener".to_owned(),
            JsValue::NativeFunc(Rc::new(|rt, _, args| {
                let evt = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                if let Some(cb) = args.get(1) {
                    rt.event_listeners.entry(evt).or_default().push(cb.clone());
                }
                Ok(JsValue::Undefined)
            })),
        );
        let doc_val = JsValue::Object(Rc::new(RefCell::new(doc)));
        self.global.borrow_mut().define("document", doc_val.clone());

        // window
        let mut win = JsObject::default();
        win.props.insert("document".to_owned(), doc_val);
        win.props
            .insert("innerWidth".to_owned(), JsValue::Number(1280.0));
        win.props
            .insert("innerHeight".to_owned(), JsValue::Number(720.0));
        let mut nav = JsObject::default();
        nav.props.insert(
            "userAgent".to_owned(),
            JsValue::String("Mozilla/5.0 (NovaOS; AeroEngine/1.0) Aero/1.0".to_owned()),
        );
        win.props.insert(
            "navigator".to_owned(),
            JsValue::Object(Rc::new(RefCell::new(nav))),
        );
        self.global
            .borrow_mut()
            .define("window", JsValue::Object(Rc::new(RefCell::new(win))));
    }

    fn tick_step(&mut self) -> Result<(), String> {
        self.steps += 1;
        if self.steps > self.max_steps {
            Err("Execution step limit exceeded".to_owned())
        } else {
            Ok(())
        }
    }

    fn exec_stmt(
        &mut self,
        stmt: &Stmt,
        env: &Rc<RefCell<Env>>,
        this_val: JsValue,
    ) -> Result<(ControlFlow, JsValue), String> {
        self.tick_step()?;
        match stmt {
            Stmt::Empty => Ok((ControlFlow::None, JsValue::Undefined)),
            Stmt::Block(stmts) => {
                let block_env = Env::new(Some(env.clone()));
                let mut last = JsValue::Undefined;
                for s in stmts {
                    let (cf, v) = self.exec_stmt(s, &block_env, this_val.clone())?;
                    if !matches!(cf, ControlFlow::None) {
                        return Ok((cf, v));
                    }
                    last = v;
                }
                Ok((ControlFlow::None, last))
            }
            Stmt::VarDecl { name, init, .. } => {
                let val = match init {
                    Some(e) => self.eval_expr(e, env, this_val)?,
                    None => JsValue::Undefined,
                };
                env.borrow_mut().define(name, val.clone());
                Ok((ControlFlow::None, val))
            }
            Stmt::Expr(e) => {
                let v = self.eval_expr(e, env, this_val)?;
                Ok((ControlFlow::None, v))
            }
            Stmt::Return(e) => {
                let v = match e {
                    Some(expr) => self.eval_expr(expr, env, this_val)?,
                    None => JsValue::Undefined,
                };
                Ok((ControlFlow::Return(v), JsValue::Undefined))
            }
            Stmt::Throw(e) => {
                let v = self.eval_expr(e, env, this_val)?;
                Ok((ControlFlow::Throw(v), JsValue::Undefined))
            }
            Stmt::Break => Ok((ControlFlow::Break, JsValue::Undefined)),
            Stmt::Continue => Ok((ControlFlow::Continue, JsValue::Undefined)),
            Stmt::If {
                cond,
                then_branch,
                else_branch,
            } => {
                if self.eval_expr(cond, env, this_val.clone())?.is_truthy() {
                    self.exec_stmt(then_branch, env, this_val)
                } else if let Some(eb) = else_branch {
                    self.exec_stmt(eb, env, this_val)
                } else {
                    Ok((ControlFlow::None, JsValue::Undefined))
                }
            }
            Stmt::While { cond, body } => {
                while self.eval_expr(cond, env, this_val.clone())?.is_truthy() {
                    let (cf, v) = self.exec_stmt(body, env, this_val.clone())?;
                    match cf {
                        ControlFlow::Break => break,
                        ControlFlow::Continue => continue,
                        ControlFlow::Return(_) | ControlFlow::Throw(_) => return Ok((cf, v)),
                        ControlFlow::None => {}
                    }
                }
                Ok((ControlFlow::None, JsValue::Undefined))
            }
            Stmt::For {
                init,
                cond,
                update,
                body,
            } => {
                let loop_env = Env::new(Some(env.clone()));
                if let Some(init_stmt) = init {
                    self.exec_stmt(init_stmt, &loop_env, this_val.clone())?;
                }
                loop {
                    if let Some(c) = cond {
                        if !self.eval_expr(c, &loop_env, this_val.clone())?.is_truthy() {
                            break;
                        }
                    }
                    let (cf, v) = self.exec_stmt(body, &loop_env, this_val.clone())?;
                    match cf {
                        ControlFlow::Break => break,
                        ControlFlow::Continue => {}
                        ControlFlow::Return(_) | ControlFlow::Throw(_) => return Ok((cf, v)),
                        ControlFlow::None => {}
                    }
                    if let Some(u) = update {
                        self.eval_expr(u, &loop_env, this_val.clone())?;
                    }
                }
                Ok((ControlFlow::None, JsValue::Undefined))
            }
            Stmt::ForOf {
                name,
                iterable,
                body,
                is_in,
            } => {
                let iter_val = self.eval_expr(iterable, env, this_val.clone())?;
                let items: Vec<JsValue> = match iter_val {
                    JsValue::Array(arr) => {
                        if *is_in {
                            (0..arr.borrow().len())
                                .map(|i| JsValue::Number(i as f64))
                                .collect()
                        } else {
                            arr.borrow().clone()
                        }
                    }
                    JsValue::Object(obj) if *is_in => obj
                        .borrow()
                        .props
                        .keys()
                        .map(|k| JsValue::String(k.clone()))
                        .collect(),
                    JsValue::String(s) => {
                        s.chars().map(|c| JsValue::String(c.to_string())).collect()
                    }
                    _ => Vec::new(),
                };
                let loop_env = Env::new(Some(env.clone()));
                for item in items {
                    loop_env.borrow_mut().define(name, item);
                    let (cf, v) = self.exec_stmt(body, &loop_env, this_val.clone())?;
                    match cf {
                        ControlFlow::Break => break,
                        ControlFlow::Continue => continue,
                        ControlFlow::Return(_) | ControlFlow::Throw(_) => return Ok((cf, v)),
                        ControlFlow::None => {}
                    }
                }
                Ok((ControlFlow::None, JsValue::Undefined))
            }
            Stmt::Switch {
                discriminant,
                cases,
            } => {
                let target = self.eval_expr(discriminant, env, this_val.clone())?;
                let mut matched = false;
                for (test, body) in cases {
                    if !matched {
                        if let Some(t) = test {
                            let tv = self.eval_expr(t, env, this_val.clone())?;
                            if strict_eq(&target, &tv) {
                                matched = true;
                            }
                        } else {
                            matched = true;
                        }
                    }
                    if matched {
                        for s in body {
                            let (cf, v) = self.exec_stmt(s, env, this_val.clone())?;
                            match cf {
                                ControlFlow::Break => {
                                    return Ok((ControlFlow::None, JsValue::Undefined))
                                }
                                ControlFlow::Return(_) | ControlFlow::Throw(_) => {
                                    return Ok((cf, v))
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Ok((ControlFlow::None, JsValue::Undefined))
            }
            Stmt::Try {
                try_block,
                catch_param,
                catch_block,
                finally_block,
            } => {
                let mut result = (ControlFlow::None, JsValue::Undefined);
                let try_env = Env::new(Some(env.clone()));
                for s in try_block {
                    let r = self.exec_stmt(s, &try_env, this_val.clone())?;
                    if !matches!(r.0, ControlFlow::None) {
                        result = r;
                        break;
                    }
                }
                if let ControlFlow::Throw(ref err_val) = result.0 {
                    let err_cloned = err_val.clone();
                    if let Some(cb) = catch_block {
                        let catch_env = Env::new(Some(env.clone()));
                        if let Some(p) = catch_param {
                            catch_env.borrow_mut().define(p, err_cloned);
                        }
                        result = (ControlFlow::None, JsValue::Undefined);
                        for s in cb {
                            let r = self.exec_stmt(s, &catch_env, this_val.clone())?;
                            if !matches!(r.0, ControlFlow::None) {
                                result = r;
                                break;
                            }
                        }
                    }
                }
                if let Some(fb) = finally_block {
                    let fin_env = Env::new(Some(env.clone()));
                    for s in fb {
                        let _ = self.exec_stmt(s, &fin_env, this_val.clone())?;
                    }
                }
                Ok(result)
            }
            Stmt::FuncDecl {
                name, params, body, ..
            } => {
                let func = JsValue::Function(Rc::new(JsFunction {
                    name: Some(name.clone()),
                    params: params.clone(),
                    body: body.clone(),
                    env: env.clone(),
                }));
                env.borrow_mut().define(name, func.clone());
                Ok((ControlFlow::None, func))
            }
            Stmt::ClassDecl { name, methods, .. } => {
                let mut ctor_fn: Option<JsFunction> = None;
                let mut proto = JsObject::default();
                for (m_name, params, body) in methods {
                    let f = JsFunction {
                        name: Some(m_name.clone()),
                        params: params.clone(),
                        body: body.clone(),
                        env: env.clone(),
                    };
                    if m_name == "constructor" {
                        ctor_fn = Some(f);
                    } else {
                        proto
                            .props
                            .insert(m_name.clone(), JsValue::Function(Rc::new(f)));
                    }
                }
                let mut class_obj = JsObject::default();
                class_obj.props.insert(
                    "prototype".to_owned(),
                    JsValue::Object(Rc::new(RefCell::new(proto))),
                );
                if let Some(ctor) = ctor_fn {
                    class_obj
                        .props
                        .insert("__ctor__".to_owned(), JsValue::Function(Rc::new(ctor)));
                }
                let val = JsValue::Object(Rc::new(RefCell::new(class_obj)));
                env.borrow_mut().define(name, val.clone());
                Ok((ControlFlow::None, val))
            }
        }
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        env: &Rc<RefCell<Env>>,
        this_val: JsValue,
    ) -> Result<JsValue, String> {
        self.tick_step()?;
        match expr {
            Expr::Number(n) => Ok(JsValue::Number(*n)),
            Expr::String(s) => Ok(JsValue::String(s.clone())),
            Expr::Template(s) => self.eval_template(s, env, this_val),
            Expr::Bool(b) => Ok(JsValue::Bool(*b)),
            Expr::Null => Ok(JsValue::Null),
            Expr::Undefined => Ok(JsValue::Undefined),
            Expr::This => Ok(this_val),
            Expr::Ident(name) => Ok(env.borrow().get(name).unwrap_or(JsValue::Undefined)),
            Expr::Array(items) => {
                let mut vec = Vec::new();
                for it in items {
                    if let Expr::Spread(inner) = it {
                        if let JsValue::Array(a) = self.eval_expr(inner, env, this_val.clone())? {
                            vec.extend(a.borrow().clone());
                        }
                    } else {
                        vec.push(self.eval_expr(it, env, this_val.clone())?);
                    }
                }
                Ok(JsValue::Array(Rc::new(RefCell::new(vec))))
            }
            Expr::Object(props) => {
                let mut obj = JsObject::default();
                for (k, v_expr) in props {
                    let v = self.eval_expr(v_expr, env, this_val.clone())?;
                    obj.props.insert(k.clone(), v);
                }
                Ok(JsValue::Object(Rc::new(RefCell::new(obj))))
            }
            Expr::Spread(inner) => self.eval_expr(inner, env, this_val),
            Expr::Await(inner) => self.eval_expr(inner, env, this_val),
            Expr::Function {
                name, params, body, ..
            } => Ok(JsValue::Function(Rc::new(JsFunction {
                name: name.clone(),
                params: params.clone(),
                body: body.clone(),
                env: env.clone(),
            }))),
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr, env, this_val)?;
                match op {
                    UnaryOp::Neg => Ok(JsValue::Number(-v.to_number())),
                    UnaryOp::Pos => Ok(JsValue::Number(v.to_number())),
                    UnaryOp::Not => Ok(JsValue::Bool(!v.is_truthy())),
                    UnaryOp::BitNot => Ok(JsValue::Number((!(v.to_number() as i32)) as f64)),
                    UnaryOp::Typeof => Ok(JsValue::String(v.type_of().to_owned())),
                    UnaryOp::Void => Ok(JsValue::Undefined),
                }
            }
            Expr::Binary { op, left, right } => {
                if *op == BinOp::And {
                    let lv = self.eval_expr(left, env, this_val.clone())?;
                    return if !lv.is_truthy() {
                        Ok(lv)
                    } else {
                        self.eval_expr(right, env, this_val)
                    };
                }
                if *op == BinOp::Or {
                    let lv = self.eval_expr(left, env, this_val.clone())?;
                    return if lv.is_truthy() {
                        Ok(lv)
                    } else {
                        self.eval_expr(right, env, this_val)
                    };
                }
                if *op == BinOp::Nullish {
                    let lv = self.eval_expr(left, env, this_val.clone())?;
                    return if matches!(lv, JsValue::Null | JsValue::Undefined) {
                        self.eval_expr(right, env, this_val)
                    } else {
                        Ok(lv)
                    };
                }
                let lv = self.eval_expr(left, env, this_val.clone())?;
                let rv = self.eval_expr(right, env, this_val)?;
                eval_binop(*op, lv, rv)
            }
            Expr::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                if self.eval_expr(cond, env, this_val.clone())?.is_truthy() {
                    self.eval_expr(then_expr, env, this_val)
                } else {
                    self.eval_expr(else_expr, env, this_val)
                }
            }
            Expr::Assign { target, value } => {
                let val = self.eval_expr(value, env, this_val.clone())?;
                self.assign_target(target, val.clone(), env, this_val)?;
                Ok(val)
            }
            Expr::CompoundAssign { op, target, value } => {
                let cur = self.eval_expr(target, env, this_val.clone())?;
                let rhs = self.eval_expr(value, env, this_val.clone())?;
                let next = eval_binop(*op, cur, rhs)?;
                self.assign_target(target, next.clone(), env, this_val)?;
                Ok(next)
            }
            Expr::Update {
                target,
                inc,
                prefix,
            } => {
                let cur = self.eval_expr(target, env, this_val.clone())?.to_number();
                let next = if *inc { cur + 1.0 } else { cur - 1.0 };
                self.assign_target(target, JsValue::Number(next), env, this_val)?;
                Ok(JsValue::Number(if *prefix { next } else { cur }))
            }
            Expr::Member {
                object,
                property,
                optional,
            } => {
                let obj = self.eval_expr(object, env, this_val)?;
                if *optional && matches!(obj, JsValue::Null | JsValue::Undefined) {
                    return Ok(JsValue::Undefined);
                }
                Ok(self.get_property(&obj, property))
            }
            Expr::Index {
                object,
                index,
                optional,
            } => {
                let obj = self.eval_expr(object, env, this_val.clone())?;
                if *optional && matches!(obj, JsValue::Null | JsValue::Undefined) {
                    return Ok(JsValue::Undefined);
                }
                let idx = self.eval_expr(index, env, this_val)?;
                Ok(self.get_index(&obj, &idx))
            }
            Expr::Call { callee, args } => {
                let mut arg_vals = Vec::new();
                for a in args {
                    arg_vals.push(self.eval_expr(a, env, this_val.clone())?);
                }
                match callee.as_ref() {
                    Expr::Member {
                        object,
                        property,
                        optional,
                    } => {
                        let obj = self.eval_expr(object, env, this_val)?;
                        if *optional && matches!(obj, JsValue::Null | JsValue::Undefined) {
                            return Ok(JsValue::Undefined);
                        }
                        let method = self.get_property(&obj, property);
                        self.call_value(method, obj, arg_vals)
                    }
                    _ => {
                        let fn_val = self.eval_expr(callee, env, this_val.clone())?;
                        self.call_value(fn_val, JsValue::Undefined, arg_vals)
                    }
                }
            }
            Expr::New { callee, args } => {
                let mut arg_vals = Vec::new();
                for a in args {
                    arg_vals.push(self.eval_expr(a, env, this_val.clone())?);
                }
                let class_val = self.eval_expr(callee, env, this_val)?;
                let mut instance = JsObject::default();
                let mut ctor: Option<JsValue> = None;
                if let JsValue::Object(ref cls) = class_val {
                    let borrowed = cls.borrow();
                    if let Some(JsValue::Object(proto)) = borrowed.props.get("prototype") {
                        for (k, v) in &proto.borrow().props {
                            instance.props.insert(k.clone(), v.clone());
                        }
                    }
                    ctor = borrowed.props.get("__ctor__").cloned();
                }
                let inst_val = JsValue::Object(Rc::new(RefCell::new(instance)));
                if let Some(c) = ctor {
                    self.call_value(c, inst_val.clone(), arg_vals)?;
                }
                Ok(inst_val)
            }
        }
    }

    fn assign_target(
        &mut self,
        target: &Expr,
        val: JsValue,
        env: &Rc<RefCell<Env>>,
        this_val: JsValue,
    ) -> Result<(), String> {
        match target {
            Expr::Ident(name) => {
                env.borrow_mut().set(name, val);
                Ok(())
            }
            Expr::Member {
                object, property, ..
            } => {
                let obj = self.eval_expr(object, env, this_val)?;
                if let JsValue::Object(o) = obj {
                    // Sync DOM textContent / innerHTML mutations back to Node tree if dom_id is set
                    let dom_id = o.borrow().dom_id.clone();
                    if let Some(id) = dom_id {
                        if property == "textContent" {
                            if let Some(node) = self.dom.borrow_mut().get_element_by_id_mut(&id) {
                                node.set_text_content(&val.to_js_string());
                            }
                        } else if property == "innerHTML" {
                            if let Some(node) = self.dom.borrow_mut().get_element_by_id_mut(&id) {
                                node.children = HtmlParser::parse_fragment(&val.to_js_string());
                            }
                        }
                    }
                    o.borrow_mut().props.insert(property.clone(), val);
                }
                Ok(())
            }
            Expr::Index { object, index, .. } => {
                let obj = self.eval_expr(object, env, this_val.clone())?;
                let idx = self.eval_expr(index, env, this_val)?;
                match obj {
                    JsValue::Array(arr) => {
                        let i = idx.to_number() as usize;
                        let mut b = arr.borrow_mut();
                        if i >= b.len() {
                            b.resize(i + 1, JsValue::Undefined);
                        }
                        b[i] = val;
                    }
                    JsValue::Object(o) => {
                        o.borrow_mut().props.insert(idx.to_js_string(), val);
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => Err("Invalid assignment target".to_owned()),
        }
    }

    fn get_property(&self, obj: &JsValue, prop: &str) -> JsValue {
        match obj {
            JsValue::Object(o) => o
                .borrow()
                .props
                .get(prop)
                .cloned()
                .unwrap_or(JsValue::Undefined),
            JsValue::Array(arr) => match prop {
                "length" => JsValue::Number(arr.borrow().len() as f64),
                "push" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    if let JsValue::Array(a) = this {
                        let mut b = a.borrow_mut();
                        b.extend(args);
                        Ok(JsValue::Number(b.len() as f64))
                    } else {
                        Ok(JsValue::Undefined)
                    }
                })),
                "pop" => JsValue::NativeFunc(Rc::new(|_, this, _| {
                    if let JsValue::Array(a) = this {
                        Ok(a.borrow_mut().pop().unwrap_or(JsValue::Undefined))
                    } else {
                        Ok(JsValue::Undefined)
                    }
                })),
                "join" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    if let JsValue::Array(a) = this {
                        let sep = args
                            .first()
                            .map(|v| v.to_js_string())
                            .unwrap_or_else(|| ",".to_owned());
                        let parts: Vec<String> =
                            a.borrow().iter().map(|v| v.to_js_string()).collect();
                        Ok(JsValue::String(parts.join(&sep)))
                    } else {
                        Ok(JsValue::String(String::new()))
                    }
                })),
                "map" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    let mut out = Vec::new();
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            out.push(rt.call_value(
                                cb.clone(),
                                JsValue::Undefined,
                                vec![item, JsValue::Number(i as f64)],
                            )?);
                        }
                    }
                    Ok(JsValue::Array(Rc::new(RefCell::new(out))))
                })),
                "filter" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    let mut out = Vec::new();
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            let keep = rt.call_value(
                                cb.clone(),
                                JsValue::Undefined,
                                vec![item.clone(), JsValue::Number(i as f64)],
                            )?;
                            if keep.is_truthy() {
                                out.push(item);
                            }
                        }
                    }
                    Ok(JsValue::Array(Rc::new(RefCell::new(out))))
                })),
                "forEach" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            rt.call_value(
                                cb.clone(),
                                JsValue::Undefined,
                                vec![item, JsValue::Number(i as f64)],
                            )?;
                        }
                    }
                    Ok(JsValue::Undefined)
                })),
                "reduce" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    let mut acc = args.get(1).cloned();
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            if let Some(cur) = acc {
                                acc = Some(rt.call_value(
                                    cb.clone(),
                                    JsValue::Undefined,
                                    vec![cur, item, JsValue::Number(i as f64)],
                                )?);
                            } else {
                                acc = Some(item);
                            }
                        }
                    }
                    Ok(acc.unwrap_or(JsValue::Undefined))
                })),
                "find" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            if rt
                                .call_value(
                                    cb.clone(),
                                    JsValue::Undefined,
                                    vec![item.clone(), JsValue::Number(i as f64)],
                                )?
                                .is_truthy()
                            {
                                return Ok(item);
                            }
                        }
                    }
                    Ok(JsValue::Undefined)
                })),
                "some" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            if rt
                                .call_value(
                                    cb.clone(),
                                    JsValue::Undefined,
                                    vec![item, JsValue::Number(i as f64)],
                                )?
                                .is_truthy()
                            {
                                return Ok(JsValue::Bool(true));
                            }
                        }
                    }
                    Ok(JsValue::Bool(false))
                })),
                "every" => JsValue::NativeFunc(Rc::new(|rt, this, args| {
                    let cb = args.first().cloned().unwrap_or(JsValue::Undefined);
                    if let JsValue::Array(a) = this {
                        let items = a.borrow().clone();
                        for (i, item) in items.into_iter().enumerate() {
                            if !rt
                                .call_value(
                                    cb.clone(),
                                    JsValue::Undefined,
                                    vec![item, JsValue::Number(i as f64)],
                                )?
                                .is_truthy()
                            {
                                return Ok(JsValue::Bool(false));
                            }
                        }
                    }
                    Ok(JsValue::Bool(true))
                })),
                "includes" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let needle = args.first().cloned().unwrap_or(JsValue::Undefined);
                    if let JsValue::Array(a) = this {
                        return Ok(JsValue::Bool(
                            a.borrow().iter().any(|x| strict_eq(x, &needle)),
                        ));
                    }
                    Ok(JsValue::Bool(false))
                })),
                "slice" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    if let JsValue::Array(a) = this {
                        let b = a.borrow();
                        let len = b.len() as i32;
                        let start = args.first().map(|v| v.to_number() as i32).unwrap_or(0);
                        let end = args.get(1).map(|v| v.to_number() as i32).unwrap_or(len);
                        let s = if start < 0 {
                            (len + start).max(0)
                        } else {
                            start.min(len)
                        } as usize;
                        let e = if end < 0 {
                            (len + end).max(0)
                        } else {
                            end.min(len)
                        } as usize;
                        let slice = if s < e { b[s..e].to_vec() } else { Vec::new() };
                        return Ok(JsValue::Array(Rc::new(RefCell::new(slice))));
                    }
                    Ok(JsValue::Array(Rc::new(RefCell::new(Vec::new()))))
                })),
                _ => JsValue::Undefined,
            },
            JsValue::String(s) => match prop {
                "length" => JsValue::Number(s.chars().count() as f64),
                "toUpperCase" => JsValue::NativeFunc(Rc::new(|_, this, _| {
                    Ok(JsValue::String(this.to_js_string().to_uppercase()))
                })),
                "toLowerCase" => JsValue::NativeFunc(Rc::new(|_, this, _| {
                    Ok(JsValue::String(this.to_js_string().to_lowercase()))
                })),
                "trim" => JsValue::NativeFunc(Rc::new(|_, this, _| {
                    Ok(JsValue::String(this.to_js_string().trim().to_owned()))
                })),
                "includes" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let needle = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(JsValue::Bool(this.to_js_string().contains(&needle)))
                })),
                "startsWith" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let needle = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(JsValue::Bool(this.to_js_string().starts_with(&needle)))
                })),
                "endsWith" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let needle = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(JsValue::Bool(this.to_js_string().ends_with(&needle)))
                })),
                "replace" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let from = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    let to = args.get(1).map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(JsValue::String(this.to_js_string().replacen(&from, &to, 1)))
                })),
                "replaceAll" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let from = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    let to = args.get(1).map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(JsValue::String(this.to_js_string().replace(&from, &to)))
                })),
                "indexOf" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let needle = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    let idx = this
                        .to_js_string()
                        .find(&needle)
                        .map(|i| i as f64)
                        .unwrap_or(-1.0);
                    Ok(JsValue::Number(idx))
                })),
                "split" => JsValue::NativeFunc(Rc::new(|_, this, args| {
                    let sep = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    let s = this.to_js_string();
                    let parts: Vec<JsValue> = if sep.is_empty() {
                        s.chars().map(|c| JsValue::String(c.to_string())).collect()
                    } else {
                        s.split(&sep)
                            .map(|p| JsValue::String(p.to_owned()))
                            .collect()
                    };
                    Ok(JsValue::Array(Rc::new(RefCell::new(parts))))
                })),
                _ => JsValue::Undefined,
            },
            _ => JsValue::Undefined,
        }
    }

    fn get_index(&self, obj: &JsValue, idx: &JsValue) -> JsValue {
        match obj {
            JsValue::Array(arr) => {
                let i = idx.to_number() as usize;
                arr.borrow().get(i).cloned().unwrap_or(JsValue::Undefined)
            }
            JsValue::Object(o) => o
                .borrow()
                .props
                .get(&idx.to_js_string())
                .cloned()
                .unwrap_or(JsValue::Undefined),
            JsValue::String(s) => {
                let i = idx.to_number() as usize;
                s.chars()
                    .nth(i)
                    .map(|c| JsValue::String(c.to_string()))
                    .unwrap_or(JsValue::Undefined)
            }
            _ => JsValue::Undefined,
        }
    }

    pub fn call_value(
        &mut self,
        callee: JsValue,
        this_val: JsValue,
        args: Vec<JsValue>,
    ) -> Result<JsValue, String> {
        match callee {
            JsValue::Function(func) => {
                let fn_env = Env::new(Some(func.env.clone()));
                for (i, param) in func.params.iter().enumerate() {
                    let val = args.get(i).cloned().unwrap_or(JsValue::Undefined);
                    fn_env.borrow_mut().define(param, val);
                }
                for stmt in &func.body {
                    let (cf, _) = self.exec_stmt(stmt, &fn_env, this_val.clone())?;
                    match cf {
                        ControlFlow::Return(v) => return Ok(v),
                        ControlFlow::Throw(v) => {
                            return Err(format!("Uncaught {}", v.to_js_string()))
                        }
                        _ => {}
                    }
                }
                Ok(JsValue::Undefined)
            }
            JsValue::NativeFunc(nf) => nf(self, this_val, args),
            _ => Err(format!("{:?} is not a function", callee)),
        }
    }
}

fn wrap_dom_node(node: &Node) -> JsValue {
    let mut obj = JsObject::default();
    if let Some(elem) = node.element_data() {
        obj.dom_id = elem.id().map(|s| s.to_owned());
        obj.dom_tag = Some(elem.tag_name.clone());
        obj.props.insert(
            "tagName".to_owned(),
            JsValue::String(elem.tag_name.to_uppercase()),
        );
        obj.props.insert(
            "id".to_owned(),
            JsValue::String(elem.id().unwrap_or("").to_owned()),
        );
        obj.props.insert(
            "className".to_owned(),
            JsValue::String(elem.get_attr("class").unwrap_or("").to_owned()),
        );
    }
    obj.props.insert(
        "textContent".to_owned(),
        JsValue::String(node.text_content()),
    );
    obj.props
        .insert("innerHTML".to_owned(), JsValue::String(node.inner_html()));
    JsValue::Object(Rc::new(RefCell::new(obj)))
}

impl JsValue {
    pub fn is_truthy(&self) -> bool {
        match self {
            JsValue::Undefined | JsValue::Null => false,
            JsValue::Bool(b) => *b,
            JsValue::Number(n) => *n != 0.0 && !n.is_nan(),
            JsValue::String(s) => !s.is_empty(),
            _ => true,
        }
    }

    pub fn to_number(&self) -> f64 {
        match self {
            JsValue::Undefined => f64::NAN,
            JsValue::Null => 0.0,
            JsValue::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            JsValue::Number(n) => *n,
            JsValue::String(s) => {
                s.trim()
                    .parse::<f64>()
                    .unwrap_or(if s.trim().is_empty() { 0.0 } else { f64::NAN })
            }
            _ => f64::NAN,
        }
    }

    pub fn to_js_string(&self) -> String {
        match self {
            JsValue::Undefined => "undefined".to_owned(),
            JsValue::Null => "null".to_owned(),
            JsValue::Bool(b) => {
                if *b {
                    "true".to_owned()
                } else {
                    "false".to_owned()
                }
            }
            JsValue::Number(n) => {
                if n.is_nan() {
                    "NaN".to_owned()
                } else if *n == (*n as i64) as f64 {
                    format!("{}", *n as i64)
                } else {
                    format!("{}", n)
                }
            }
            JsValue::String(s) => s.clone(),
            JsValue::Array(a) => {
                let parts: Vec<String> = a.borrow().iter().map(|v| v.to_js_string()).collect();
                parts.join(",")
            }
            JsValue::Object(_) => "[object Object]".to_owned(),
            JsValue::Function(_) | JsValue::NativeFunc(_) => "[Function]".to_owned(),
        }
    }

    pub fn to_json_string(&self) -> String {
        match self {
            JsValue::Undefined | JsValue::Function(_) | JsValue::NativeFunc(_) => "null".to_owned(),
            JsValue::Null => "null".to_owned(),
            JsValue::Bool(b) => {
                if *b {
                    "true".to_owned()
                } else {
                    "false".to_owned()
                }
            }
            JsValue::Number(_n) => self.to_js_string(),
            JsValue::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
            JsValue::Array(a) => {
                let parts: Vec<String> = a.borrow().iter().map(|v| v.to_json_string()).collect();
                format!("[{}]", parts.join(","))
            }
            JsValue::Object(o) => {
                let parts: Vec<String> = o
                    .borrow()
                    .props
                    .iter()
                    .map(|(k, v)| format!("\"{}\":{}", k, v.to_json_string()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }

    pub fn type_of(&self) -> &'static str {
        match self {
            JsValue::Undefined => "undefined",
            JsValue::Null => "object",
            JsValue::Bool(_) => "boolean",
            JsValue::Number(_) => "number",
            JsValue::String(_) => "string",
            JsValue::Function(_) | JsValue::NativeFunc(_) => "function",
            JsValue::Array(_) | JsValue::Object(_) => "object",
        }
    }
}

fn strict_eq(a: &JsValue, b: &JsValue) -> bool {
    match (a, b) {
        (JsValue::Undefined, JsValue::Undefined) => true,
        (JsValue::Null, JsValue::Null) => true,
        (JsValue::Bool(x), JsValue::Bool(y)) => x == y,
        (JsValue::Number(x), JsValue::Number(y)) => x == y,
        (JsValue::String(x), JsValue::String(y)) => x == y,
        _ => false,
    }
}

fn eval_binop(op: BinOp, l: JsValue, r: JsValue) -> Result<JsValue, String> {
    match op {
        BinOp::Add => match (&l, &r) {
            (JsValue::String(a), _) => Ok(JsValue::String(format!("{}{}", a, r.to_js_string()))),
            (_, JsValue::String(b)) => Ok(JsValue::String(format!("{}{}", l.to_js_string(), b))),
            _ => Ok(JsValue::Number(l.to_number() + r.to_number())),
        },
        BinOp::Sub => Ok(JsValue::Number(l.to_number() - r.to_number())),
        BinOp::Mul => Ok(JsValue::Number(l.to_number() * r.to_number())),
        BinOp::Div => Ok(JsValue::Number(l.to_number() / r.to_number())),
        BinOp::Mod => Ok(JsValue::Number(l.to_number() % r.to_number())),
        BinOp::Pow => Ok(JsValue::Number(pow_f64(
            l.to_number(),
            r.to_number() as i32,
        ))),
        BinOp::EqEq | BinOp::EqEqEq => Ok(JsValue::Bool(strict_eq(&l, &r))),
        BinOp::NotEq | BinOp::NotEqEq => Ok(JsValue::Bool(!strict_eq(&l, &r))),
        BinOp::Lt => Ok(JsValue::Bool(l.to_number() < r.to_number())),
        BinOp::Le => Ok(JsValue::Bool(l.to_number() <= r.to_number())),
        BinOp::Gt => Ok(JsValue::Bool(l.to_number() > r.to_number())),
        BinOp::Ge => Ok(JsValue::Bool(l.to_number() >= r.to_number())),
        BinOp::BitAnd => Ok(JsValue::Number(
            ((l.to_number() as i32) & (r.to_number() as i32)) as f64,
        )),
        BinOp::BitOr => Ok(JsValue::Number(
            ((l.to_number() as i32) | (r.to_number() as i32)) as f64,
        )),
        BinOp::BitXor => Ok(JsValue::Number(
            ((l.to_number() as i32) ^ (r.to_number() as i32)) as f64,
        )),
        BinOp::Shl => Ok(JsValue::Number(
            ((l.to_number() as i32) << (r.to_number() as u32 & 31)) as f64,
        )),
        BinOp::Shr => Ok(JsValue::Number(
            ((l.to_number() as i32) >> (r.to_number() as u32 & 31)) as f64,
        )),
        _ => Ok(JsValue::Bool(false)),
    }
}

fn floor_f64(x: f64) -> f64 {
    let i = x as i64;
    if (i as f64) > x {
        (i - 1) as f64
    } else {
        i as f64
    }
}

fn ceil_f64(x: f64) -> f64 {
    let i = x as i64;
    if (i as f64) < x {
        (i + 1) as f64
    } else {
        i as f64
    }
}

fn pow_f64(base: f64, exp: i32) -> f64 {
    if exp == 0 {
        return 1.0;
    }
    let mut res = 1.0;
    let abs_e = exp.unsigned_abs();
    for _ in 0..abs_e {
        res *= base;
    }
    if exp < 0 {
        1.0 / res
    } else {
        res
    }
}

impl JsRuntime {
    fn eval_template(
        &mut self,
        tpl: &str,
        env: &Rc<RefCell<Env>>,
        this_val: JsValue,
    ) -> Result<JsValue, String> {
        let mut out = String::new();
        let chars: Vec<char> = tpl.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
                i += 2;
                let mut depth = 1usize;
                let mut expr_src = String::new();
                while i < chars.len() && depth > 0 {
                    if chars[i] == '{' {
                        depth += 1;
                    } else if chars[i] == '}' {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    expr_src.push(chars[i]);
                    i += 1;
                }
                let tokens = crate::js::lexer::tokenize(&expr_src);
                let mut parser = crate::js::parser::Parser::new(tokens);
                if let Ok(expr) = parser.parse_expr() {
                    let val = self.eval_expr(&expr, env, this_val.clone())?;
                    out.push_str(&val.to_js_string());
                }
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        Ok(JsValue::String(out))
    }
}

fn make_resolved_promise(val: JsValue, ok: bool) -> JsValue {
    let mut obj = JsObject::default();
    obj.props
        .insert("__fulfilled__".to_owned(), JsValue::Bool(ok));
    obj.props.insert("__value__".to_owned(), val);
    obj.props.insert(
        "then".to_owned(),
        JsValue::NativeFunc(Rc::new(|rt, this, args| {
            if let JsValue::Object(o) = this {
                let (fulfilled, v) = {
                    let b = o.borrow();
                    let f = b
                        .props
                        .get("__fulfilled__")
                        .map(|x| x.is_truthy())
                        .unwrap_or(true);
                    let v = b
                        .props
                        .get("__value__")
                        .cloned()
                        .unwrap_or(JsValue::Undefined);
                    (f, v)
                };
                if fulfilled {
                    if let Some(cb) = args.first() {
                        let next = rt.call_value(cb.clone(), JsValue::Undefined, vec![v])?;
                        return Ok(make_resolved_promise(next, true));
                    }
                }
                return Ok(make_resolved_promise(v, fulfilled));
            }
            Ok(JsValue::Undefined)
        })),
    );
    obj.props.insert(
        "catch".to_owned(),
        JsValue::NativeFunc(Rc::new(|rt, this, args| {
            if let JsValue::Object(o) = this {
                let (fulfilled, v) = {
                    let b = o.borrow();
                    let f = b
                        .props
                        .get("__fulfilled__")
                        .map(|x| x.is_truthy())
                        .unwrap_or(true);
                    let v = b
                        .props
                        .get("__value__")
                        .cloned()
                        .unwrap_or(JsValue::Undefined);
                    (f, v)
                };
                if !fulfilled {
                    if let Some(cb) = args.first() {
                        let next = rt.call_value(cb.clone(), JsValue::Undefined, vec![v])?;
                        return Ok(make_resolved_promise(next, true));
                    }
                }
                return Ok(make_resolved_promise(v, fulfilled));
            }
            Ok(JsValue::Undefined)
        })),
    );
    JsValue::Object(Rc::new(RefCell::new(obj)))
}

/// Pure-Rust, `no_std + alloc` JSON parser for `JSON.parse`.
pub fn parse_json_str(src: &str) -> Option<JsValue> {
    let chars: Vec<char> = src.chars().collect();
    let mut pos = 0;
    let val = parse_json_val(&chars, &mut pos)?;
    skip_json_ws(&chars, &mut pos);
    Some(val)
}

fn skip_json_ws(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn parse_json_val(chars: &[char], pos: &mut usize) -> Option<JsValue> {
    skip_json_ws(chars, pos);
    let c = *chars.get(*pos)?;
    match c {
        'n' if chars[*pos..].starts_with(&['n', 'u', 'l', 'l']) => {
            *pos += 4;
            Some(JsValue::Null)
        }
        't' if chars[*pos..].starts_with(&['t', 'r', 'u', 'e']) => {
            *pos += 4;
            Some(JsValue::Bool(true))
        }
        'f' if chars[*pos..].starts_with(&['f', 'a', 'l', 's', 'e']) => {
            *pos += 5;
            Some(JsValue::Bool(false))
        }
        '"' => parse_json_string(chars, pos).map(JsValue::String),
        '[' => {
            *pos += 1;
            let mut arr = Vec::new();
            skip_json_ws(chars, pos);
            if chars.get(*pos) == Some(&']') {
                *pos += 1;
                return Some(JsValue::Array(Rc::new(RefCell::new(arr))));
            }
            loop {
                arr.push(parse_json_val(chars, pos)?);
                skip_json_ws(chars, pos);
                match chars.get(*pos) {
                    Some(&',') => *pos += 1,
                    Some(&']') => {
                        *pos += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(JsValue::Array(Rc::new(RefCell::new(arr))))
        }
        '{' => {
            *pos += 1;
            let mut obj = JsObject::default();
            skip_json_ws(chars, pos);
            if chars.get(*pos) == Some(&'}') {
                *pos += 1;
                return Some(JsValue::Object(Rc::new(RefCell::new(obj))));
            }
            loop {
                skip_json_ws(chars, pos);
                let key = parse_json_string(chars, pos)?;
                skip_json_ws(chars, pos);
                if chars.get(*pos) != Some(&':') {
                    return None;
                }
                *pos += 1;
                let val = parse_json_val(chars, pos)?;
                obj.props.insert(key, val);
                skip_json_ws(chars, pos);
                match chars.get(*pos) {
                    Some(&',') => *pos += 1,
                    Some(&'}') => {
                        *pos += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(JsValue::Object(Rc::new(RefCell::new(obj))))
        }
        '-' | '0'..='9' => {
            let start = *pos;
            if chars[*pos] == '-' {
                *pos += 1;
            }
            while *pos < chars.len()
                && (chars[*pos].is_ascii_digit()
                    || matches!(chars[*pos], '.' | 'e' | 'E' | '+' | '-'))
            {
                *pos += 1;
            }
            let s: String = chars[start..*pos].iter().collect();
            s.parse::<f64>().ok().map(JsValue::Number)
        }
        _ => None,
    }
}

fn parse_json_string(chars: &[char], pos: &mut usize) -> Option<String> {
    if chars.get(*pos) != Some(&'"') {
        return None;
    }
    *pos += 1;
    let mut s = String::new();
    while *pos < chars.len() {
        let c = chars[*pos];
        *pos += 1;
        if c == '"' {
            return Some(s);
        }
        if c == '\\' && *pos < chars.len() {
            let esc = chars[*pos];
            *pos += 1;
            match esc {
                'n' => s.push('\n'),
                'r' => s.push('\r'),
                't' => s.push('\t'),
                '\\' => s.push('\\'),
                '"' => s.push('"'),
                '/' => s.push('/'),
                other => s.push(other),
            }
        } else {
            s.push(c);
        }
    }
    None
}
