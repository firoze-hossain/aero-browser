//! # Aero UI
//!
//! Sleek, modern browser interface components synthesizing the best UX patterns
//! from Brave, Google Chrome, and Mozilla Firefox:
//! - Chrome: rounded tab strip, Omnibox with live lock & star icons, split DevTools DOM inspector
//! - Brave: Lion Shields privacy button, flyout panel with per-site blocking toggles and stats
//! - Firefox: distraction-free Reader View extractor and theme switcher, bookmarks quick-bar

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(not(feature = "std"))]
extern crate alloc;

pub mod bookmarks;
pub mod browser;
#[cfg(feature = "std")]
pub mod cdp;
pub mod chrome;
pub mod devtools;
#[cfg(feature = "std")]
pub mod http3;
pub mod pdf;
pub mod shields_panel;
pub mod tab;
pub mod vortex_bridge;

pub use bookmarks::{Bookmark, BookmarkManager};
pub use browser::{AeroBrowser, AeroCursor, LayoutGeometry, SearchEngine, WindowAction};
pub use chrome::{
    hit_test_chrome, render_chrome, ChromeClickTarget, BOOKMARKS_HEIGHT, NAVBAR_HEIGHT,
    TAB_STRIP_HEIGHT, TOTAL_CHROME_HEIGHT,
};
pub use devtools::{render_devtools_panel, DevToolsDragMode, DevToolsState, DevToolsTab, DockSide};
pub use shields_panel::render_shields_flyout;
pub use tab::{Tab, TabManager};
pub use vortex_bridge::VortexOverlayState;

#[cfg(feature = "std")]
pub fn ipc_http_get(url: &str) -> (u16, Vec<u8>) {
    match reqwest::blocking::Client::new().get(url).send() {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let body = resp.bytes().map(|b| b.to_vec()).unwrap_or_default();
            (status, body)
        }
        Err(_) => (502, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_browser_initialization() {
        let browser = AeroBrowser::new();
        assert_eq!(browser.tab_mgr.tabs.len(), 1);
        assert_eq!(browser.active_tab().url, "about:newtab");
        assert!(!browser.bookmarks.items.is_empty());
        assert!(!browser.devtools.is_open);
        assert!(!browser.show_shields_flyout);
    }

    #[test]
    fn test_tab_navigation_and_history() {
        let mut browser = AeroBrowser::new();
        assert_eq!(browser.active_tab().url, "about:newtab");

        browser.navigate("about:shields");
        assert_eq!(browser.active_tab().url, "about:shields");
        assert!(browser.active_tab().can_go_back());

        browser.go_back();
        assert_eq!(browser.active_tab().url, "about:newtab");
        assert!(browser.active_tab().can_go_forward());

        browser.go_forward();
        assert_eq!(browser.active_tab().url, "about:shields");
    }

    #[test]
    fn test_multi_tab_operations() {
        let mut browser = AeroBrowser::new();
        assert_eq!(browser.tab_mgr.tabs.len(), 1);

        // Open new tab
        browser
            .tab_mgr
            .new_tab("about:version", &browser.shields.stats);
        assert_eq!(browser.tab_mgr.tabs.len(), 2);
        assert_eq!(browser.tab_mgr.active_index, 1);
        assert_eq!(browser.active_tab().url, "about:version");

        // Close second tab
        browser.tab_mgr.close_tab(1);
        assert_eq!(browser.tab_mgr.tabs.len(), 1);
        assert_eq!(browser.tab_mgr.active_index, 0);
    }

    #[test]
    fn test_omnibox_input_and_navigation() {
        let mut browser = AeroBrowser::new();
        browser.omnibox_focused = true;
        browser.omnibox_text = "about:".to_string();

        browser.handle_key(0, 'b');
        browser.handle_key(0, 'l');
        browser.handle_key(0, 'a');
        browser.handle_key(0, 'n');
        browser.handle_key(0, 'k');
        assert_eq!(browser.omnibox_text, "about:blank");

        // Commit with Enter (key code 13)
        browser.handle_key(13, '\n');
        assert_eq!(browser.active_tab().url, "about:blank");
        assert!(!browser.omnibox_focused);
    }

    #[test]
    fn test_full_browser_frame_rendering() {
        let mut browser = AeroBrowser::new();
        let width = 800;
        let height = 600;
        let mut surface = vec![0u32; width * height];

        // 1. Initial render
        browser.render(&mut surface, width, height);
        let non_zero_pixels = surface.iter().filter(|&&p| p != 0).count();
        assert!(non_zero_pixels > 1000);

        // 2. Open shields flyout and re-render
        browser.show_shields_flyout = true;
        browser.render(&mut surface, width, height);

        // 3. Open devtools and re-render
        browser.devtools.is_open = true;
        browser.render(&mut surface, width, height);
    }

    #[test]
    fn test_omnibox_copy_paste_edit_and_new_tab_no_hang() {
        let mut browser = AeroBrowser::new();
        // Focus in-page input in tab 1
        browser.navigate("about:blank");
        browser.page_input_focused = true;

        // Open new tab: must clear page_input_focused and focus Omnibox with select-all
        browser.new_tab("about:newtab");
        assert!(!browser.page_input_focused);
        assert!(browser.omnibox_focused);
        assert!(browser.omnibox_select_all);

        // Paste a URL into Omnibox
        assert!(browser.paste_text("https://novaos.org"));
        assert_eq!(browser.omnibox_text, "https://novaos.org");

        // Copy & edit with Left arrow + Backspace + insert
        assert_eq!(browser.copy_text().as_deref(), Some("https://novaos.org"));
        browser.handle_key_with_mods(37, '\0', false); // Left
        browser.handle_key_with_mods(0, 'X', false);
        assert_eq!(browser.omnibox_text, "https://novaos.orXg");

        // Ctrl+A then Backspace clears
        browser.handle_key_with_mods(0, 'a', true);
        assert!(browser.omnibox_select_all);
        browser.handle_key_with_mods(8, '\x08', false);
        assert_eq!(browser.omnibox_text, "");

        // Typing '.' (even with ASCII key_code 46) inserts '.' instead of triggering Delete
        for c in "example.com".chars() {
            browser.handle_key_with_mods(c as u8, c, false);
        }
        assert_eq!(browser.omnibox_text, "example.com");
    }

    #[test]
    fn test_google_default_search_engine_and_serp_url_generation() {
        let mut browser = AeroBrowser::new();
        assert_eq!(browser.search_engine, SearchEngine::Google);
        assert_eq!(
            browser.search_engine.search_url("rust browser"),
            "https://www.google.com/search?q=rust+browser"
        );

        let shell_html = Tab::build_aero_shell_page(
            "Search",
            "Results",
            "<a href=\"https://www.rust-lang.org/\">Rust</a>",
        );
        assert!(shell_html.contains("https://www.rust-lang.org/"));

        // Switch search engine dynamically
        browser.search_engine = SearchEngine::Brave;
        assert_eq!(
            browser.search_engine.search_url("novaos"),
            "https://search.brave.com/search?q=novaos"
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_dynamic_viewport_and_dpr_sync() {
        let mut browser = AeroBrowser::with_viewport(1440, 900, 2.0);
        assert_eq!(browser.viewport_w, 1440);
        assert_eq!(browser.viewport_h, 900);
        assert!((browser.scale_factor - 2.0).abs() < 0.01);

        let html = "<html><body><div>hi</div></body></html>";
        let mock_http: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = aero_js_bridge::AeroJsBridge::with_page(
            "https://example.test/",
            html,
            mock_http,
            None,
        );
        aero_engine::js::JsEngineBackend::set_viewport(&mut sess, 1440, 900, 2.0);
        browser.tab_mgr.active_tab_mut().js_session = Some(crate::tab::SharedJsSession::new(sess));

        browser.set_viewport(1024, 640, 1.5);
        assert_eq!(browser.viewport_w, 1024);
        assert_eq!(browser.viewport_h, 640);
        let geo = browser.layout_geometry(1024, 640);
        let js_dims = browser
            .tab_mgr
            .active_tab()
            .js_session
            .as_ref()
            .unwrap()
            .0
            .borrow_mut()
            .eval_script("window.innerWidth + 'x' + window.innerHeight + '@' + window.devicePixelRatio")
            .unwrap();
        assert_eq!(js_dims, format!("{}x{}@1.5", geo.vp_w, geo.vp_h));
    }

    #[test]
    fn test_bookmark_folders_and_dropdown_navigation() {
        let mut browser = AeroBrowser::new();

        // 1. Dynamically create a bookmark folder and add bookmarks (no static pre-populated bookmarks)
        assert_eq!(browser.bookmarks.items.len(), 1);
        assert_eq!(browser.bookmarks.items[0].title(), "All Bookmarks");
        let folder_idx = browser.bookmarks.add_folder("My Work");
        browser
            .bookmarks
            .add_bookmark("Rust Docs", "https://doc.rust-lang.org", Some(folder_idx));
        browser.bookmarks.add_bookmark(
            "NovaOS Sheet",
            "https://docs.google.com/spreadsheets/d/novaos_build_plan",
            Some(folder_idx),
        );

        // 2. Open dynamic folder dropdown
        browser.open_bookmark_folder = Some(folder_idx);

        // 3. Render frame with open folder dropdown
        let mut surface = vec![0u32; 1024 * 720];
        browser.render(&mut surface, 1024, 720);
        let non_zero = surface.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 1000);

        // 4. Hit-test click inside dropdown on second item (NovaOS Sheet)
        let dd_w = 340;
        let dd_x = 12i32.min(1024 - dd_w - 8).max(8);
        let dd_y = TOTAL_CHROME_HEIGHT;
        let clicked = browser.handle_click(dd_x + 50, dd_y + 40, 1024, 720);
        assert!(clicked);
        assert_eq!(
            browser.active_tab().url,
            "https://docs.google.com/spreadsheets/d/novaos_build_plan"
        );
        assert!(browser.open_bookmark_folder.is_none());
    }

    #[test]
    fn test_main_toggle_menu_and_more_tools_submenu() {
        let mut browser = AeroBrowser::new();

        // 1. Click top-right hamburger toggle button [≡]
        let clicked = browser.handle_click(1024 - 20, 50, 1024, 720);
        assert!(clicked);
        assert!(browser.show_main_menu);

        // 2. Click "More tools >" in the main menu
        // menu_x = 1024 - 280 - 10 = 734
        // More tools is row 18 (y ~= TOTAL_CHROME_HEIGHT - 4 + 8 + 18 * 24 + dividers)
        browser.show_more_tools_submenu = true;

        // 3. Click "Developer tools" from submenu
        let sub_w = 260;
        let menu_x = 1024 - 350 - 12;
        let sub_x = menu_x - sub_w - 4;
        let sub_y = TOTAL_CHROME_HEIGHT + 236;
        // DevTools is at rel_y ~245
        let dev_clicked = browser.handle_click(sub_x + 50, sub_y + 245, 1024, 720);
        assert!(dev_clicked);
        assert!(browser.devtools.is_open);
        assert!(!browser.show_main_menu);
        assert!(!browser.show_more_tools_submenu);

        // 4. Open main menu again and click "Settings"
        browser.show_main_menu = true;
        let menu_y = TOTAL_CHROME_HEIGHT - 4;
        // Settings is at rel_y ~510
        let settings_clicked = browser.handle_click(menu_x + 50, menu_y + 510, 1024, 720);
        assert!(settings_clicked);
        assert_eq!(browser.active_tab().url, "about:settings");
        assert!(!browser.show_main_menu);
    }

    #[test]
    fn test_settings_page_rendering_and_category_navigation() {
        let mut browser = AeroBrowser::new();
        browser.navigate("about:settings");

        assert_eq!(browser.active_tab().url, "about:settings");
        let html = &browser.active_tab().html_source;
        assert!(html.contains("Get started"));
        assert!(html.contains("Appearance"));
        assert!(html.contains("Shields"));
        assert!(html.contains("Sync your settings across devices"));
        assert!(html.contains("Profile 1"));
        assert!(html.contains("Make Aero default browser"));
        assert!(html.contains("On startup"));
        assert!(html.contains("Dashboard"));

        // Click sidebar category: Appearance (index 1: y = TOTAL_CHROME_HEIGHT + 56 + 32)
        let clicked = browser.handle_click(80, TOTAL_CHROME_HEIGHT + 56 + 36, 1024, 720);
        assert!(clicked);
        assert_eq!(
            browser.active_tab().url,
            "about:settings?category=appearance"
        );
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero Theme & Colors"));

        // Click sidebar category: Shields (index 3: y = TOTAL_CHROME_HEIGHT + 56 + 3 * 32)
        let clicked_shields = browser.handle_click(80, TOTAL_CHROME_HEIGHT + 56 + 100, 1024, 720);
        assert!(clicked_shields);
        assert_eq!(browser.active_tab().url, "about:settings?category=shields");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero Brave Shields Engine"));

        // Click sidebar category: About Aero (index 16)
        let clicked_about =
            browser.handle_click(80, TOTAL_CHROME_HEIGHT + 56 + 16 * 32 + 10, 1024, 720);
        assert!(clicked_about);
        assert_eq!(browser.active_tab().url, "about:settings?category=about");
        assert!(browser
            .active_tab()
            .html_source
            .contains("About Aero Browser"));
        assert!(browser
            .active_tab()
            .html_source
            .contains("Multi-Paradigm Engine Architecture"));
    }

    #[test]
    fn test_devtools_panels_and_tab_switching() {
        let mut browser = AeroBrowser::new();
        assert!(!browser.devtools.is_open);

        // Open DevTools
        browser.devtools.is_open = true;
        assert_eq!(browser.devtools.active_tab, DevToolsTab::Elements);

        let devtools_y = 720 - browser.devtools.panel_height;

        // Click on Console tab (x: ~140, y: devtools_y + 12)
        // Tabs: Elements (58..136), Console (136..206), Sources (206..276), Network (276..346), Performance (346..438), Memory (438..508), Application (508..600)
        let clicked = browser.handle_click(160, devtools_y + 12, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.devtools.active_tab, DevToolsTab::Console);

        // Click on Network tab
        let clicked = browser.handle_click(300, devtools_y + 12, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.devtools.active_tab, DevToolsTab::Network);

        // Click on Performance tab
        let clicked = browser.handle_click(380, devtools_y + 12, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.devtools.active_tab, DevToolsTab::Performance);

        // Click on Memory tab
        let clicked = browser.handle_click(470, devtools_y + 12, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.devtools.active_tab, DevToolsTab::Memory);

        // Click on Application tab
        let clicked = browser.handle_click(550, devtools_y + 12, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.devtools.active_tab, DevToolsTab::Application);

        // Render full frame with Application tab open
        let mut surface = vec![0u32; 1024 * 720];
        browser.render(&mut surface, 1024, 720);
        let non_zero = surface.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 100_000);
    }

    #[test]
    fn test_devtools_options_popup_and_docking() {
        let mut browser = AeroBrowser::new();
        browser.devtools.is_open = true;

        // Open more options popup
        let devtools_y = 720 - browser.devtools.panel_height;
        let right_x = 1024 - 120;
        let clicked = browser.handle_click(right_x + 18, devtools_y + 12, 1024, 720);
        assert!(clicked);
        assert!(browser.devtools.show_more_options);

        // Click dock side: Left (pop_x + 105 + 30)
        let pop_x = 1024 - 240;
        let pop_y = devtools_y + 28 + 2;
        let clicked = browser.handle_click(pop_x + 140, pop_y + 15, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.devtools.dock_side, devtools::DockSide::Left);
        assert!(!browser.devtools.show_more_options);

        // Close DevTools button on Left-docked panel (dt_w = 440, close_x = 440 - 120 + 36 = 356)
        let geo = browser.layout_geometry(1024, 720);
        let clicked_close =
            browser.handle_click(geo.dt_x + geo.dt_w - 120 + 40, geo.dt_y + 12, 1024, 720);
        assert!(clicked_close);
        assert!(!browser.devtools.is_open);
    }

    #[test]
    fn test_devtools_mouse_drag_resize_and_docking_modes() {
        let mut browser = AeroBrowser::new();
        browser.devtools.is_open = true;

        // 1. Bottom Dock Drag Resize
        browser.devtools.dock_side = devtools::DockSide::Bottom;
        browser.devtools.panel_height = 300;
        let geo = browser.layout_geometry(1024, 720);
        assert_eq!(geo.dt_y, 720 - 300);

        // Mouse down on splitter handle
        let down = browser.handle_mouse_down(512, geo.dt_y - 2, 1024, 720);
        assert!(down);
        assert!(browser.devtools.is_dragging);
        assert_eq!(browser.devtools.drag_mode, DevToolsDragMode::ResizeBottom);

        // Drag up 60px -> height becomes 360
        let moved = browser.handle_mouse_move(512, geo.dt_y - 62, 1024, 720);
        assert!(moved);
        assert_eq!(browser.devtools.panel_height, 360);

        // Mouse up
        let up = browser.handle_mouse_up(512, geo.dt_y - 62, 1024, 720);
        assert!(up);
        assert!(!browser.devtools.is_dragging);

        // 2. Right Dock Drag Resize
        browser.devtools.dock_side = devtools::DockSide::Right;
        browser.devtools.panel_width = 400;
        let geo_r = browser.layout_geometry(1024, 720);
        assert_eq!(geo_r.dt_x, 1024 - 400);

        // Mouse down on vertical splitter
        let down_r = browser.handle_mouse_down(geo_r.dt_x - 2, 300, 1024, 720);
        assert!(down_r);
        assert_eq!(browser.devtools.drag_mode, DevToolsDragMode::ResizeRight);

        // Drag left 50px -> width becomes 450
        let moved_r = browser.handle_mouse_move(geo_r.dt_x - 52, 300, 1024, 720);
        assert!(moved_r);
        assert_eq!(browser.devtools.panel_width, 450);

        browser.handle_mouse_up(geo_r.dt_x - 52, 300, 1024, 720);

        // 3. Undocked Floating Window
        browser.devtools.dock_side = devtools::DockSide::Undocked;
        let geo_u = browser.layout_geometry(1024, 720);

        // Title bar drag moves window
        let down_u = browser.handle_mouse_down(geo_u.dt_x + 100, geo_u.dt_y + 10, 1024, 720);
        assert!(down_u);
        assert_eq!(browser.devtools.drag_mode, DevToolsDragMode::MoveUndocked);

        let moved_u = browser.handle_mouse_move(geo_u.dt_x + 130, geo_u.dt_y + 30, 1024, 720);
        assert!(moved_u);
        browser.handle_mouse_up(geo_u.dt_x + 130, geo_u.dt_y + 30, 1024, 720);

        // Render frame with undocked window
        let mut surface = vec![0u32; 1024 * 720];
        browser.render(&mut surface, 1024, 720);
        let non_zero = surface.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 100_000);
    }

    #[test]
    fn test_dynamic_persistent_bookmarks_star_dialog_and_manager() {
        let mut browser = AeroBrowser::new();
        browser.navigate("about:newtab");
        browser.last_non_internal_url = "https://github.com/firoze-hossain".to_owned();
        browser.last_non_internal_title = "Firoze GitHub".to_owned();

        // 1. Click Omnibox Bookmark Star -> opens interactive Bookmark Dialog
        let w = 1280usize;
        let omni_w = (w as i32 - 112 - 270).max(220);
        let star_x = 112 + omni_w - 20;
        let star_y = chrome::TAB_STRIP_HEIGHT + 15;
        assert!(browser.handle_click(star_x, star_y, w, 720));
        assert!(browser.bookmark_dialog_open);

        // Type custom suffix and click Done -> adds bookmark dynamically
        browser.handle_key_with_mods(0, '!', false);
        assert!(browser.bookmark_dialog_title.ends_with('!'));
        let dlg_x = (star_x - 340 + 30).clamp(12, w as i32 - 352);
        let dlg_y = chrome::TAB_STRIP_HEIGHT + chrome::NAVBAR_HEIGHT + 2;
        assert!(browser.handle_click(dlg_x + 280, dlg_y + 155, w, 720)); // Done
        assert!(!browser.bookmark_dialog_open);
        assert!(browser.bookmarks.is_bookmarked("about:newtab"));

        // 2. Dynamic about:bookmarks CRUD (add folder, remove url)
        browser.navigate("about:bookmarks?new_folder=1");
        assert!(browser
            .bookmarks
            .folder_names()
            .iter()
            .any(|f| f.starts_with("Folder ")));
        browser.navigate("about:bookmarks?remove=about:newtab");
        assert!(!browser.bookmarks.is_bookmarked("about:newtab"));

        // 3. Disk JSON persistence roundtrip
        let tmp_path = std::env::temp_dir().join("aero_bookmarks_test.json");
        let _ = std::fs::remove_file(&tmp_path);
        bookmarks::BookmarkManager::save_to_file(&browser.bookmarks.items, &tmp_path).unwrap();
        let reloaded = bookmarks::BookmarkManager::load_from_file(&tmp_path).unwrap();
        assert_eq!(reloaded.len(), browser.bookmarks.items.len());
        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn test_dynamic_toggle_menu_all_non_settings_options() {
        let mut browser = AeroBrowser::new();
        let w = 1280usize;
        let h = 720usize;

        // Open Main Toggle Menu
        assert!(browser.handle_click(w as i32 - 20, chrome::TAB_STRIP_HEIGHT + 15, w, h));
        assert!(browser.show_main_menu);

        let menu_x = w as i32 - 350 - 12;
        let menu_y = chrome::TOTAL_CHROME_HEIGHT - 4;

        // 1. Sidebar -> On shifts viewport x to 44px
        let pill_x = menu_x + 350 - 128;
        assert!(browser.handle_click(pill_x + 10, menu_y + 8 + 168, w, h));
        assert_eq!(browser.sidebar_mode, chrome::SidebarMode::On);
        assert_eq!(browser.layout_geometry(w, h).vp_x, 44);

        // 2. Zoom + / - updates zoom_pct live
        let zoom_x = menu_x + 350 - 104;
        assert!(browser.handle_click(zoom_x + 62, menu_y + 8 + 350, w, h)); // +
        assert_eq!(browser.zoom_pct, 110);
        assert!(browser.handle_click(zoom_x + 4, menu_y + 8 + 350, w, h)); // -
        assert!(browser.handle_click(zoom_x + 4, menu_y + 8 + 350, w, h)); // -
        assert_eq!(browser.zoom_pct, 90);

        // 3. Bookmarks and lists > submenu -> Show bookmarks bar toggle
        assert!(browser.handle_click(menu_x + 50, menu_y + 8 + 245, w, h));
        assert_eq!(browser.active_submenu, chrome::MenuSubmenuKind::Bookmarks);
        let bm_sub_x = menu_x - 270 - 4;
        let bm_sub_y = chrome::TOTAL_CHROME_HEIGHT + 216;
        assert!(browser.handle_click(bm_sub_x + 40, bm_sub_y + 8 + 56, w, h));
        assert!(!browser.show_bookmarks_bar);
        assert!(browser.chrome_height() < chrome::TOTAL_CHROME_HEIGHT as usize);

        // 4. Dynamic about:* pages & Clear Data & Extensions toggle & Private tab
        browser.new_private_tab(true);
        assert!(browser.active_tab().is_private && browser.active_tab().is_tor);

        browser.navigate("about:extensions?toggle=0");
        assert!(!browser.extensions_list[0].2);
        browser.navigate("about:task-manager");
        assert!(browser.active_tab().html_source.contains("Tab #"));
        browser.navigate("about:performance");
        assert!(browser.active_tab().html_source.contains("Open Tabs:"));
        browser.navigate("about:ai?q=rust");
        assert!(browser.active_tab().html_source.contains("Leo AI"));
        browser.navigate("about:clear-data?confirm=1");
        assert!(browser.history_entries.is_empty());

        // 5. Find bar (Ctrl+F) & Exit
        assert!(browser.handle_key_with_mods(b'f', 'f', true));
        assert!(browser.find_bar_open);
        assert!(browser.handle_click(w as i32 - 20, chrome::TAB_STRIP_HEIGHT + 15, w, h));
        assert!(browser.handle_click(menu_x + 40, menu_y + 8 + 530, w, h)); // Exit
        assert_eq!(browser.pending_window_action, Some(WindowAction::Close));
    }

    #[test]
    fn test_bookmark_bar_right_click_link_and_folder_context_menus() {
        let mut browser = AeroBrowser::new();
        let w = 1280usize;
        let h = 720usize;
        let bm_y = chrome::TAB_STRIP_HEIGHT + chrome::NAVBAR_HEIGHT + 12;

        // Add 1 folder with 2 links + 1 top-level link dynamically
        let fidx = browser.bookmarks.add_folder("Dev");
        browser
            .bookmarks
            .add_bookmark("Rust", "https://doc.rust-lang.org", Some(fidx));
        browser
            .bookmarks
            .add_bookmark("Crates", "https://crates.io", Some(fidx));
        browser
            .bookmarks
            .add_bookmark("GitHub", "https://github.com", None);

        // 1. Right-click Folder ("Dev") -> opens folder context menu (Image 3)
        assert!(browser.handle_right_click(25, bm_y, w, h));
        let ctx = browser.bookmark_context_menu.clone().unwrap();
        assert!(ctx.is_folder);
        assert_eq!(ctx.folder_link_count, 2);

        // Click "Open all (2)" (row 0) -> opens 2 tabs!
        let before_tabs = browser.tab_mgr.tabs.len();
        assert!(browser.handle_click(50, bm_y + 16, w, h));
        assert!(browser.bookmark_context_menu.is_none());
        assert_eq!(browser.tab_mgr.tabs.len(), before_tabs + 2);

        // 2. Right-click Link ("GitHub") -> Copy, then Paste onto empty bar!
        let link_x = 12 + ("Dev".len() as i32 * 8 + 28) + 16;
        assert!(browser.handle_right_click(link_x, bm_y, w, h));
        let ctx2 = browser.bookmark_context_menu.clone().unwrap();
        assert!(!ctx2.is_folder);

        // Copy row is at y = my + 8 + 3*24 + 7 + 24 + 7 + 24 = my + 142
        let my = bm_y;
        assert!(browser.handle_click(link_x + 20, my + 146, w, h));
        assert!(browser.bookmark_clipboard.is_some());

        // Right-click empty bar -> Paste!
        assert!(browser.handle_right_click(700, bm_y, w, h));
        assert!(browser.handle_click(720, my + 16, w, h));
        assert!(browser.bookmarks.items.len() >= 4);

        // 3. Left-click Folder ("Dev") opens clean child dropdown (Image 2)
        assert!(browser.handle_click(25, bm_y, w, h));
        assert_eq!(browser.open_bookmark_folder, Some(fidx));
    }

    #[test]
    fn test_http3_quic_and_symphonia_resample() {
        // 1. Verify symphonia decode + 48kHz stereo S16LE resampler for pure-Rust audio bridge
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&40u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&24000u32.to_le_bytes());
        wav.extend_from_slice(&48000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4u32.to_le_bytes());
        wav.extend_from_slice(&1234i16.to_le_bytes());
        wav.extend_from_slice(&(-1234i16).to_le_bytes());
        let dec = aero_engine::media::decode_audio_to_pcm_s16le(&wav, Some("wav")).unwrap();
        let pcm = aero_engine::media::resample_to_48khz_stereo_s16le(&dec);
        // 2 frames @ 24kHz -> 4 frames @ 48kHz stereo (4 * 4 bytes = 16 bytes)
        assert_eq!(pcm.len(), 16);

        // 2. Live HTTP/3 QUIC request against Cloudflare / Google HTTP/3 endpoint
        if let Some((status, _hdrs, body)) =
            crate::tab::Tab::http3_request("GET", "https://cloudflare-quic.com/", None, &[])
        {
            assert!(
                (200..400).contains(&status),
                "Unexpected H3 status {}",
                status
            );
            assert!(!body.is_empty());
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_persistent_tab_js_session_and_tick_bridge() {
        let mut browser = AeroBrowser::new();
        let html = r#"<html><body>
            <button id="playbtn">Play</button>
            <div id="state">init</div>
            <script>
                let n = 0;
                document.getElementById('playbtn').addEventListener('click', () => {
                    n++;
                    document.getElementById('state').textContent = 'playing:' + n;
                });
            </script>
        </body></html>"#;
        let mock_http: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = aero_js_bridge::AeroJsBridge::new_deferred(
            "https://www.youtube.com/watch?v=test&official=1",
            html,
            1280,
            720,
            1.0,
            mock_http,
            None,
        );
        sess.step_scripts(100);
        browser.tab_mgr.active_tab_mut().js_session = Some(crate::tab::SharedJsSession::new(sess));
        assert!(browser.dispatch_active_js_event("playbtn", "click"));
        let _ = browser.tick_animation();
        let live_text = browser
            .tab_mgr
            .active_tab()
            .live_dom
            .as_ref()
            .map(|d| d.text_content(d.doc_id))
            .unwrap_or_default();
        assert!(
            live_text.contains("playing:1"),
            "Expected persistent tab JS session to update live_dom on click+tick: {}",
            live_text
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_cookie_jar_session_document_cookie_and_logout_flow() {
        let mut browser = AeroBrowser::new();
        browser.logout_clear_cookies();
        assert!(!browser.has_session_for_domain("youtube.com"));

        // Inject an HttpOnly + JS-visible cookie into shared_jar for youtube.com
        {
            let yt = aero_engine::net::Url::parse("https://www.youtube.com/").unwrap();
            let now = aero_engine::net::CookieJar::current_epoch_secs();
            let mut j = browser.shared_jar.lock().unwrap();
            j.set_from_header_for_url(
                "SID=http_only_secret; Domain=youtube.com; Path=/; Secure; HttpOnly",
                &yt,
                now,
                false,
                false,
            );
            j.set_from_header_for_url(
                "PREF=theme=dark; Domain=youtube.com; Path=/; Secure",
                &yt,
                now,
                false,
                false,
            );
        }
        browser.sync_cookie_jar();
        assert!(browser.has_session_for_domain("youtube.com"));

        // Verify JsTabSession document.cookie exposes PREF but strictly hides HttpOnly SID,
        // and ignores JS attempts to set HttpOnly cookies.
        let html = r#"<html><body><div id="c"></div><script>
            document.cookie = 'EVIL=1; HttpOnly';
            document.cookie = 'JS_SET=ok; Path=/; Secure';
            document.getElementById('c').textContent = document.cookie;
        </script></body></html>"#;
        let mock_http: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = aero_js_bridge::AeroJsBridge::new_deferred(
            "https://www.youtube.com/",
            html,
            1280,
            720,
            1.0,
            mock_http,
            Some(browser.shared_jar.clone()),
        );
        sess.step_scripts(100);
        let out = {
            let d = aero_engine::js::JsEngineBackend::export_dom_tree(&sess);
            d.outer_html(d.doc_id)
        };
        assert!(
            out.contains("<div id=\"c\">PREF=theme=dark; JS_SET=ok</div>"),
            "Unexpected document.cookie div output: {}",
            out
        );
        assert!(
            !out.contains("http_only_secret"),
            "HttpOnly SID leaked to JS: {}",
            out
        );

        // Verify about:logout clears both cookie_jar and shared_jar
        browser.navigate("about:logout");
        assert!(!browser.has_session_for_domain("youtube.com"));
        assert!(browser.shared_jar.lock().unwrap().cookies.is_empty());
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase6_tab_cache_shields_v2_and_proxy_wiring() {
        let shields = Tab::shields_v2_engine();
        assert!(shields.should_block(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "news.example",
            aero_engine::shields::RequestResourceType::Script
        ));
        assert!(!shields.should_block(
            "https://news.example/app.js",
            "news.example",
            aero_engine::shields::RequestResourceType::Script
        ));

        {
            let mut cache = Tab::partitioned_http_cache().lock().unwrap();
            cache.store(
                "news.example",
                "https://news.example/article",
                200,
                b"<html><title>Cached Article</title><body>OK</body></html>".to_vec(),
                "max-age=600",
                Some("\"art-1\"".to_owned()),
                aero_engine::net::CookieJar::current_epoch_secs(),
            );
        }
        let (title, body, _, _) =
            Tab::fetch_live_web_session("https://news.example/article", None, None)
                .expect("should serve from PartitionedHttpCache without network");
        assert_eq!(title, "Cached Article");
        assert!(body.contains("OK"));
        assert_eq!(Tab::resolve_proxy_for_host("localhost"), "DIRECT");
        assert!(
            shields.rule_count() >= 20_000,
            "Expected >= 20k EasyList/EasyPrivacy rules in Shields v2"
        );
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_local_http_server_cache_cookies_css_and_shields() {
        use std::io::{Read, Write};
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Mutex,
        };

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = hits.clone();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_srv = stop.clone();

        let srv = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        if path == "/app.css" {
                            let css = "body { background-color: #112233; }";
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nCache-Control: max-age=120\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                css.len(),
                                css
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        } else {
                            hits_srv.fetch_add(1, Ordering::SeqCst);
                            let html = "<!doctype html><html><head><title>Local HTTP</title>\
                                <link rel=\"stylesheet\" href=\"/app.css\">\
                                <link rel=\"stylesheet\" href=\"https://doubleclick.net/ads.css\">\
                                </head><body><div class=\"ADBox\">Ad</div>\
                                <p id=\"res\">ok</p>\
                                <script>fetch('https://pagead2.googlesyndication.com/bad.js').catch(()=>{});</script>\
                                </body></html>";
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: max-age=120\r\nETag: \"local-1\"\r\nSet-Cookie: local_sid=v9; Path=/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                html.len(),
                                html
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        let jar = Arc::new(Mutex::new(aero_engine::net::CookieJar::new()));
        let url = format!("http://{}/page", addr);
        let (title1, body1, _, _) =
            Tab::fetch_live_web_session(&url, Some(jar.clone()), None).expect("first fetch");
        assert_eq!(title1, "Local HTTP");
        assert!(
            body1.contains("#112233"),
            "CSS stylesheet injected: {}",
            body1
        );
        assert!(
            body1.contains("data-aero-shields=\"1\""),
            "Cosmetic Shields CSS should be injected"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Verify Set-Cookie stored
        assert!(
            jar.lock()
                .unwrap()
                .cookies
                .iter()
                .any(|c| c.name == "local_sid" && c.value == "v9"),
            "Expected Set-Cookie from local HTTP server"
        );

        // Second request must be served from PartitionedHttpCache without hitting TCP server again
        let (title2, body2, _, _) =
            Tab::fetch_live_web_session(&url, Some(jar), None).expect("cached fetch");
        assert_eq!(title2, "Local HTTP");
        assert!(body2.contains("#112233"));
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "Second fetch must be served from PartitionedHttpCache"
        );

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_nonblocking_async_navigation_paints_before_scripts() {
        use std::io::{Read, Write};
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();

        let srv = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        if path == "/slow.css" {
                            std::thread::sleep(std::time::Duration::from_millis(200));
                            let css = "body { background-color: #223344; }";
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                css.len(),
                                css
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        } else {
                            let html = "<!doctype html><html><head><title>Async First Paint</title>\
                                <link rel=\"stylesheet\" href=\"/slow.css\"></head>\
                                <body><h1 id=\"msg\">Painted Early</h1>\
                                <script>document.getElementById('msg').textContent = 'Hydrated';</script>\
                                </body></html>";
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                html.len(),
                                html
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        let mut browser = AeroBrowser::with_viewport(900, 640, 2.0);
        let url = format!("http://{}/index.html", addr);
        let t0 = std::time::Instant::now();
        browser.navigate(&url);
        let nav_elapsed = t0.elapsed();
        assert!(
            browser.tab_mgr.active_tab().is_loading,
            "navigate() must return immediately in loading state without blocking on network/CSS/JS"
        );
        assert!(
            nav_elapsed < std::time::Duration::from_millis(50),
            "navigate() blocked for {:?}",
            nav_elapsed
        );

        let mut saw_html_before_css = false;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            let _ = browser.tick_animation();
            let tab = browser.tab_mgr.active_tab();
            if tab.html_source.contains("Painted Early") && !tab.html_source.contains("#223344") {
                saw_html_before_css = true;
            }
            if !tab.is_loading && tab.html_source.contains("#223344") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            saw_html_before_css,
            "First paint should have received HTML before slow.css completed"
        );
        assert!(!browser.tab_mgr.active_tab().is_loading);
        assert!(browser.tab_mgr.active_tab().html_source.contains("#223344"));

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[test]
    fn test_scroll_uses_cached_display_list_and_splits_fixed_layer() {
        let mut browser = AeroBrowser::with_viewport(800, 600, 1.0);
        let tab = browser.tab_mgr.active_tab_mut();
        tab.url = "about:scroll-layer-test".to_owned();
        tab.html_source = r#"<!doctype html><html><body style="margin:0;background:#fff">
            <header style="position:fixed;top:0;left:0;width:800px;height:48px;background:#112233;color:#fff">FixedNav</header>
            <div style="height:2200px;padding-top:60px;background:#f1f5f9">Body content</div>
        </body></html>"#
            .to_owned();
        tab.dom_version = 1;

        let mut surf = vec![0u32; 800 * 600];
        browser.render(&mut surf, 800, 600);
        assert!(browser.cached_display_list.is_some());
        assert!(browser.cached_dl_meta.is_some());
        assert!(
            browser.retained_compositor.layers.len() >= 2,
            "expected base + fixed overlay compositor layers, got {}",
            browser.retained_compositor.layers.len()
        );

        let initial_dl_len = browser.cached_display_list.as_ref().unwrap().items.len();
        assert!(browser.handle_scroll(180.0));
        browser.render(&mut surf, 800, 600);
        assert_eq!(
            browser.cached_display_list.as_ref().unwrap().items.len(),
            initial_dl_len
        );
        assert!(browser.retained_compositor.layers.len() >= 2);
        // Fixed header stays pinned at top row inside viewport after scroll
        let geo = browser.layout_geometry(800, 600);
        let header_sample_px = surf[(geo.vp_y + 10) * 800 + 400] & 0x00FF_FFFF;
        assert_eq!(header_sample_px, 0x0011_2233);
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_phase8_multiprocess_crash_recovery_and_oopif() {
        let mut browser = AeroBrowser::new();
        let tab1_id = browser.tab_mgr.active_tab().id as u64;
        browser.new_tab("about:blank");
        let tab2_id = browser.tab_mgr.active_tab().id as u64;

        let (r1, _) = browser
            .supervisor
            .isolation
            .assign_tab(tab1_id, "https://alpha.example.com/page");
        let (r2, _) = browser
            .supervisor
            .isolation
            .assign_tab(tab2_id, "https://beta.example.org/app");
        assert_ne!(r1, r2);

        // Spawn two real OS child processes (one per site-locked renderer)
        let spawn_sleeper = || {
            #[cfg(windows)]
            {
                std::process::Command::new("cmd")
                    .args(["/C", "ping -n 10 127.0.0.1 >nul"])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .spawn()
            }
            #[cfg(not(windows))]
            {
                std::process::Command::new("sleep")
                    .arg("10")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .spawn()
            }
        };
        let child1 = spawn_sleeper().expect("spawn renderer 1");
        let child2 = spawn_sleeper().expect("spawn renderer 2");

        browser
            .supervisor
            .children
            .push(aero_ipc::supervisor::ChildProcessHandle {
                renderer_id: r1,
                role: aero_ipc::ProcessRole::Renderer {
                    site_key: "https://alpha.example.com".to_owned(),
                },
                child: child1,
            });
        browser
            .supervisor
            .children
            .push(aero_ipc::supervisor::ChildProcessHandle {
                renderer_id: r2,
                role: aero_ipc::ProcessRole::Renderer {
                    site_key: "https://beta.example.org".to_owned(),
                },
                child: child2,
            });

        // Kill renderer 1 (`SIGKILL`) while renderer 2 stays alive
        browser.supervisor.children[0]
            .kill_process()
            .expect("SIGKILL renderer 1");
        let _ = browser.supervisor.children[0].child.wait();

        assert!(browser.poll_subprocesses());
        let tab1 = browser
            .tab_mgr
            .tabs
            .iter()
            .find(|t| t.id as u64 == tab1_id)
            .unwrap();
        let tab2 = browser
            .tab_mgr
            .tabs
            .iter()
            .find(|t| t.id as u64 == tab2_id)
            .unwrap();
        assert_eq!(tab1.url, "about:crashed");
        assert!(tab1.html_source.contains("Aw, Snap! This tab crashed"));
        assert_ne!(tab2.url, "about:crashed");
        assert_eq!(browser.supervisor.children.len(), 1);
        assert!(browser.supervisor.children[0].is_alive());

        // Cleanup renderer 2
        let _ = browser.supervisor.children[0].kill_process();
        let _ = browser.supervisor.children[0].child.wait();

        // OOPIF routing for cross-site iframe
        browser.tab_mgr.active_tab_mut().url = "https://news.example.com/article".to_owned();
        browser.tab_mgr.active_tab_mut().html_source =
            r#"<html><body><iframe src="https://ads.doubleclick.net/frame"></iframe></body></html>"#
                .to_owned();
        browser.sync_oopifs_for_active_tab();
        let assigns = browser.oopif_router.assignments_for_tab(tab2_id);
        assert_eq!(assigns.len(), 1);
        assert!(assigns[0].is_out_of_process);
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_phase9_ui_features_pdf_session_and_cdp_smoke() {
        let mut browser = AeroBrowser::new();

        // 9.1 Tab groups, containers, search, memory-saver discard/restore, find-in-page, omnibox, session restore
        let gid = browser.create_tab_group("Research", 0xFF25_63EB);
        let t2 = browser.new_tab_in_container("about:bookmarks", 1);
        assert!(browser.assign_tab_to_group(t2, Some(gid)));
        assert_eq!(browser.search_tabs("bookmarks").len(), 1);

        assert!(browser.discard_inactive_tab(0));
        assert!(browser.tab_mgr.tabs[0].discarded);
        browser.switch_to_tab(0);
        assert!(!browser.tab_mgr.tabs[0].discarded);

        let hits = browser.find_in_page("Aero");
        assert!(hits > 0);
        assert_eq!(browser.find_next(), if hits > 1 { 2 } else { 1 });
        assert!(!browser.omnibox_suggestions("Aero").is_empty());

        let sess_json = browser.export_session_json();
        let mut restored = AeroBrowser::new();
        assert!(restored.restore_session_json(&sess_json));
        assert_eq!(restored.tab_mgr.tabs.len(), 2);
        assert_eq!(restored.tab_mgr.tabs[1].container_id, 1);

        // Built-in PDF Viewer + Print-to-PDF
        let pdf_bytes = browser.print_active_tab_pdf();
        assert!(pdf::is_pdf_bytes(&pdf_bytes));
        browser.open_pdf_bytes("TestDoc", &pdf_bytes);
        assert!(browser.active_tab().html_source.contains("Aero PDF Viewer"));

        // MV3 extensions UI (`about:extensions`)
        let m = aero_engine::extensions::ExtensionManifest::parse(
            "ubo",
            r#"{"manifest_version":3,"name":"uBlock Origin Lite","version":"1.0","permissions":["declarativeNetRequest"]}"#,
        )
        .unwrap();
        browser
            .extension_mgr
            .install(aero_engine::extensions::InstalledExtension::new(m));
        browser.navigate("about:extensions");
        assert!(browser
            .active_tab()
            .html_source
            .contains("uBlock Origin Lite"));

        // 9.2 CDP Smoke Suite across DOM, CSS, Network, Runtime, Debugger, Page, Performance, Input
        let dom_res = cdp::dispatch_cdp_method(&mut browser, "DOM.getDocument", "{}");
        assert!(dom_res.contains("about:extensions"));
        let css_res = cdp::dispatch_cdp_method(&mut browser, "CSS.getComputedStyleForNode", "{}");
        assert!(css_res.contains("computedStyle"));
        let net_res = cdp::dispatch_cdp_method(&mut browser, "Network.getResponseBody", "{}");
        assert!(net_res.contains("Aero Extensions"));
        let rt_res = cdp::dispatch_cdp_method(
            &mut browser,
            "Runtime.evaluate",
            r#"{"expression":"1 + 2"}"#,
        );
        assert!(rt_res.contains("3"));
        let dbg_res = cdp::dispatch_cdp_method(&mut browser, "Debugger.setBreakpointByUrl", "{}");
        assert!(dbg_res.contains("bp-1"));
        let pdf_res = cdp::dispatch_cdp_method(&mut browser, "Page.printToPDF", "{}");
        assert!(pdf_res.contains("data"));
        let perf_res = cdp::dispatch_cdp_method(&mut browser, "Performance.getMetrics", "{}");
        assert!(perf_res.contains("Documents"));
        let _ = cdp::dispatch_cdp_method(&mut browser, "Input.dispatchKeyEvent", r#"{"text":"a"}"#);

        // Real TCP HTTP /json/version endpoint smoke check
        let srv = cdp::CdpServer::bind("127.0.0.1:0").expect("bind CDP server");
        let port = srv.port;
        let handle = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .write_all(b"GET /json/version HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .unwrap();
            let mut buf = [0u8; 512];
            let n = stream.read(&mut buf).unwrap();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        while !srv.accept_and_handle_once(&mut browser).unwrap() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let http_resp = handle.join().unwrap();
        assert!(http_resp.contains("Aero/1.0"));
        assert!(http_resp.contains("webSocketDebuggerUrl"));
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_phase10_enterprise_policies_dlp_and_diagnostics_pages() {
        let mut browser = AeroBrowser::new();

        // Diagnostics pages
        browser.navigate("aero://policy");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero Enterprise Policies"));
        browser.navigate("aero://gpu");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero GPU Internals"));
        browser.navigate("aero://net-internals");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero Net Internals"));
        browser.navigate("aero://memory");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero Memory Diagnostics"));
        browser.navigate("aero://processes");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Aero Multi-Process Explorer"));

        // URLBlocklist enforcement
        browser.policy_catalog.set(
            "URLBlocklist",
            aero_enterprise::PolicyValue::StringList(vec!["blocked-corp.invalid".to_owned()]),
            aero_enterprise::PolicySource::LinuxJson,
        );
        browser.navigate("https://blocked-corp.invalid/secret");
        assert!(browser
            .active_tab()
            .html_source
            .contains("Blocked by Enterprise Policy"));
        assert!(!browser.audit_log.events.is_empty());

        // DLP print, clipboard, and screenshot blocking
        browser.policy_catalog.set(
            "PrintingEnabled",
            aero_enterprise::PolicyValue::Bool(false),
            aero_enterprise::PolicySource::LinuxJson,
        );
        assert!(browser.print_active_tab_pdf().is_empty());

        browser.omnibox_focused = true;
        browser.omnibox_text = "confidential".to_owned();
        browser.policy_catalog.set(
            "ClipboardCopyAllowed",
            aero_enterprise::PolicyValue::Bool(false),
            aero_enterprise::PolicySource::LinuxJson,
        );
        assert!(browser.copy_text().is_none());

        browser.policy_catalog.set(
            "ScreenshotAllowed",
            aero_enterprise::PolicyValue::Bool(false),
            aero_enterprise::PolicySource::LinuxJson,
        );
        let shot = cdp::dispatch_cdp_method(&mut browser, "Page.captureScreenshot", "{}");
        assert!(shot.contains("blocked by enterprise DLP"));

        // Opt-in crash minidump
        assert!(browser.write_crash_minidump("test").is_none());
        browser.policy_catalog.set(
            "CrashMinidumpOptIn",
            aero_enterprise::PolicyValue::Bool(true),
            aero_enterprise::PolicySource::LinuxJson,
        );
        let dump = browser.write_crash_minidump("OOM").unwrap();
        assert!(dump.contains("OOM"));
    }

    #[test]
    fn test_issues_panel_and_aero_log_recording() {
        let mut browser = AeroBrowser::with_viewport(960, 700, 1.0);
        browser.devtools.is_open = true;
        browser.devtools.active_tab = DevToolsTab::Issues;

        let tmp_log = std::env::temp_dir().join(format!("aero_issues_{}.log", std::process::id()));
        let _ = std::fs::remove_file(&tmp_log);
        let prev = std::env::var_os("AERO_LOG_PATH");
        std::env::set_var("AERO_LOG_PATH", &tmp_log);

        browser.tab_mgr.active_tab_mut().record_issues(&[
            aero_engine::diagnostics::BrowserIssue::new(
                aero_engine::diagnostics::IssueSeverity::Error,
                aero_engine::diagnostics::IssueCategory::UnsupportedApi,
                "https://example.test/app.js",
                42,
                "TypeError: foo.bar is not a function",
            ),
        ]);
        browser.devtools.issues = browser.tab_mgr.active_tab().issues.clone();

        let mut surf = vec![0u32; 960 * 700];
        browser.render(&mut surf, 960, 700);
        let logged = std::fs::read_to_string(&tmp_log).expect("aero.log written");
        assert!(logged.contains("[ERROR][API] https://example.test/app.js:42"));
        assert_eq!(browser.devtools.issues.len(), 1);

        let _ = std::fs::remove_file(&tmp_log);
        match prev {
            Some(v) => std::env::set_var("AERO_LOG_PATH", v),
            None => std::env::remove_var("AERO_LOG_PATH"),
        }
    }

    #[test]
    fn test_js_worker_thread_survives_deep_dom_and_js_recursion() {
        let html = format!(
            "<!DOCTYPE html><html><body>{}<p id='ok'>alive</p>{}<script>\
            function blowup(n){{ return blowup(n+1); }}\
            blowup(0);\
            </script></body></html>",
            "<div>".repeat(800),
            "</div>".repeat(800)
        );
        let http_fn: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let handle = tab::JsWorkerHandle::spawn(
            "https://worker.aero.local/".to_owned(),
            html,
            1024,
            768,
            1.0,
            http_fn,
            None,
            String::new(),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut got_snapshot = None;
        while std::time::Instant::now() < deadline {
            if let Ok(rx) = handle.snap_rx.lock() {
                while let Ok(snap) = rx.try_recv() {
                    got_snapshot = Some(snap);
                }
            }
            if let Some(ref s) = got_snapshot {
                if !s.issues.is_empty() && s.dom.outer_html(s.dom.doc_id).contains("alive") {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = handle.cmd_tx.send(tab::JsWorkerCmd::Shutdown);
        let snap = got_snapshot.expect("aero-js-tab worker must emit snapshot without crashing");
        assert!(snap.dom.outer_html(snap.dom.doc_id).contains("alive"));
        assert!(
            snap.issues
                .iter()
                .any(|i| i.category == aero_engine::diagnostics::IssueCategory::JsException),
            "expected runaway recursion surfaced to worker issues, got: {:?}",
            snap.issues
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_day6_brave_ui_vertical_tabs_groups_speedreader_and_tor() {
        let mut browser = AeroBrowser::new();

        // 1. Vertical tabs + collapsible strip
        assert_eq!(browser.vertical_tab_strip_width(), 0);
        browser.toggle_vertical_tabs_collapsed();
        assert!(browser.vertical_tabs);
        assert!(browser.vertical_tabs_collapsed);
        assert_eq!(browser.vertical_tab_strip_width(), 44);
        browser.toggle_vertical_tabs_collapsed();
        assert!(!browser.vertical_tabs_collapsed);
        assert_eq!(browser.vertical_tab_strip_width(), 220);

        // 2. Tab groups with color labels & collapse
        let gid = browser.create_tab_group("YouTube", 0xFFFF_0000);
        assert!(browser.assign_tab_to_group(0, Some(gid)));
        browser.toggle_tab_group_collapse(gid);
        assert!(browser.tab_groups.iter().find(|g| g.id == gid).unwrap().collapsed);

        // 3. Speedreader auto-extract on article-rich DOM
        let long_body = "word ".repeat(150);
        let html = format!("<html><body><article><h1>News</h1><p>{long_body}</p></article></body></html>");
        browser.active_tab_mut().html_source = html;
        browser.toggle_speedreader();
        assert!(browser.speedreader_enabled);
        assert!(browser.active_tab().reader_mode);

        // 4. Private / Tor-routed window mode
        browser.new_private_tab(true);
        assert!(browser.active_tab().is_private && browser.active_tab().is_tor);
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_day7_chrome_productivity_cdp_and_firefox_containers() {
        let mut browser = AeroBrowser::new();

        // 1. Multi-profile switcher
        browser.switch_profile("WorkProfile");
        assert_eq!(browser.active_profile, "WorkProfile");
        assert_eq!(browser.active_profile_badge().as_deref(), Some("WorkProfile"));

        // 2. Download Manager (start, advance, pause, resume, progress, complete)
        let dl_id = browser.start_download("https://example.com/archive.zip", "archive.zip", 1000);
        assert!(browser.advance_download(dl_id, 400));
        assert_eq!(browser.downloads[0].progress_pct(), 40);
        assert!(browser.pause_download(dl_id));
        assert!(!browser.advance_download(dl_id, 200));
        assert!(browser.resume_download(dl_id));
        assert!(browser.advance_download(dl_id, 600));
        assert_eq!(browser.downloads[0].state, browser::DownloadState::Completed);
        assert_eq!(browser.downloads[0].progress_pct(), 100);

        // 3. Encrypted Password Vault + Autofill
        let master = b"aero-master-key-2026";
        browser.password_vault.save_encrypted_credential("github.com", "alice", "s3cr3t!", master);
        let filled = browser.password_vault.decrypt_credential("github.com", "alice", master);
        assert_eq!(filled.as_deref(), Some("s3cr3t!"));
        assert_ne!(browser.password_vault.decrypt_credential("github.com", "alice", b"wrong-key").as_deref(), Some("s3cr3t!"));

        // 4. Firefox Multi-Account Containers: 2 isolated GitHub/Gmail tabs side-by-side
        let t_work = browser.new_tab_in_container("about:blank", 1);
        let t_personal = browser.new_tab_in_container("about:blank", 2);
        assert_eq!(browser.tab_mgr.tabs[t_work].container_id, 1);
        assert_eq!(browser.tab_mgr.tabs[t_personal].container_id, 2);

        let jar_work = browser.jar_for_container(1);
        let jar_personal = browser.jar_for_container(2);
        jar_work.lock().unwrap().set_from_header("session=work_acct", "github.com", true, false);
        jar_personal.lock().unwrap().set_from_header("session=personal_acct", "github.com", true, false);
        let gh_url = aero_engine::net::Url::parse("https://github.com/").unwrap();
        assert_eq!(jar_work.lock().unwrap().header_for_url(&gh_url).as_deref(), Some("session=work_acct"));
        assert_eq!(jar_personal.lock().unwrap().header_for_url(&gh_url).as_deref(), Some("session=personal_acct"));

        // 5. Reader View typography & theme controls
        browser.active_tab_mut().html_source = "<html><body><article><h1>Doc</h1><p>Reader content paragraph.</p></article></body></html>".to_owned();
        browser.active_tab_mut().set_reader_theme(aero_engine::reader::ReaderTheme::Sepia);
        browser.active_tab_mut().set_reader_font_size(22);
        let reader_html = browser.active_tab().render_reader_html();
        assert!(reader_html.contains("22px"));
        assert!(reader_html.contains("Reader content paragraph."));

        // 6. Chrome DevTools / CDP live DOM, Console REPL, Network & Metrics
        let dom = cdp::dispatch_cdp_method(&mut browser, "DOM.getDocument", "{}");
        assert!(dom.contains("root"));
        let eval = cdp::dispatch_cdp_method(&mut browser, "Runtime.evaluate", r#"{"expression":"6*7"}"#);
        assert!(eval.contains("42"));
        let net = cdp::dispatch_cdp_method(&mut browser, "Network.getResponseBody", "{}");
        assert!(net.contains("body"));
    }

    #[cfg(feature = "std")]
    #[test]
    fn step1_spa_history_push_replace_popstate_hash_and_omnibox_sync() {
        let mut browser = AeroBrowser::new();
        let html = r#"<!doctype html><html><head>
            <title>Home</title>
            <link rel="icon" href="/assets/fav.png">
        </head><body>
            <button id="search"></button>
            <button id="watch"></button>
            <script>
                window.__pops = [];
                window.__hashes = [];
                document.getElementById('search').addEventListener('click', () => {
                    history.pushState({q:'rust'}, 'Results - App', '/results?search_query=rust');
                });
                document.getElementById('watch').addEventListener('click', () => {
                    history.pushState({v:'abc'}, 'Watch - App', '/watch?v=abc');
                });
                window.addEventListener('popstate', e => window.__pops.push(location.pathname + location.search + location.hash));
                window.addEventListener('hashchange', e => window.__hashes.push(location.hash));
            </script>
        </body></html>"#;
        let mock_http: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = aero_js_bridge::AeroJsBridge::new_deferred(
            "https://example.org/",
            html,
            1280,
            720,
            1.0,
            mock_http,
            None,
        );
        sess.step_scripts(100);
        {
            let tab = browser.tab_mgr.active_tab_mut();
            tab.url = "https://example.org/".to_owned();
            tab.history = vec![tab.url.clone()];
            tab.history_doc_ids = vec![tab.current_doc_id];
            tab.history_index = 0;
            tab.js_session = Some(crate::tab::SharedJsSession::new(sess));
        }
        let _ = browser.tick_animation();

        // 1. pushState to /results?search_query=rust updates tab.url, omnibox, title, favicon, and history
        assert!(browser.dispatch_active_js_event("search", "click"));
        let _ = browser.tick_animation();
        assert_eq!(browser.active_tab().url, "https://example.org/results?search_query=rust");
        assert_eq!(browser.omnibox_text, "https://example.org/results?search_query=rust");
        assert_eq!(browser.active_tab().title, "Results - App");
        assert_eq!(browser.active_tab().favicon_url.as_deref(), Some("https://example.org:443/assets/fav.png"));

        // 2. pushState to /watch?v=abc + hashchange + replaceState
        assert!(browser.dispatch_active_js_event("watch", "click"));
        let _ = browser.tick_animation();
        assert_eq!(browser.active_tab().url, "https://example.org/watch?v=abc");
        assert_eq!(browser.omnibox_text, "https://example.org/watch?v=abc");

        // 3. Same-document Back -> /results?search_query=rust, Forward -> /watch?v=abc
        assert!(browser.go_back());
        assert_eq!(browser.active_tab().url, "https://example.org/results?search_query=rust");
        assert_eq!(browser.omnibox_text, "https://example.org/results?search_query=rust");
        assert!(browser.go_forward());
        assert_eq!(browser.active_tab().url, "https://example.org/watch?v=abc");
        assert_eq!(browser.omnibox_text, "https://example.org/watch?v=abc");

        // Verify popstate fired on both traversals without reloading the document
        let pops = browser
            .active_tab()
            .js_session
            .as_ref()
            .unwrap()
            .0
            .borrow_mut()
            .eval_script("window.__pops.join('|')")
            .unwrap();
        assert_eq!(pops, "/results?search_query=rust|/watch?v=abc");
    }
}
