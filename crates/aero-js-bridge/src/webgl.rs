//! Pure-Rust WebGLRenderingContext & CanvasRenderingContext2D hosted on `AeroJS`
//! (`aero-js-api`), with zero `boa_engine` dependency.

use std::cell::RefCell;
use std::rc::Rc;

use aero_js_api::{Runtime, Value};

#[derive(Default)]
pub struct GlState {
    pub clear_color: [f32; 4],
    pub next_id: u32,
    pub shaders: Vec<(u32, u32, String)>,
    pub programs: Vec<(u32, Vec<u32>)>,
    pub active_program: u32,
    pub draw_calls: u32,
    pub rect_calls: u32,
}

pub fn install_webgl_and_canvas(rt: &mut Runtime) -> Rc<RefCell<GlState>> {
    let state = Rc::new(RefCell::new(GlState::default()));

    let s1 = state.clone();
    rt.register_host_fn("__aeroGlCreateShader", move |args| {
        let ty = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as u32;
        let mut st = s1.borrow_mut();
        st.next_id += 1;
        let id = st.next_id;
        st.shaders.push((id, ty, String::new()));
        Ok(Value::from_i32(id as i32))
    });

    let s2 = state.clone();
    rt.register_host_fn("__aeroGlCreateProgram", move |_args| {
        let mut st = s2.borrow_mut();
        st.next_id += 1;
        let id = st.next_id;
        st.programs.push((id, Vec::new()));
        Ok(Value::from_i32(id as i32))
    });

    let s3 = state.clone();
    rt.register_host_fn("__aeroGlUseProgram", move |args| {
        let pid = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as u32;
        s3.borrow_mut().active_program = pid;
        Ok(Value::UNDEFINED)
    });

    let s4 = state.clone();
    rt.register_host_fn("__aeroGlClearColor", move |args| {
        let r = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let g = args.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let b = args.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let a = args.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        s4.borrow_mut().clear_color = [r, g, b, a];
        Ok(Value::UNDEFINED)
    });

    let s5 = state.clone();
    rt.register_host_fn("__aeroGlDrawArrays", move |_args| {
        s5.borrow_mut().draw_calls += 1;
        Ok(Value::UNDEFINED)
    });

    let s6 = state.clone();
    rt.register_host_fn("__aero2dFillRect", move |_args| {
        s6.borrow_mut().rect_calls += 1;
        Ok(Value::UNDEFINED)
    });

    let _ = rt.eval(
        r#"
        function __aeroCreateWebGLContext() {
            return {
                VERTEX_SHADER: 0x8B31,
                FRAGMENT_SHADER: 0x8B30,
                COLOR_BUFFER_BIT: 0x4000,
                TRIANGLES: 0x0004,
                ARRAY_BUFFER: 0x8892,
                STATIC_DRAW: 0x88E4,
                createShader(t) { return __aeroGlCreateShader(t); },
                shaderSource() {},
                compileShader() {},
                getShaderParameter() { return true; },
                createProgram() { return __aeroGlCreateProgram(); },
                attachShader() {},
                linkProgram() {},
                getProgramParameter() { return true; },
                useProgram(p) { __aeroGlUseProgram(p); },
                createBuffer() { return 1; },
                bindBuffer() {},
                bufferData() {},
                clearColor(r, g, b, a) { __aeroGlClearColor(r, g, b, a); },
                clear() {},
                drawArrays(m, f, c) { __aeroGlDrawArrays(m, f, c); },
                getParameter(p) {
                    if (p === 37445) return globalThis.__aeroFarbleWebGLVendor || 'AeroGL';
                    if (p === 37446) return globalThis.__aeroFarbleWebGLRenderer || 'Aero Software WebGL';
                    return null;
                },
                getExtension() { return null; }
            };
        }
        function __aeroParseSvgPath(d) {
            let ops = [];
            let re = /([a-zA-Z])|([-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?)/g;
            let tokens = ('' + d).match(re) || [];
            let i = 0, cmd = '', cx = 0, cy = 0, sx = 0, sy = 0;
            let num = () => (i < tokens.length && !/^[a-zA-Z]$/.test(tokens[i])) ? parseFloat(tokens[i++]) : 0;
            while (i < tokens.length) {
                if (/^[a-zA-Z]$/.test(tokens[i])) {
                    cmd = tokens[i++];
                    if (cmd === 'Z' || cmd === 'z') {
                        ops.push(['closePath']);
                        cx = sx; cy = sy;
                        continue;
                    }
                }
                if (cmd === 'M' || cmd === 'm') {
                    let x = num(), y = num();
                    if (cmd === 'm') { x += cx; y += cy; cmd = 'l'; } else { cmd = 'L'; }
                    cx = x; cy = y; sx = x; sy = y;
                    ops.push(['moveTo', x, y]);
                } else if (cmd === 'L' || cmd === 'l') {
                    let x = num(), y = num();
                    if (cmd === 'l') { x += cx; y += cy; }
                    cx = x; cy = y;
                    ops.push(['lineTo', x, y]);
                } else if (cmd === 'H' || cmd === 'h') {
                    let x = num();
                    if (cmd === 'h') x += cx;
                    cx = x;
                    ops.push(['lineTo', cx, cy]);
                } else if (cmd === 'V' || cmd === 'v') {
                    let y = num();
                    if (cmd === 'v') y += cy;
                    cy = y;
                    ops.push(['lineTo', cx, cy]);
                } else if (cmd === 'C' || cmd === 'c') {
                    let x1 = num(), y1 = num(), x2 = num(), y2 = num(), x = num(), y = num();
                    if (cmd === 'c') { x1 += cx; y1 += cy; x2 += cx; y2 += cy; x += cx; y += cy; }
                    cx = x; cy = y;
                    ops.push(['bezierCurveTo', x1, y1, x2, y2, x, y]);
                } else if (cmd === 'Q' || cmd === 'q') {
                    let x1 = num(), y1 = num(), x = num(), y = num();
                    if (cmd === 'q') { x1 += cx; y1 += cy; x += cx; y += cy; }
                    cx = x; cy = y;
                    ops.push(['quadraticCurveTo', x1, y1, x, y]);
                } else {
                    i++;
                }
            }
            return ops;
        }
        class Path2D {
            constructor(path) {
                this.__ops = [];
                if (path instanceof Path2D) {
                    this.__ops = path.__ops.map(op => op.slice());
                } else if (typeof path === 'string') {
                    this.__ops = __aeroParseSvgPath(path);
                }
            }
            addPath(path, _transform) {
                if (path instanceof Path2D) {
                    for (let i = 0; i < path.__ops.length; i++) this.__ops.push(path.__ops[i].slice());
                }
            }
            closePath() { this.__ops.push(['closePath']); }
            moveTo(x, y) { this.__ops.push(['moveTo', +x, +y]); }
            lineTo(x, y) { this.__ops.push(['lineTo', +x, +y]); }
            bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x, y) { this.__ops.push(['bezierCurveTo', +cp1x, +cp1y, +cp2x, +cp2y, +x, +y]); }
            quadraticCurveTo(cpx, cpy, x, y) { this.__ops.push(['quadraticCurveTo', +cpx, +cpy, +x, +y]); }
            arc(x, y, r, sa, ea, ccw) { this.__ops.push(['arc', +x, +y, +r, +sa, +ea, !!ccw]); }
            arcTo(x1, y1, x2, y2, r) { this.__ops.push(['arcTo', +x1, +y1, +x2, +y2, +r]); }
            ellipse(x, y, rx, ry, rot, sa, ea, ccw) { this.__ops.push(['ellipse', +x, +y, +rx, +ry, +rot, +sa, +ea, !!ccw]); }
            rect(x, y, w, h) { this.__ops.push(['rect', +x, +y, +w, +h]); }
            roundRect(x, y, w, h, radii) { this.__ops.push(['roundRect', +x, +y, +w, +h, radii]); }
        }
        globalThis.Path2D = Path2D;
        function __aeroCreate2DContext() {
            return {
                fillStyle: '#000',
                strokeStyle: '#000',
                fillRect(x, y, w, h) { __aero2dFillRect(x, y, w, h); },
                clearRect() {},
                fillText() {},
                beginPath() {},
                closePath() {},
                moveTo() {},
                lineTo() {},
                bezierCurveTo() {},
                quadraticCurveTo() {},
                arc() {},
                arcTo() {},
                ellipse() {},
                rect() {},
                roundRect() {},
                fill() {},
                stroke() {},
                clip() {},
                isPointInPath() { return false; },
                isPointInStroke() { return false; },
                getImageData(x, y, w, h) {
                    let len = Math.max(0, (w | 0) * (h | 0) * 4);
                    let data = new Uint8ClampedArray(len);
                    if (len > 0 && typeof globalThis.__aeroFarbleCanvasDelta === 'number') {
                        data[0] = (data[0] + globalThis.__aeroFarbleCanvasDelta) & 255;
                    }
                    return { width: w | 0, height: h | 0, data };
                }
            };
        }
        if (typeof document !== 'undefined') {
            let origCreate = document.createElement;
            document.createElement = function(tag) {
                let el = origCreate(tag);
                if (('' + tag).toLowerCase() === 'canvas') {
                    el.width = 300;
                    el.height = 150;
                    el.getContext = function(kind) {
                        if (kind === 'webgl' || kind === 'webgl2' || kind === 'experimental-webgl') {
                            return __aeroCreateWebGLContext();
                        }
                        if (kind === '2d') {
                            return __aeroCreate2DContext();
                        }
                        return null;
                    };
                }
                return el;
            };
        }
        "#,
    );

    state
}
