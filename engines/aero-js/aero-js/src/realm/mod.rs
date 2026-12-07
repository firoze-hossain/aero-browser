//! Realm: Global Object, Intrinsics, ShapeTable, AtomTable, and Native Registry.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::AtomicBool;

use crate::heap::{GcHeap, GcKind, GcPtr, Trace, Tracer};
use crate::interp::Vm;
use crate::object::{JsObject, ObjectKind, PropAttrs, ShapeTable};
use crate::string::AtomTable;
use crate::value::Value;

pub type NativeFnPtr = fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>;
pub type HostFnBox = Box<dyn FnMut(&mut Vm, Value, &[Value]) -> Result<Value, Value>>;

pub enum NativeCallable {
    Static(NativeFnPtr),
    Host(HostFnBox),
}

pub struct Realm {
    pub global: GcPtr<JsObject>,
    pub object_proto: GcPtr<JsObject>,
    pub array_proto: GcPtr<JsObject>,
    pub function_proto: GcPtr<JsObject>,
    pub string_proto: GcPtr<JsObject>,
    pub error_proto: GcPtr<JsObject>,
    pub shapes: ShapeTable,
    pub atoms: AtomTable,
    pub natives: Vec<NativeCallable>,
    pub console_output: Vec<String>,
}

impl Trace for Realm {
    fn trace(&self, tracer: &mut Tracer) {
        tracer.mark_ptr(self.global);
        tracer.mark_ptr(self.object_proto);
        tracer.mark_ptr(self.array_proto);
        tracer.mark_ptr(self.function_proto);
        tracer.mark_ptr(self.string_proto);
        tracer.mark_ptr(self.error_proto);
    }
}

impl Realm {
    pub fn new(heap: &mut GcHeap) -> Self {
        let shapes = ShapeTable::new();
        let atoms = AtomTable::new();
        let root_shape = shapes.root();

        let object_proto = heap.alloc(GcKind::Object, JsObject::new(root_shape, None, ObjectKind::Ordinary));
        let function_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let array_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let string_proto = heap.alloc(
            GcKind::Object,
            JsObject::new(root_shape, Some(object_proto), ObjectKind::Ordinary),
        );
        let error_proto = heap.alloc(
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
            string_proto,
            error_proto,
            shapes,
            atoms,
            natives: Vec::new(),
            console_output: Vec::new(),
        };

        crate::builtins::install_builtins(&mut realm, heap);
        realm
    }

    pub fn register_native(&mut self, heap: &mut GcHeap, f: NativeFnPtr) -> GcPtr<JsObject> {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::Static(f));
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
    }

    pub fn register_host<F>(&mut self, heap: &mut GcHeap, f: F) -> GcPtr<JsObject>
    where
        F: FnMut(&mut Vm, Value, &[Value]) -> Result<Value, Value> + 'static,
    {
        let id = self.natives.len() as u32;
        self.natives.push(NativeCallable::Host(Box::new(f)));
        heap.alloc(
            GcKind::Object,
            JsObject::new(self.shapes.root(), Some(self.function_proto), ObjectKind::Native(id)),
        )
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

    pub fn set_global(&mut self, name: &str, val: Value) {
        let g = self.global;
        self.set_prop_on(g, name, val);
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
    pub interrupt: AtomicBool,
}

impl Default for RuntimeLimits {
    fn default() -> Self {
        Self {
            max_frames: 4096,
            max_regs: 1_048_576,
            max_heap_bytes: 256 * 1024 * 1024,
            interrupt: AtomicBool::new(false),
        }
    }
}
