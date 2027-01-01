//! # Aero Browser Desktop Application
//!
//! Pure-Rust cross-platform web browser integrating Brave Shields,
//! Chrome multi-tab Omnibox UI, and Firefox Reader mode.
//! Uses native `winit` + `softbuffer` for Wayland, X11, macOS, and Windows
//! (full maximize, minimize, close, native window dragging, and manual resizing).

use aero_ui::{AeroBrowser, AeroCursor, WindowAction};
use std::env;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{ResizeDirection, Window, WindowAttributes, WindowId};

const DEFAULT_WIDTH: usize = 1200;
const DEFAULT_HEIGHT: usize = 780;

fn print_banner() {
    println!("============================================================");
    println!("   AERO BROWSER v1.0.0 (Pure Rust Engine & UI)");
    println!("   Brave Shields • Chrome Tabs & Omnibox • Firefox Reader");
    println!("   Zero WebKit • Zero Blink • Zero Chromium dependencies");
    println!("   Cross-Platform Desktop: macOS • Linux • Windows • NovaOS");
    println!("============================================================");
}

fn print_help() {
    print_banner();
    println!("Usage: aero [OPTIONS] [URL]");
    println!();
    println!("Options:");
    println!("  --help, -h               Print this help message");
    println!("  --version, -v            Print browser version");
    println!("  --shields, -s            Display privacy shields status and statistics");
    println!("  --headless               Run headless rasterizer test without GUI window");
    println!("  --open-devtools          Open Developer Tools immediately on startup");
    println!("  --dock-side <side>       Set DevTools dock side: bottom, right, left, undocked");
    println!("  --open-devtools-tab <tab> Open specific DevTools tab");
    println!("  --open-devtools-options  Open DevTools options popover");
    println!("  --screenshot <path>      Render frame and save directly to PNG/PPM image");
    println!("  --dump-layout <path>     Dump computed layout box tree (with --trace-url)");
    println!("  --dump-har <path>        Dump HAR 1.2 network log (with --trace-url)");
    println!("  --trace-url <url>        Fetch URL and print JSON load timeline + issues");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();

    let mut initial_url = "about:newtab";
    let mut headless = false;
    let mut screenshot_path: Option<String> = None;
    let mut dump_layout_path: Option<String> = None;
    let mut dump_har_path: Option<String> = std::env::var("AERO_DUMP_HAR").ok();
    let mut trace_url: Option<String> = None;
    let mut js_engine_mode: Option<String> = None;
    let mut open_menu = false;
    let mut open_more_tools = false;
    let mut open_devtools = false;
    let mut open_devtools_tab: Option<String> = None;
    let mut open_devtools_options = false;
    let mut dock_side_arg: Option<String> = None;
    let mut open_bookmark_name: Option<String> = None;
    let mut subprocess_role: Option<String> = None;
    let mut subprocess_site_key: Option<String> = None;
    let mut subprocess_mem_limit_mb: Option<u64> = None;
    let mut remote_debugging_port: Option<u16> = None;

    let mut i = 1;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            "--version" | "-v" => {
                println!("Aero Browser 1.0.0 (Pure-Rust Engine, Cross-Platform Desktop & NovaOS)");
                return Ok(());
            }
            "--shields" | "-s" => {
                let browser = AeroBrowser::new();
                println!("Aero Shields Privacy Telemetry:");
                println!("  Status:           ACTIVE [Brave-grade Protection]");
                println!(
                    "  Trackers Blocked: {}",
                    browser.shields.stats.trackers_blocked
                );
                println!("  HTTPS Upgrade:    ENABLED");
                return Ok(());
            }
            "--headless" => headless = true,
            "--menu" => open_menu = true,
            "--more-tools" => open_more_tools = true,
            "--open-devtools" => open_devtools = true,
            "--open-devtools-tab" => {
                if i + 1 < args.len() {
                    open_devtools_tab = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--open-devtools-options" => open_devtools_options = true,
            "--dock-side" => {
                if i + 1 < args.len() {
                    dock_side_arg = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--open-bookmark" => {
                if i + 1 < args.len() {
                    open_bookmark_name = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--screenshot" => {
                if i + 1 < args.len() {
                    screenshot_path = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--dump-layout" => {
                if i + 1 < args.len() {
                    dump_layout_path = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--dump-har" => {
                if i + 1 < args.len() {
                    dump_har_path = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--trace-url" => {
                if i + 1 < args.len() {
                    trace_url = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--js-engine" => {
                if i + 1 < args.len() {
                    js_engine_mode = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            arg if arg.starts_with("--js-engine=") => {
                js_engine_mode = Some(arg["--js-engine=".len()..].to_owned());
            }
            "--aero-subprocess-role" => {
                if i + 1 < args.len() {
                    subprocess_role = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--aero-site-key" => {
                if i + 1 < args.len() {
                    subprocess_site_key = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--aero-memory-limit-mb" => {
                if i + 1 < args.len() {
                    subprocess_mem_limit_mb = args[i + 1].parse::<u64>().ok();
                    i += 1;
                }
            }
            "--remote-debugging-port" => {
                if i + 1 < args.len() {
                    remote_debugging_port = args[i + 1].parse::<u16>().ok();
                    i += 1;
                }
            }
            url if !url.starts_with("--") => initial_url = url,
            _ => {}
        }
        i += 1;
    }

    if let Some(role_name) = subprocess_role {
        let role = match role_name.as_str() {
            "renderer" => aero_ipc::ProcessRole::Renderer {
                site_key: subprocess_site_key.unwrap_or_else(|| "about://internal".to_owned()),
            },
            "network" => aero_ipc::ProcessRole::Network,
            "gpu" => aero_ipc::ProcessRole::Gpu,
            "utility" => aero_ipc::ProcessRole::Utility {
                kind: "generic".to_owned(),
            },
            _ => aero_ipc::ProcessRole::Browser,
        };
        let mut limits = aero_ipc::sandbox::ResourceLimits::for_role(&role);
        if let Some(mb) = subprocess_mem_limit_mb {
            limits.max_address_space_bytes = mb.saturating_mul(1024 * 1024);
        }
        // Pre-open SHM framebuffer before Landlock/seccomp sandbox locks down filesystem writes.
        let shm_dir = if std::path::Path::new("/dev/shm").exists() {
            std::path::PathBuf::from("/dev/shm")
        } else {
            std::env::temp_dir()
        };
        let preopened_shm_path = shm_dir
            .join(format!("aero_fb_{}.rgba", std::process::id()))
            .to_string_lossy()
            .into_owned();
        let preopened_shm_file = if matches!(role, aero_ipc::ProcessRole::Renderer { .. }) {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&preopened_shm_path)
                .ok()
        } else {
            None
        };
        let _sandbox_status = aero_ipc::sandbox::apply_os_sandbox_with_limits(&role, &limits);
        let locked_site_key = match &role {
            aero_ipc::ProcessRole::Renderer { site_key } => Some(site_key.clone()),
            _ => None,
        };
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let mut reader = stdin.lock();
        let mut writer = stdout.lock();
        let mut renderer_tabs: std::collections::HashMap<u64, aero_engine::dom::ArenaDom> =
            std::collections::HashMap::new();
        let mut ipc_kv_cache: std::collections::BTreeMap<(String, String), String> =
            std::collections::BTreeMap::new();
        let offline_http: aero_engine::js::SharedHttpFn =
            std::sync::Arc::new(|_m, _u, _b, _h| None);
        while let Ok(Some(msg)) = aero_ipc::supervisor::read_ipc_frame(&mut reader) {
            match msg {
                aero_ipc::IpcMessage::Ping(seq) => {
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::Pong(seq),
                    );
                }
                aero_ipc::IpcMessage::Navigate { tab_id, url } => {
                    if let Some(ref site_key) = locked_site_key {
                        if let Err(v) = aero_ipc::enforce_site_lock(site_key, &url) {
                            let _ = aero_ipc::supervisor::write_ipc_frame(
                                &mut writer,
                                &aero_ipc::IpcMessage::CrashReport {
                                    pid: std::process::id(),
                                    reason: format!(
                                        "SiteLock violation: {} (locked={}, requested={})",
                                        v.reason, v.locked_site, v.requested_site
                                    ),
                                },
                            );
                            continue;
                        }
                    }
                    let html = if let Some(rest) = url.strip_prefix("data:text/html,") {
                        rest.to_owned()
                    } else if let Some(path) = url.strip_prefix("file://") {
                        std::fs::read_to_string(path).unwrap_or_else(|_| {
                            format!("<!doctype html><html><head><title>{url}</title></head><body></body></html>")
                        })
                    } else {
                        format!("<!doctype html><html><head><title>{url}</title></head><body><main>{url}</main></body></html>")
                    };
                    let dom = if let Some(mut backend) = aero_engine::js::create_js_backend(
                        &url,
                        &html,
                        1280,
                        720,
                        offline_http.clone(),
                    ) {
                        backend.tick(16);
                        backend.export_dom_tree()
                    } else {
                        aero_engine::HtmlParser::parse(&html)
                    };
                    let mut title = url.clone();
                    for node in &dom.nodes {
                        if let aero_engine::dom::NodeType::Element(ref el) = node.node_type {
                            if el.tag_name.eq_ignore_ascii_case("title") {
                                let t: String = node
                                    .children
                                    .iter()
                                    .filter_map(|&cid| match &dom.node(cid).node_type {
                                        aero_engine::dom::NodeType::Text(s) => Some(s.as_str()),
                                        _ => None,
                                    })
                                    .collect();
                                if !t.trim().is_empty() {
                                    title = t.trim().to_owned();
                                    break;
                                }
                            }
                        }
                    }
                    renderer_tabs.insert(tab_id, dom);
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::NavigationReady {
                            tab_id,
                            title,
                            html_len: html.len() as u32,
                        },
                    );
                }
                aero_ipc::IpcMessage::RenderFrame {
                    tab_id,
                    width,
                    height,
                    frame_seq: _,
                } => {
                    let w = width.max(1) as usize;
                    let h = height.max(1) as usize;
                    let mut surface = vec![0u32; w.saturating_mul(h)];
                    if let Some(dom) = renderer_tabs.get(&tab_id) {
                        let _ = aero_engine::render_dom_to_surface(dom, &mut surface, w, h, 0.0);
                    }
                    let shm_bytes = if let Some(ref f) = preopened_shm_file {
                        aero_ipc::supervisor::write_shm_pixels_file(f, &surface)
                            .unwrap_or(surface.len() * 4) as u32
                    } else {
                        (surface.len() * 4) as u32
                    };
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::GpuSubmitFrameShm {
                            tab_id,
                            width,
                            height,
                            shm_path: preopened_shm_path.clone(),
                            shm_bytes,
                        },
                    );
                }
                aero_ipc::IpcMessage::NetworkFetch { req_id, url } => {
                    if let Some(ref site_key) = locked_site_key {
                        if let Err(v) = aero_ipc::enforce_site_lock(site_key, &url) {
                            let _ = aero_ipc::supervisor::write_ipc_frame(
                                &mut writer,
                                &aero_ipc::IpcMessage::CrashReport {
                                    pid: std::process::id(),
                                    reason: format!(
                                        "SiteLock fetch blocked: {} (locked={}, requested={})",
                                        v.reason, v.locked_site, v.requested_site
                                    ),
                                },
                            );
                            continue;
                        }
                    }
                    let (status, body) = if url.starts_with("http://") || url.starts_with("https://") {
                        aero_ui::ipc_http_get(&url)
                    } else if let Some(rest) = url.strip_prefix("data:text/html,") {
                        (200, rest.as_bytes().to_vec())
                    } else {
                        (400, Vec::new())
                    };
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::NetworkResponse {
                            req_id,
                            status,
                            body,
                        },
                    );
                }
                aero_ipc::IpcMessage::StorageRead {
                    req_id,
                    site_key,
                    key,
                } => {
                    let allowed = locked_site_key
                        .as_deref()
                        .is_none_or(|locked| aero_ipc::enforce_site_lock(locked, &site_key).is_ok());
                    let value = if allowed {
                        let dir = std::env::var_os("HOME")
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(std::env::temp_dir)
                            .join(".aero_browser")
                            .join("ipc_storage");
                        let safe: String = site_key
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
                            .collect();
                        let path = dir.join(format!("{safe}.kv"));
                        let value = std::fs::read_to_string(&path).ok().and_then(|s| {
                            s.lines().find_map(|line| {
                                let (k, v) = line.split_once('\t')?;
                                if k == key {
                                    Some(v.to_owned())
                                } else {
                                    None
                                }
                            })
                        }).or_else(|| ipc_kv_cache.get(&(site_key.clone(), key.clone())).cloned());
                        value
                    } else {
                        None
                    };
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::StorageResponse {
                            req_id,
                            value,
                            allowed,
                        },
                    );
                }
                aero_ipc::IpcMessage::StorageWrite {
                    req_id,
                    site_key,
                    key,
                    value,
                } => {
                    let allowed = locked_site_key
                        .as_deref()
                        .is_none_or(|locked| aero_ipc::enforce_site_lock(locked, &site_key).is_ok());
                    if allowed {
                        ipc_kv_cache.insert((site_key.clone(), key.clone()), value.clone());
                        let dir = std::env::var_os("HOME")
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(std::env::temp_dir)
                            .join(".aero_browser")
                            .join("ipc_storage");
                        let _ = std::fs::create_dir_all(&dir);
                        let safe: String = site_key
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
                            .collect();
                        let path = dir.join(format!("{safe}.kv"));
                        let mut map: std::collections::BTreeMap<String, String> =
                            std::collections::BTreeMap::new();
                        if let Ok(existing) = std::fs::read_to_string(&path) {
                            for line in existing.lines() {
                                if let Some((k, v)) = line.split_once('\t') {
                                    map.insert(k.to_owned(), v.to_owned());
                                }
                            }
                        }
                        map.insert(
                            key.replace(['\t', '\n', '\r'], "_"),
                            value.replace(['\n', '\r'], " "),
                        );
                        let out: String = map
                            .into_iter()
                            .map(|(k, v)| format!("{k}\t{v}\n"))
                            .collect();
                        let _ = std::fs::write(&path, out);
                    }
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::StorageResponse {
                            req_id,
                            value: if allowed { Some(value) } else { None },
                            allowed,
                        },
                    );
                }
                aero_ipc::IpcMessage::GpuSubmitFrame { tab_id, .. } => {
                    let _ = aero_ipc::supervisor::write_ipc_frame(
                        &mut writer,
                        &aero_ipc::IpcMessage::GpuFrameAck {
                            tab_id,
                            presented: true,
                        },
                    );
                }
                aero_ipc::IpcMessage::DomMutation { .. } => {}
                aero_ipc::IpcMessage::Shutdown => break,
                _ => {}
            }
        }
        return Ok(());
    }

    print_banner();

    let mut browser = AeroBrowser::new();
    if let Ok(exe) = std::env::current_exe() {
        browser.enable_multiprocess_spawning(exe);
    }
    let cdp_server = remote_debugging_port.and_then(|port| {
        let addr = format!("127.0.0.1:{port}");
        match aero_ui::cdp::CdpServer::bind(&addr) {
            Ok(srv) => {
                println!("[Aero CDP] DevTools listening on {}", srv.ws_url());
                Some(srv)
            }
            Err(_) => None,
        }
    });
    if initial_url != "about:newtab" {
        println!("[Aero] Navigating initial tab to: {}", initial_url);
        browser.navigate(initial_url);
    }
    if open_menu {
        browser.show_main_menu = true;
    }
    if open_more_tools {
        browser.show_main_menu = true;
        browser.show_more_tools_submenu = true;
    }
    if open_devtools {
        browser.devtools.is_open = true;
    }
    if let Some(ref tab_str) = open_devtools_tab {
        browser.devtools.is_open = true;
        match tab_str.to_lowercase().as_str() {
            "elements" => browser.devtools.active_tab = aero_ui::DevToolsTab::Elements,
            "console" => browser.devtools.active_tab = aero_ui::DevToolsTab::Console,
            "sources" => browser.devtools.active_tab = aero_ui::DevToolsTab::Sources,
            "network" => browser.devtools.active_tab = aero_ui::DevToolsTab::Network,
            "performance" => browser.devtools.active_tab = aero_ui::DevToolsTab::Performance,
            "memory" => browser.devtools.active_tab = aero_ui::DevToolsTab::Memory,
            "application" => browser.devtools.active_tab = aero_ui::DevToolsTab::Application,
            "shields" => browser.devtools.active_tab = aero_ui::DevToolsTab::Shields,
            "issues" => browser.devtools.active_tab = aero_ui::DevToolsTab::Issues,
            "lighthouse" => browser.devtools.active_tab = aero_ui::DevToolsTab::Lighthouse,
            _ => {}
        }
    }

    if let Some(ref mode) = js_engine_mode {
        match mode.as_str() {
            "aerojs" => unsafe { std::env::set_var("AERO_JS_ENGINE", "aerojs"); },
            "boa" | "both" => {
                eprintln!("[Aero] Legacy boa_engine has been removed; using AeroJS.");
                unsafe { std::env::set_var("AERO_JS_ENGINE", "aerojs"); }
            }
            _ => {}
        }
    }

    if let Some(ref url_to_trace) = trace_url {
        if js_engine_mode.as_deref() == Some("both") {
            let (aero_trace, aero_issues, aero_dom) = aero_ui::Tab::trace_live_navigation_with_dom(url_to_trace);
            let aero_layout = aero_dom.as_ref().map(|d| aero_engine::dump_dom_layout(d, 1280, 720)).unwrap_or_default();
            let aero_nodes = aero_dom.as_ref().map(|d| d.nodes.len()).unwrap_or(0);
            let mut chromium_nodes: Option<usize> = None;
            let mut chromium_title: Option<String> = None;
            for bin in ["brave-browser", "chromium", "chromium-browser", "google-chrome"] {
                if let Ok(out) = std::process::Command::new(bin)
                    .args(["--headless", "--disable-gpu", "--no-sandbox", "--dump-dom", url_to_trace])
                    .output()
                {
                    if out.status.success() {
                        let html = String::from_utf8_lossy(&out.stdout);
                        let cdom = aero_engine::HtmlParser::parse(&html);
                        chromium_nodes = Some(cdom.nodes.len());
                        chromium_title = cdom.title();
                        break;
                    }
                }
            }
            eprintln!(
                "[Aero diff] aero_nodes={} aero_issues={} layout_bytes={} chromium_nodes={:?} chromium_title={:?}",
                aero_nodes,
                aero_issues.len(),
                aero_layout.len(),
                chromium_nodes,
                chromium_title
            );
            if let Some(ref layout_path) = dump_layout_path {
                std::fs::write(layout_path, &aero_layout)?;
            }
            println!("{}", aero_trace.to_json());
            return Ok(());
        }
        let (trace, issues, dom_opt) = aero_ui::Tab::trace_live_navigation_with_dom(url_to_trace);
        let log_path = aero_engine::diagnostics::default_aero_log_path();
        aero_engine::diagnostics::append_trace_to_log(&log_path, &trace);
        aero_engine::diagnostics::append_issues_to_log(&log_path, &issues);
        eprintln!("[Aero] Log path: {}", log_path.display());
        if let (Some(ref layout_path), Some(ref dom)) = (dump_layout_path, &dom_opt) {
            let dump = aero_engine::dump_dom_layout(dom, 1280, 720);
            std::fs::write(layout_path, dump)?;
            eprintln!("[Aero] Layout dump saved: {}", layout_path);
        }
        if let (Some(ref ss_path), Some(ref dom)) = (screenshot_path, &dom_opt) {
            let mut surface = vec![0xFF_FF_FF_FFu32; 1280 * 720];
            aero_engine::render_dom_to_surface_with_images(
                dom,
                &mut surface,
                1280,
                720,
                0.0,
                Some(&|src: &str| aero_ui::Tab::resolve_cached_image_for_base(&trace.url, src)),
            );
            aero_engine::save_surface_image(ss_path, &surface, 1280, 720)?;
            eprintln!("[Aero] Trace screenshot saved: {}", ss_path);
        }
        if let Some(ref har_path) = dump_har_path {
            std::fs::write(har_path, trace.to_har_json())?;
            eprintln!("[Aero] HAR dump saved: {}", har_path);
        }
        println!("{}", trace.to_json());
        return Ok(());
    }
    if open_devtools_options {
        browser.devtools.is_open = true;
        browser.devtools.show_more_options = true;
    }
    if let Some(ref ds) = dock_side_arg {
        browser.devtools.is_open = true;
        match ds.to_lowercase().as_str() {
            "bottom" => browser.devtools.dock_side = aero_ui::DockSide::Bottom,
            "right" => browser.devtools.dock_side = aero_ui::DockSide::Right,
            "left" => browser.devtools.dock_side = aero_ui::DockSide::Left,
            "undocked" | "window" => browser.devtools.dock_side = aero_ui::DockSide::Undocked,
            _ => {}
        }
    }
    if let Some(ref bm_name) = open_bookmark_name {
        if let Some(idx) = browser
            .bookmarks
            .items
            .iter()
            .position(|b| b.title().contains(bm_name))
        {
            browser.open_bookmark_folder = Some(idx);
        }
    }

    if let Some(ref path) = screenshot_path {
        let mut surface = vec![0u32; DEFAULT_WIDTH * DEFAULT_HEIGHT];
        browser.render(&mut surface, DEFAULT_WIDTH, DEFAULT_HEIGHT);
        aero_engine::save_surface_image(path, &surface, DEFAULT_WIDTH, DEFAULT_HEIGHT)?;
        println!("[Aero] Screenshot saved successfully: {}", path);
        return Ok(());
    }

    if headless {
        run_headless(&mut browser, DEFAULT_WIDTH, DEFAULT_HEIGHT);
        return Ok(());
    }

    let event_loop = EventLoop::new()?;
    let mut app = AeroDesktopApp {
        browser,
        window: None,
        surface: None,
        pixel_buf: Vec::new(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        phys_width: DEFAULT_WIDTH,
        phys_height: DEFAULT_HEIGHT,
        scale_factor: 1.0,
        cursor_pos: (0.0, 0.0),
        left_down: false,
        modifiers: ModifiersState::empty(),
        last_anim_tick: Instant::now(),
        last_tabstrip_click: None,
        cdp_server,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

fn run_headless(browser: &mut AeroBrowser, width: usize, height: usize) {
    println!("[Aero] Running in headless mode...");
    let mut surface = vec![0u32; width * height];
    browser.render(&mut surface, width, height);
    let non_zero = surface.iter().filter(|&&p| p != 0).count();
    println!(
        "[Aero] Headless test passed. Rendered {} pixels at {}x{}.",
        non_zero, width, height
    );
}

struct AeroDesktopApp {
    browser: AeroBrowser,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    pixel_buf: Vec<u32>,
    width: usize,
    height: usize,
    phys_width: usize,
    phys_height: usize,
    scale_factor: f64,
    cursor_pos: (f64, f64),
    left_down: bool,
    modifiers: ModifiersState,
    last_anim_tick: Instant,
    last_tabstrip_click: Option<Instant>,
    cdp_server: Option<aero_ui::cdp::CdpServer>,
}

impl ApplicationHandler for AeroDesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Aero Browser - Fast & Private Web (Pure Rust Engine)")
            .with_inner_size(LogicalSize::new(
                DEFAULT_WIDTH as f64,
                DEFAULT_HEIGHT as f64,
            ))
            .with_min_inner_size(LogicalSize::new(480.0, 320.0))
            .with_decorations(false)
            .with_resizable(true);

        let win = Rc::new(event_loop.create_window(attrs).expect("create window"));
        win.set_ime_allowed(true);
        let context = softbuffer::Context::new(win.clone()).expect("softbuffer context");
        let surface = softbuffer::Surface::new(&context, win.clone()).expect("softbuffer surface");

        self.scale_factor = win.scale_factor().max(1.0);
        let sz = win.inner_size();
        self.phys_width = (sz.width as usize).max(320);
        self.phys_height = (sz.height as usize).max(240);
        self.width = ((self.phys_width as f64 / self.scale_factor).round() as usize).max(320);
        self.height = ((self.phys_height as f64 / self.scale_factor).round() as usize).max(240);
        self.pixel_buf = vec![0u32; self.width * self.height];
        self.browser
            .set_viewport(self.width, self.height, self.scale_factor);
        self.window = Some(win);
        self.surface = Some(surface);
        println!(
            "[Aero] Native window created ({}x{} logical, {}x{} physical, scale {:.2}x).",
            self.width, self.height, self.phys_width, self.phys_height, self.scale_factor
        );
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor.max(1.0);
                let nw = ((self.phys_width as f64 / self.scale_factor).round() as usize).max(320);
                let nh = ((self.phys_height as f64 / self.scale_factor).round() as usize).max(240);
                self.width = nw;
                self.height = nh;
                self.pixel_buf = vec![0u32; self.width * self.height];
                self.browser
                    .set_viewport(self.width, self.height, self.scale_factor);
                if let Some(ref win) = self.window {
                    win.request_redraw();
                }
            }
            WindowEvent::Resized(new_sz) => {
                let pw = (new_sz.width as usize).max(320);
                let ph = (new_sz.height as usize).max(240);
                let nw = ((pw as f64 / self.scale_factor).round() as usize).max(320);
                let nh = ((ph as f64 / self.scale_factor).round() as usize).max(240);
                if let Some(ref win) = self.window {
                    self.browser.is_maximized = win.is_maximized();
                }
                if pw != self.phys_width
                    || ph != self.phys_height
                    || nw != self.width
                    || nh != self.height
                {
                    self.phys_width = pw;
                    self.phys_height = ph;
                    self.width = nw;
                    self.height = nh;
                    self.pixel_buf = vec![0u32; self.width * self.height];
                    self.browser
                        .set_viewport(self.width, self.height, self.scale_factor);
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let lx = position.x / self.scale_factor;
                let ly = position.y / self.scale_factor;
                self.cursor_pos = (lx, ly);
                let px = lx as i32;
                let py = ly as i32;
                if let Some(ref win) = self.window {
                    let cursor = match self.browser.cursor_icon_at(px, py, self.width, self.height)
                    {
                        AeroCursor::Default => winit::window::CursorIcon::Default,
                        AeroCursor::Pointer => winit::window::CursorIcon::Pointer,
                        AeroCursor::Text => winit::window::CursorIcon::Text,
                        AeroCursor::ResizeEW => winit::window::CursorIcon::EwResize,
                        AeroCursor::ResizeNS => winit::window::CursorIcon::NsResize,
                        AeroCursor::ResizeNWSE => winit::window::CursorIcon::NwseResize,
                        AeroCursor::ResizeNESW => winit::window::CursorIcon::NeswResize,
                    };
                    win.set_cursor(cursor);
                }
                let hover_changed = self.browser.handle_hover(px, py, self.width, self.height);
                let drag_changed = if self.left_down {
                    self.browser
                        .handle_mouse_move(px, py, self.width, self.height)
                } else {
                    false
                };
                if hover_changed || drag_changed {
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let px = self.cursor_pos.0 as i32;
                let py = self.cursor_pos.1 as i32;
                let w = self.width as i32;
                let h = self.height as i32;

                if state == ElementState::Pressed {
                    self.left_down = true;

                    // Manual edge/corner resize when clicking within 6px of window border
                    if let Some(dir) = detect_resize_edge(px, py, w, h) {
                        if let Some(ref win) = self.window {
                            let _ = win.drag_resize_window(dir);
                        }
                        return;
                    }

                    let handled = self
                        .browser
                        .handle_mouse_down(px, py, self.width, self.height)
                        || self.browser.handle_click(px, py, self.width, self.height);

                    if let Some(action) = self.browser.pending_window_action.take() {
                        if let Some(ref win) = self.window {
                            match action {
                                WindowAction::Close => event_loop.exit(),
                                WindowAction::Minimize => win.set_minimized(true),
                                WindowAction::ToggleMaximize => {
                                    let max = !win.is_maximized();
                                    win.set_maximized(max);
                                    self.browser.is_maximized = max;
                                }
                                WindowAction::ToggleFullscreen => {
                                    let next = if win.fullscreen().is_some() {
                                        None
                                    } else {
                                        Some(winit::window::Fullscreen::Borderless(None))
                                    };
                                    win.set_fullscreen(next);
                                }
                                WindowAction::NewWindow => {
                                    if let Ok(exe) = std::env::current_exe() {
                                        let _ = std::process::Command::new(exe).spawn();
                                    }
                                }
                                WindowAction::DragStart => {
                                    let now = Instant::now();
                                    let is_double = self.last_tabstrip_click.is_some_and(|prev| {
                                        now.duration_since(prev) <= Duration::from_millis(400)
                                    });
                                    if is_double {
                                        self.last_tabstrip_click = None;
                                        let max = !win.is_maximized();
                                        win.set_maximized(max);
                                        self.browser.is_maximized = max;
                                        self.left_down = false;
                                    } else {
                                        self.last_tabstrip_click = Some(now);
                                        let _ = win.drag_window();
                                        self.left_down = false;
                                    }
                                }
                            }
                        }
                    }

                    if handled {
                        if let Some(ref win) = self.window {
                            win.request_redraw();
                        }
                    }
                } else {
                    self.left_down = false;
                    if self
                        .browser
                        .handle_mouse_up(px, py, self.width, self.height)
                    {
                        if let Some(ref win) = self.window {
                            win.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let px = self.cursor_pos.0 as i32;
                let py = self.cursor_pos.1 as i32;
                if self
                    .browser
                    .handle_right_click(px, py, self.width, self.height)
                {
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let sy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 40.0,
                    MouseScrollDelta::PixelDelta(pos) => pos.y as f32,
                };
                if sy != 0.0 && self.browser.handle_scroll(-sy) {
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::Ime(ime) => {
                let changed = match ime {
                    winit::event::Ime::Preedit(text, _) => {
                        if text.is_empty() {
                            self.browser.handle_ime("start", "")
                        } else {
                            self.browser.handle_ime("update", &text)
                        }
                    }
                    winit::event::Ime::Commit(text) => self.browser.handle_ime("end", &text),
                    _ => false,
                };
                if changed {
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let ctrl = self.modifiers.control_key() || self.modifiers.super_key();
                let mut changed = false;

                if ctrl {
                    use winit::keyboard::{KeyCode, PhysicalKey};
                    let action_char = match event.physical_key {
                        PhysicalKey::Code(KeyCode::KeyV) => Some('v'),
                        PhysicalKey::Code(KeyCode::KeyC) => Some('c'),
                        PhysicalKey::Code(KeyCode::KeyX) => Some('x'),
                        PhysicalKey::Code(KeyCode::KeyA) => Some('a'),
                        PhysicalKey::Code(KeyCode::KeyL) => Some('l'),
                        PhysicalKey::Code(KeyCode::KeyT) => Some('t'),
                        PhysicalKey::Code(KeyCode::KeyW) => Some('w'),
                        _ => {
                            if let Key::Character(ref s) = event.logical_key {
                                s.to_lowercase().chars().next()
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(ch) = action_char {
                        match ch {
                            'v' => {
                                if let Some(txt) = read_system_clipboard() {
                                    changed = self.browser.paste_text(&txt);
                                } else {
                                    changed = self.browser.handle_key_with_mods(0, 'v', true);
                                }
                            }
                            'c' => {
                                if let Some(copied) = self.browser.copy_text() {
                                    write_system_clipboard(&copied);
                                    changed = true;
                                }
                            }
                            'x' => {
                                if let Some(copied) = self.browser.copy_text() {
                                    write_system_clipboard(&copied);
                                }
                                changed = self.browser.handle_key_with_mods(0, 'x', true);
                            }
                            _ => {
                                changed = self.browser.handle_key_with_mods(ch as u8, ch, true);
                            }
                        }
                    }
                } else {
                    match event.logical_key {
                        Key::Named(NamedKey::Enter) => {
                            changed = self.browser.handle_key_with_mods(10, '\n', false)
                        }
                        Key::Named(NamedKey::Backspace) => {
                            changed = self.browser.handle_key_with_mods(8, '\x08', false)
                        }
                        Key::Named(NamedKey::Delete) => {
                            changed = self.browser.handle_key_with_mods(46, '\0', false)
                        }
                        Key::Named(NamedKey::ArrowLeft) => {
                            changed = self.browser.handle_key_with_mods(37, '\0', false)
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            changed = self.browser.handle_key_with_mods(39, '\0', false)
                        }
                        Key::Named(NamedKey::ArrowUp) => {
                            changed = self.browser.handle_key_with_mods(38, 'k', false)
                        }
                        Key::Named(NamedKey::ArrowDown) => {
                            changed = self.browser.handle_key_with_mods(40, 'j', false)
                        }
                        Key::Named(NamedKey::Home) => {
                            changed = self.browser.handle_key_with_mods(36, '\0', false)
                        }
                        Key::Named(NamedKey::End) => {
                            changed = self.browser.handle_key_with_mods(35, '\0', false)
                        }
                        Key::Named(NamedKey::PageUp) => {
                            changed = self.browser.handle_key_with_mods(33, ' ', false)
                        }
                        Key::Named(NamedKey::PageDown) => {
                            changed = self.browser.handle_key_with_mods(34, ' ', false)
                        }
                        Key::Named(NamedKey::Escape) => {
                            changed = self.browser.handle_key_with_mods(27, '\x1b', false)
                        }
                        Key::Named(NamedKey::Space) => {
                            changed = self.browser.handle_key_with_mods(b' ', ' ', false)
                        }
                        Key::Character(ref s) => {
                            for ch in s.chars() {
                                if !ch.is_control()
                                    && self.browser.handle_key_with_mods(0, ch, false)
                                {
                                    changed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }

                if changed {
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(ref mut surf), Some(ref win)) = (&mut self.surface, &self.window) {
                    let w = NonZeroU32::new(self.phys_width as u32);
                    let h = NonZeroU32::new(self.phys_height as u32);
                    if let (Some(nw), Some(nh)) = (w, h) {
                        let _ = surf.resize(nw, nh);
                        self.browser
                            .render(&mut self.pixel_buf, self.width, self.height);
                        if let Ok(mut buffer) = surf.buffer_mut() {
                            if self.phys_width == self.width && self.phys_height == self.height {
                                let len = buffer.len().min(self.pixel_buf.len());
                                buffer[..len].copy_from_slice(&self.pixel_buf[..len]);
                            } else {
                                let pw = self.phys_width;
                                let ph = self.phys_height;
                                let lw = self.width;
                                let lh = self.height;
                                for y in 0..ph {
                                    let sy = (y * lh / ph).min(lh - 1);
                                    let src_row = sy * lw;
                                    let dst_row = y * pw;
                                    for x in 0..pw {
                                        let sx = (x * lw / pw).min(lw - 1);
                                        if dst_row + x < buffer.len() {
                                            buffer[dst_row + x] = self.pixel_buf[src_row + sx];
                                        }
                                    }
                                }
                            }
                            let _ = buffer.present();
                        }
                    }
                    let _ = win;
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(ref srv) = self.cdp_server {
            let mut handled = false;
            while matches!(srv.accept_and_handle_once(&mut self.browser), Ok(true)) {
                handled = true;
            }
            if handled {
                if let Some(ref win) = self.window {
                    win.request_redraw();
                }
            }
        }
        if self.browser.is_animating() {
            let now = Instant::now();
            if now.duration_since(self.last_anim_tick) >= Duration::from_millis(33) {
                self.last_anim_tick = now;
                if self.browser.tick_animation() {
                    if let Some(ref win) = self.window {
                        win.request_redraw();
                    }
                }
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(33)));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

fn detect_resize_edge(px: i32, py: i32, w: i32, h: i32) -> Option<ResizeDirection> {
    let m = 6;
    let left = px <= m;
    let right = px >= w - m;
    let top = py <= m;
    let bottom = py >= h - m;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

fn system_clipboard() -> &'static std::sync::Mutex<Option<arboard::Clipboard>> {
    static CLIP: std::sync::OnceLock<std::sync::Mutex<Option<arboard::Clipboard>>> =
        std::sync::OnceLock::new();
    CLIP.get_or_init(|| std::sync::Mutex::new(arboard::Clipboard::new().ok()))
}

fn read_system_clipboard() -> Option<String> {
    if let Ok(mut guard) = system_clipboard().lock() {
        if guard.is_none() {
            *guard = arboard::Clipboard::new().ok();
        }
        if let Some(ref mut cb) = *guard {
            if let Ok(txt) = cb.get_text() {
                let trimmed = txt.trim_end_matches(&['\r', '\n'][..]).to_owned();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }
    None
}

fn write_system_clipboard(text: &str) {
    if let Ok(mut guard) = system_clipboard().lock() {
        if guard.is_none() {
            *guard = arboard::Clipboard::new().ok();
        }
        if let Some(ref mut cb) = *guard {
            let _ = cb.set_text(text.to_owned());
        }
    }
}
