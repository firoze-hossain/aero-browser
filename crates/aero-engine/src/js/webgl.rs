//! # Pure-Rust WebGL 1/2 3D Software Rasterizer & GLSL ES Shader Engine
//!
//! Provides real vertex/fragment shader evaluation, `WebGLBuffer` vertex/index
//! binding, `mat4`/`vec4` transforms, perspective-correct triangle rasterization,
//! Z-buffer depth testing, `readPixels`, and `canvas.toDataURL` integration.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use boa_engine::object::builtins::{JsArray, JsArrayBuffer, JsUint8Array};
use boa_engine::object::FunctionObjectBuilder;
use boa_engine::{js_string, Context, JsObject, JsValue, NativeFunction};

#[derive(Clone, Debug)]
pub enum UniformVal {
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Mat4([f32; 16]),
}

impl UniformVal {
    fn as_vec4(&self) -> [f32; 4] {
        match *self {
            UniformVal::Float(x) => [x, 0.0, 0.0, 1.0],
            UniformVal::Vec2(v) => [v[0], v[1], 0.0, 1.0],
            UniformVal::Vec3(v) => [v[0], v[1], v[2], 1.0],
            UniformVal::Vec4(v) => v,
            UniformVal::Mat4(m) => [m[0], m[1], m[2], m[3]],
        }
    }
}

#[derive(Clone, Debug)]
struct ShaderObj {
    kind: u32,
    source: String,
}

#[derive(Clone, Debug, Default)]
struct ProgramObj {
    vs_source: String,
    fs_source: String,
    attribs: Vec<String>,
    uniforms: BTreeMap<String, UniformVal>,
}

#[derive(Clone, Debug, Default)]
struct VertexAttrib {
    buffer_id: usize,
    size: usize,
    stride: usize,
    offset: usize,
    enabled: bool,
}

pub struct WebGlState {
    pub width: usize,
    pub height: usize,
    pub is_gl2: bool,
    pub color_buf: Vec<u8>, // top-down RGBA8 (matches HTMLCanvasElement & PNG)
    pub depth_buf: Vec<f32>,
    pub clear_color: [f32; 4],
    pub clear_depth: f32,
    pub depth_test: bool,
    pub vp: (i32, i32, i32, i32),
    buffers: Vec<Vec<u8>>,
    array_buffer: Option<usize>,
    element_buffer: Option<usize>,
    shaders: Vec<ShaderObj>,
    programs: Vec<ProgramObj>,
    current_program: Option<usize>,
    attribs: BTreeMap<usize, VertexAttrib>,
}

impl WebGlState {
    pub fn new(width: usize, height: usize, is_gl2: bool) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            is_gl2,
            color_buf: vec![0u8; w * h * 4],
            depth_buf: vec![1.0f32; w * h],
            clear_color: [0.0, 0.0, 0.0, 0.0],
            clear_depth: 1.0,
            depth_test: false,
            vp: (0, 0, w as i32, h as i32),
            buffers: Vec::new(),
            array_buffer: None,
            element_buffer: None,
            shaders: Vec::new(),
            programs: Vec::new(),
            current_program: None,
            attribs: BTreeMap::new(),
        }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        let w = w.max(1);
        let h = h.max(1);
        if w != self.width || h != self.height {
            self.width = w;
            self.height = h;
            self.color_buf = vec![0u8; w * h * 4];
            self.depth_buf = vec![1.0f32; w * h];
            self.vp = (0, 0, w as i32, h as i32);
        }
    }

    pub fn clear(&mut self, mask: u32) {
        if mask & 0x4000 != 0 {
            let r = (self.clear_color[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = (self.clear_color[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = (self.clear_color[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            let a = (self.clear_color[3].clamp(0.0, 1.0) * 255.0).round() as u8;
            for px in self.color_buf.as_chunks_mut::<4>().0 {
                px[0] = r;
                px[1] = g;
                px[2] = b;
                px[3] = a;
            }
        }
        if mask & 0x0100 != 0 {
            self.depth_buf.fill(self.clear_depth);
        }
    }

    fn read_attrib(&self, loc: usize, v_idx: usize) -> [f32; 4] {
        let Some(attr) = self.attribs.get(&loc) else {
            return [0.0, 0.0, 0.0, 1.0];
        };
        if !attr.enabled {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let Some(buf) = self.buffers.get(attr.buffer_id) else {
            return [0.0, 0.0, 0.0, 1.0];
        };
        let stride = if attr.stride == 0 {
            attr.size * 4
        } else {
            attr.stride
        };
        let base = attr.offset + v_idx * stride;
        let mut out = [0.0f32, 0.0, 0.0, 1.0];
        let count = attr.size.min(4);
        for (i, slot) in out.iter_mut().enumerate().take(count) {
            let p = base + i * 4;
            if p + 4 <= buf.len() {
                *slot = f32::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3]]);
            }
        }
        out
    }

    pub fn draw_arrays(&mut self, mode: u32, first: usize, count: usize) {
        let indices: Vec<usize> = (first..first + count).collect();
        self.draw_indexed_verts(mode, &indices);
    }

    pub fn draw_elements(&mut self, mode: u32, count: usize, ty: u32, offset: usize) {
        let Some(eb_id) = self.element_buffer else {
            return;
        };
        let Some(buf) = self.buffers.get(eb_id) else {
            return;
        };
        let mut indices = Vec::with_capacity(count);
        if ty == 0x1405 {
            // UNSIGNED_INT
            for i in 0..count {
                let p = offset + i * 4;
                if p + 4 <= buf.len() {
                    indices.push(
                        u32::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3]]) as usize,
                    );
                }
            }
        } else {
            // UNSIGNED_SHORT (0x1403) or UNSIGNED_BYTE (0x1401)
            let step = if ty == 0x1401 { 1 } else { 2 };
            for i in 0..count {
                let p = offset + i * step;
                if step == 1 && p < buf.len() {
                    indices.push(buf[p] as usize);
                } else if p + 2 <= buf.len() {
                    indices.push(u16::from_le_bytes([buf[p], buf[p + 1]]) as usize);
                }
            }
        }
        self.draw_indexed_verts(mode, &indices);
    }

    fn draw_indexed_verts(&mut self, mode: u32, indices: &[usize]) {
        let Some(prog_id) = self.current_program else {
            return;
        };
        let Some(prog) = self.programs.get(prog_id).cloned() else {
            return;
        };
        let vs_stmts = parse_shader_stmts(&prog.vs_source);
        let fs_stmts = parse_shader_stmts(&prog.fs_source);

        let mut shaded: Vec<([f32; 4], BTreeMap<String, UniformVal>)> =
            Vec::with_capacity(indices.len());
        for &vi in indices {
            let mut vars: BTreeMap<String, UniformVal> = prog.uniforms.clone();
            for (loc, name) in prog.attribs.iter().enumerate() {
                vars.insert(name.clone(), UniformVal::Vec4(self.read_attrib(loc, vi)));
            }
            vars.insert(
                "gl_Position".to_owned(),
                UniformVal::Vec4([0.0, 0.0, 0.0, 1.0]),
            );
            eval_stmts(&vs_stmts, &mut vars);
            let pos = vars
                .get("gl_Position")
                .map(|v| v.as_vec4())
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            shaded.push((pos, vars));
        }

        // TRIANGLES (4) or TRIANGLE_STRIP (5)
        let tri_step = if mode == 5 { 1 } else { 3 };
        let limit = if mode == 5 {
            shaded.len().saturating_sub(2)
        } else {
            shaded.len() / 3 * 3
        };
        let mut i = 0usize;
        while i < limit {
            let (i0, i1, i2) = if mode == 5 {
                if i.is_multiple_of(2) {
                    (i, i + 1, i + 2)
                } else {
                    (i + 1, i, i + 2)
                }
            } else {
                (i, i + 1, i + 2)
            };
            if i2 < shaded.len() {
                self.rasterize_triangle(
                    &shaded[i0],
                    &shaded[i1],
                    &shaded[i2],
                    &prog.uniforms,
                    &fs_stmts,
                );
            }
            i += tri_step;
        }
    }

    fn rasterize_triangle(
        &mut self,
        v0: &([f32; 4], BTreeMap<String, UniformVal>),
        v1: &([f32; 4], BTreeMap<String, UniformVal>),
        v2: &([f32; 4], BTreeMap<String, UniformVal>),
        uniforms: &BTreeMap<String, UniformVal>,
        fs_stmts: &[ShaderStmt],
    ) {
        let w0 = if v0.0[3].abs() < 1e-6 { 1.0 } else { v0.0[3] };
        let w1 = if v1.0[3].abs() < 1e-6 { 1.0 } else { v1.0[3] };
        let w2 = if v2.0[3].abs() < 1e-6 { 1.0 } else { v2.0[3] };
        let inv_w = [1.0 / w0, 1.0 / w1, 1.0 / w2];

        let (vx, vy, vw, vh) = self.vp;
        let to_screen = |p: [f32; 4], iw: f32| -> [f32; 3] {
            let ndc_x = p[0] * iw;
            let ndc_y = p[1] * iw;
            let ndc_z = p[2] * iw;
            let sx = vx as f32 + (ndc_x + 1.0) * 0.5 * (vw as f32);
            // Top-down screen Y: NDC +1 is top (y=0), -1 is bottom (y=height)
            let sy = vy as f32 + (1.0 - ndc_y) * 0.5 * (vh as f32);
            let sz = (ndc_z + 1.0) * 0.5;
            [sx, sy, sz]
        };

        let p0 = to_screen(v0.0, inv_w[0]);
        let p1 = to_screen(v1.0, inv_w[1]);
        let p2 = to_screen(v2.0, inv_w[2]);

        let area = edge_fn(p0, p1, p2);
        if area.abs() < 1e-5 {
            return;
        }

        let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as i32;
        let max_x = p0[0]
            .max(p1[0])
            .max(p2[0])
            .ceil()
            .min((self.width as f32) - 1.0) as i32;
        let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as i32;
        let max_y = p0[1]
            .max(p1[1])
            .max(p2[1])
            .ceil()
            .min((self.height as f32) - 1.0) as i32;

        // Collect varying keys
        let varying_keys: Vec<String> =
            v0.1.keys()
                .filter(|k| *k != "gl_Position" && !uniforms.contains_key(*k))
                .cloned()
                .collect();

        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let p = [px as f32 + 0.5, py as f32 + 0.5, 0.0];
                let e0 = edge_fn(p1, p2, p);
                let e1 = edge_fn(p2, p0, p);
                let e2 = edge_fn(p0, p1, p);
                let inside = if area > 0.0 {
                    e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0
                } else {
                    e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0
                };
                if !inside {
                    continue;
                }
                let b0 = e0 / area;
                let b1 = e1 / area;
                let b2 = e2 / area;

                let z = b0 * p0[2] + b1 * p1[2] + b2 * p2[2];
                let idx = (py as usize) * self.width + (px as usize);
                if self.depth_test && z >= self.depth_buf[idx] {
                    continue;
                }
                if self.depth_test {
                    self.depth_buf[idx] = z;
                }

                // Perspective-correct interpolation
                let w_interp = b0 * inv_w[0] + b1 * inv_w[1] + b2 * inv_w[2];
                let w_rec = if w_interp.abs() < 1e-9 {
                    1.0
                } else {
                    1.0 / w_interp
                };
                let mut fvars = uniforms.clone();
                for key in &varying_keys {
                    let a = v0.1.get(key).map(|v| v.as_vec4()).unwrap_or([0.0; 4]);
                    let b = v1.1.get(key).map(|v| v.as_vec4()).unwrap_or([0.0; 4]);
                    let c = v2.1.get(key).map(|v| v.as_vec4()).unwrap_or([0.0; 4]);
                    let interp = [
                        (b0 * a[0] * inv_w[0] + b1 * b[0] * inv_w[1] + b2 * c[0] * inv_w[2])
                            * w_rec,
                        (b0 * a[1] * inv_w[0] + b1 * b[1] * inv_w[1] + b2 * c[1] * inv_w[2])
                            * w_rec,
                        (b0 * a[2] * inv_w[0] + b1 * b[2] * inv_w[1] + b2 * c[2] * inv_w[2])
                            * w_rec,
                        (b0 * a[3] * inv_w[0] + b1 * b[3] * inv_w[1] + b2 * c[3] * inv_w[2])
                            * w_rec,
                    ];
                    fvars.insert(key.clone(), UniformVal::Vec4(interp));
                }
                fvars.insert(
                    "gl_FragColor".to_owned(),
                    UniformVal::Vec4([1.0, 1.0, 1.0, 1.0]),
                );
                eval_stmts(fs_stmts, &mut fvars);
                let col = fvars
                    .get("gl_FragColor")
                    .or_else(|| fvars.get("fragColor"))
                    .map(|v| v.as_vec4())
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);

                let off = idx * 4;
                self.color_buf[off] = (col[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                self.color_buf[off + 1] = (col[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                self.color_buf[off + 2] = (col[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                self.color_buf[off + 3] = (col[3].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

fn edge_fn(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

#[derive(Clone, Debug)]
struct ShaderStmt {
    lhs: String,
    rhs: String,
}

fn parse_shader_stmts(src: &str) -> Vec<ShaderStmt> {
    let mut out = Vec::new();
    let body = src.split("main").nth(1).unwrap_or(src);
    let inner = body.split_once('{').map(|(_, r)| r).unwrap_or(body);
    let inner = inner.rsplit_once('}').map(|(l, _)| l).unwrap_or(inner);
    for raw in inner.split(';') {
        let s = raw.trim();
        if s.is_empty() || s.starts_with("//") {
            continue;
        }
        if let Some((l, r)) = s.split_once('=') {
            let lhs = l.split_whitespace().last().unwrap_or("").to_owned();
            if !lhs.is_empty() {
                out.push(ShaderStmt {
                    lhs,
                    rhs: r.trim().to_owned(),
                });
            }
        }
    }
    out
}

fn eval_stmts(stmts: &[ShaderStmt], vars: &mut BTreeMap<String, UniformVal>) {
    for st in stmts {
        let val = eval_glsl_expr(&st.rhs, vars);
        vars.insert(st.lhs.clone(), val);
    }
}

fn eval_glsl_expr(expr: &str, vars: &BTreeMap<String, UniformVal>) -> UniformVal {
    let e = strip_outer_parens(expr.trim());
    if let Ok(f) = e.parse::<f32>() {
        return UniformVal::Float(f);
    }
    // Binary + / - at top level (right-to-left scan outside parens)
    if let Some((idx, op)) = find_top_level_op(e, &['+', '-']) {
        if idx > 0 {
            let l = eval_glsl_expr(&e[..idx], vars);
            let r = eval_glsl_expr(&e[idx + 1..], vars);
            return combine_val(&l, &r, op);
        }
    }
    // Binary * / / at top level
    if let Some((idx, op)) = find_top_level_op(e, &['*', '/']) {
        let l = eval_glsl_expr(&e[..idx], vars);
        let r = eval_glsl_expr(&e[idx + 1..], vars);
        return combine_val(&l, &r, op);
    }
    // Function / constructor call: vec4(...), vec3(...), vec2(...), sin(...), mix(...)
    if let Some(open) = e.find('(') {
        if e.ends_with(')') {
            let fname = e[..open].trim();
            let args = split_top_args(&e[open + 1..e.len() - 1]);
            let vals: Vec<UniformVal> = args.iter().map(|a| eval_glsl_expr(a, vars)).collect();
            return eval_glsl_call(fname, &vals);
        }
    }
    // Variable or swizzle: v.xyz, v.rgb, v.xy, v.x
    if let Some((base, swiz)) = e.split_once('.') {
        if let Some(v) = vars.get(base.trim()) {
            return apply_swizzle(v, swiz.trim());
        }
    }
    if let Some(v) = vars.get(e) {
        return v.clone();
    }
    UniformVal::Float(0.0)
}

fn strip_outer_parens(mut s: &str) -> &str {
    while s.starts_with('(') && s.ends_with(')') {
        let mut depth = 0i32;
        let mut wraps = true;
        for (i, ch) in s.char_indices() {
            if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                if depth == 0 && i < s.len() - 1 {
                    wraps = false;
                    break;
                }
            }
        }
        if wraps {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

fn find_top_level_op(s: &str, ops: &[char]) -> Option<(usize, char)> {
    let mut depth = 0i32;
    let mut found = None;
    let bytes = s.as_bytes();
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if depth == 0 && ops.contains(&c) => {
                // Skip unary +/- after another operator or at start
                if (c == '+' || c == '-') && i > 0 {
                    let prev = bytes[i - 1] as char;
                    if prev == '('
                        || prev == ','
                        || prev == '+'
                        || prev == '-'
                        || prev == '*'
                        || prev == '/'
                    {
                        continue;
                    }
                }
                found = Some((i, c));
            }
            _ => {}
        }
    }
    found
}

fn split_top_args(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn flatten_floats(vals: &[UniformVal]) -> Vec<f32> {
    let mut out = Vec::new();
    for v in vals {
        match v {
            UniformVal::Float(x) => out.push(*x),
            UniformVal::Vec2(a) => out.extend_from_slice(a),
            UniformVal::Vec3(a) => out.extend_from_slice(a),
            UniformVal::Vec4(a) => out.extend_from_slice(a),
            UniformVal::Mat4(a) => out.extend_from_slice(a),
        }
    }
    out
}

fn eval_glsl_call(name: &str, args: &[UniformVal]) -> UniformVal {
    let flat = flatten_floats(args);
    match name {
        "vec2" => {
            let x = flat.first().copied().unwrap_or(0.0);
            let y = flat.get(1).copied().unwrap_or(x);
            UniformVal::Vec2([x, y])
        }
        "vec3" => {
            let x = flat.first().copied().unwrap_or(0.0);
            let y = flat.get(1).copied().unwrap_or(x);
            let z = flat.get(2).copied().unwrap_or(x);
            UniformVal::Vec3([x, y, z])
        }
        "vec4" => {
            let x = flat.first().copied().unwrap_or(0.0);
            let y = flat.get(1).copied().unwrap_or(x);
            let z = flat.get(2).copied().unwrap_or(x);
            let w = flat.get(3).copied().unwrap_or(1.0);
            UniformVal::Vec4([x, y, z, w])
        }
        "sin" => UniformVal::Float(flat.first().copied().unwrap_or(0.0).sin()),
        "cos" => UniformVal::Float(flat.first().copied().unwrap_or(0.0).cos()),
        "abs" => UniformVal::Float(flat.first().copied().unwrap_or(0.0).abs()),
        "clamp" => {
            let x = flat.first().copied().unwrap_or(0.0);
            let lo = flat.get(1).copied().unwrap_or(0.0);
            let hi = flat.get(2).copied().unwrap_or(1.0);
            UniformVal::Float(x.clamp(lo, hi))
        }
        "mix" => {
            if args.len() >= 3 {
                let a = args[0].as_vec4();
                let b = args[1].as_vec4();
                let t = match args[2] {
                    UniformVal::Float(x) => x,
                    _ => args[2].as_vec4()[0],
                };
                UniformVal::Vec4([
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                    a[3] + (b[3] - a[3]) * t,
                ])
            } else {
                UniformVal::Float(0.0)
            }
        }
        _ => UniformVal::Float(0.0),
    }
}

fn apply_swizzle(val: &UniformVal, swiz: &str) -> UniformVal {
    let v = val.as_vec4();
    let pick = |c: char| -> f32 {
        match c {
            'x' | 'r' | 's' => v[0],
            'y' | 'g' | 't' => v[1],
            'z' | 'b' | 'p' => v[2],
            'w' | 'a' | 'q' => v[3],
            _ => 0.0,
        }
    };
    let cs: Vec<f32> = swiz.chars().map(pick).collect();
    match cs.len() {
        1 => UniformVal::Float(cs[0]),
        2 => UniformVal::Vec2([cs[0], cs[1]]),
        3 => UniformVal::Vec3([cs[0], cs[1], cs[2]]),
        4 => UniformVal::Vec4([cs[0], cs[1], cs[2], cs[3]]),
        _ => val.clone(),
    }
}

fn combine_val(l: &UniformVal, r: &UniformVal, op: char) -> UniformVal {
    if op == '*' {
        if let UniformVal::Mat4(m) = l {
            let v = r.as_vec4();
            // Column-major mat4 * vec4
            return UniformVal::Vec4([
                m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12] * v[3],
                m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13] * v[3],
                m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14] * v[3],
                m[3] * v[0] + m[7] * v[1] + m[11] * v[2] + m[15] * v[3],
            ]);
        }
    }
    let apply = |a: f32, b: f32| match op {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        '/' => {
            if b.abs() < 1e-9 {
                0.0
            } else {
                a / b
            }
        }
        _ => a,
    };
    match (l, r) {
        (UniformVal::Float(a), UniformVal::Float(b)) => UniformVal::Float(apply(*a, *b)),
        (UniformVal::Float(s), UniformVal::Vec3(v))
        | (UniformVal::Vec3(v), UniformVal::Float(s)) => {
            UniformVal::Vec3([apply(v[0], *s), apply(v[1], *s), apply(v[2], *s)])
        }
        (UniformVal::Float(s), UniformVal::Vec4(v))
        | (UniformVal::Vec4(v), UniformVal::Float(s)) => UniformVal::Vec4([
            apply(v[0], *s),
            apply(v[1], *s),
            apply(v[2], *s),
            apply(v[3], *s),
        ]),
        _ => {
            let a = l.as_vec4();
            let b = r.as_vec4();
            UniformVal::Vec4([
                apply(a[0], b[0]),
                apply(a[1], b[1]),
                apply(a[2], b[2]),
                apply(a[3], b[3]),
            ])
        }
    }
}

#[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
struct GlCap {
    #[unsafe_ignore_trace]
    state: Rc<RefCell<WebGlState>>,
}

fn read_typed_bytes(val: &JsValue, ctx: &mut Context) -> Vec<u8> {
    let Some(obj) = val.as_object() else {
        return Vec::new();
    };
    if let Ok(ab) = JsArrayBuffer::from_object(obj.clone()) {
        if let Some(slice) = ab.data() {
            return slice.to_vec();
        }
    }
    // Check TypedArray `.buffer`, `.byteOffset`, `.byteLength`
    if let Ok(buf_val) = obj.get(js_string!("buffer"), ctx) {
        if let Some(buf_obj) = buf_val.as_object() {
            if let Ok(ab) = JsArrayBuffer::from_object(buf_obj) {
                if let Some(slice) = ab.data() {
                    let off = obj
                        .get(js_string!("byteOffset"), ctx)
                        .ok()
                        .and_then(|v| v.to_number(ctx).ok())
                        .unwrap_or(0.0) as usize;
                    let len = obj
                        .get(js_string!("byteLength"), ctx)
                        .ok()
                        .and_then(|v| v.to_number(ctx).ok())
                        .unwrap_or(slice.len() as f64) as usize;
                    let end = (off + len).min(slice.len());
                    if off <= end {
                        return slice[off..end].to_vec();
                    }
                }
            }
        }
    }
    Vec::new()
}

/// Installs native `__aeroCreateWebGL(canvas, isGl2)` factory into `context`.
pub fn install_webgl_runtime(context: &mut Context) {
    let create_gl = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let canvas_obj = args.first().and_then(|v| v.as_object());
        let w = canvas_obj
            .as_ref()
            .and_then(|c| c.get(js_string!("width"), ctx).ok())
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(300.0) as usize;
        let h = canvas_obj
            .as_ref()
            .and_then(|c| c.get(js_string!("height"), ctx).ok())
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(150.0) as usize;
        let is_gl2 = args.get(1).map(|v| v.to_boolean()).unwrap_or(false);

        let state = Rc::new(RefCell::new(WebGlState::new(w, h, is_gl2)));
        let gl = JsObject::with_object_proto(ctx.intrinsics());
        if let Some(c) = &canvas_obj {
            let _ = gl.set(js_string!("canvas"), c.clone(), false, ctx);
        }
        let _ = gl.set(js_string!("drawingBufferWidth"), w as i32, false, ctx);
        let _ = gl.set(js_string!("drawingBufferHeight"), h as i32, false, ctx);

        // Standard GL constants
        for (name, val) in [
            ("VERTEX_SHADER", 0x8B31u32),
            ("FRAGMENT_SHADER", 0x8B30),
            ("ARRAY_BUFFER", 0x8892),
            ("ELEMENT_ARRAY_BUFFER", 0x8893),
            ("STATIC_DRAW", 0x88E4),
            ("DYNAMIC_DRAW", 0x88E8),
            ("FLOAT", 0x1406),
            ("UNSIGNED_BYTE", 0x1401),
            ("UNSIGNED_SHORT", 0x1403),
            ("UNSIGNED_INT", 0x1405),
            ("TRIANGLES", 0x0004),
            ("TRIANGLE_STRIP", 0x0005),
            ("COLOR_BUFFER_BIT", 0x4000),
            ("DEPTH_BUFFER_BIT", 0x0100),
            ("DEPTH_TEST", 0x0B71),
            ("COMPILE_STATUS", 0x8B81),
            ("LINK_STATUS", 0x8B82),
            ("VENDOR", 0x1F00),
            ("RENDERER", 0x1F01),
            ("VERSION", 0x1F02),
            ("SHADING_LANGUAGE_VERSION", 0x8B8C),
            ("RGBA", 0x1908),
        ] {
            let _ = gl.set(js_string!(name), val, false, ctx);
        }

        let cap = GlCap {
            state: state.clone(),
        };
        let add_fn =
            |gl_obj: &JsObject,
             name: &str,
             f: fn(&JsValue, &[JsValue], &GlCap, &mut Context) -> boa_engine::JsResult<JsValue>,
             c: GlCap,
             ctx: &mut Context| {
                let fun = FunctionObjectBuilder::new(
                    ctx.realm(),
                    NativeFunction::from_copy_closure_with_captures(f, c),
                )
                .build();
                let _ = gl_obj.set(js_string!(name), fun, false, ctx);
            };

        add_fn(
            &gl,
            "getParameter",
            |_, a, c, gctx| {
                let p = a.first().and_then(|v| v.to_u32(gctx).ok()).unwrap_or(0);
                let gl2 = c.state.borrow().is_gl2;
                Ok(match p {
                    0x1F00 => JsValue::from(js_string!("Aero")),
                    0x1F01 => JsValue::from(js_string!(if gl2 {
                        "Aero WebGL 2.0 (Rust 3D)"
                    } else {
                        "Aero WebGL 1.0 (Rust 3D)"
                    })),
                    0x1F02 => {
                        JsValue::from(js_string!(if gl2 { "WebGL 2.0" } else { "WebGL 1.0" }))
                    }
                    0x8B8C => JsValue::from(js_string!(if gl2 {
                        "WebGL GLSL ES 3.00"
                    } else {
                        "WebGL GLSL ES 1.00"
                    })),
                    _ => JsValue::from(0),
                })
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getSupportedExtensions",
            |_, _, _, cctx| {
                let arr = JsArray::new(cctx)?;
                let _ = arr.push(js_string!("OES_element_index_uint"), cctx);
                let _ = arr.push(js_string!("WEBGL_debug_renderer_info"), cctx);
                Ok(arr.into())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getExtension",
            |_, _, _, cctx| Ok(JsObject::with_object_proto(cctx.intrinsics()).into()),
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getError",
            |_, _, _, _| Ok(JsValue::from(0)),
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "enable",
            |_, a, c, gctx| {
                if a.first().and_then(|v| v.to_u32(gctx).ok()) == Some(0x0B71) {
                    c.state.borrow_mut().depth_test = true;
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "disable",
            |_, a, c, gctx| {
                if a.first().and_then(|v| v.to_u32(gctx).ok()) == Some(0x0B71) {
                    c.state.borrow_mut().depth_test = false;
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "viewport",
            |_, a, c, gctx| {
                let x = a
                    .first()
                    .and_then(|v| v.to_number(gctx).ok())
                    .unwrap_or(0.0) as i32;
                let y = a.get(1).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as i32;
                let vw = a
                    .get(2)
                    .and_then(|v| v.to_number(gctx).ok())
                    .unwrap_or(300.0) as i32;
                let vh = a
                    .get(3)
                    .and_then(|v| v.to_number(gctx).ok())
                    .unwrap_or(150.0) as i32;
                let mut st = c.state.borrow_mut();
                st.resize(vw.max(1) as usize, vh.max(1) as usize);
                st.vp = (x, y, vw, vh);
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "clearColor",
            |_, a, c, gctx| {
                let r = a
                    .first()
                    .and_then(|v| v.to_number(gctx).ok())
                    .unwrap_or(0.0) as f32;
                let g = a.get(1).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                let b = a.get(2).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                let al = a.get(3).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                c.state.borrow_mut().clear_color = [r, g, b, al];
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "clear",
            |_, a, c, gctx| {
                let mask = a.first().and_then(|v| v.to_u32(gctx).ok()).unwrap_or(0);
                c.state.borrow_mut().clear(mask);
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "createBuffer",
            |_, _, c, _| {
                let mut st = c.state.borrow_mut();
                let id = st.buffers.len();
                st.buffers.push(Vec::new());
                Ok(JsValue::from(id as i32))
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "bindBuffer",
            |_, a, c, gctx| {
                let target = a.first().and_then(|v| v.to_u32(gctx).ok()).unwrap_or(0);
                let id = a
                    .get(1)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .filter(|&x| x >= 0)
                    .map(|x| x as usize);
                let mut st = c.state.borrow_mut();
                if target == 0x8892 {
                    st.array_buffer = id;
                } else if target == 0x8893 {
                    st.element_buffer = id;
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "bufferData",
            |_, a, c, gctx| {
                let target = a.first().and_then(|v| v.to_u32(gctx).ok()).unwrap_or(0);
                let bytes = a
                    .get(1)
                    .map(|v| read_typed_bytes(v, gctx))
                    .unwrap_or_default();
                let mut st = c.state.borrow_mut();
                let id_opt = if target == 0x8893 {
                    st.element_buffer
                } else {
                    st.array_buffer
                };
                if let Some(id) = id_opt {
                    if let Some(buf) = st.buffers.get_mut(id) {
                        *buf = bytes;
                    }
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "createShader",
            |_, a, c, gctx| {
                let kind = a
                    .first()
                    .and_then(|v| v.to_u32(gctx).ok())
                    .unwrap_or(0x8B31);
                let mut st = c.state.borrow_mut();
                let id = st.shaders.len();
                st.shaders.push(ShaderObj {
                    kind,
                    source: String::new(),
                });
                Ok(JsValue::from(id as i32))
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "shaderSource",
            |_, a, c, gctx| {
                let id = a.first().and_then(|v| v.to_i32(gctx).ok()).unwrap_or(-1) as usize;
                let src = a
                    .get(1)
                    .and_then(|v| v.to_string(gctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                if let Some(sh) = c.state.borrow_mut().shaders.get_mut(id) {
                    sh.source = src;
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "compileShader",
            |_, _, _, _| Ok(JsValue::undefined()),
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getShaderParameter",
            |_, _, _, _| Ok(JsValue::from(true)),
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "createProgram",
            |_, _, c, _| {
                let mut st = c.state.borrow_mut();
                let id = st.programs.len();
                st.programs.push(ProgramObj::default());
                Ok(JsValue::from(id as i32))
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "attachShader",
            |_, a, c, gctx| {
                let pid = a.first().and_then(|v| v.to_i32(gctx).ok()).unwrap_or(-1) as usize;
                let sid = a.get(1).and_then(|v| v.to_i32(gctx).ok()).unwrap_or(-1) as usize;
                let mut st = c.state.borrow_mut();
                if let Some(sh) = st.shaders.get(sid).cloned() {
                    if let Some(prog) = st.programs.get_mut(pid) {
                        if sh.kind == 0x8B31 {
                            prog.vs_source = sh.source;
                        } else {
                            prog.fs_source = sh.source;
                        }
                    }
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "linkProgram",
            |_, _, _, _| Ok(JsValue::undefined()),
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getProgramParameter",
            |_, _, _, _| Ok(JsValue::from(true)),
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "useProgram",
            |_, a, c, gctx| {
                let pid = a
                    .first()
                    .and_then(|v| v.to_i32(gctx).ok())
                    .filter(|&x| x >= 0)
                    .map(|x| x as usize);
                c.state.borrow_mut().current_program = pid;
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getAttribLocation",
            |_, a, c, gctx| {
                let pid = a.first().and_then(|v| v.to_i32(gctx).ok()).unwrap_or(-1) as usize;
                let name = a
                    .get(1)
                    .and_then(|v| v.to_string(gctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let mut st = c.state.borrow_mut();
                if let Some(prog) = st.programs.get_mut(pid) {
                    if let Some(idx) = prog.attribs.iter().position(|n| n == &name) {
                        return Ok(JsValue::from(idx as i32));
                    }
                    let idx = prog.attribs.len();
                    prog.attribs.push(name);
                    return Ok(JsValue::from(idx as i32));
                }
                Ok(JsValue::from(-1))
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "enableVertexAttribArray",
            |_, a, c, gctx| {
                let loc = a.first().and_then(|v| v.to_i32(gctx).ok()).unwrap_or(0) as usize;
                c.state.borrow_mut().attribs.entry(loc).or_default().enabled = true;
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "vertexAttribPointer",
            |_, a, c, gctx| {
                let loc = a.first().and_then(|v| v.to_i32(gctx).ok()).unwrap_or(0) as usize;
                let size = a.get(1).and_then(|v| v.to_i32(gctx).ok()).unwrap_or(3) as usize;
                let stride = a.get(4).and_then(|v| v.to_i32(gctx).ok()).unwrap_or(0) as usize;
                let offset = a.get(5).and_then(|v| v.to_i32(gctx).ok()).unwrap_or(0) as usize;
                let mut st = c.state.borrow_mut();
                let buf_id = st.array_buffer.unwrap_or(0);
                let attr = st.attribs.entry(loc).or_default();
                attr.buffer_id = buf_id;
                attr.size = size;
                attr.stride = stride;
                attr.offset = offset;
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "getUniformLocation",
            |_, a, _, gctx| {
                let name = a
                    .get(1)
                    .and_then(|v| v.to_string(gctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                Ok(JsValue::from(js_string!(name.as_str())))
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "uniform1f",
            |_, a, c, gctx| {
                let name = a
                    .first()
                    .and_then(|v| v.to_string(gctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let x = a.get(1).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                let mut st = c.state.borrow_mut();
                if let Some(pid) = st.current_program {
                    if let Some(prog) = st.programs.get_mut(pid) {
                        prog.uniforms.insert(name, UniformVal::Float(x));
                    }
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "uniform4f",
            |_, a, c, gctx| {
                let name = a
                    .first()
                    .and_then(|v| v.to_string(gctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let x = a.get(1).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                let y = a.get(2).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                let z = a.get(3).and_then(|v| v.to_number(gctx).ok()).unwrap_or(0.0) as f32;
                let w = a.get(4).and_then(|v| v.to_number(gctx).ok()).unwrap_or(1.0) as f32;
                let mut st = c.state.borrow_mut();
                if let Some(pid) = st.current_program {
                    if let Some(prog) = st.programs.get_mut(pid) {
                        prog.uniforms.insert(name, UniformVal::Vec4([x, y, z, w]));
                    }
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "uniformMatrix4fv",
            |_, a, c, gctx| {
                let name = a
                    .first()
                    .and_then(|v| v.to_string(gctx).ok())
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let mut mat = [0.0f32; 16];
                if let Some(arr_obj) = a.get(2).and_then(|v| v.as_object()) {
                    for (i, slot) in mat.iter_mut().enumerate() {
                        *slot = arr_obj
                            .get(i, gctx)
                            .ok()
                            .and_then(|v| v.to_number(gctx).ok())
                            .unwrap_or(0.0) as f32;
                    }
                }
                let mut st = c.state.borrow_mut();
                if let Some(pid) = st.current_program {
                    if let Some(prog) = st.programs.get_mut(pid) {
                        prog.uniforms.insert(name, UniformVal::Mat4(mat));
                    }
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "drawArrays",
            |_, a, c, gctx| {
                let mode = a.first().and_then(|v| v.to_u32(gctx).ok()).unwrap_or(4);
                let first = a
                    .get(1)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(0)
                    .max(0) as usize;
                let count = a
                    .get(2)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(0)
                    .max(0) as usize;
                c.state.borrow_mut().draw_arrays(mode, first, count);
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "drawElements",
            |_, a, c, gctx| {
                let mode = a.first().and_then(|v| v.to_u32(gctx).ok()).unwrap_or(4);
                let count = a
                    .get(1)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(0)
                    .max(0) as usize;
                let ty = a.get(2).and_then(|v| v.to_u32(gctx).ok()).unwrap_or(0x1403);
                let off = a
                    .get(3)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(0)
                    .max(0) as usize;
                c.state.borrow_mut().draw_elements(mode, count, ty, off);
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "readPixels",
            |_, a, c, gctx| {
                let x = a
                    .first()
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(0)
                    .max(0) as usize;
                let y = a
                    .get(1)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(0)
                    .max(0) as usize;
                let rw = a
                    .get(2)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(1)
                    .max(0) as usize;
                let rh = a
                    .get(3)
                    .and_then(|v| v.to_i32(gctx).ok())
                    .unwrap_or(1)
                    .max(0) as usize;
                let st = c.state.borrow();
                if let Some(dst) = a.get(6).and_then(|v| v.as_object()) {
                    for dy in 0..rh {
                        // WebGL readPixels origin is bottom-left
                        let src_y = st.height.saturating_sub(1 + y + dy);
                        if src_y >= st.height {
                            continue;
                        }
                        for dx in 0..rw {
                            let sx = x + dx;
                            if sx >= st.width {
                                continue;
                            }
                            let si = (src_y * st.width + sx) * 4;
                            let di = (dy * rw + dx) * 4;
                            for ch in 0..4 {
                                let _ = dst.set(di + ch, st.color_buf[si + ch], false, gctx);
                            }
                        }
                    }
                }
                Ok(JsValue::undefined())
            },
            cap.clone(),
            ctx,
        );
        add_fn(
            &gl,
            "__readColorBuffer",
            |_, _, c, gctx| {
                let buf = c.state.borrow().color_buf.clone();
                let u8a = JsUint8Array::from_iter(buf, gctx)?;
                Ok(u8a.into())
            },
            cap,
            ctx,
        );

        Ok(gl.into())
    });

    let _ = context.global_object().set(
        js_string!("__aeroCreateWebGL"),
        create_gl.to_js_function(context.realm()),
        false,
        context,
    );
}
