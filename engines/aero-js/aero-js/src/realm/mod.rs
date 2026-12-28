//! Realm: Global Object, Intrinsics, ShapeTable, AtomTable, Promises, Collections, and Native Registry.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::AtomicBool;
use hashbrown::HashMap;

use crate::heap::{GcHeap, GcKind, GcPtr, Trace, Tracer};
use crate::interp::Vm;
use crate::job::JobQueue;
use crate::module::ModuleRegistry;
use crate::object::{JsObject, ObjectKind, PropAttrs, ShapeTable};
use crate::regexp::CompiledRegExp;
use crate::string::AtomTable;
use crate::value::Value;

pub type NativeFnPtr = fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>;
pub type HostFnBox = Box<dyn FnMut(&mut Vm, Value, &[Value]) -> Result<Value, Value>>;

pub enum NativeCallable {
    Static(NativeFnPtr),
    StaticLeaf(NativeFnPtr),
    Host(HostFnBox),
}

#[derive(Clone)]
pub struct PromiseReaction {
    pub on_fulfilled: Value,
    pub on_rejected: Value,
    pub child_promise: u32,
}

#[derive(Clone)]
pub enum PromiseState {
    Pending,
    Fulfilled(Value),
    Rejected(Value),
}

pub struct PromiseRecord {
    pub state: PromiseState,
    pub reactions: Vec<PromiseReaction>,
}

pub struct GeneratorState {
    pub closure: GcPtr<crate::object::Closure>,
    pub regs: Vec<Value>,
    pub pc: usize,
    pub resume_dst: Option<u16>,
    pub upvalues: Vec<(u16, GcPtr<crate::object::Upvalue>)>,
    pub done: bool,
}

pub struct AsyncState {
    pub closure: GcPtr<crate::object::Closure>,
    pub regs: Vec<Value>,
    pub pc: usize,
    pub resume_dst: u16,
    pub try_handlers: Vec<(u32, u16)>,
    pub upvalues: Vec<(u16, GcPtr<crate::object::Upvalue>)>,
    pub result_promise: u32,
    pub done: bool,
}

pub struct Realm {
    pub global: GcPtr<JsObject>,
    pub object_proto: GcPtr<JsObject>,
    pub array_proto: GcPtr<JsObject>,
    pub function_proto: GcPtr<JsObject>,
    pub async_fn_proto: GcPtr<JsObject>,
    pub string_proto: GcPtr<JsObject>,
    pub number_proto: GcPtr<JsObject>,
    pub boolean_proto: GcPtr<JsObject>,
    pub bigint_proto: GcPtr<JsObject>,
    pub symbol_proto: GcPtr<JsObject>,
    pub error_proto: GcPtr<JsObject>,
    pub type_error_proto: GcPtr<JsObject>,
    pub range_error_proto: GcPtr<JsObject>,
    pub reference_error_proto: GcPtr<JsObject>,
    pub syntax_error_proto: GcPtr<JsObject>,
    pub eval_error_proto: GcPtr<JsObject>,
    pub uri_error_proto: GcPtr<JsObject>,
    pub promise_proto: GcPtr<JsObject>,
    pub map_proto: GcPtr<JsObject>,
    pub set_proto: GcPtr<JsObject>,
    pub weakmap_proto: GcPtr<JsObject>,
    pub weakset_proto: GcPtr<JsObject>,
    pub regexp_proto: GcPtr<JsObject>,
    pub date_proto: GcPtr<JsObject>,
    pub arraybuffer_proto: GcPtr<JsObject>,
    pub typedarray_proto: GcPtr<JsObject>,
    pub uint8array_proto: GcPtr<JsObject>,
    pub generator_proto: GcPtr<JsObject>,
    pub array_iter_proto: GcPtr<JsObject>,
    pub weakref_proto: GcPtr<JsObject>,
    pub shapes: ShapeTable,
    pub atoms: AtomTable,
    pub natives: Vec<NativeCallable>,
    pub native_meta: Vec<(u16, &'static str)>,
    pub native_is_ctor: Vec<bool>,
    pub host_data: Vec<Box<dyn core::any::Any>>,
    pub generators: Vec<GeneratorState>,
    pub async_frames: Vec<AsyncState>,
    pub buffers: Vec<Vec<u8>>,
    pub detached_buffers: hashbrown::HashSet<u32>,
    pub resizable_buffers: hashbrown::HashMap<u32, usize>,
    pub promises: Vec<PromiseRecord>,
    pub maps: Vec<Vec<(Value, Value)>>,
    pub map_buckets: Vec<hashbrown::HashTable<(u64, u32)>>,
    pub sets: Vec<Vec<Value>>,
    pub set_buckets: Vec<hashbrown::HashTable<(u64, u32)>>,
    pub weak_maps: Vec<hashbrown::HashMap<u64, Value>>,
    pub weak_sets: Vec<hashbrown::HashSet<u64>>,
    pub regexps: Vec<CompiledRegExp>,
    pub rng_state: u64,
    pub jobs: JobQueue,
    pub modules: ModuleRegistry,
    pub next_symbol_id: u32,
    pub sym_to_primitive: Value,
    pub symbol_registry: HashMap<String, u32>,
    pub symbol_descriptions: HashMap<u32, String>,
    pub console_output: Vec<String>,
}

impl Trace for Realm {
    fn trace(&self, tracer: &mut Tracer) {
        tracer.mark_ptr(self.global);
        tracer.mark_ptr(self.object_proto);
        tracer.mark_ptr(self.array_proto);
        tracer.mark_ptr(self.function_proto);
        tracer.mark_ptr(self.async_fn_proto);
        tracer.mark_ptr(self.string_proto);
        tracer.mark_ptr(self.number_proto);
        tracer.mark_ptr(self.boolean_proto);
        tracer.mark_ptr(self.bigint_proto);
        tracer.mark_ptr(self.symbol_proto);
        tracer.mark_ptr(self.error_proto);
        tracer.mark_ptr(self.type_error_proto);
        tracer.mark_ptr(self.range_error_proto);
        tracer.mark_ptr(self.reference_error_proto);
        tracer.mark_ptr(self.syntax_error_proto);
        tracer.mark_ptr(self.promise_proto);
        tracer.mark_ptr(self.map_proto);
        tracer.mark_ptr(self.set_proto);
        tracer.mark_ptr(self.weakmap_proto);
        tracer.mark_ptr(self.weakset_proto);
        tracer.mark_ptr(self.regexp_proto);
        tracer.mark_ptr(self.date_proto);
        for p in &self.promises {
            match p.state {
                PromiseState::Fulfilled(v) | PromiseState::Rejected(v) => tracer.mark_value(v),
                PromiseState::Pending => {}
            }
            for r in &p.reactions {
                tracer.mark_value(r.on_fulfilled);
                tracer.mark_value(r.on_rejected);
            }
        }
        for m in &self.maps {
            for &(k, v) in m {
                tracer.mark_value(k);
                tracer.mark_value(v);
            }
        }
        for s in &self.sets {
            for &v in s {
                tracer.mark_value(v);
            }
        }
        for wm in &self.weak_maps {
            for (_, &v) in wm {
                tracer.mark_value(v);
            }
        }
        for ns in self.modules.list_namespaces() {
            tracer.mark_ptr(ns);
        }
        for job in self.jobs.iter() {
            tracer.mark_value(job.callback);
            tracer.mark_value(job.this_arg);
            for &arg in &job.args {
                tracer.mark_value(arg);
            }
        }
    }
}

impl Realm {
    pub fn new(heap: &mut GcHeap) -> Self {
        let shapes = ShapeTable::new();
        let atoms = AtomTable::new();
        let root_shape = shapes.root();

        let object_proto = heap.alloc(GcKind::Object, JsObject::new(root_shape, None, ObjectKind::Ordinary));
        let mut natives: Vec<NativeCallable> = Vec::new();
        let mut native_meta: Vec<(u16, &'static str)> = Vec::new();
        let mut native_is_ctor: Vec<bool> = Vec::new();
        let fp_id = natives.len() as u32;
        natives.push(NativeCallable::Static(|_, _, _| Ok(Value::UNDEFINED)));
        native_meta.push((0, ""));
        native_is_ctor.push(false);
        let function_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Native(fp_id)),
        );
        let async_fn_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(function_proto), ObjectKind::Ordinary),
        );
        let array_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let string_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let number_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let boolean_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let bigint_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let symbol_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let type_error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(error_proto), ObjectKind::Ordinary),
        );
        let range_error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(error_proto), ObjectKind::Ordinary),
        );
        let reference_error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(error_proto), ObjectKind::Ordinary),
        );
        let syntax_error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(error_proto), ObjectKind::Ordinary),
        );
        let promise_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let map_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let set_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let weakmap_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let weakset_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let regexp_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let date_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let arraybuffer_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let typedarray_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let uint8array_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(typedarray_proto), ObjectKind::Ordinary),
        );
        let eval_error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(error_proto), ObjectKind::Ordinary),
        );
        let uri_error_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(error_proto), ObjectKind::Ordinary),
        );
        let generator_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let array_iter_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let weakref_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let global = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );

        let mut realm = Self {
            global,
            object_proto,
            array_proto,
            function_proto,
            async_fn_proto,
            string_proto,
            number_proto,
            boolean_proto,
            bigint_proto,
            symbol_proto,
            error_proto,
            type_error_proto,
            range_error_proto,
            reference_error_proto,
            syntax_error_proto,
            eval_error_proto,
            uri_error_proto,
            promise_proto,
            map_proto,
            set_proto,
            weakmap_proto,
            weakset_proto,
            regexp_proto,
            date_proto,
            arraybuffer_proto,
            typedarray_proto,
            uint8array_proto,
            generator_proto,
            array_iter_proto,
            weakref_proto,
            shapes,
            atoms,
            natives,
            native_meta,
            native_is_ctor,
            host_data: Vec::new(),
            generators: Vec::new(),
            async_frames: Vec::new(),
            buffers: Vec::new(),
            detached_buffers: hashbrown::HashSet::new(),
            resizable_buffers: hashbrown::HashMap::new(),
            promises: Vec::new(),
            maps: Vec::new(),
            map_buckets: Vec::new(),
            sets: Vec::new(),
            set_buckets: Vec::new(),
            weak_maps: Vec::new(),
            weak_sets: Vec::new(),
            regexps: Vec::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
            jobs: JobQueue::new(),
            modules: ModuleRegistry::new(),
            next_symbol_id: 1,
            sym_to_primitive: Value::UNDEFINED,
            symbol_registry: HashMap::new(),
            symbol_descriptions: HashMap::new(),
            console_output: Vec::new(),
        };

        crate::builtins::install_builtins(&mut realm, heap);
        realm
    }

    pub fn register_native(&mut self, heap: &mut GcHeap, f: NativeFnPtr) -> GcPtr<JsObject> {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::Static(f));
        self.native_meta.push((0, ""));
        self.native_is_ctor.push(false);
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
    }

    pub fn register_native_fn(
        &mut self,
        heap: &mut GcHeap,
        f: NativeFnPtr,
        name: &'static str,
        arity: u16,
    ) -> GcPtr<JsObject> {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::Static(f));
        self.native_meta.push((arity, name));
        self.native_is_ctor.push(false);
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
    }

    pub fn register_native_leaf_fn(
        &mut self,
        heap: &mut GcHeap,
        f: NativeFnPtr,
        name: &'static str,
        arity: u16,
    ) -> GcPtr<JsObject> {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::StaticLeaf(f));
        self.native_meta.push((arity, name));
        self.native_is_ctor.push(false);
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
    }

    pub fn register_native_ctor(
        &mut self,
        heap: &mut GcHeap,
        f: NativeFnPtr,
        name: &'static str,
        arity: u16,
    ) -> GcPtr<JsObject> {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::Static(f));
        self.native_meta.push((arity, name));
        self.native_is_ctor.push(true);
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
    }

    pub fn register_host<F>(&mut self, heap: &mut GcHeap, f: F) -> GcPtr<JsObject>
    where
        F: FnMut(&mut Vm, Value, &[Value]) -> Result<Value, Value> + 'static,
    {
        self.register_host_arity(heap, 0, f)
    }

    pub fn register_host_arity<F>(&mut self, heap: &mut GcHeap, arity: u16, f: F) -> GcPtr<JsObject>
    where
        F: FnMut(&mut Vm, Value, &[Value]) -> Result<Value, Value> + 'static,
    {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::Host(Box::new(f)));
        self.native_meta.push((arity, ""));
        self.native_is_ctor.push(false);
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
    }

    pub fn alloc_symbol(&mut self, desc: Option<&str>) -> Value {
        let id = self.next_symbol_id;
        self.next_symbol_id += 1;
        if let Some(d) = desc {
            self.symbol_descriptions.insert(id, String::from(d));
        }
        Value::from_symbol(id)
    }

    pub fn set_prop_on(&mut self, mut obj: GcPtr<JsObject>, name: &str, val: Value) {
        let atom = self.atoms.intern(name);
        let (new_shape, slot) = self.shapes.transition_add(obj.shape, atom, PropAttrs::DEFAULT);
        obj.shape = new_shape;
        let idx = slot as usize;
        if idx >= obj.slots.len() {
            obj.slots.resize(idx + 1, Value::UNDEFINED);
        }
        obj.slots[idx] = val;
    }

    pub fn define_prop_with_attrs(
        &mut self,
        mut obj: GcPtr<JsObject>,
        name: &str,
        val: Option<Value>,
        attrs: PropAttrs,
    ) {
        let atom = self.atoms.intern(name);
        let (new_shape, slot) = self.shapes.define_prop(obj.shape, atom, attrs);
        obj.shape = new_shape;
        let idx = slot as usize;
        if idx >= obj.slots.len() {
            obj.slots.resize(idx + 1, Value::UNDEFINED);
        }
        if let Some(v) = val {
            obj.slots[idx] = v;
        }
    }

    pub fn define_accessor_on(
        &mut self,
        mut obj: GcPtr<JsObject>,
        name: &str,
        getter: Value,
        setter: Value,
    ) {
        let atom = self.atoms.intern(name);
        let (prev_g, prev_s) = obj
            .accessors
            .get(&atom)
            .copied()
            .unwrap_or((Value::UNDEFINED, Value::UNDEFINED));
        let g = if getter.is_undefined() { prev_g } else { getter };
        let s = if setter.is_undefined() { prev_s } else { setter };
        obj.has_accessors = 1;
        obj.accessors.insert(atom, (g, s));
    }

    pub fn set_global(&mut self, name: &str, val: Value) {
        let g = self.global;
        self.define_prop_with_attrs(g, name, Some(val), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }

    pub fn get_prop_on(&self, obj: GcPtr<JsObject>, name_id: crate::string::AtomId) -> Option<Value> {
        let mut cur = Some(obj);
        while let Some(o) = cur {
            if let Some((slot, _)) = self.shapes.lookup(o.shape, name_id) {
                return Some(o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
            }
            cur = o.prototype;
        }
        None
    }
}

pub struct RuntimeLimits {
    pub max_frames: usize,
    pub max_regs: usize,
    pub max_heap_bytes: usize,
    pub max_steps: u64,
    pub max_wall_ms: u64,
    pub interrupt: alloc::sync::Arc<AtomicBool>,
}

impl Default for RuntimeLimits {
    fn default() -> Self {
        Self {
            max_frames: 1024,
            max_regs: 1_048_576,
            max_heap_bytes: 512 * 1024 * 1024,
            max_steps: 0,
            max_wall_ms: 0,
            interrupt: alloc::sync::Arc::new(AtomicBool::new(false)),
        }
    }
}
