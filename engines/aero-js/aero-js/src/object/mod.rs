//! Shapes (Hidden Classes), Property Attributes, and `JsObject`.

use alloc::vec::Vec;
use bitflags::bitflags;
use hashbrown::HashMap;

use crate::heap::{GcPtr, Trace, Tracer};
use crate::string::AtomId;
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeId(pub u32);

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct PropAttrs: u8 {
        const WRITABLE     = 0b0001;
        const ENUMERABLE   = 0b0010;
        const CONFIGURABLE = 0b0100;
        const ACCESSOR     = 0b1000;
        const DEFAULT      = Self::WRITABLE.bits() | Self::ENUMERABLE.bits() | Self::CONFIGURABLE.bits();
    }
}

pub struct Shape {
    pub id: ShapeId,
    pub parent: Option<ShapeId>,
    pub slots: HashMap<AtomId, (u32, PropAttrs)>,
    pub slot_order: Vec<AtomId>,
    pub transitions: HashMap<(AtomId, PropAttrs), ShapeId>,
    pub is_unique: bool,
}

pub struct ShapeTable {
    shapes: Vec<Shape>,
}

impl Default for ShapeTable {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapeTable {
    pub fn new() -> Self {
        let root = Shape {
            id: ShapeId(0),
            parent: None,
            slots: HashMap::new(),
            slot_order: Vec::new(),
            transitions: HashMap::new(),
            is_unique: false,
        };
        Self { shapes: alloc::vec![root] }
    }

    pub fn root(&self) -> ShapeId {
        ShapeId(0)
    }

    #[inline(always)]
    pub fn get(&self, id: ShapeId) -> &Shape {
        &self.shapes[id.0 as usize]
    }

    #[inline(always)]
    pub fn lookup(&self, id: ShapeId, name: AtomId) -> Option<(u32, PropAttrs)> {
        self.get(id).slots.get(&name).copied()
    }

    pub fn transition_add(&mut self, id: ShapeId, name: AtomId, attrs: PropAttrs) -> (ShapeId, u32) {
        if let Some((slot, _)) = self.get(id).slots.get(&name).copied() {
            return (id, slot);
        }
        if self.get(id).is_unique {
            let sh = &mut self.shapes[id.0 as usize];
            let slot = sh.slot_order.len() as u32;
            sh.slots.insert(name, (slot, attrs));
            sh.slot_order.push(name);
            return (id, slot);
        }
        if let Some(&next_id) = self.get(id).transitions.get(&(name, attrs)) {
            let slot = self.get(next_id).slots[&name].0;
            return (next_id, slot);
        }
        let next_id = ShapeId(self.shapes.len() as u32);
        let mut slots = self.get(id).slots.clone();
        let mut slot_order = self.get(id).slot_order.clone();
        let slot = slot_order.len() as u32;
        slots.insert(name, (slot, attrs));
        slot_order.push(name);
        let make_unique = slot_order.len() >= 64;
        self.shapes.push(Shape {
            id: next_id,
            parent: Some(id),
            slots,
            slot_order,
            transitions: HashMap::new(),
            is_unique: make_unique,
        });
        if !make_unique {
            self.shapes[id.0 as usize]
                .transitions
                .insert((name, attrs), next_id);
        }
        (next_id, slot)
    }

    /// Define or reconfigure a property with explicit attributes, creating a new shape if attributes changed.
    pub fn define_prop(&mut self, id: ShapeId, name: AtomId, attrs: PropAttrs) -> (ShapeId, u32) {
        if let Some((slot, existing_attrs)) = self.get(id).slots.get(&name).copied() {
            if existing_attrs == attrs {
                return (id, slot);
            }
            if let Some(&next_id) = self.get(id).transitions.get(&(name, attrs)) {
                return (next_id, slot);
            }
            let next_id = ShapeId(self.shapes.len() as u32);
            let mut slots = self.get(id).slots.clone();
            let slot_order = self.get(id).slot_order.clone();
            slots.insert(name, (slot, attrs));
            self.shapes.push(Shape {
                id: next_id,
                parent: Some(id),
                slots,
                slot_order,
                transitions: HashMap::new(),
                is_unique: false,
            });
            self.shapes[id.0 as usize]
                .transitions
                .insert((name, attrs), next_id);
            return (next_id, slot);
        }
        self.transition_add(id, name, attrs)
    }

    /// Remove a property from a shape, returning the new shape and the removed slot index.
    pub fn remove_prop(&mut self, id: ShapeId, name: AtomId) -> Option<(ShapeId, usize)> {
        let (removed_slot, _) = self.get(id).slots.get(&name).copied()?;
        let next_id = ShapeId(self.shapes.len() as u32);
        let mut slot_order = self.get(id).slot_order.clone();
        slot_order.remove(removed_slot as usize);
        let mut slots = HashMap::new();
        for (idx, &atom) in slot_order.iter().enumerate() {
            let (_, attrs) = self.get(id).slots[&atom];
            slots.insert(atom, (idx as u32, attrs));
        }
        self.shapes.push(Shape {
            id: next_id,
            parent: Some(id),
            slots,
            slot_order,
            transitions: HashMap::new(),
            is_unique: false,
        });
        Some((next_id, removed_slot as usize))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedArrayKind {
    Int8,
    Uint8,
    Uint8Clamped,
    Int16,
    Uint16,
    Int32,
    Uint32,
    Float16,
    Float32,
    Float64,
    BigInt64,
    BigUint64,
}

impl TypedArrayKind {
    pub const fn elem_size(self) -> usize {
        match self {
            Self::Int8 | Self::Uint8 | Self::Uint8Clamped => 1,
            Self::Int16 | Self::Uint16 | Self::Float16 => 2,
            Self::Int32 | Self::Uint32 | Self::Float32 => 4,
            Self::Float64 | Self::BigInt64 | Self::BigUint64 => 8,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Int8 => "Int8Array",
            Self::Uint8 => "Uint8Array",
            Self::Uint8Clamped => "Uint8ClampedArray",
            Self::Int16 => "Int16Array",
            Self::Uint16 => "Uint16Array",
            Self::Int32 => "Int32Array",
            Self::Uint32 => "Uint32Array",
            Self::Float16 => "Float16Array",
            Self::Float32 => "Float32Array",
            Self::Float64 => "Float64Array",
            Self::BigInt64 => "BigInt64Array",
            Self::BigUint64 => "BigUint64Array",
        }
    }

    pub const fn is_bigint(self) -> bool {
        matches!(self, Self::BigInt64 | Self::BigUint64)
    }
}

#[derive(Clone, Copy)]
pub enum ObjectKind {
    Ordinary,
    Array,
    ArrayBuffer(u32),
    TypedArray {
        buf_id: u32,
        kind: TypedArrayKind,
        byte_offset: usize,
        len: usize,
    },
    DataView {
        buf_id: u32,
        byte_offset: usize,
        byte_length: usize,
    },
    Function(GcPtr<Closure>),
    Native(u32),
    BoundFunction {
        target: Value,
        this_arg: Value,
    },
    Error,
    Promise(u32),
    Map(u32),
    Set(u32),
    WeakMap(u32),
    WeakSet(u32),
    RegExp(u32),
    Date(f64),
    HostData(u32),
    WeakRef(u64),
    Generator(u32),
    Proxy {
        target: Value,
        handler: Value,
    },
}

pub struct Upvalue {
    pub location: Option<usize>,
    pub closed: Value,
}

impl Trace for Upvalue {
    fn trace(&self, tracer: &mut Tracer) {
        tracer.mark_value(self.closed);
    }
}

pub struct Closure {
    pub code: GcPtr<crate::bytecode::CodeBlock>,
    pub upvalues: Vec<GcPtr<Upvalue>>,
}

impl Trace for Closure {
    fn trace(&self, tracer: &mut Tracer) {
        tracer.mark_ptr(self.code);
        for &uv in &self.upvalues {
            tracer.mark_ptr(uv);
        }
    }
}

pub struct JsObject {
    pub shape: ShapeId,
    pub slots: Vec<Value>,
    pub elements: Vec<Value>,
    pub accessors: HashMap<AtomId, (Value, Value)>,
    pub symbol_props: HashMap<u32, Value>,
    pub prototype: Option<GcPtr<JsObject>>,
    pub kind: ObjectKind,
    pub extensible: bool,
    pub deleted_virtual: u8,
    pub has_accessors: u8,
}

impl Trace for JsObject {
    fn trace(&self, tracer: &mut Tracer) {
        for &v in &self.slots {
            tracer.mark_value(v);
        }
        for &v in &self.elements {
            tracer.mark_value(v);
        }
        for &(g, s) in self.accessors.values() {
            tracer.mark_value(g);
            tracer.mark_value(s);
        }
        for &v in self.symbol_props.values() {
            tracer.mark_value(v);
        }
        if let Some(p) = self.prototype {
            tracer.mark_ptr(p);
        }
        match self.kind {
            ObjectKind::Function(cl) => tracer.mark_ptr(cl),
            ObjectKind::BoundFunction { target, this_arg } => {
                tracer.mark_value(target);
                tracer.mark_value(this_arg);
            }
            ObjectKind::Proxy { target, handler } => {
                tracer.mark_value(target);
                tracer.mark_value(handler);
            }
            _ => {}
        }
    }
}

impl JsObject {
    pub fn new(shape: ShapeId, prototype: Option<GcPtr<JsObject>>, kind: ObjectKind) -> Self {
        Self {
            shape,
            slots: Vec::new(),
            elements: Vec::new(),
            accessors: HashMap::new(),
            symbol_props: HashMap::new(),
            prototype,
            kind,
            extensible: true,
            deleted_virtual: 0,
            has_accessors: 0,
        }
    }
}
