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
pub mod shields_panel;
pub mod tab;
pub mod vortex_bridge;

pub use bookmarks::{Bookmark, BookmarkManager};
pub use browser::{AeroBrowser, AeroCursor, LayoutGeometry, SearchEngine, WindowAction};
pub use chrome::{
    hit_test_chrome, render_chrome, ChromeClickTarget, BOOKMARKS_HEIGHT, NAVBAR_HEIGHT,
    TAB_STRIP_HEIGHT, TOTAL_CHROME_HEIGHT,
};
pub use devtools::{
    render_devtools_panel, DevToolsDragMode, DevToolsState, DevToolsTab, DockSide,
};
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
        browser.tab_mgr.new_tab("about:version", &browser.shields.stats);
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
        assert_eq!(browser.active_tab().url, "https://www.youtube.com/results?search_query=vla");
        assert!(browser.active_tab().html_source.to_lowercase().contains("vla"));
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
        assert_eq!(browser.active_tab().url, "https://www.google.com/search?q=youtub");
        assert!(browser.active_tab().html_source.contains("https://www.youtube.com"));

        // Click the top YouTube result card -> navigates to YouTube homepage
        assert!(browser.handle_click(200, crate::chrome::TOTAL_CHROME_HEIGHT + 110, 1200, 780));
        assert_eq!(browser.active_tab().url, "https://www.youtube.com");

        // Switch search engine dynamically
        browser.search_engine = SearchEngine::Brave;
        assert_eq!(browser.search_engine.search_url("novaos"), "https://search.brave.com/search?q=novaos");
    }

    #[test]
    fn test_youtube_search_history_remove_and_clear_all() {
        let mut browser = AeroBrowser::new();
        let initial_len = browser.yt_search_history.len();
        browser.record_yt_search("aero engine rust");
        assert_eq!(browser.yt_search_history[0], "aero engine rust");
        assert_eq!(browser.yt_search_history.len(), initial_len + 1);

        // Remove specific item
        browser.yt_search_history.retain(|h| h != "aero engine rust");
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
        assert!(vpx >= player_right || vpy < 130, "Vortex pill must not collide with video stage");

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

        assert_eq!(browser.playback_sec, 2); // 00:02
        assert!(browser.active_tab().html_source.contains("00:02"));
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
        let (_, _, hud_w, _, tag_w, main_w, _, _, _, _, speaker_w) = Tab::get_player_stage_details(&v_waqas);
        assert!(hud_w.contains("1080p"));
        assert!(tag_w.contains("STUDIO"));
        assert!(main_w.contains("PAGOL NAKI"));
        assert!(speaker_w.contains("WAQAS"));

        let v_parliament = Tab::get_video_by_id("yt_parliament");
        assert!(v_parliament.title.contains("Parliament"));
        let (_, _, hud_p, _, tag_p, main_p, _, _, _, _, speaker_p) = Tab::get_player_stage_details(&v_parliament);
        assert!(hud_p.contains("1080p60"));
        assert!(tag_p.contains("PARLIAMENT"));
        assert!(main_p.contains("MUGDHO PURO SANGSAD"));
        assert!(speaker_p.contains("ATN"));
    }

    #[test]
    fn test_print_feed_layout_cards() {
        let (_title, html) = Tab::build_youtube_page_html("https://www.youtube.com?feed=true", "", false, false, true, false, 4300, 134, 0);
        let mut surface = vec![0u32; 1024 * 768];
        let (_height, dl) = aero_engine::render_html_to_surface(&html, &mut surface, 1024, 768, 0.0);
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

        // 1. Verify default bookmark folders matching user's Brave bar
        let f_7th = browser.bookmarks.items.iter().find(|b| b.title() == "7th Dream Pr...").unwrap();
        assert!(f_7th.is_folder());
        let children = f_7th.children().unwrap();
        assert!(children.iter().any(|c| c.title().contains("Google Sheets")));
        assert!(children.iter().any(|c| c.title() == "novaos"));
        assert!(children.iter().any(|c| c.title() == "roze"));
        assert!(children.iter().any(|c| c.title() == "stratosdb"));

        // 2. Click folder to open dropdown
        let folder_idx = browser.bookmarks.items.iter().position(|b| b.title() == "7th Dream Pr...").unwrap();
        browser.open_bookmark_folder = Some(folder_idx);

        // 3. Render frame with open folder dropdown
        let mut surface = vec![0u32; 1024 * 720];
        browser.render(&mut surface, 1024, 720);
        let non_zero = surface.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 1000);

        // 4. Hit-test click inside dropdown on NovaOS_Build_Plan.xlsx
        // dd_x is calculated from folder position, dd_y is TOTAL_CHROME_HEIGHT
        let mut fx = 12;
        for (i, bm) in browser.bookmarks.items.iter().enumerate() {
            if i == folder_idx { break; }
            fx += (bm.title().len() * 8) as i32 + 28;
        }
        let dd_w = 320;
        let dd_x = fx.min(1024 - dd_w - 8).max(8);
        let dd_y = TOTAL_CHROME_HEIGHT;
        // Second item is NovaOS_Build_Plan.xlsx (y = dd_y + 6 + 30 = dd_y + 36)
        let clicked = browser.handle_click(dd_x + 50, dd_y + 40, 1024, 720);
        assert!(clicked);
        assert_eq!(browser.active_tab().url, "https://docs.google.com/spreadsheets/d/novaos_build_plan");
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
        assert_eq!(browser.active_tab().url, "about:settings?category=appearance");
        assert!(browser.active_tab().html_source.contains("Aero Theme & Colors"));

        // Click sidebar category: Shields (index 3: y = TOTAL_CHROME_HEIGHT + 56 + 3 * 32)
        let clicked_shields = browser.handle_click(80, TOTAL_CHROME_HEIGHT + 56 + 100, 1024, 720);
        assert!(clicked_shields);
        assert_eq!(browser.active_tab().url, "about:settings?category=shields");
        assert!(browser.active_tab().html_source.contains("Aero Brave Shields Engine"));

        // Click sidebar category: About Aero (index 16)
        let clicked_about = browser.handle_click(80, TOTAL_CHROME_HEIGHT + 56 + 16 * 32 + 10, 1024, 720);
        assert!(clicked_about);
        assert_eq!(browser.active_tab().url, "about:settings?category=about");
        assert!(browser.active_tab().html_source.contains("About Aero Browser"));
        assert!(browser.active_tab().html_source.contains("Multi-Paradigm Engine Architecture"));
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
        let clicked_close = browser.handle_click(geo.dt_x + geo.dt_w - 120 + 40, geo.dt_y + 12, 1024, 720);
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

        let orig_stop = browser.live_stream_stop.clone().expect("stream stop flag must exist");
        let orig_paused = browser.live_stream_paused.clone().expect("stream paused flag must exist");
        assert!(!orig_stop.load(Relaxed));
        assert!(!orig_paused.load(Relaxed));

        // Open and switch to Tab 1 (non-YouTube)
        let new_idx = browser.new_tab("about:newtab");
        assert_eq!(new_idx, 1);
        assert_eq!(browser.active_tab().url, "about:newtab");
        assert!(!browser.tab_mgr.tabs[1].has_playing_audio);
        assert!(browser.tab_mgr.tabs[0].has_playing_audio, "Background YouTube tab must keep audio badge");

        // Tab 0's stream must NOT be stopped or paused when switching tabs
        assert!(!orig_stop.load(Relaxed), "Switching tabs must NOT stop Tab 0 stream");
        assert!(!orig_paused.load(Relaxed), "Switching tabs must NOT pause Tab 0 stream");
        assert!(browser.is_animating(), "is_animating must remain true while background tab plays");

        // Advance 20 animation ticks while Tab 1 is active
        for _ in 0..20 {
            let _ = browser.tick_animation();
            assert!(!orig_paused.load(Relaxed));
        }

        // Switch back to Tab 0 and verify it remained playing with updated progress
        browser.switch_to_tab(0);
        assert_eq!(browser.active_tab().id, yt_tab_id);
        assert!(browser.video_playing, "Returning to YouTube tab must remain playing");
        assert_eq!(browser.playback_sec, 2, "Background tab timeline must have kept advancing");
        assert!(!orig_stop.load(Relaxed));

        // Open a 2nd YouTube tab? Wait: switching cleanly kills ONLY closed tab
        browser.switch_to_tab(1);
        browser.close_tab_at(0);
        assert!(orig_stop.load(Relaxed), "Closing playing tab must stop its stream cleanly");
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
        browser.live_stream_frame = Some(std::sync::Arc::new(std::sync::Mutex::new(Some(vec![0x00FF8844; 200 * 400]))));
        let mut surface = vec![0u32; 1280 * 720];
        browser.render(&mut surface, 1280, 720);
        // Viewport starts at y = TOTAL_CHROME_HEIGHT (108). Stage top y in viewport = 70 -> surface y = 178 + 100 = 278.
        let sample_y = chrome::TOTAL_CHROME_HEIGHT as usize + 180;
        let left_margin_px = surface[sample_y * 1280 + 40];
        let center_px = surface[sample_y * 1280 + 25 + ((1280 - 412) / 2)];
        assert_eq!(left_margin_px, 0x00000000, "Left pillarbox border of portrait Short must be crisp black");
        assert_eq!(center_px, 0x00FF8844, "Center of portrait Short must contain decoded frame pixel");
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

        let search_html = tab::Tab::build_youtube_search_results_html("saki saki", &parsed, "saki saki", false, false);
        assert!(search_html.contains("display: flex; align-items: center; justify-content: space-between;"), "Search topbar must use Flexbox layout so search & mic buttons stay aligned on one row");
        assert!(!search_html.contains("[🏠 Home]") && !search_html.contains("[⚡ Shorts]"), "Sidebar must use SVG icons without bracketed emoji placeholders");
        assert!(search_html.contains("Live Rust Engine Tutorial"));

        let feed_html = tab::Tab::build_youtube_feed_html("All", &parsed, "", false, false);
        assert!(feed_html.contains("display: flex; align-items: center; justify-content: space-between;"));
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
        let ctrl_click_y = chrome::TOTAL_CHROME_HEIGHT + 69 + 410 + 18;
        assert!(browser.handle_click(full_btn_x, ctrl_click_y, 1280, 720));
        assert!(browser.video_fullscreen);
        assert!(!stop_arc.load(Relaxed), "Entering fullscreen must NOT stop/restart active stream");
        assert_eq!(browser.playback_sec, 42, "Entering fullscreen must preserve current playback timestamp");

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
        assert!(!stop_arc.load(Relaxed), "Volume/mute adjustments must NOT restart stream");

        // Pause immediately sets live_stream_paused synchronously
        assert!(browser.handle_key_with_mods(b' ', ' ', false));
        assert!(!browser.video_playing);
        assert!(paused_arc.load(Relaxed));

        // Exit Fullscreen by clicking Exit Full button (bottom-right of fullscreen controls)
        let ex_y = chrome::TOTAL_CHROME_HEIGHT + geo.vp_h as i32 - 20;
        assert!(browser.handle_click(geo.vp_w as i32 - 40, ex_y, 1280, 720));
        assert!(!browser.video_fullscreen);
        assert!(!stop_arc.load(Relaxed), "Exiting fullscreen must NOT stop/restart active stream");
        assert_eq!(browser.playback_sec, 42);
    }
}
