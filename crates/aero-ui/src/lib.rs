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
pub mod chrome;
pub mod devtools;
#[cfg(feature = "std")]
pub mod http3;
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
    fn test_youtube_search_typing_and_execution() {
        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com");
        assert_eq!(browser.active_tab().url, "https://www.youtube.com");

        // Click search box area to focus in-page search
        let handled = browser.handle_click(300, 110, 1024, 720);
        assert!(handled);
        assert!(browser.page_input_focused);
        assert!(!browser.omnibox_focused);

        // Type "vlad"
        browser.handle_key(0, 'v');
        browser.handle_key(0, 'l');
        browser.handle_key(0, 'a');
        browser.handle_key(0, 'd');
        assert_eq!(browser.page_search_query, "vlad");

        // Backspace
        browser.handle_key(8, '\x08');
        assert_eq!(browser.page_search_query, "vla");

        // Commit search with Enter
        browser.handle_key(13, '\n');
        assert!(!browser.page_input_focused);
        assert_eq!(
            browser.active_tab().url,
            "https://www.youtube.com/results?search_query=vla"
        );
        assert!(browser
            .active_tab()
            .html_source
            .to_lowercase()
            .contains("vla"));
    }

    #[test]
    fn test_omnibox_copy_paste_edit_and_new_tab_no_hang() {
        let mut browser = AeroBrowser::new();
        // Open YouTube in tab 1 and focus in-page search
        browser.navigate("https://www.youtube.com");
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
        for c in "youtube.com".chars() {
            browser.handle_key_with_mods(c as u8, c, false);
        }
        assert_eq!(browser.omnibox_text, "youtube.com");
    }

    #[test]
    fn test_google_default_search_engine_and_serp_link_navigation() {
        let mut browser = AeroBrowser::new();
        assert_eq!(browser.search_engine, SearchEngine::Google);

        // Type "youtub" in Omnibox and press Enter -> Google search SERP
        browser.omnibox_focused = true;
        browser.omnibox_text = "youtub".to_string();
        browser.omnibox_cursor = 6;
        browser.handle_key_with_mods(13, '\n', false);
        assert_eq!(
            browser.active_tab().url,
            "https://www.google.com/search?q=youtub"
        );
        assert!(browser
            .active_tab()
            .html_source
            .contains("https://www.youtube.com"));

        // Click the top YouTube result card -> navigates to YouTube homepage
        assert!(browser.handle_click(200, crate::chrome::TOTAL_CHROME_HEIGHT + 110, 1200, 780));
        assert_eq!(browser.active_tab().url, "https://www.youtube.com");

        // Switch search engine dynamically
        browser.search_engine = SearchEngine::Brave;
        assert_eq!(
            browser.search_engine.search_url("novaos"),
            "https://search.brave.com/search?q=novaos"
        );
    }

    #[test]
    fn test_youtube_search_history_remove_and_clear_all() {
        let mut browser = AeroBrowser::new();
        let initial_len = browser.yt_search_history.len();
        browser.record_yt_search("aero engine rust");
        assert_eq!(browser.yt_search_history[0], "aero engine rust");
        assert_eq!(browser.yt_search_history.len(), initial_len + 1);

        // Remove specific item
        browser
            .yt_search_history
            .retain(|h| h != "aero engine rust");
        assert_eq!(browser.yt_search_history.len(), initial_len);

        // Clear all
        browser.yt_search_history.clear();
        assert!(browser.yt_search_history.is_empty());
    }

    #[test]
    fn test_youtube_fullscreen_quality_and_vortex_separation() {
        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com/watch?v=bY1cozLiK14");
        let geo = browser.layout_geometry(1280, 720);

        // Vortex pill is docked above Up Next right column (not inside left video canvas)
        let (vpx, vpy, _, _) = VortexOverlayState::pill_rect(&geo);
        let player_right = 24 + (geo.vp_w as i32 - 410);
        assert!(
            vpx >= player_right || vpy < 130,
            "Vortex pill must not collide with video stage"
        );

        // Toggle Fullscreen via keyboard shortcut 'f'
        assert!(browser.handle_key_with_mods(0, 'f', false));
        assert!(browser.video_fullscreen);

        // Quality popup toggle + Escape dismisses popup then exits fullscreen
        browser.quality_menu_open = true;
        assert!(browser.handle_key_with_mods(27, '\0', false));
        assert!(!browser.quality_menu_open);
        assert!(browser.video_fullscreen);
        assert!(browser.handle_key_with_mods(27, '\0', false));
        assert!(!browser.video_fullscreen);

        // Toggle Description expand & Mute shortcut
        assert!(browser.handle_key_with_mods(0, 'm', false));
        assert!(browser.video_muted);
        browser.desc_expanded = true;
        browser.refresh_current_page();
        assert!(browser.active_tab().html_source.contains("Show less"));
    }

    #[test]
    fn test_youtube_video_streaming_and_playback_ticking() {
        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com/watch?v=bY1cozLiK14");

        assert!(browser.video_playing);
        assert_eq!(browser.playback_sec, 0);
        assert!(browser.is_animating());

        // Simulate 20 animation ticks (2 seconds)
        for _ in 0..20 {
            browser.tick_animation();
        }

        assert!(browser.playback_sec >= 1);
        let expected_ts = format!(
            "{:02}:{:02}",
            browser.playback_sec / 60,
            browser.playback_sec % 60
        );
        assert!(browser.active_tab().html_source.contains(&expected_ts));
        assert!(browser.active_tab().html_source.contains("SPECTRUM:"));

        // Toggle play/pause
        browser.video_playing = false;
        browser.refresh_current_page();
        assert!(browser.active_tab().html_source.contains("PAUSED"));
    }

    #[test]
    fn test_youtube_video_thematic_metadata_and_cinema_stage() {
        let v_vlad = Tab::get_video_by_id("bY1cozLiK14");
        assert!(v_vlad.title.contains("Vlad and Niki"));
        let (_, _, hud, _, tag, main, _, _, _, _, speaker) = Tab::get_player_stage_details(&v_vlad);
        assert!(hud.contains("4K UHD"));
        assert!(tag.contains("ICE CREAM"));
        assert!(main.contains("VLAD"));
        assert!(speaker.contains("VLAD"));

        let v_waqas = Tab::get_video_by_id("pagi23");
        assert!(v_waqas.title.contains("Pagol Naki"));
        let (_, _, hud_w, _, tag_w, main_w, _, _, _, _, speaker_w) =
            Tab::get_player_stage_details(&v_waqas);
        assert!(hud_w.contains("1080p"));
        assert!(tag_w.contains("STUDIO"));
        assert!(main_w.contains("PAGOL NAKI"));
        assert!(speaker_w.contains("WAQAS"));

        let v_parliament = Tab::get_video_by_id("yt_parliament");
        assert!(v_parliament.title.contains("Parliament"));
        let (_, _, hud_p, _, tag_p, main_p, _, _, _, _, speaker_p) =
            Tab::get_player_stage_details(&v_parliament);
        assert!(hud_p.contains("1080p60"));
        assert!(tag_p.contains("PARLIAMENT"));
        assert!(main_p.contains("MUGDHO PURO SANGSAD"));
        assert!(speaker_p.contains("ATN"));
    }

    #[test]
    fn test_print_feed_layout_cards() {
        let (_title, html) = Tab::build_youtube_page_html(
            "https://www.youtube.com?feed=true",
            "",
            false,
            false,
            true,
            false,
            4300,
            134,
            0,
        );
        let mut surface = vec![0u32; 1024 * 768];
        let (_height, dl) =
            aero_engine::render_html_to_surface(&html, &mut surface, 1024, 768, 0.0);
        for (i, item) in dl.items.iter().enumerate() {
            let s = format!("{:?}", item);
            if s.contains("Chupchap") || s.contains("Motiversity") || s.contains("MB") {
                println!("Item #{}: {:?}", i, item);
            }
        }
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
    fn test_youtube_background_tab_continues_playing_on_switch() {
        use std::sync::atomic::Ordering::Relaxed;

        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com/watch?v=_uUdJalMaF8");
        let yt_tab_id = browser.active_tab().id;
        assert!(browser.video_playing);
        assert!(browser.tab_mgr.tabs[0].has_playing_audio);

        let orig_stop = browser
            .live_stream_stop
            .clone()
            .expect("stream stop flag must exist");
        let orig_paused = browser
            .live_stream_paused
            .clone()
            .expect("stream paused flag must exist");
        assert!(!orig_stop.load(Relaxed));
        assert!(!orig_paused.load(Relaxed));

        // Open and switch to Tab 1 (non-YouTube)
        let new_idx = browser.new_tab("about:newtab");
        assert_eq!(new_idx, 1);
        assert_eq!(browser.active_tab().url, "about:newtab");
        assert!(!browser.tab_mgr.tabs[1].has_playing_audio);
        assert!(
            browser.tab_mgr.tabs[0].has_playing_audio,
            "Background YouTube tab must keep audio badge"
        );

        // Tab 0's stream must NOT be stopped or paused when switching tabs
        assert!(
            !orig_stop.load(Relaxed),
            "Switching tabs must NOT stop Tab 0 stream"
        );
        assert!(
            !orig_paused.load(Relaxed),
            "Switching tabs must NOT pause Tab 0 stream"
        );
        assert!(
            browser.is_animating(),
            "is_animating must remain true while background tab plays"
        );

        // Advance 20 animation ticks while Tab 1 is active
        for _ in 0..20 {
            let _ = browser.tick_animation();
            assert!(!orig_paused.load(Relaxed));
        }

        // Switch back to Tab 0 and verify it remained playing with updated progress
        browser.switch_to_tab(0);
        assert_eq!(browser.active_tab().id, yt_tab_id);
        assert!(
            browser.video_playing,
            "Returning to YouTube tab must remain playing"
        );
        assert_eq!(
            browser.playback_sec, 2,
            "Background tab timeline must have kept advancing"
        );
        assert!(!orig_stop.load(Relaxed));

        // Open a 2nd YouTube tab? Wait: switching cleanly kills ONLY closed tab
        browser.switch_to_tab(1);
        browser.close_tab_at(0);
        assert!(
            orig_stop.load(Relaxed),
            "Closing playing tab must stop its stream cleanly"
        );
    }

    #[test]
    fn test_youtube_aspect_fit_and_related_lockup_parsing() {
        // 1. Test lockupViewModel Up Next parsing (real distinct titles instead of cloned search title)
        let sample_html = r#"
            {"lockupViewModel":{"contentImage":{"thumbnailViewModel":{"overlays":[{"thumbnailBottomOverlayViewModel":{"badges":[{"thumbnailBadgeViewModel":{"text":"04:15","animationActivationTargetId":"vidAAA11111"}}]}}]}},"metadata":{"lockupMetadataViewModel":{"title":{"content":"First Related Song"}}}}}
            {"lockupViewModel":{"contentImage":{"thumbnailViewModel":{"overlays":[{"thumbnailBottomOverlayViewModel":{"badges":[{"thumbnailBadgeViewModel":{"text":"08:30","animationActivationTargetId":"A8RXdGoPBew"}}]}}]}},"metadata":{"lockupMetadataViewModel":{"title":{"content":"Current Playing Video"}}}}}
            {"lockupViewModel":{"contentImage":{"thumbnailViewModel":{"overlays":[{"thumbnailBottomOverlayViewModel":{"badges":[{"thumbnailBadgeViewModel":{"text":"12:05","animationActivationTargetId":"vidBBB22222"}}]}}]}},"metadata":{"lockupMetadataViewModel":{"title":{"content":"Second Related Video"}}}}}
        "#;
        let related = tab::Tab::parse_related_watch_videos(sample_html, "A8RXdGoPBew");
        assert_eq!(related.len(), 2);
        assert_eq!(related[0].video_id, "vidAAA11111");
        assert_eq!(related[0].title, "First Related Song");
        assert_eq!(related[0].duration, "04:15");
        assert_eq!(related[1].video_id, "vidBBB22222");
        assert_eq!(related[1].title, "Second Related Video");

        // 2. Test portrait (9:16) stream frame preserves black pillarbox margins in 16:9 stage
        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com/watch?v=A8RXdGoPBew");
        browser.live_stream_dims = Some(std::sync::Arc::new(std::sync::Mutex::new((200, 400))));
        browser.live_stream_frame = Some(std::sync::Arc::new(std::sync::Mutex::new(Some(
            vec![0x00FF8844; 200 * 400],
        ))));
        let mut surface = vec![0u32; 1280 * 720];
        browser.render(&mut surface, 1280, 720);
        // Viewport starts at y = TOTAL_CHROME_HEIGHT (108). Stage top y in viewport = 70 -> surface y = 178 + 100 = 278.
        let sample_y = chrome::TOTAL_CHROME_HEIGHT as usize + 180;
        let left_margin_px = surface[sample_y * 1280 + 40];
        let center_px = surface[sample_y * 1280 + 25 + ((1280 - 412) / 2)];
        assert_eq!(
            left_margin_px, 0x00000000,
            "Left pillarbox border of portrait Short must be crisp black"
        );
        assert_eq!(
            center_px, 0x00FF8844,
            "Center of portrait Short must contain decoded frame pixel"
        );
        browser.stop_live_video_stream();
    }

    #[test]
    fn test_youtube_flex_topbar_svg_sidebar_and_dynamic_feed_parsing() {
        let sample_feed = r#"
            {"videoRenderer":{"videoId":"vid11111111","title":{"runs":[{"text":"Live Rust Engine Tutorial"}]},"shortBylineText":{"runs":[{"text":"Aero Dev"}]},"viewCountText":{"simpleText":"120K views"},"lengthText":{"simpleText":"15:20"},"publishedTimeText":{"simpleText":"1 day ago"}}}
            {"lockupViewModel":{"contentImage":{"thumbnailViewModel":{"overlays":[{"thumbnailBottomOverlayViewModel":{"badges":[{"thumbnailBadgeViewModel":{"text":"09:42","animationActivationTargetId":"vid22222222"}}]}}]}},"metadata":{"lockupMetadataViewModel":{"title":{"content":"Dynamic Home Lockup Video"},"metadataParts":{"runs":[{"text":"Music Channel"}]}}}}}
        "#;
        let parsed = tab::Tab::parse_youtube_videos_from_html(sample_feed);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].video_id, "vid11111111");
        assert_eq!(parsed[0].title, "Live Rust Engine Tutorial");
        assert_eq!(parsed[1].video_id, "vid22222222");
        assert_eq!(parsed[1].title, "Dynamic Home Lockup Video");

        let search_html = tab::Tab::build_youtube_search_results_html(
            "saki saki",
            &parsed,
            "saki saki",
            false,
            false,
        );
        assert!(
            search_html
                .contains("display: flex; align-items: center; justify-content: space-between;"),
            "Search topbar must use Flexbox layout so search & mic buttons stay aligned on one row"
        );
        assert!(
            !search_html.contains("[🏠 Home]") && !search_html.contains("[⚡ Shorts]"),
            "Sidebar must use SVG icons without bracketed emoji placeholders"
        );
        assert!(search_html.contains("Live Rust Engine Tutorial"));

        let feed_html = tab::Tab::build_youtube_feed_html("All", &parsed, "", false, false);
        assert!(feed_html
            .contains("display: flex; align-items: center; justify-content: space-between;"));
        assert!(feed_html.contains("href=\"https://www.youtube.com/watch?v=vid11111111\""));
        assert!(!feed_html.contains("[🏠 Home]") && !feed_html.contains("MASJID NABAWI"));
    }

    #[test]
    fn test_youtube_fullscreen_and_volume_preserve_stream_position() {
        use std::sync::atomic::Ordering::Relaxed;

        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com/watch?v=A8RXdGoPBew");
        browser.stop_live_video_stream();

        let stop_arc = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let paused_arc = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let vol_arc = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(85));
        let clock_arc = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(42_000));
        browser.live_stream_stop = Some(stop_arc.clone());
        browser.live_stream_paused = Some(paused_arc.clone());
        browser.live_stream_volume = Some(vol_arc.clone());
        browser.live_stream_clock_ms = Some(clock_arc.clone());
        browser.playback_sec = 42;
        browser.save_active_media_session();

        // Enter Fullscreen by clicking Fullscreen button (right edge of embedded controls)
        let geo = browser.layout_geometry(1280, 720);
        let pw = (geo.vp_w as i32 - 410).max(320);
        let full_btn_x = 24 + pw - 30;
        let ctrl_click_y = chrome::TOTAL_CHROME_HEIGHT + 69 + 488 + 18;
        assert!(browser.handle_click(full_btn_x, ctrl_click_y, 1280, 720));
        assert!(browser.video_fullscreen);
        assert!(
            !stop_arc.load(Relaxed),
            "Entering fullscreen must NOT stop/restart active stream"
        );
        assert_eq!(
            browser.playback_sec, 42,
            "Entering fullscreen must preserve current playback timestamp"
        );

        // Adjust volume live (+ / - / Mute) without restarting stream
        assert!(browser.handle_key_with_mods(0, '+', false));
        assert_eq!(browser.volume_pct, 95);
        assert_eq!(vol_arc.load(Relaxed), 95);
        assert!(browser.handle_key_with_mods(0, '-', false));
        assert!(browser.handle_key_with_mods(0, '-', false));
        assert_eq!(browser.volume_pct, 75);
        assert_eq!(vol_arc.load(Relaxed), 75);
        assert!(browser.handle_key_with_mods(0, 'm', false));
        assert!(browser.video_muted);
        assert_eq!(vol_arc.load(Relaxed), 0);
        assert!(
            !stop_arc.load(Relaxed),
            "Volume/mute adjustments must NOT restart stream"
        );

        // Pause immediately sets live_stream_paused synchronously
        assert!(browser.handle_key_with_mods(b' ', ' ', false));
        assert!(!browser.video_playing);
        assert!(paused_arc.load(Relaxed));

        // Exit Fullscreen by clicking Exit Full button (bottom-right of fullscreen controls)
        let ex_y = chrome::TOTAL_CHROME_HEIGHT + geo.vp_h as i32 - 20;
        assert!(browser.handle_click(geo.vp_w as i32 - 40, ex_y, 1280, 720));
        assert!(!browser.video_fullscreen);
        assert!(
            !stop_arc.load(Relaxed),
            "Exiting fullscreen must NOT stop/restart active stream"
        );
        assert_eq!(browser.playback_sec, 42);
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
    fn test_youtube_hand_cursor_and_comments_parsing() {
        let mut browser = AeroBrowser::new();
        let w = 1280usize;
        let h = 720usize;

        // Toggle menu button (≡) and Bookmark star in chrome should show Pointer cursor
        let tb_y = crate::chrome::TAB_STRIP_HEIGHT + crate::chrome::NAVBAR_HEIGHT / 2;
        assert_eq!(
            browser.cursor_icon_at(w as i32 - 20, tb_y, w, h),
            crate::AeroCursor::Pointer
        );

        // Set active tab to YouTube Watch page
        {
            let tab = browser.tab_mgr.active_tab_mut();
            tab.url = "https://www.youtube.com/watch?v=z5y0Cip_TdE".to_string();
        }
        let ch = browser.chrome_height() as i32;
        let sc_x = ((w as i32).saturating_sub(420) / 2).max(200);

        // Hovering over YouTube Hamburger / YouTube Logo at top-left -> Pointer
        assert_eq!(
            browser.cursor_icon_at(24, ch + 24, w, h),
            crate::AeroCursor::Pointer
        );
        assert_eq!(
            browser.cursor_icon_at(90, ch + 24, w, h),
            crate::AeroCursor::Pointer
        );
        // Hovering over YouTube Search pill -> Text
        assert_eq!(
            browser.cursor_icon_at(sc_x + 40, ch + 24, w, h),
            crate::AeroCursor::Text
        );

        // Parse both modern commentEntityPayload and legacy commentRenderer JSON formats
        let entity_json = r#"{
            "header":{"commentsHeaderRenderer":{"countText":{"runs":[{"text":"14,532 Comments"}]}}},
            "frameworkUpdates":{"entityBatchUpdate":{"mutations":[
                {"payload":{"commentEntityPayload":{
                    "properties":{"content":{"content":"Understanding - 0%\nVibe - 200%"},"publishedTime":"3 months ago"},
                    "author":{"displayName":"@Vandana-u1t"},
                    "toolbar":{"likeCountNotliked":"21K","replyCount":"618"}
                }}}
            ]}}
        }"#;
        let (cnt1, cmts1) = crate::tab::Tab::parse_youtube_comments_json(entity_json);
        assert_eq!(cnt1, "14,532 Comments");
        assert_eq!(cmts1.len(), 1);
        assert_eq!(cmts1[0].author, "@Vandana-u1t");
        assert_eq!(cmts1[0].published, "3 months ago");
        assert!(cmts1[0].text.contains("Vibe - 200%"));
        assert_eq!(cmts1[0].likes, "21K");
        assert_eq!(cmts1[0].replies, "618");

        let legacy_json = r#"{
            "commentRenderer":{
                "authorText":{"simpleText":"@Krishna_gamerz_861"},
                "publishedTimeText":{"runs":[{"text":"2 hours ago"}]},
                "contentText":{"runs":[{"text":"Nice song!"}]},
                "voteCount":{"simpleText":"16"},
                "replyCount":3
            }
        }"#;
        let (_cnt2, cmts2) = crate::tab::Tab::parse_youtube_comments_json(legacy_json);
        assert_eq!(cmts2.len(), 1);
        assert_eq!(cmts2[0].author, "@Krishna_gamerz_861");
        assert_eq!(cmts2[0].published, "2 hours ago");
        assert_eq!(cmts2[0].text, "Nice song!");
        assert_eq!(cmts2[0].likes, "16");
        assert_eq!(cmts2[0].replies, "3");
    }

    #[test]
    fn test_youtube_search_click_target_and_live_comments() {
        // 1. Live comments via InnerTube /youtubei/v1/next
        let (cnt, cmts) = crate::tab::Tab::fetch_youtube_comments("dQw4w9WgXcQ");
        assert!(!cnt.is_empty(), "Expected live comment count text");
        assert!(
            !cmts.is_empty(),
            "Expected live comments parsed from InnerTube next"
        );

        // 2. Search results click hits exact video card under cursor via DisplayList
        let mut browser = AeroBrowser::new();
        let w = 1280usize;
        let h = 720usize;
        browser.navigate("https://www.youtube.com/results?search_query=saki+saki");
        let mut surf = vec![0u32; w * h];
        browser.render(&mut surf, w, h);

        let dl = browser
            .cached_display_list
            .clone()
            .expect("DisplayList rendered");
        let mut watch_links: Vec<(String, i32, i32)> = Vec::new();
        for probe_y in (110..680).step_by(30) {
            if let Some(aero_engine::render::HitAction::Link(href)) =
                dl.hit_test_action(420.0, probe_y as f32)
            {
                if href.contains("watch?v=") && !watch_links.iter().any(|(u, _, _)| u == href) {
                    watch_links.push((href.clone(), 420, probe_y));
                }
            }
        }
        assert!(
            watch_links.len() >= 2,
            "Expected at least 2 search result cards"
        );
        let (expected_url, cx, cy) = watch_links[1].clone();
        let ch = browser.chrome_height() as i32;
        assert!(browser.handle_click(cx, ch + cy, w, h));
        assert_eq!(browser.active_tab().url, expected_url);
    }

    #[test]
    #[ignore = "Requires live internet access to youtube.com (run with --ignored)"]
    fn test_youtube_5eqb_live_video_frames_and_audio_clock() {
        let mut browser = AeroBrowser::new();
        browser.navigate("https://www.youtube.com/watch?v=5Eqb_-j3FDA");
        let mut got_frame = false;
        for _ in 0..80 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            browser.tick_animation();
            if let Some(ref fb) = browser.live_stream_frame {
                if let Ok(guard) = fb.lock() {
                    if let Some(ref px) = *guard {
                        if !px.is_empty() {
                            got_frame = true;
                            break;
                        }
                    }
                }
            }
        }
        assert!(
            got_frame,
            "Expected live decoded video frames for 5Eqb_-j3FDA"
        );
        browser.stop_live_video_stream();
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
        let sess = aero_engine::js::JsTabSession::new(
            "https://www.youtube.com/watch?v=test&official=1",
            html,
            1280,
            720,
            mock_http,
        );
        browser.tab_mgr.active_tab_mut().js_session = Some(crate::tab::SharedJsSession::new(sess));
        assert!(browser.dispatch_active_js_event("playbtn", "click"));
        let _ = browser.tick_animation();
        let live_text = browser
            .tab_mgr
            .active_tab()
            .live_dom
            .as_ref()
            .map(|d| d.text_content())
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
        assert!(!browser.has_youtube_session());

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
        assert!(browser.has_youtube_session());

        // Verify JsTabSession document.cookie exposes PREF but strictly hides HttpOnly SID,
        // and ignores JS attempts to set HttpOnly cookies.
        let html = r#"<html><body><div id="c"></div><script>
            document.cookie = 'EVIL=1; HttpOnly';
            document.cookie = 'JS_SET=ok; Path=/; Secure';
            document.getElementById('c').textContent = document.cookie;
        </script></body></html>"#;
        let mock_http: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let sess = aero_engine::js::JsTabSession::new_with_cookies(
            "https://www.youtube.com/",
            html,
            1280,
            720,
            mock_http,
            Some(browser.shared_jar.clone()),
        );
        let out = sess.export_html();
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
        assert!(!browser.has_youtube_session());
        assert!(browser.shared_jar.lock().unwrap().cookies.is_empty());
    }

    #[cfg(feature = "std")]
    #[test]
    #[ignore = "Requires live internet access to youtube.com"]
    fn test_live_youtube_official_and_mobile_validation() {
        let handle = std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let jar = std::sync::Arc::new(std::sync::Mutex::new(aero_engine::net::CookieJar::new()));

                // 1. Official desktop watch page with &official=1
                match crate::tab::Tab::fetch_live_web_session(
                    "https://www.youtube.com/watch?v=5Eqb_-j3FDA&official=1",
                    Some(jar.clone()),
                    None,
                ) {
                    Ok((title, html, logs, sess_opt)) => {
                        println!(
                            "[LIVE OFFICIAL WATCH] title={:?} html_len={} js_logs_count={} has_session={} mse_pipelines={}",
                            title,
                            html.len(),
                            logs.len(),
                            sess_opt.is_some(),
                            aero_engine::js::active_mse_pipeline_count(),
                        );
                        for (i, l) in logs.iter().take(15).enumerate() {
                            println!("  [WATCH JS LOG {}] {}", i, l);
                        }
                        if let Some(sess) = sess_opt {
                            let mut s = sess.0.borrow_mut();
                            s.tick(500);
                            let video_probe = s.eval(
                                "(function(){ const v = document.querySelector('video'); return v ? ('video:ready=' + v.readyState + ',src=' + (v.src||'').slice(0,40)) : 'no-video-el'; })()"
                            );
                            println!("  [WATCH VIDEO PROBE] {:?}", video_probe);
                        }
                    }
                    Err(e) => println!("[LIVE OFFICIAL WATCH ERROR] {}", e),
                }

                // 2. Official mobile YouTube homepage
                match crate::tab::Tab::fetch_live_web_session("https://m.youtube.com/", Some(jar.clone()), None) {
                    Ok((title, html, logs, _)) => {
                        println!(
                            "[LIVE MOBILE YT] title={:?} html_len={} js_logs_count={}",
                            title,
                            html.len(),
                            logs.len(),
                        );
                        for (i, l) in logs.iter().take(15).enumerate() {
                            println!("  [MOBILE JS LOG {}] {}", i, l);
                        }
                    }
                    Err(e) => println!("[LIVE MOBILE YT ERROR] {}", e),
                }

                // 3. Probe Range request past ~31s on unauthenticated stream (honest CDN status check)
                if let Some((v_url, _a_url, quals, chosen)) =
                    crate::tab::Tab::fetch_youtube_av_streams_with_quality("5Eqb_-j3FDA", "720p")
                {
                    println!("[STREAM PROBE] chosen={} quals={:?}", chosen, quals);
                    let client = reqwest::blocking::Client::builder()
                        .timeout(std::time::Duration::from_secs(10))
                        .build()
                        .unwrap();
                    let ua = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X)";
                    let r0 = client.get(&v_url).header("User-Agent", ua).header("Range", "bytes=0-1023").send();
                    let r_late = client.get(&v_url).header("User-Agent", ua).header("Range", "bytes=5000000-5001023").send();
                    println!(
                        "[CDN RANGE STATUS] 0-1KB={:?} 5MB-gate={:?}",
                        r0.map(|r| r.status().as_u16()),
                        r_late.map(|r| r.status().as_u16())
                    );
                }
            })
            .unwrap();
        handle.join().unwrap();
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
    }
}
