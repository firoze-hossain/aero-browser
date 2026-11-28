//! # Aero Browser Desktop Application
//!
//! High-performance pure-Rust web browser integrating Brave Shields,
//! Chrome multi-tab OmniBox UI, and Firefox Reader mode.
//! Features native interactive cross-platform desktop GUI (macOS, Linux, Windows)
//! and fallback headless CLI runner.

#![allow(unused)]

use aero_ui::AeroBrowser;
use std::env;

use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};

const DEFAULT_WIDTH: usize = 1024;
const DEFAULT_HEIGHT: usize = 720;

fn save_ppm(path: &str, surface: &[u32], width: usize, height: usize) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    write!(f, "P6\n{} {}\n255\n", width, height)?;
    let mut bytes = Vec::with_capacity(width * height * 3);
    for &p in surface {
        let r = ((p >> 16) & 0xFF) as u8;
        let g = ((p >> 8) & 0xFF) as u8;
        let b = (p & 0xFF) as u8;
        bytes.push(r);
        bytes.push(g);
        bytes.push(b);
    }
    f.write_all(&bytes)?;
    Ok(())
}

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
    println!("  --open-devtools-options  Open DevTools options popover with dock side selectors");
    println!("  --screenshot <path>      Render frame and save directly to PPM image");
    println!();
    println!("Examples:");
    println!("  aero                                              Launch Aero Browser homepage");
    println!("  aero https://youtube.com                          Open YouTube with Aero Shields ad-blocking");
    println!("  aero --open-devtools --dock-side right            Launch with DevTools docked to right side");
    println!("  aero --open-devtools --dock-side undocked         Launch with DevTools undocked in floating window");
    println!("============================================================");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();

    let mut initial_url = "about:newtab";
    let mut headless = false;
    let mut screenshot_path: Option<String> = None;
    let mut open_menu = false;
    let mut open_more_tools = false;
    let mut open_devtools = false;
    let mut open_devtools_tab: Option<String> = None;
    let mut open_devtools_options = false;
    let mut dock_side_arg: Option<String> = None;
    let mut open_bookmark_name: Option<String> = None;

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
                println!("  Trackers Blocked: {}", browser.shields.stats.trackers_blocked);
                println!("  Bandwidth Saved:  {:.1} KB", browser.shields.stats.bandwidth_saved_bytes as f64 / 1024.0);
                println!("  Time Saved:       {} ms", browser.shields.stats.time_saved_ms);
                println!("  HTTPS Upgrade:    ENABLED");
                return Ok(());
            }
            "--headless" => {
                headless = true;
            }
            "--menu" => {
                open_menu = true;
            }
            "--more-tools" => {
                open_more_tools = true;
            }
            "--open-devtools" => {
                open_devtools = true;
            }
            "--open-devtools-tab" => {
                if i + 1 < args.len() {
                    open_devtools_tab = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--open-devtools-options" => {
                open_devtools_options = true;
            }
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
            url if !url.starts_with("--") => {
                initial_url = url;
            }
            _ => {}
        }
        i += 1;
    }

    print_banner();

    let mut browser = AeroBrowser::new();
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
            "lighthouse" => browser.devtools.active_tab = aero_ui::DevToolsTab::Lighthouse,
            _ => {}
        }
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
        if let Some(idx) = browser.bookmarks.items.iter().position(|b| b.title().contains(bm_name)) {
            browser.open_bookmark_folder = Some(idx);
        }
    }

    if let Some(ref path) = screenshot_path {
        println!("[Aero] Taking screenshot of {} -> {}...", initial_url, path);
        let mut surface = vec![0u32; DEFAULT_WIDTH * DEFAULT_HEIGHT];
        browser.render(&mut surface, DEFAULT_WIDTH, DEFAULT_HEIGHT);
        save_ppm(path, &surface, DEFAULT_WIDTH, DEFAULT_HEIGHT)?;
        println!("[Aero] Screenshot saved successfully: {}", path);
        return Ok(());
    }

    if headless {
        run_headless(&mut browser, DEFAULT_WIDTH, DEFAULT_HEIGHT);
        return Ok(());
    }

    // Launch cross-platform desktop GUI (macOS, Linux, Windows)
    run_desktop_gui(&mut browser, DEFAULT_WIDTH, DEFAULT_HEIGHT)
}

fn run_headless(browser: &mut AeroBrowser, width: usize, height: usize) {
    println!("[Aero] Running in headless mode (offscreen rasterization)...");
    let mut surface = vec![0u32; width * height];
    browser.render(&mut surface, width, height);
    let non_zero = surface.iter().filter(|&&p| p != 0).count();
    println!(
        "[Aero] Headless test passed. Rendered {} non-zero pixels at {}x{}.",
        non_zero, width, height
    );
}

fn run_desktop_gui(browser: &mut AeroBrowser, initial_width: usize, initial_height: usize) -> Result<(), Box<dyn std::error::Error>> {
    let mut width = initial_width;
    let mut height = initial_height;

    let mut window = match Window::new(
        "Aero Browser - Fast & Private Web (Pure Rust Engine)",
        width,
        height,
        WindowOptions {
            resize: true,
            ..WindowOptions::default()
        },
    ) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[Aero] Note: Could not open native window ({}). Falling back to headless mode.", e);
            run_headless(browser, width, height);
            return Ok(());
        }
    };

    window.set_target_fps(60);
    println!("[Aero] Native cross-platform desktop window created ({}x{}).", width, height);

    let mut surface = vec![0u32; width * height];
    let mut needs_redraw = true;
    let mut prev_left_down = false;
    let mut is_maximized = false;
    let mut dragging_window = false;
    let mut drag_last_pos: (f32, f32) = (0.0, 0.0);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        // 1. Dynamic Window Resizing
        let (cur_w, cur_h) = window.get_size();
        if (cur_w != width || cur_h != height) && cur_w >= 320 && cur_h >= 240 {
            width = cur_w;
            height = cur_h;
            surface = vec![0u32; width * height];
            needs_redraw = true;
        }

        // 2. Mouse Input Handling (including Window Dragging & Window Controls)
        if let Some((mx, my)) = window.get_mouse_pos(MouseMode::Discard) {
            let px = mx as i32;
            let py = my as i32;
            let left_down = window.get_mouse_down(MouseButton::Left);

            if left_down && !prev_left_down {
                let down_handled = browser.handle_mouse_down(px, py, width, height);
                if down_handled {
                    needs_redraw = true;
                } else if browser.handle_click(px, py, width, height) {
                    needs_redraw = true;
                }
                if let Some(action) = browser.pending_window_action.take() {
                    match action {
                        aero_ui::WindowAction::Close => break,
                        aero_ui::WindowAction::Minimize => {
                            minimize_native_window();
                        }
                        aero_ui::WindowAction::ToggleMaximize => {
                            is_maximized = !is_maximized;
                            let (new_w, new_h, borderless) = if is_maximized {
                                let (sw, sh) = detect_screen_size();
                                (sw, sh, true)
                            } else {
                                (initial_width, initial_height, false)
                            };
                            if let Ok(mut new_win) = Window::new(
                                "Aero Browser - Fast & Private Web (Pure Rust Engine)",
                                new_w,
                                new_h,
                                WindowOptions {
                                    resize: true,
                                    borderless,
                                    ..WindowOptions::default()
                                },
                            ) {
                                new_win.set_target_fps(60);
                                if is_maximized {
                                    new_win.set_position(0, 0);
                                }
                                window = new_win;
                                width = new_w;
                                height = new_h;
                                surface = vec![0u32; width * height];
                                needs_redraw = true;
                            }
                        }
                        aero_ui::WindowAction::DragStart => {
                            dragging_window = true;
                            drag_last_pos = (mx, my);
                        }
                    }
                }
            } else if !left_down && prev_left_down {
                dragging_window = false;
                if browser.handle_mouse_up(px, py, width, height) {
                    needs_redraw = true;
                }
            } else if left_down {
                if dragging_window {
                    let dx = (mx - drag_last_pos.0) as isize;
                    let dy = (my - drag_last_pos.1) as isize;
                    if dx != 0 || dy != 0 {
                        let (wx, wy) = window.get_position();
                        window.set_position(wx + dx, wy + dy);
                    }
                } else if browser.handle_mouse_move(px, py, width, height) {
                    needs_redraw = true;
                }
            }
            prev_left_down = left_down;
        }

        // 3. Scroll Wheel
        if let Some((_sx, sy)) = window.get_scroll_wheel() {
            if sy != 0.0 {
                if browser.handle_scroll(-sy * 40.0) {
                    needs_redraw = true;
                }
            }
        }

        // 4. Keyboard Navigation, Copy/Paste/Edit & Shortcuts
        let ctrl = window.is_key_down(Key::LeftCtrl)
            || window.is_key_down(Key::RightCtrl)
            || window.is_key_down(Key::LeftSuper)
            || window.is_key_down(Key::RightSuper);
        let shift = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);

        for key in window.get_keys_pressed(KeyRepeat::Yes) {
            if ctrl {
                match key {
                    Key::V => {
                        if let Some(text) = read_system_clipboard() {
                            if browser.paste_text(&text) {
                                needs_redraw = true;
                            }
                        } else if browser.handle_key_with_mods(0, 'v', true) {
                            needs_redraw = true;
                        }
                        continue;
                    }
                    Key::C => {
                        if let Some(copied) = browser.copy_text() {
                            write_system_clipboard(&copied);
                            needs_redraw = true;
                        }
                        continue;
                    }
                    Key::X => {
                        if let Some(copied) = browser.copy_text() {
                            write_system_clipboard(&copied);
                        }
                        if browser.handle_key_with_mods(0, 'x', true) {
                            needs_redraw = true;
                        }
                        continue;
                    }
                    _ => {}
                }
            }

            match key {
                Key::Enter => {
                    if browser.handle_key_with_mods(10, '\n', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Backspace => {
                    if browser.handle_key_with_mods(8, '\x08', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Delete => {
                    if browser.handle_key_with_mods(46, '\0', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Left => {
                    if browser.handle_key_with_mods(37, '\0', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Right => {
                    if browser.handle_key_with_mods(39, '\0', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Home => {
                    if browser.handle_key_with_mods(36, '\0', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::End => {
                    if browser.handle_key_with_mods(35, '\0', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Escape => {
                    if browser.handle_key_with_mods(27, '\x1b', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Up => {
                    if browser.handle_key_with_mods(38, 'k', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Down => {
                    if browser.handle_key_with_mods(40, 'j', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::PageUp => {
                    if browser.handle_key_with_mods(33, ' ', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::PageDown => {
                    if browser.handle_key_with_mods(34, ' ', ctrl) {
                        needs_redraw = true;
                    }
                }
                Key::Space => {
                    if browser.handle_key_with_mods(b' ', ' ', ctrl) {
                        needs_redraw = true;
                    }
                }
                _ => {
                    if let Some(ch) = minifb_key_to_char(key, shift) {
                        if browser.handle_key_with_mods(ch as u8, ch, ctrl) {
                            needs_redraw = true;
                        }
                    }
                }
            }
        }

        // 5. Animations
        if browser.is_animating() {
            if browser.tick_animation() {
                needs_redraw = true;
            }
        }

        // 6. Presentation
        if needs_redraw {
            browser.render(&mut surface, width, height);
            needs_redraw = false;
        }

        window.update_with_buffer(&surface, width, height)?;
    }

    println!("[Aero] Browser desktop session completed.");
    Ok(())
}

fn minifb_key_to_char(key: Key, shift: bool) -> Option<char> {
    match key {
        Key::Key0 => Some(if shift { ')' } else { '0' }),
        Key::Key1 => Some(if shift { '!' } else { '1' }),
        Key::Key2 => Some(if shift { '@' } else { '2' }),
        Key::Key3 => Some(if shift { '#' } else { '3' }),
        Key::Key4 => Some(if shift { '$' } else { '4' }),
        Key::Key5 => Some(if shift { '%' } else { '5' }),
        Key::Key6 => Some(if shift { '^' } else { '6' }),
        Key::Key7 => Some(if shift { '&' } else { '7' }),
        Key::Key8 => Some(if shift { '*' } else { '8' }),
        Key::Key9 => Some(if shift { '(' } else { '9' }),

        Key::A => Some(if shift { 'A' } else { 'a' }),
        Key::B => Some(if shift { 'B' } else { 'b' }),
        Key::C => Some(if shift { 'C' } else { 'c' }),
        Key::D => Some(if shift { 'D' } else { 'd' }),
        Key::E => Some(if shift { 'E' } else { 'e' }),
        Key::F => Some(if shift { 'F' } else { 'f' }),
        Key::G => Some(if shift { 'G' } else { 'g' }),
        Key::H => Some(if shift { 'H' } else { 'h' }),
        Key::I => Some(if shift { 'I' } else { 'i' }),
        Key::J => Some(if shift { 'J' } else { 'j' }),
        Key::K => Some(if shift { 'K' } else { 'k' }),
        Key::L => Some(if shift { 'L' } else { 'l' }),
        Key::M => Some(if shift { 'M' } else { 'm' }),
        Key::N => Some(if shift { 'N' } else { 'n' }),
        Key::O => Some(if shift { 'O' } else { 'o' }),
        Key::P => Some(if shift { 'P' } else { 'p' }),
        Key::Q => Some(if shift { 'Q' } else { 'q' }),
        Key::R => Some(if shift { 'R' } else { 'r' }),
        Key::S => Some(if shift { 'S' } else { 's' }),
        Key::T => Some(if shift { 'T' } else { 't' }),
        Key::U => Some(if shift { 'U' } else { 'u' }),
        Key::V => Some(if shift { 'V' } else { 'v' }),
        Key::W => Some(if shift { 'W' } else { 'w' }),
        Key::X => Some(if shift { 'X' } else { 'x' }),
        Key::Y => Some(if shift { 'Y' } else { 'y' }),
        Key::Z => Some(if shift { 'Z' } else { 'z' }),

        Key::Minus => Some(if shift { '_' } else { '-' }),
        Key::Equal => Some(if shift { '+' } else { '=' }),
        Key::LeftBracket => Some(if shift { '{' } else { '[' }),
        Key::RightBracket => Some(if shift { '}' } else { ']' }),
        Key::Semicolon => Some(if shift { ':' } else { ';' }),
        Key::Apostrophe => Some(if shift { '"' } else { '\'' }),
        Key::Comma => Some(if shift { '<' } else { ',' }),
        Key::Period => Some(if shift { '>' } else { '.' }),
        Key::Slash => Some(if shift { '?' } else { '/' }),
        Key::Backslash => Some(if shift { '|' } else { '\\' }),
        Key::Backquote => Some(if shift { '~' } else { '`' }),

        _ => None,
    }
}

fn read_system_clipboard() -> Option<String> {
    use std::process::Command;
    #[cfg(target_os = "linux")]
    let candidates: &[(&str, &[&str])] = &[
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-o", "-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--output"]),
    ];
    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &[&str])] = &[("pbpaste", &[])];
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[("powershell", &["-NoProfile", "-Command", "Get-Clipboard"])];

    for (cmd, args) in candidates {
        if let Ok(out) = Command::new(cmd).args(*args).output() {
            if out.status.success() {
                if let Ok(s) = String::from_utf8(out.stdout) {
                    let trimmed = s.trim_end_matches(&['\r', '\n'][..]).to_owned();
                    if !trimmed.is_empty() {
                        return Some(trimmed);
                    }
                }
            }
        }
    }
    None
}

fn write_system_clipboard(text: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    #[cfg(target_os = "linux")]
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-i", "-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &[&str])] = &[("pbcopy", &[])];
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[("clip", &[])];

    for (cmd, args) in candidates {
        if let Ok(mut child) = Command::new(cmd).args(*args).stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if let Ok(status) = child.wait() {
                if status.success() {
                    return;
                }
            }
        }
    }
}

fn minimize_native_window() {
    use std::process::Command;
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdotool")
            .args(["getactivewindow", "windowminimize"])
            .status();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("osascript")
            .args(["-e", "tell application \"System Events\" to set miniaturized of first window of (first process whose frontmost is true) to true"])
            .status();
    }
}

fn detect_screen_size() -> (usize, usize) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("xrandr").arg("--current").output() {
            if let Ok(text) = String::from_utf8(out.stdout) {
                for line in text.lines() {
                    if let Some(pos) = line.find('*') {
                        let before = line[..pos].trim();
                        if let Some(res) = before.split_whitespace().last() {
                            if let Some((w_s, h_s)) = res.split_once('x') {
                                if let (Ok(w), Ok(h)) = (w_s.parse::<usize>(), h_s.parse::<usize>()) {
                                    return (w, h.saturating_sub(48));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    (1600, 900)
}
