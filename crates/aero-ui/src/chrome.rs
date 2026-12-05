//! # Aero Browser Chrome (Tab Strip, Navigation & Omnibox)
//!
//! Synthesizes the best interface patterns from Brave, Chrome, and Firefox:
//! - Sleek Chrome-style rounded tab strip with close buttons and `+` action
//! - Omnibox address bar with live security & TLS lock indicators
//! - Brave-style interactive Lion Shield button with blocked counter pill
//! - Firefox-style distraction-free Reader View trigger
//! - Quick Bookmarks bar with interactive Folder dropdowns (Brave/Chrome style)
//! - Main hamburger toggle menu [≡] with full browser options (Image 3)
//! - Secondary "More tools >" flyout popover with Developer Tools (Image 5)

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec::Vec,
};

use crate::bookmarks::{BookmarkItem, BookmarkManager};
use crate::tab::TabManager;
use aero_engine::css::Color;
use aero_engine::font::render_text;

pub const TAB_STRIP_HEIGHT: i32 = 34;
pub const NAVBAR_HEIGHT: i32 = 40;
pub const BOOKMARKS_HEIGHT: i32 = 28;
pub const TOTAL_CHROME_HEIGHT: i32 = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT + BOOKMARKS_HEIGHT;

/// Chrome hit-test click targets for user interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    On,
    Autohide,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSubmenuKind {
    None,
    Bookmarks,
    SaveShare,
    MoreTools,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChromeClickTarget {
    TabSelect(usize),
    TabClose(usize),
    NewTab,
    NavBack,
    NavForward,
    NavReload,
    NavHome,
    OmniboxFocus,
    BookmarkStar,
    ToggleShields,
    ToggleReader,
    ToggleDevTools,
    ToggleIssues,
    ToggleMainMenu,
    BookmarkFolderClick(usize),
    BookmarkClick(String),
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    WindowDrag,
    None,
}

fn toolbar_script_error_count(tab_mgr: &TabManager) -> usize {
    tab_mgr
        .active_tab()
        .issues
        .iter()
        .filter(|i| i.severity == aero_engine::diagnostics::IssueSeverity::Error)
        .count()
}

fn toolbar_right_actions_w(err_count: usize) -> i32 {
    if err_count > 0 {
        374
    } else {
        270
    }
}

/// Renders the complete browser chrome banner (Tabs, Navigation, Omnibox, Bookmarks).
#[allow(clippy::too_many_arguments)]
pub fn render_chrome(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    tab_mgr: &TabManager,
    bookmarks: &BookmarkManager,
    shields_open: bool,
    main_menu_open: bool,
    open_bookmark_folder: Option<usize>,
    trackers_blocked: u64,
    omnibox_text: &str,
    omnibox_focused: bool,
) {
    render_chrome_with_cursor(
        surface,
        surface_w,
        surface_h,
        tab_mgr,
        bookmarks,
        shields_open,
        main_menu_open,
        open_bookmark_folder,
        trackers_blocked,
        omnibox_text,
        omnibox_focused,
        omnibox_text.chars().count(),
        false,
    );
}

/// Renders the complete browser chrome banner with explicit Omnibox cursor & selection state.
#[allow(clippy::too_many_arguments)]
pub fn render_chrome_with_cursor(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    tab_mgr: &TabManager,
    bookmarks: &BookmarkManager,
    shields_open: bool,
    main_menu_open: bool,
    open_bookmark_folder: Option<usize>,
    trackers_blocked: u64,
    omnibox_text: &str,
    omnibox_focused: bool,
    omnibox_cursor: usize,
    omnibox_select_all: bool,
) {
    render_chrome_full(
        surface,
        surface_w,
        surface_h,
        tab_mgr,
        bookmarks,
        shields_open,
        main_menu_open,
        open_bookmark_folder,
        trackers_blocked,
        omnibox_text,
        omnibox_focused,
        omnibox_cursor,
        omnibox_select_all,
        false,
        ChromeClickTarget::None,
    );
}

/// Full Chrome renderer with dynamic window maximize/restore icon & hover states.
#[allow(clippy::too_many_arguments)]
pub fn render_chrome_full(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    tab_mgr: &TabManager,
    bookmarks: &BookmarkManager,
    shields_open: bool,
    main_menu_open: bool,
    open_bookmark_folder: Option<usize>,
    trackers_blocked: u64,
    omnibox_text: &str,
    omnibox_focused: bool,
    omnibox_cursor: usize,
    omnibox_select_all: bool,
    is_maximized: bool,
    hovered_target: ChromeClickTarget,
) {
    render_chrome_with_opts(
        surface,
        surface_w,
        surface_h,
        tab_mgr,
        bookmarks,
        shields_open,
        main_menu_open,
        open_bookmark_folder,
        trackers_blocked,
        omnibox_text,
        omnibox_focused,
        omnibox_cursor,
        omnibox_select_all,
        is_maximized,
        hovered_target,
        true,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_chrome_with_opts(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    tab_mgr: &TabManager,
    bookmarks: &BookmarkManager,
    shields_open: bool,
    main_menu_open: bool,
    open_bookmark_folder: Option<usize>,
    trackers_blocked: u64,
    omnibox_text: &str,
    omnibox_focused: bool,
    omnibox_cursor: usize,
    omnibox_select_all: bool,
    is_maximized: bool,
    hovered_target: ChromeClickTarget,
    show_bookmarks_bar: bool,
    profile_badge: Option<&str>,
) {
    let w = surface_w as i32;

    // 1. Tab Strip (y: 0..34)
    fill_rect(
        surface,
        surface_w,
        surface_h,
        0,
        0,
        w,
        TAB_STRIP_HEIGHT,
        Color::rgb(15, 23, 42),
    );

    let win_controls_w = 114;
    let available_tab_w = (w - 80 - win_controls_w).max(120);
    let tab_count = tab_mgr.tabs.len().max(1) as i32;
    let tab_w = (available_tab_w / tab_count).clamp(110, 200);
    let mut tab_x = 8;

    for (idx, tab) in tab_mgr.tabs.iter().enumerate() {
        let is_active = idx == tab_mgr.active_index;
        let tab_bg = if is_active {
            Color::rgb(30, 41, 59)
        } else {
            Color::rgb(20, 27, 45)
        };

        fill_rounded_rect(
            surface,
            surface_w,
            surface_h,
            tab_x,
            4,
            tab_w - 6,
            TAB_STRIP_HEIGHT - 4,
            6,
            tab_bg,
        );

        if is_active {
            // Brave Orange active tab indicator line
            fill_rect(
                surface,
                surface_w,
                surface_h,
                tab_x + 2,
                4,
                tab_w - 10,
                2,
                Color::BRAVE_ORANGE,
            );
        }

        // Tab Title truncated
        let audio_reserve = if tab.has_playing_audio { 16 } else { 0 };
        let max_title_chars = ((tab_w - 40 - audio_reserve) / 8).max(4) as usize;
        let title_chars: String = tab.title.chars().take(max_title_chars).collect();
        let text_col = if is_active {
            Color::WHITE
        } else {
            Color::TEXT_MUTED
        };
        render_text(
            surface,
            surface_w,
            surface_h,
            tab_x + 12,
            13,
            &title_chars,
            text_col,
            13.0,
            is_active,
        );

        // Background/active playing audio indicator (Chrome/Brave/Firefox speaker bars)
        if tab.has_playing_audio {
            let ax = tab_x + tab_w - 34;
            let bar_col = Color::rgb(52, 211, 153);
            fill_rect(surface, surface_w, surface_h, ax, 17, 2, 5, bar_col);
            fill_rect(surface, surface_w, surface_h, ax + 4, 13, 2, 9, bar_col);
            fill_rect(surface, surface_w, surface_h, ax + 8, 15, 2, 7, bar_col);
        }

        // Close Button (x)
        let close_cx = tab_x + tab_w - 18;
        let close_cy = 17;
        let close_col = if is_active {
            Color::rgb(148, 163, 184)
        } else {
            Color::rgb(100, 116, 139)
        };
        draw_close_x(surface, surface_w, surface_h, close_cx, close_cy, close_col);

        tab_x += tab_w;
    }

    // New Tab (+) Button
    let new_tab_x = tab_x + 4;
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        new_tab_x,
        6,
        26,
        24,
        4,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        new_tab_x + 9,
        10,
        "+",
        Color::WHITE,
        14.0,
        true,
    );

    // Window Controls (Minimize _, Maximize/Restore □/❐, Close ×) at top-right of Tab Strip
    let min_x = w - 110;
    let max_x = w - 74;
    let cls_x = w - 38;
    let min_bg = if hovered_target == ChromeClickTarget::WindowMinimize {
        Color::rgb(51, 65, 85)
    } else {
        Color::rgb(24, 33, 54)
    };
    let max_bg = if hovered_target == ChromeClickTarget::WindowMaximize {
        Color::rgb(51, 65, 85)
    } else {
        Color::rgb(24, 33, 54)
    };
    let cls_bg = if hovered_target == ChromeClickTarget::WindowClose {
        Color::rgb(220, 38, 38)
    } else {
        Color::rgb(127, 29, 29)
    };

    // Minimize (_)
    fill_rounded_rect(surface, surface_w, surface_h, min_x, 5, 32, 24, 4, min_bg);
    fill_rect(
        surface,
        surface_w,
        surface_h,
        min_x + 10,
        19,
        12,
        2,
        Color::rgb(203, 213, 225),
    );
    // Maximize (□) or Restore (❐) dynamically based on `is_maximized`
    fill_rounded_rect(surface, surface_w, surface_h, max_x, 5, 32, 24, 4, max_bg);
    if is_maximized {
        // Overlapping restore squares (❐)
        draw_border(
            surface,
            surface_w,
            surface_h,
            max_x + 13,
            9,
            10,
            9,
            1,
            0,
            Color::rgb(203, 213, 225),
        );
        fill_rect(surface, surface_w, surface_h, max_x + 9, 13, 10, 9, max_bg);
        draw_border(
            surface,
            surface_w,
            surface_h,
            max_x + 9,
            13,
            10,
            9,
            1,
            0,
            Color::rgb(248, 250, 252),
        );
    } else {
        draw_border(
            surface,
            surface_w,
            surface_h,
            max_x + 10,
            11,
            12,
            11,
            1,
            0,
            Color::rgb(203, 213, 225),
        );
    }
    // Close (×)
    fill_rounded_rect(surface, surface_w, surface_h, cls_x, 5, 32, 24, 4, cls_bg);
    draw_close_x(surface, surface_w, surface_h, cls_x + 16, 17, Color::WHITE);

    // 2. Navigation Bar (y: 34..74)
    let nav_y = TAB_STRIP_HEIGHT;
    fill_rect(
        surface,
        surface_w,
        surface_h,
        0,
        nav_y,
        w,
        NAVBAR_HEIGHT,
        Color::rgb(30, 41, 59),
    );
    fill_rect(
        surface,
        surface_w,
        surface_h,
        0,
        nav_y + NAVBAR_HEIGHT - 1,
        w,
        1,
        Color::rgb(51, 65, 85),
    );

    // Nav Buttons: Back, Forward, Reload, Home
    let active_tab = tab_mgr.active_tab();
    let back_col = if active_tab.can_go_back() {
        Color::WHITE
    } else {
        Color::rgb(71, 85, 105)
    };
    let fwd_col = if active_tab.can_go_forward() {
        Color::WHITE
    } else {
        Color::rgb(71, 85, 105)
    };

    draw_back_arrow(surface, surface_w, surface_h, 16, nav_y + 20, back_col);
    draw_forward_arrow(surface, surface_w, surface_h, 40, nav_y + 20, fwd_col);
    draw_reload_icon(surface, surface_w, surface_h, 64, nav_y + 20, Color::WHITE);
    draw_home_icon(surface, surface_w, surface_h, 88, nav_y + 20, Color::WHITE);

    // Omnibox URL Bar
    let err_count = toolbar_script_error_count(tab_mgr);
    let omni_x = 112;
    let right_actions_w = toolbar_right_actions_w(err_count);
    let omni_w = (w - omni_x - right_actions_w).max(220);
    let omni_h = 30;
    let omni_y = nav_y + 5;

    let omni_bg = if omnibox_focused {
        Color::rgb(12, 16, 28)
    } else {
        Color::rgb(20, 27, 45)
    };
    let omni_border = if omnibox_focused {
        Color::BRAVE_ORANGE
    } else {
        Color::rgb(51, 65, 85)
    };

    fill_rounded_rect(
        surface, surface_w, surface_h, omni_x, omni_y, omni_w, omni_h, 14, omni_bg,
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        omni_x,
        omni_y,
        omni_w,
        omni_h,
        1,
        14,
        omni_border,
    );

    // Security Badge inside Omnibox: Green Lock or Shield
    let is_secure = active_tab.url.starts_with("https://") || active_tab.url.starts_with("about:");
    let lock_col = if is_secure {
        Color::rgb(74, 222, 128)
    } else {
        Color::rgb(251, 146, 60)
    };
    draw_lock_icon(
        surface,
        surface_w,
        surface_h,
        omni_x + 10,
        omni_y + 8,
        lock_col,
    );

    // Omnibox Display Text + Selection Highlight + Cursor (measured via proportional TTF widths)
    let url_display = if omnibox_focused {
        omnibox_text
    } else {
        &active_tab.url
    };
    let max_omni_px = (omni_w - 64).max(80) as f32;
    let chars: Vec<char> = url_display.chars().collect();
    let clamped_cursor = omnibox_cursor.min(chars.len());
    let mut scroll_chars = 0usize;
    if omnibox_focused && clamped_cursor > 0 {
        while scroll_chars < clamped_cursor {
            let sub: String = chars[scroll_chars..clamped_cursor].iter().collect();
            if aero_engine::font::measure_text(&sub, 13.0).0 <= max_omni_px {
                break;
            }
            scroll_chars += 1;
        }
    }
    let mut end_chars = scroll_chars;
    while end_chars < chars.len() {
        let candidate: String = chars[scroll_chars..=end_chars].iter().collect();
        if aero_engine::font::measure_text(&candidate, 13.0).0 > max_omni_px {
            break;
        }
        end_chars += 1;
    }
    let visible_text: String = chars[scroll_chars..end_chars].iter().collect();

    if omnibox_focused && omnibox_select_all && !visible_text.is_empty() {
        let sel_w = (aero_engine::font::measure_text(&visible_text, 13.0)
            .0
            .round() as i32)
            .clamp(2, omni_w - 60);
        fill_rect(
            surface,
            surface_w,
            surface_h,
            omni_x + 29,
            omni_y + 6,
            sel_w + 2,
            18,
            Color::rgb(51, 90, 150),
        );
    }

    render_text(
        surface,
        surface_w,
        surface_h,
        omni_x + 30,
        omni_y + 8,
        &visible_text,
        Color::TEXT_MAIN,
        13.0,
        false,
    );

    if omnibox_focused {
        let vis_end = clamped_cursor.min(end_chars).max(scroll_chars);
        let before_cursor: String = chars[scroll_chars..vis_end].iter().collect();
        let caret_offset = aero_engine::font::measure_text(&before_cursor, 13.0)
            .0
            .round() as i32;
        let cursor_x = omni_x + 30 + caret_offset.clamp(0, (omni_w - 58).max(4));
        fill_rect(
            surface,
            surface_w,
            surface_h,
            cursor_x,
            omni_y + 7,
            2,
            16,
            Color::BRAVE_ORANGE,
        );
    }

    // Bookmark star icon inside Omnibox right edge
    let is_starred = bookmarks.is_bookmarked(&active_tab.url);
    let star_col = if is_starred {
        Color::rgb(234, 179, 8)
    } else {
        Color::rgb(148, 163, 184)
    };
    draw_star_icon(
        surface,
        surface_w,
        surface_h,
        omni_x + omni_w - 20,
        omni_y + 15,
        star_col,
    );

    // Optional Private / Tor / Guest / Profile pill in right side of Omnibox
    if let Some(badge) = profile_badge {
        if !badge.is_empty() {
            let bw = (badge.len() * 7) as i32 + 16;
            let bx = omni_x + omni_w - 38 - bw;
            if bx > omni_x + 120 {
                let bg = if badge.contains("Tor") {
                    Color::rgb(88, 28, 135)
                } else if badge.contains("Private") {
                    Color::rgb(67, 56, 202)
                } else {
                    Color::rgb(30, 58, 138)
                };
                fill_rounded_rect(
                    surface,
                    surface_w,
                    surface_h,
                    bx,
                    omni_y + 4,
                    bw,
                    22,
                    11,
                    bg,
                );
                render_text(
                    surface,
                    surface_w,
                    surface_h,
                    bx + 8,
                    omni_y + 8,
                    badge,
                    Color::WHITE,
                    10.5,
                    true,
                );
            }
        }
    }

    // Right Action Buttons:
    let mut action_x = omni_x + omni_w + 12;

    // 1. Brave Shields Badge Button `[Shield X]`
    let shield_bg = if shields_open {
        Color::BRAVE_ORANGE
    } else {
        Color::rgb(40, 25, 20)
    };
    fill_rounded_rect(
        surface, surface_w, surface_h, action_x, omni_y, 64, omni_h, 14, shield_bg,
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        action_x,
        omni_y,
        64,
        omni_h,
        1,
        14,
        Color::BRAVE_ORANGE,
    );
    draw_shield_icon(
        surface,
        surface_w,
        surface_h,
        action_x + 8,
        omni_y + 8,
        Color::WHITE,
    );
    let shield_badge = format!("{}", trackers_blocked.min(99));
    render_text(
        surface,
        surface_w,
        surface_h,
        action_x + 28,
        omni_y + 9,
        &shield_badge,
        Color::WHITE,
        12.0,
        true,
    );
    action_x += 74;

    // 2. Firefox Reader View Button
    let reader_bg = if active_tab.reader_mode {
        Color::FIREFOX_ACCENT
    } else {
        Color::rgb(20, 27, 45)
    };
    fill_rounded_rect(
        surface, surface_w, surface_h, action_x, omni_y, 36, omni_h, 6, reader_bg,
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        action_x,
        omni_y,
        36,
        omni_h,
        1,
        6,
        Color::rgb(51, 65, 85),
    );
    draw_reader_icon(
        surface,
        surface_w,
        surface_h,
        action_x + 11,
        omni_y + 9,
        Color::WHITE,
    );
    action_x += 44;

    // 3. Chrome DevTools Toggle Button `</>`
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        action_x,
        omni_y,
        36,
        omni_h,
        6,
        Color::rgb(20, 27, 45),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        action_x,
        omni_y,
        36,
        omni_h,
        1,
        6,
        Color::rgb(51, 65, 85),
    );
    draw_devtools_icon(
        surface,
        surface_w,
        surface_h,
        action_x + 10,
        omni_y + 10,
        Color::rgb(56, 189, 248),
    );
    action_x += 42;

    if err_count > 0 {
        let label = if err_count == 1 {
            "1 script error".to_owned()
        } else {
            format!("{} script errors", err_count)
        };
        let badge_w = 112;
        fill_rounded_rect(
            surface,
            surface_w,
            surface_h,
            action_x,
            omni_y + 2,
            badge_w,
            omni_h - 4,
            6,
            Color::rgb(127, 29, 29),
        );
        draw_border(
            surface,
            surface_w,
            surface_h,
            action_x,
            omni_y + 2,
            badge_w,
            omni_h - 4,
            1,
            6,
            Color::rgb(239, 68, 68),
        );
        render_text(
            surface,
            surface_w,
            surface_h,
            action_x + 8,
            omni_y + 8,
            &label,
            Color::rgb(254, 226, 226),
            11.0,
            true,
        );
    }

    // 4. Hamburger Main Menu Toggle Button `[≡]` (Image 3 trigger)
    let menu_btn_x = w - 38;
    let menu_btn_bg = if main_menu_open {
        Color::rgb(51, 65, 85)
    } else {
        Color::rgb(20, 27, 45)
    };
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        menu_btn_x,
        omni_y,
        30,
        omni_h,
        6,
        menu_btn_bg,
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        menu_btn_x,
        omni_y,
        30,
        omni_h,
        1,
        6,
        Color::rgb(51, 65, 85),
    );
    draw_hamburger_icon(
        surface,
        surface_w,
        surface_h,
        menu_btn_x + 8,
        omni_y + 8,
        Color::WHITE,
    );

    // 3. Bookmarks Bar (y: 74..104) - hidden when Ctrl+Shift+B / menu toggles it off
    if !show_bookmarks_bar {
        return;
    }
    let bm_y = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT;
    fill_rect(
        surface,
        surface_w,
        surface_h,
        0,
        bm_y,
        w,
        BOOKMARKS_HEIGHT,
        Color::rgb(20, 27, 45),
    );
    fill_rect(
        surface,
        surface_w,
        surface_h,
        0,
        bm_y + BOOKMARKS_HEIGHT - 1,
        w,
        1,
        Color::rgb(30, 41, 59),
    );

    let all_bm_w = 110;
    let all_bm_x = w - all_bm_w - 8;

    let mut bm_x = 12;
    for (idx, bm) in bookmarks.items.iter().enumerate() {
        if idx == bookmarks.items.len() - 1 {
            // "All Bookmarks" rendered on the far right
            continue;
        }

        let is_folder = bm.is_folder();
        let is_open = open_bookmark_folder == Some(idx);
        let item_title = bm.title();
        let item_w = (item_title.len() * 8) as i32 + 28;

        if bm_x + item_w > all_bm_x - 8 {
            break;
        }

        if is_open {
            fill_rounded_rect(
                surface,
                surface_w,
                surface_h,
                bm_x,
                bm_y + 3,
                item_w - 4,
                BOOKMARKS_HEIGHT - 6,
                4,
                Color::rgb(51, 65, 85),
            );
        }

        if is_folder {
            draw_folder_icon(
                surface,
                surface_w,
                surface_h,
                bm_x + 5,
                bm_y + 9,
                Color::rgb(203, 213, 225),
            );
        } else {
            draw_star_icon(
                surface,
                surface_w,
                surface_h,
                bm_x + 5,
                bm_y + 14,
                Color::rgb(234, 179, 8),
            );
        }

        let text_col = if is_open {
            Color::WHITE
        } else {
            Color::rgb(226, 232, 240)
        };
        render_text(
            surface,
            surface_w,
            surface_h,
            bm_x + 20,
            bm_y + 7,
            item_title,
            text_col,
            12.0,
            is_open,
        );

        bm_x += item_w;
    }

    // Render "All Bookmarks" on far right of bookmarks bar
    let is_all_open = open_bookmark_folder == Some(bookmarks.items.len() - 1);
    if is_all_open {
        fill_rounded_rect(
            surface,
            surface_w,
            surface_h,
            all_bm_x,
            bm_y + 3,
            all_bm_w,
            BOOKMARKS_HEIGHT - 6,
            4,
            Color::rgb(51, 65, 85),
        );
    }
    draw_folder_icon(
        surface,
        surface_w,
        surface_h,
        all_bm_x + 6,
        bm_y + 9,
        Color::rgb(203, 213, 225),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        all_bm_x + 24,
        bm_y + 7,
        "All Bookmarks",
        Color::rgb(226, 232, 240),
        12.0,
        is_all_open,
    );
}

/// Renders a clean left-click bookmark folder dropdown popover matching Brave/Chrome (Image 2).
pub fn render_bookmark_folder_dropdown(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    folder_x: i32,
    folder_item: &BookmarkItem,
) {
    render_bookmark_folder_dropdown_at(
        surface,
        surface_w,
        surface_h,
        folder_x,
        TOTAL_CHROME_HEIGHT,
        folder_item,
    );
}

pub fn render_bookmark_folder_dropdown_at(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    folder_x: i32,
    dd_y: i32,
    folder_item: &BookmarkItem,
) {
    let w = surface_w as i32;
    let children = match folder_item.children() {
        Some(c) => c,
        None => return,
    };

    let item_h = 30;
    let rows = children.len().max(1);
    let dd_w = 320;
    let dd_h = (rows as i32 * item_h) + 12;
    let dd_x = folder_x.min(w - dd_w - 8).max(8);

    // Drop shadow
    fill_rect(
        surface,
        surface_w,
        surface_h,
        dd_x + 3,
        dd_y + 3,
        dd_w,
        dd_h,
        Color::rgb(0, 0, 0),
    );
    // Popover container
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dd_x,
        dd_y,
        dd_w,
        dd_h,
        6,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        dd_x,
        dd_y,
        dd_w,
        dd_h,
        1,
        6,
        Color::rgb(51, 65, 85),
    );

    let mut item_y = dd_y + 6;
    if children.is_empty() {
        render_text(
            surface,
            surface_w,
            surface_h,
            dd_x + 16,
            item_y + 8,
            "(Empty)",
            Color::rgb(148, 163, 184),
            12.0,
            false,
        );
        return;
    }
    for child in children {
        let is_folder = child.is_folder();
        let title = child.title();

        if is_folder {
            draw_folder_icon(
                surface,
                surface_w,
                surface_h,
                dd_x + 12,
                item_y + 9,
                Color::rgb(203, 213, 225),
            );
            draw_chevron_right(
                surface,
                surface_w,
                surface_h,
                dd_x + dd_w - 18,
                item_y + 11,
                Color::rgb(148, 163, 184),
            );
        } else if title.contains("Google Sheets") || title.contains("xlsx") {
            draw_sheets_icon(surface, surface_w, surface_h, dd_x + 12, item_y + 9);
        } else if title.contains("drive.google.com") {
            draw_folder_icon(
                surface,
                surface_w,
                surface_h,
                dd_x + 12,
                item_y + 9,
                Color::rgb(56, 189, 248),
            );
        } else {
            draw_star_icon(
                surface,
                surface_w,
                surface_h,
                dd_x + 18,
                item_y + 15,
                Color::rgb(234, 179, 8),
            );
        }

        let max_chars = ((dd_w - 55) / 8).max(4) as usize;
        let display_title: String = title.chars().take(max_chars).collect();
        render_text(
            surface,
            surface_w,
            surface_h,
            dd_x + 32,
            item_y + 8,
            &display_title,
            Color::rgb(241, 245, 249),
            12.0,
            false,
        );

        item_y += item_h;
    }
}

/// Renders Brave-style Bookmarks Bar Right-Click Context Menu (Image 1 for Link, Image 3 for Folder).
#[allow(clippy::too_many_arguments)]
pub fn render_bookmark_context_menu(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    x: i32,
    y: i32,
    is_folder: bool,
    is_empty_bar: bool,
    folder_link_count: usize,
    can_paste: bool,
    show_bookmarks_bar: bool,
    show_all_bookmarks_btn: bool,
) {
    let w = surface_w as i32;
    let h = surface_h as i32;
    let menu_w = 248;
    let item_h = 24;
    let menu_h = if is_empty_bar { 176 } else { 418 };
    let mx = x.clamp(8, (w - menu_w - 8).max(8));
    let my = y.clamp(
        TAB_STRIP_HEIGHT + 4,
        (h - menu_h - 8).max(TAB_STRIP_HEIGHT + 4),
    );

    fill_rect(
        surface,
        surface_w,
        surface_h,
        mx + 4,
        my + 4,
        menu_w,
        menu_h,
        Color::rgb(0, 0, 0),
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        mx,
        my,
        menu_w,
        menu_h,
        8,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        mx,
        my,
        menu_w,
        menu_h,
        1,
        8,
        Color::rgb(51, 65, 85),
    );

    let mut cy = my + 8;
    if !is_empty_bar {
        if is_folder {
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                &format!("Open all ({})", folder_link_count),
                "",
                false,
                false,
            );
            cy += item_h;
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                &format!("Open all ({}) in new window", folder_link_count),
                "",
                false,
                false,
            );
            cy += item_h;
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                &format!("Open all ({}) in Private window", folder_link_count),
                "",
                false,
                false,
            );
            cy += item_h;
            draw_menu_divider(surface, surface_w, surface_h, mx, cy, menu_w);
            cy += 7;
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                "Rename...",
                "",
                false,
                false,
            );
            cy += item_h;
        } else {
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                "Open in new tab",
                "",
                false,
                false,
            );
            cy += item_h;
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                "Open in new window",
                "",
                false,
                false,
            );
            cy += item_h;
            draw_menu_row(
                surface,
                surface_w,
                surface_h,
                mx,
                cy,
                menu_w,
                "Open in Private window",
                "",
                false,
                false,
            );
            cy += item_h;
            draw_menu_divider(surface, surface_w, surface_h, mx, cy, menu_w);
            cy += 7;
            draw_menu_row(
                surface, surface_w, surface_h, mx, cy, menu_w, "Edit...", "", false, false,
            );
            cy += item_h;
        }
        draw_menu_divider(surface, surface_w, surface_h, mx, cy, menu_w);
        cy += 7;
        draw_menu_row(
            surface, surface_w, surface_h, mx, cy, menu_w, "Cut", "", false, false,
        );
        cy += item_h;
        draw_menu_row(
            surface, surface_w, surface_h, mx, cy, menu_w, "Copy", "", false, false,
        );
        cy += item_h;
        let paste_col = if can_paste {
            Color::WHITE
        } else {
            Color::rgb(100, 116, 139)
        };
        render_text(
            surface,
            surface_w,
            surface_h,
            mx + 16,
            cy + 4,
            "Paste",
            paste_col,
            12.0,
            false,
        );
        cy += item_h;
        draw_menu_divider(surface, surface_w, surface_h, mx, cy, menu_w);
        cy += 7;
        draw_menu_row(
            surface, surface_w, surface_h, mx, cy, menu_w, "Delete", "", false, false,
        );
        cy += item_h;
        draw_menu_divider(surface, surface_w, surface_h, mx, cy, menu_w);
        cy += 7;
    } else if can_paste {
        draw_menu_row(
            surface, surface_w, surface_h, mx, cy, menu_w, "Paste", "", false, false,
        );
        cy += item_h;
    }

    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        mx,
        cy,
        menu_w,
        "Add page...",
        "",
        false,
        false,
    );
    cy += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        mx,
        cy,
        menu_w,
        "Add folder...",
        "",
        false,
        false,
    );
    cy += item_h;
    draw_menu_divider(surface, surface_w, surface_h, mx, cy, menu_w);
    cy += 7;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        mx,
        cy,
        menu_w,
        "Open bookmarks manager",
        "",
        false,
        false,
    );
    cy += item_h;
    let bar_lbl = if show_bookmarks_bar {
        "[x] Show bookmark bar"
    } else {
        "[ ] Show bookmark bar"
    };
    draw_menu_row(
        surface, surface_w, surface_h, mx, cy, menu_w, bar_lbl, "", false, false,
    );
    cy += item_h;
    let all_lbl = if show_all_bookmarks_btn {
        "[x] Show all bookmarks button"
    } else {
        "[ ] Show all bookmarks button"
    };
    draw_menu_row(
        surface, surface_w, surface_h, mx, cy, menu_w, all_lbl, "", false, false,
    );
}

/// Renders the Brave/Chrome interactive "Bookmark added / Edit bookmark" dialog anchored under the Omnibox Star.
#[allow(clippy::too_many_arguments)]
pub fn render_bookmark_dialog(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    title_input: &str,
    folder_label: &str,
    already_saved: bool,
    input_focused: bool,
) {
    let w = surface_w as i32;
    let dlg_w = 340;
    let dlg_h = 196;
    let right_actions_w = 270;
    let omni_w = (w - 112 - right_actions_w).max(220);
    let star_x = 112 + omni_w - 20;
    let dlg_x = (star_x - dlg_w + 30).clamp(12, w - dlg_w - 12);
    let dlg_y = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT + 2;

    fill_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x + 4,
        dlg_y + 4,
        dlg_w,
        dlg_h,
        Color::rgb(0, 0, 0),
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x,
        dlg_y,
        dlg_w,
        dlg_h,
        10,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        dlg_x,
        dlg_y,
        dlg_w,
        dlg_h,
        1,
        10,
        Color::rgb(59, 130, 246),
    );

    let heading = if already_saved {
        "Edit bookmark"
    } else {
        "Bookmark added"
    };
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 16,
        dlg_y + 14,
        heading,
        Color::WHITE,
        14.0,
        true,
    );

    // Name input row
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 16,
        dlg_y + 50,
        "Name",
        Color::rgb(148, 163, 184),
        12.0,
        false,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x + 76,
        dlg_y + 42,
        dlg_w - 92,
        28,
        6,
        Color::rgb(15, 23, 42),
    );
    let border_c = if input_focused {
        Color::rgb(59, 130, 246)
    } else {
        Color::rgb(51, 65, 85)
    };
    draw_border(
        surface,
        surface_w,
        surface_h,
        dlg_x + 76,
        dlg_y + 42,
        dlg_w - 92,
        28,
        1,
        6,
        border_c,
    );
    let disp_title: String = title_input.chars().take(28).collect();
    let caret = if input_focused { "|" } else { "" };
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 84,
        dlg_y + 50,
        &format!("{}{}", disp_title, caret),
        Color::WHITE,
        12.0,
        false,
    );

    // Folder selector row (click to cycle folder)
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 16,
        dlg_y + 92,
        "Folder",
        Color::rgb(148, 163, 184),
        12.0,
        false,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x + 76,
        dlg_y + 84,
        dlg_w - 92,
        28,
        6,
        Color::rgb(15, 23, 42),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        dlg_x + 76,
        dlg_y + 84,
        dlg_w - 92,
        28,
        1,
        6,
        Color::rgb(51, 65, 85),
    );
    let disp_folder: String = folder_label.chars().take(24).collect();
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 84,
        dlg_y + 92,
        &disp_folder,
        Color::rgb(226, 232, 240),
        12.0,
        false,
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + dlg_w - 30,
        dlg_y + 92,
        "v",
        Color::rgb(148, 163, 184),
        11.0,
        false,
    );

    // Bottom buttons: More... | Remove | Done
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x + 16,
        dlg_y + 144,
        78,
        30,
        15,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 30,
        dlg_y + 153,
        "More...",
        Color::rgb(203, 213, 225),
        11.5,
        false,
    );

    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x + 166,
        dlg_y + 144,
        78,
        30,
        15,
        Color::rgb(51, 65, 85),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 182,
        dlg_y + 153,
        "Remove",
        Color::WHITE,
        11.5,
        false,
    );

    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        dlg_x + 252,
        dlg_y + 144,
        72,
        30,
        15,
        Color::rgb(59, 130, 246),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        dlg_x + 271,
        dlg_y + 153,
        "Done",
        Color::WHITE,
        12.0,
        true,
    );
}

/// Renders the complete Brave Main Toggle Menu (Image 3).
pub fn render_main_toggle_menu(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    show_more_tools: bool,
) {
    render_main_toggle_menu_with_state(
        surface,
        surface_w,
        surface_h,
        if show_more_tools {
            MenuSubmenuKind::MoreTools
        } else {
            MenuSubmenuKind::None
        },
        SidebarMode::Off,
        100,
    );
}

pub fn render_main_toggle_menu_with_state(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    active_submenu: MenuSubmenuKind,
    sidebar_mode: SidebarMode,
    zoom_pct: u16,
) {
    let w = surface_w as i32;
    let menu_w = 350;
    let menu_h = 574;
    let menu_x = w - menu_w - 12;
    let menu_y = TOTAL_CHROME_HEIGHT - 4;

    // Drop shadow
    fill_rect(
        surface,
        surface_w,
        surface_h,
        menu_x + 4,
        menu_y + 4,
        menu_w,
        menu_h,
        Color::rgb(0, 0, 0),
    );
    // Background & border
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        menu_x,
        menu_y,
        menu_w,
        menu_h,
        8,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        menu_x,
        menu_y,
        menu_w,
        menu_h,
        1,
        8,
        Color::rgb(51, 65, 85),
    );

    let mut cur_y = menu_y + 8;
    let item_h = 24;

    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "New tab", "Ctrl+T", false, false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "New window",
        "Ctrl+N",
        false,
        false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "New private window",
        "Ctrl+Shift+N",
        false,
        false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "New private window with Tor",
        "Shift+Alt+N",
        false,
        false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, menu_x, cur_y, menu_w);
    cur_y += 7;

    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "Leo AI", "", false, false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "Wallet", "", false, false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, menu_x, cur_y, menu_w);
    cur_y += 7;

    // Dynamic Sidebar selector: On | Autohide | Off
    render_text(
        surface,
        surface_w,
        surface_h,
        menu_x + 16,
        cur_y + 4,
        "Sidebar",
        Color::WHITE,
        12.0,
        false,
    );
    let pill_x = menu_x + menu_w - 128;
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        pill_x,
        cur_y - 1,
        114,
        20,
        4,
        Color::rgb(15, 23, 42),
    );
    if sidebar_mode == SidebarMode::On {
        fill_rounded_rect(
            surface,
            surface_w,
            surface_h,
            pill_x + 2,
            cur_y,
            26,
            18,
            3,
            Color::rgb(59, 130, 246),
        );
    } else if sidebar_mode == SidebarMode::Autohide {
        fill_rounded_rect(
            surface,
            surface_w,
            surface_h,
            pill_x + 28,
            cur_y,
            52,
            18,
            3,
            Color::rgb(59, 130, 246),
        );
    } else {
        fill_rounded_rect(
            surface,
            surface_w,
            surface_h,
            pill_x + 82,
            cur_y,
            30,
            18,
            3,
            Color::rgb(59, 130, 246),
        );
    }
    let on_c = if sidebar_mode == SidebarMode::On {
        Color::WHITE
    } else {
        Color::rgb(148, 163, 184)
    };
    let auto_c = if sidebar_mode == SidebarMode::Autohide {
        Color::WHITE
    } else {
        Color::rgb(148, 163, 184)
    };
    let off_c = if sidebar_mode == SidebarMode::Off {
        Color::WHITE
    } else {
        Color::rgb(148, 163, 184)
    };
    render_text(
        surface,
        surface_w,
        surface_h,
        pill_x + 6,
        cur_y + 3,
        "On",
        on_c,
        10.0,
        sidebar_mode == SidebarMode::On,
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        pill_x + 30,
        cur_y + 3,
        "Autohide",
        auto_c,
        10.0,
        sidebar_mode == SidebarMode::Autohide,
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        pill_x + 88,
        cur_y + 3,
        "Off",
        off_c,
        10.0,
        sidebar_mode == SidebarMode::Off,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, menu_x, cur_y, menu_w);
    cur_y += 7;

    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Passwords and autofill",
        "",
        true,
        false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "History", "", true, false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Bookmarks and lists",
        "",
        true,
        active_submenu == MenuSubmenuKind::Bookmarks,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Downloads",
        "Ctrl+J",
        false,
        false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Extensions",
        "",
        false,
        false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Delete browsing data...",
        "Ctrl+Shift+Del",
        false,
        false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, menu_x, cur_y, menu_w);
    cur_y += 7;

    // Dynamic Zoom: - {zoom_pct}% + []
    render_text(
        surface,
        surface_w,
        surface_h,
        menu_x + 16,
        cur_y + 4,
        "Zoom",
        Color::WHITE,
        12.0,
        false,
    );
    let zoom_x = menu_x + menu_w - 104;
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        zoom_x - 4,
        cur_y,
        20,
        20,
        4,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        zoom_x + 2,
        cur_y + 3,
        "-",
        Color::WHITE,
        13.0,
        true,
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        zoom_x + 20,
        cur_y + 4,
        &format!("{}%", zoom_pct),
        Color::rgb(226, 232, 240),
        11.0,
        false,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        zoom_x + 56,
        cur_y,
        20,
        20,
        4,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        zoom_x + 61,
        cur_y + 3,
        "+",
        Color::WHITE,
        13.0,
        true,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        zoom_x + 80,
        cur_y,
        20,
        20,
        4,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        zoom_x + 84,
        cur_y + 3,
        "[]",
        Color::rgb(203, 213, 225),
        11.0,
        false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, menu_x, cur_y, menu_w);
    cur_y += 7;

    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "Print...", "Ctrl+P", false, false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Find and edit",
        "Ctrl+F",
        true,
        false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "Save and share",
        "",
        true,
        active_submenu == MenuSubmenuKind::SaveShare,
    );
    cur_y += item_h;
    draw_menu_row(
        surface,
        surface_w,
        surface_h,
        menu_x,
        cur_y,
        menu_w,
        "More tools",
        "",
        true,
        active_submenu == MenuSubmenuKind::MoreTools,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, menu_x, cur_y, menu_w);
    cur_y += 7;

    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "Help", "", true, false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "Settings", "", false, false,
    );
    cur_y += item_h;
    draw_menu_row(
        surface, surface_w, surface_h, menu_x, cur_y, menu_w, "Exit", "", false, false,
    );
}

/// Renders the "Bookmarks and lists >" submenu flyout matching Brave & Chrome.
pub fn render_bookmarks_submenu(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    show_bookmarks_bar: bool,
) {
    let w = surface_w as i32;
    let sub_w = 270;
    let sub_h = 114;
    let menu_x = w - 350 - 12;
    let sub_x = menu_x - sub_w - 4;
    let sub_y = TOTAL_CHROME_HEIGHT + 216;

    fill_rect(
        surface,
        surface_w,
        surface_h,
        sub_x + 4,
        sub_y + 4,
        sub_w,
        sub_h,
        Color::rgb(0, 0, 0),
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        8,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        1,
        8,
        Color::rgb(51, 65, 85),
    );

    let mut cur_y = sub_y + 8;
    let item_h = 24;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Bookmark this tab...",
        "Ctrl+D",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Bookmark all tabs...",
        "",
        false,
    );
    cur_y += item_h;
    let bar_lbl = if show_bookmarks_bar {
        "[x] Show bookmarks bar"
    } else {
        "[ ] Show bookmarks bar"
    };
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        bar_lbl,
        "Ctrl+Shift+B",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Bookmark manager",
        "Ctrl+Shift+O",
        false,
    );
}

/// Renders the "Save and share >" submenu flyout matching Brave & Chrome.
pub fn render_save_share_submenu(surface: &mut [u32], surface_w: usize, surface_h: usize) {
    let w = surface_w as i32;
    let sub_w = 240;
    let sub_h = 90;
    let menu_x = w - 350 - 12;
    let sub_x = menu_x - sub_w - 4;
    let sub_y = TOTAL_CHROME_HEIGHT + 408;

    fill_rect(
        surface,
        surface_w,
        surface_h,
        sub_x + 4,
        sub_y + 4,
        sub_w,
        sub_h,
        Color::rgb(0, 0, 0),
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        8,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        1,
        8,
        Color::rgb(51, 65, 85),
    );

    let mut cur_y = sub_y + 8;
    let item_h = 24;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Save page as...",
        "Ctrl+S",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Copy link to page",
        "",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Create QR / Share",
        "",
        false,
    );
}

/// Renders the 44px left quick-access Sidebar when SidebarMode is On (or Autohide hovered).
pub fn render_left_quick_sidebar(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    top_y: i32,
    active_url: &str,
) {
    let sb_w = 44;
    let sb_h = (surface_h as i32 - top_y).max(100);
    fill_rect(
        surface,
        surface_w,
        surface_h,
        0,
        top_y,
        sb_w,
        sb_h,
        Color::rgb(15, 23, 42),
    );
    fill_rect(
        surface,
        surface_w,
        surface_h,
        sb_w - 1,
        top_y,
        1,
        sb_h,
        Color::rgb(45, 55, 75),
    );

    let buttons: [(&str, &str); 6] = [
        ("BM", "about:bookmarks"),
        ("HS", "about:history"),
        ("DL", "about:downloads"),
        ("EX", "about:extensions"),
        ("AI", "about:ai"),
        ("SH", "about:shields"),
    ];
    for (idx, (lbl, target)) in buttons.iter().enumerate() {
        let by = top_y + 12 + (idx as i32) * 44;
        let is_active = active_url.starts_with(target);
        let bg = if is_active {
            Color::rgb(59, 130, 246)
        } else {
            Color::rgb(30, 41, 59)
        };
        fill_rounded_rect(surface, surface_w, surface_h, 6, by, 32, 32, 8, bg);
        render_text(
            surface,
            surface_w,
            surface_h,
            13,
            by + 10,
            lbl,
            Color::WHITE,
            11.0,
            true,
        );
    }
}

/// Renders the Ctrl+F Find-in-Page bar at the top-right of the viewport.
pub fn render_find_bar(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    top_y: i32,
    query: &str,
    match_idx: usize,
    match_total: usize,
) {
    let w = surface_w as i32;
    let fb_w = 340;
    let fb_h = 38;
    let fb_x = w - fb_w - 20;
    let fb_y = top_y + 8;

    fill_rect(
        surface,
        surface_w,
        surface_h,
        fb_x + 3,
        fb_y + 3,
        fb_w,
        fb_h,
        Color::rgb(0, 0, 0),
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        fb_x,
        fb_y,
        fb_w,
        fb_h,
        8,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        fb_x,
        fb_y,
        fb_w,
        fb_h,
        1,
        8,
        Color::rgb(59, 130, 246),
    );

    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        fb_x + 8,
        fb_y + 6,
        166,
        26,
        5,
        Color::rgb(15, 23, 42),
    );
    let disp_q: String = query.chars().take(18).collect();
    render_text(
        surface,
        surface_w,
        surface_h,
        fb_x + 14,
        fb_y + 13,
        &format!("{}|", disp_q),
        Color::WHITE,
        11.5,
        false,
    );

    let count_lbl = if match_total == 0 {
        "0/0".to_owned()
    } else {
        format!("{}/{}", match_idx + 1, match_total)
    };
    render_text(
        surface,
        surface_w,
        surface_h,
        fb_x + 182,
        fb_y + 13,
        &count_lbl,
        Color::rgb(148, 163, 184),
        11.0,
        false,
    );

    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        fb_x + 236,
        fb_y + 7,
        24,
        24,
        4,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        fb_x + 244,
        fb_y + 12,
        "^",
        Color::WHITE,
        12.0,
        true,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        fb_x + 264,
        fb_y + 7,
        24,
        24,
        4,
        Color::rgb(30, 41, 59),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        fb_x + 272,
        fb_y + 12,
        "v",
        Color::WHITE,
        11.5,
        true,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        fb_x + 296,
        fb_y + 7,
        24,
        24,
        4,
        Color::rgb(51, 65, 85),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        fb_x + 304,
        fb_y + 12,
        "x",
        Color::WHITE,
        11.5,
        true,
    );
}

/// Renders the Quick Overlay modal for Tab Search (`Ctrl+Shift+A`), Quick Commands (`Ctrl+Space`), or Window Naming.
pub fn render_quick_overlay(
    surface: &mut [u32],
    surface_w: usize,
    surface_h: usize,
    title: &str,
    query: &str,
    rows: &[(String, String)],
) {
    let w = surface_w as i32;
    let ov_w = 460;
    let ov_h = 84 + (rows.len().clamp(1, 7) as i32 * 32);
    let ov_x = (w - ov_w) / 2;
    let ov_y = TOTAL_CHROME_HEIGHT + 24;

    fill_rect(
        surface,
        surface_w,
        surface_h,
        ov_x + 4,
        ov_y + 4,
        ov_w,
        ov_h,
        Color::rgb(0, 0, 0),
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        ov_x,
        ov_y,
        ov_w,
        ov_h,
        10,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        ov_x,
        ov_y,
        ov_w,
        ov_h,
        1,
        10,
        Color::rgb(59, 130, 246),
    );

    render_text(
        surface,
        surface_w,
        surface_h,
        ov_x + 16,
        ov_y + 12,
        title,
        Color::rgb(148, 163, 184),
        11.5,
        true,
    );
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        ov_x + 14,
        ov_y + 34,
        ov_w - 28,
        30,
        6,
        Color::rgb(15, 23, 42),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        ov_x + 14,
        ov_y + 34,
        ov_w - 28,
        30,
        1,
        6,
        Color::rgb(59, 130, 246),
    );
    render_text(
        surface,
        surface_w,
        surface_h,
        ov_x + 22,
        ov_y + 43,
        &format!("{}|", query),
        Color::WHITE,
        12.5,
        false,
    );

    let mut ry = ov_y + 74;
    for (idx, (label, badge)) in rows.iter().take(7).enumerate() {
        if idx == 0 {
            fill_rounded_rect(
                surface,
                surface_w,
                surface_h,
                ov_x + 10,
                ry,
                ov_w - 20,
                28,
                6,
                Color::rgb(30, 58, 138),
            );
        }
        let disp: String = label.chars().take(40).collect();
        render_text(
            surface,
            surface_w,
            surface_h,
            ov_x + 20,
            ry + 7,
            &disp,
            Color::WHITE,
            12.0,
            idx == 0,
        );
        if !badge.is_empty() {
            let bx = ov_x + ov_w - (badge.len() * 7) as i32 - 22;
            render_text(
                surface,
                surface_w,
                surface_h,
                bx,
                ry + 8,
                badge,
                Color::rgb(148, 163, 184),
                10.5,
                false,
            );
        }
        ry += 32;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_menu_row(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    shortcut: &str,
    chevron: bool,
    is_active: bool,
) {
    if is_active {
        fill_rounded_rect(
            surface,
            sw,
            sh,
            x + 4,
            y - 2,
            w - 8,
            24,
            4,
            Color::rgb(51, 65, 85),
        );
    }
    render_text(
        surface,
        sw,
        sh,
        x + 16,
        y + 4,
        label,
        Color::WHITE,
        12.0,
        is_active,
    );
    if !shortcut.is_empty() {
        let sc_x = x + w - (shortcut.len() * 8) as i32 - 16;
        render_text(
            surface,
            sw,
            sh,
            sc_x,
            y + 4,
            shortcut,
            Color::rgb(148, 163, 184),
            11.0,
            false,
        );
    }
    if chevron {
        draw_chevron_right(
            surface,
            sw,
            sh,
            x + w - 18,
            y + 7,
            Color::rgb(148, 163, 184),
        );
    }
}

fn draw_menu_divider(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, w: i32) {
    fill_rect(
        surface,
        sw,
        sh,
        x + 8,
        y + 3,
        w - 16,
        1,
        Color::rgb(45, 55, 75),
    );
}

/// Renders the "More tools >" secondary flyout submenu (Image 5).
pub fn render_more_tools_submenu(surface: &mut [u32], surface_w: usize, surface_h: usize) {
    let w = surface_w as i32;
    let sub_w = 260;
    let sub_h = 330;
    let main_menu_w = 350;
    let menu_x = w - main_menu_w - 12;
    let sub_x = menu_x - sub_w - 4;
    let sub_y = TOTAL_CHROME_HEIGHT + 236;

    // Drop shadow
    fill_rect(
        surface,
        surface_w,
        surface_h,
        sub_x + 4,
        sub_y + 4,
        sub_w,
        sub_h,
        Color::rgb(0, 0, 0),
    );
    // Container
    fill_rounded_rect(
        surface,
        surface_w,
        surface_h,
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        8,
        Color::rgb(24, 32, 47),
    );
    draw_border(
        surface,
        surface_w,
        surface_h,
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        1,
        8,
        Color::rgb(51, 65, 85),
    );

    let mut cur_y = sub_y + 8;
    let item_h = 24;

    // Items from Image 5:
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Add new profile",
        "",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Open Guest profile",
        "",
        false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, sub_x, cur_y, sub_w);
    cur_y += 7;

    draw_submenu_row(
        surface, surface_w, surface_h, sub_x, cur_y, sub_w, "Sync", "", false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, sub_x, cur_y, sub_w);
    cur_y += 7;

    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Tab search",
        "Ctrl+Shift+A",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Name window...",
        "",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Quick commands",
        "Ctrl+Space",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Show apps",
        "",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Show tabs vertically",
        "",
        false,
    );
    cur_y += item_h;
    draw_menu_divider(surface, surface_w, surface_h, sub_x, cur_y, sub_w);
    cur_y += 7;

    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Performance",
        "",
        false,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Developer tools",
        "Ctrl+Shift+I",
        true,
    );
    cur_y += item_h;
    draw_submenu_row(
        surface,
        surface_w,
        surface_h,
        sub_x,
        cur_y,
        sub_w,
        "Task manager",
        "Shift+Esc",
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_submenu_row(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    shortcut: &str,
    is_highlighted: bool,
) {
    if is_highlighted {
        fill_rounded_rect(
            surface,
            sw,
            sh,
            x + 4,
            y - 2,
            w - 8,
            24,
            4,
            Color::rgb(51, 65, 85),
        );
    }
    render_text(
        surface,
        sw,
        sh,
        x + 14,
        y + 4,
        label,
        Color::WHITE,
        12.0,
        is_highlighted,
    );
    if !shortcut.is_empty() {
        let sc_x = x + w - (shortcut.len() * 8) as i32 - 14;
        render_text(
            surface,
            sw,
            sh,
            sc_x,
            y + 4,
            shortcut,
            Color::rgb(148, 163, 184),
            11.0,
            false,
        );
    }
}

/// Hit-tests an (x, y) click against the chrome components.
pub fn hit_test_chrome(
    x: i32,
    y: i32,
    surface_w: usize,
    tab_mgr: &TabManager,
    bookmarks: &BookmarkManager,
) -> ChromeClickTarget {
    hit_test_chrome_with_opts(x, y, surface_w, tab_mgr, bookmarks, true)
}

pub fn hit_test_chrome_with_opts(
    x: i32,
    y: i32,
    surface_w: usize,
    tab_mgr: &TabManager,
    bookmarks: &BookmarkManager,
    show_bookmarks_bar: bool,
) -> ChromeClickTarget {
    let w = surface_w as i32;

    // 1. Tab Strip
    if (0..TAB_STRIP_HEIGHT).contains(&y) {
        // Window Controls at top-right
        if x >= w - 110 && x < w - 78 && (4..=30).contains(&y) {
            return ChromeClickTarget::WindowMinimize;
        }
        if x >= w - 74 && x < w - 42 && (4..=30).contains(&y) {
            return ChromeClickTarget::WindowMaximize;
        }
        if x >= w - 38 && x < w - 4 && (4..=30).contains(&y) {
            return ChromeClickTarget::WindowClose;
        }

        let win_controls_w = 114;
        let available_tab_w = (w - 80 - win_controls_w).max(120);
        let tab_count = tab_mgr.tabs.len().max(1) as i32;
        let tab_w = (available_tab_w / tab_count).clamp(110, 200);
        let mut tab_x = 8;

        for idx in 0..tab_mgr.tabs.len() {
            if x >= tab_x && x < tab_x + tab_w - 6 {
                let close_cx = tab_x + tab_w - 18;
                if x >= close_cx - 8 && x <= close_cx + 8 && (8..=26).contains(&y) {
                    return ChromeClickTarget::TabClose(idx);
                }
                return ChromeClickTarget::TabSelect(idx);
            }
            tab_x += tab_w;
        }

        if x >= tab_x + 4 && x < tab_x + 30 {
            return ChromeClickTarget::NewTab;
        }

        return ChromeClickTarget::WindowDrag;
    }

    // 2. Navigation Bar
    let nav_y = TAB_STRIP_HEIGHT;
    if y >= nav_y && y < nav_y + NAVBAR_HEIGHT {
        if (8..28).contains(&x) {
            return ChromeClickTarget::NavBack;
        } else if (30..50).contains(&x) {
            return ChromeClickTarget::NavForward;
        } else if (52..74).contains(&x) {
            return ChromeClickTarget::NavReload;
        } else if (76..98).contains(&x) {
            return ChromeClickTarget::NavHome;
        }

        let err_count = toolbar_script_error_count(tab_mgr);
        let omni_x = 112;
        let right_actions_w = toolbar_right_actions_w(err_count);
        let omni_w = (w - omni_x - right_actions_w).max(220);

        if x >= omni_x && x < omni_x + omni_w {
            if x >= omni_x + omni_w - 34 {
                return ChromeClickTarget::BookmarkStar;
            }
            return ChromeClickTarget::OmniboxFocus;
        }

        let mut action_x = omni_x + omni_w + 12;
        if x >= action_x && x < action_x + 64 {
            return ChromeClickTarget::ToggleShields;
        }
        action_x += 74;

        if x >= action_x && x < action_x + 36 {
            return ChromeClickTarget::ToggleReader;
        }
        action_x += 44;

        if x >= action_x && x < action_x + 36 {
            return ChromeClickTarget::ToggleDevTools;
        }
        action_x += 42;

        if err_count > 0 && x >= action_x && x < action_x + 112 {
            return ChromeClickTarget::ToggleIssues;
        }

        // Hamburger Main Menu button at top right
        let menu_x = w - 42;
        if x >= menu_x && x <= w - 6 {
            return ChromeClickTarget::ToggleMainMenu;
        }
    }

    // 3. Bookmarks Bar
    if show_bookmarks_bar {
        let bm_y = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT;
        if y >= bm_y && y < bm_y + BOOKMARKS_HEIGHT {
            let all_bm_w = 110;
            let all_bm_x = w - all_bm_w - 8;
            if x >= all_bm_x && x < all_bm_x + all_bm_w {
                return ChromeClickTarget::BookmarkFolderClick(bookmarks.items.len() - 1);
            }

            let mut bm_x = 12;
            for (idx, bm) in bookmarks.items.iter().enumerate() {
                if idx == bookmarks.items.len() - 1 {
                    continue;
                }
                let item_w = (bm.title().len() * 8) as i32 + 28;
                if x >= bm_x && x < bm_x + item_w {
                    if bm.is_folder() {
                        return ChromeClickTarget::BookmarkFolderClick(idx);
                    } else if let Some(url) = bm.url() {
                        return ChromeClickTarget::BookmarkClick(url.to_owned());
                    }
                }
                bm_x += item_w;
            }
        }
    }

    ChromeClickTarget::None
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: Color,
) {
    let x0 = x.clamp(0, sw as i32) as usize;
    let y0 = y.clamp(0, sh as i32) as usize;
    let x1 = (x + w).clamp(0, sw as i32) as usize;
    let y1 = (y + h).clamp(0, sh as i32) as usize;
    let xrgb = color.to_xrgb();

    for cy in y0..y1 {
        let row_start = cy * sw;
        for cx in x0..x1 {
            surface[row_start + cx] = xrgb;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    _r: i32,
    color: Color,
) {
    fill_rect(surface, sw, sh, x, y, w, h, color);
}

#[allow(clippy::too_many_arguments)]
fn draw_border(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    b: i32,
    _r: i32,
    color: Color,
) {
    fill_rect(surface, sw, sh, x, y, w, b, color);
    fill_rect(surface, sw, sh, x, y + h - b, w, b, color);
    fill_rect(surface, sw, sh, x, y, b, h, color);
    fill_rect(surface, sw, sh, x + w - b, y, b, h, color);
}

fn draw_back_arrow(surface: &mut [u32], sw: usize, sh: usize, cx: i32, cy: i32, color: Color) {
    fill_rect(surface, sw, sh, cx - 4, cy, 9, 2, color);
    for d in 0..5 {
        fill_rect(surface, sw, sh, cx - 4 + d, cy - d, 2, 2, color);
        fill_rect(surface, sw, sh, cx - 4 + d, cy + d, 2, 2, color);
    }
}

fn draw_forward_arrow(surface: &mut [u32], sw: usize, sh: usize, cx: i32, cy: i32, color: Color) {
    fill_rect(surface, sw, sh, cx - 4, cy, 9, 2, color);
    for d in 0..5 {
        fill_rect(surface, sw, sh, cx + 4 - d, cy - d, 2, 2, color);
        fill_rect(surface, sw, sh, cx + 4 - d, cy + d, 2, 2, color);
    }
}

fn draw_reload_icon(surface: &mut [u32], sw: usize, sh: usize, cx: i32, cy: i32, color: Color) {
    for dy in -4..=4 {
        for dx in -4..=4 {
            let dist_sq = dx * dx + dy * dy;
            if (9..=18).contains(&dist_sq) && !(dx > 1 && dy < -1) {
                fill_rect(surface, sw, sh, cx + dx, cy + dy, 1, 1, color);
            }
        }
    }
    fill_rect(surface, sw, sh, cx + 1, cy - 6, 4, 2, color);
    fill_rect(surface, sw, sh, cx + 3, cy - 6, 2, 4, color);
}

fn draw_home_icon(surface: &mut [u32], sw: usize, sh: usize, cx: i32, cy: i32, color: Color) {
    for dy in 0..5 {
        let hw = dy;
        fill_rect(surface, sw, sh, cx - hw, cy - 5 + dy, hw * 2 + 1, 1, color);
    }
    fill_rect(surface, sw, sh, cx - 4, cy, 9, 6, color);
    fill_rect(
        surface,
        sw,
        sh,
        cx - 1,
        cy + 2,
        3,
        4,
        Color::rgb(30, 41, 59),
    );
}

fn draw_lock_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    fill_rect(surface, sw, sh, x + 2, y, 6, 2, color);
    fill_rect(surface, sw, sh, x + 1, y + 1, 2, 5, color);
    fill_rect(surface, sw, sh, x + 7, y + 1, 2, 5, color);
    fill_rect(surface, sw, sh, x, y + 6, 10, 8, color);
    fill_rect(surface, sw, sh, x + 4, y + 9, 2, 3, Color::rgb(15, 23, 42));
}

fn draw_shield_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    fill_rect(surface, sw, sh, x, y, 12, 6, color);
    for dy in 0..6 {
        let w = (12 - dy * 2).max(2);
        fill_rect(surface, sw, sh, x + dy, y + 6 + dy, w, 1, color);
    }
    fill_rect(surface, sw, sh, x + 5, y + 2, 2, 6, Color::rgb(255, 85, 0));
    fill_rect(surface, sw, sh, x + 3, y + 4, 6, 2, Color::rgb(255, 85, 0));
}

fn draw_star_icon(surface: &mut [u32], sw: usize, sh: usize, cx: i32, cy: i32, color: Color) {
    fill_rect(surface, sw, sh, cx, cy - 4, 1, 9, color);
    fill_rect(surface, sw, sh, cx - 4, cy, 9, 1, color);
    fill_rect(surface, sw, sh, cx - 2, cy - 2, 5, 5, color);
    fill_rect(surface, sw, sh, cx - 1, cy - 3, 3, 7, color);
    fill_rect(surface, sw, sh, cx - 3, cy - 1, 7, 3, color);
}

fn draw_reader_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    fill_rect(surface, sw, sh, x, y, 6, 10, color);
    fill_rect(surface, sw, sh, x + 7, y, 6, 10, color);
    fill_rect(surface, sw, sh, x + 6, y, 1, 10, Color::rgb(30, 41, 59));
    fill_rect(surface, sw, sh, x + 1, y + 2, 4, 1, Color::rgb(30, 41, 59));
    fill_rect(surface, sw, sh, x + 1, y + 5, 4, 1, Color::rgb(30, 41, 59));
    fill_rect(surface, sw, sh, x + 8, y + 2, 4, 1, Color::rgb(30, 41, 59));
    fill_rect(surface, sw, sh, x + 8, y + 5, 4, 1, Color::rgb(30, 41, 59));
}

fn draw_devtools_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    fill_rect(surface, sw, sh, x, y + 3, 2, 2, color);
    fill_rect(surface, sw, sh, x + 2, y + 1, 2, 2, color);
    fill_rect(surface, sw, sh, x + 2, y + 5, 2, 2, color);

    fill_rect(surface, sw, sh, x + 6, y, 2, 2, color);
    fill_rect(surface, sw, sh, x + 5, y + 3, 2, 2, color);
    fill_rect(surface, sw, sh, x + 4, y + 6, 2, 2, color);

    fill_rect(surface, sw, sh, x + 9, y + 3, 2, 2, color);
    fill_rect(surface, sw, sh, x + 7, y + 1, 2, 2, color);
    fill_rect(surface, sw, sh, x + 7, y + 5, 2, 2, color);
}

fn draw_hamburger_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    fill_rect(surface, sw, sh, x, y + 2, 14, 2, color);
    fill_rect(surface, sw, sh, x, y + 6, 14, 2, color);
    fill_rect(surface, sw, sh, x, y + 10, 14, 2, color);
}

fn draw_folder_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    fill_rect(surface, sw, sh, x, y, 6, 2, color);
    fill_rect(surface, sw, sh, x, y + 2, 13, 8, color);
    fill_rect(surface, sw, sh, x + 1, y + 3, 11, 2, Color::rgb(30, 41, 59));
}

fn draw_chevron_right(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, color: Color) {
    for d in 0..4 {
        fill_rect(surface, sw, sh, x + d, y + d, 2, 1, color);
        fill_rect(surface, sw, sh, x + d, y + 6 - d, 2, 1, color);
    }
}

fn draw_sheets_icon(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32) {
    fill_rect(surface, sw, sh, x, y, 12, 12, Color::rgb(34, 197, 94));
    fill_rect(surface, sw, sh, x + 2, y + 3, 8, 1, Color::WHITE);
    fill_rect(surface, sw, sh, x + 2, y + 6, 8, 1, Color::WHITE);
    fill_rect(surface, sw, sh, x + 2, y + 9, 8, 1, Color::WHITE);
}

fn draw_close_x(surface: &mut [u32], sw: usize, sh: usize, cx: i32, cy: i32, color: Color) {
    for d in 0..7 {
        fill_rect(surface, sw, sh, cx - 3 + d, cy - 3 + d, 2, 1, color);
        fill_rect(surface, sw, sh, cx - 3 + d, cy + 3 - d, 2, 1, color);
    }
}
