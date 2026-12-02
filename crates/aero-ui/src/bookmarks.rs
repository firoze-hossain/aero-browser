//! # Aero Bookmarks Manager
//!
//! Stores and manages hierarchical bookmarks, folders, and quick-dial shortcuts.
//! Provides interactive folder navigation and instant bookmarking matching Brave and Chrome.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec::Vec,
};

/// A single bookmark link or container folder node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarkItem {
    Link {
        title: String,
        url: String,
        icon: String,
    },
    Folder {
        title: String,
        children: Vec<BookmarkItem>,
    },
}

impl BookmarkItem {
    /// Returns the display title for this bookmark or folder.
    pub fn title(&self) -> &str {
        match self {
            BookmarkItem::Link { title, .. } => title,
            BookmarkItem::Folder { title, .. } => title,
        }
    }

    /// Returns true if this node is a bookmark folder.
    pub fn is_folder(&self) -> bool {
        matches!(self, BookmarkItem::Folder { .. })
    }

    /// Returns the target URL if this is a bookmark link.
    pub fn url(&self) -> Option<&str> {
        match self {
            BookmarkItem::Link { url, .. } => Some(url),
            BookmarkItem::Folder { .. } => None,
        }
    }

    /// Returns the children if this is a folder.
    pub fn children(&self) -> Option<&[BookmarkItem]> {
        match self {
            BookmarkItem::Folder { children, .. } => Some(children),
            BookmarkItem::Link { .. } => None,
        }
    }
}

/// Backward compatibility alias for single bookmark links.
pub type Bookmark = BookmarkItem;

/// Bookmarks hierarchical storage collection with optional disk persistence.
#[derive(Debug, Clone)]
pub struct BookmarkManager {
    pub items: Vec<BookmarkItem>,
    #[cfg(feature = "std")]
    storage_path: Option<std::path::PathBuf>,
}

impl Default for BookmarkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl BookmarkManager {
    /// Initializes bookmarks: loads persisted `~/.config/aero-browser/bookmarks.json` if present,
    /// otherwise seeds default starter folders on first launch.
    pub fn new() -> Self {
        #[cfg(feature = "std")]
        let storage_path = if cfg!(test) {
            None
        } else {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h)
                    .join(".config")
                    .join("aero-browser")
                    .join("bookmarks.json")
            })
        };

        #[cfg(feature = "std")]
        if let Some(ref p) = storage_path {
            if let Some(loaded) = Self::load_from_file(p) {
                return BookmarkManager {
                    items: loaded,
                    storage_path: Some(p.clone()),
                };
            }
        }

        let mgr = BookmarkManager {
            items: Self::default_starter_items(),
            #[cfg(feature = "std")]
            storage_path,
        };
        #[cfg(feature = "std")]
        mgr.save();
        mgr
    }

    fn default_starter_items() -> Vec<BookmarkItem> {
        vec![BookmarkItem::Folder {
            title: "All Bookmarks".to_owned(),
            children: Vec::new(),
        }]
    }

    /// Recursively checks whether a URL is currently bookmarked.
    pub fn is_bookmarked(&self, url: &str) -> bool {
        fn check_list(items: &[BookmarkItem], url: &str) -> bool {
            for item in items {
                match item {
                    BookmarkItem::Link { url: u, .. } => {
                        if u == url {
                            return true;
                        }
                    }
                    BookmarkItem::Folder { children, .. } => {
                        if check_list(children, url) {
                            return true;
                        }
                    }
                }
            }
            false
        }
        check_list(&self.items, url)
    }

    /// Toggles bookmarking state for a URL (at top-level or recursively) and persists.
    pub fn toggle_bookmark(&mut self, title: &str, url: &str) -> bool {
        if self.is_bookmarked(url) {
            self.remove_bookmark_url(url);
            false
        } else {
            self.add_bookmark(title, url, None);
            true
        }
    }

    /// Returns names of all top-level bookmark folders (excluding trailing "All Bookmarks").
    pub fn folder_names(&self) -> Vec<String> {
        let last = self.items.len().saturating_sub(1);
        self.items
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                if i != last && b.is_folder() {
                    Some(b.title().to_owned())
                } else {
                    None
                }
            })
            .collect()
    }

    /// Adds a bookmark either to the top-level bookmarks bar (`folder_idx == None`)
    /// or inside the specified folder, avoiding duplicate URLs in the same container.
    pub fn add_bookmark(&mut self, title: &str, url: &str, folder_idx: Option<usize>) {
        let clean_title = if title.trim().is_empty() {
            url
        } else {
            title.trim()
        };
        let link = BookmarkItem::Link {
            title: clean_title.to_owned(),
            url: url.to_owned(),
            icon: "★".to_owned(),
        };
        if let Some(fidx) = folder_idx {
            if let Some(BookmarkItem::Folder { children, .. }) = self.items.get_mut(fidx) {
                if let Some(existing) = children.iter_mut().find(|c| c.url() == Some(url)) {
                    *existing = link;
                } else {
                    children.push(link);
                }
                self.save();
                return;
            }
        }
        // Insert before trailing "All Bookmarks" folder if present
        let insert_at = if self
            .items
            .last()
            .is_some_and(|b| b.is_folder() && b.title() == "All Bookmarks")
        {
            self.items.len().saturating_sub(1)
        } else {
            self.items.len()
        };
        if let Some(existing) = self.items.iter_mut().find(|c| c.url() == Some(url)) {
            *existing = link;
        } else {
            self.items.insert(insert_at, link);
        }
        self.save();
    }

    /// Creates a new top-level bookmark folder before "All Bookmarks" and returns its index.
    pub fn add_folder(&mut self, title: &str) -> usize {
        let clean = if title.trim().is_empty() {
            "New Folder"
        } else {
            title.trim()
        };
        let insert_at = if self
            .items
            .last()
            .is_some_and(|b| b.is_folder() && b.title() == "All Bookmarks")
        {
            self.items.len().saturating_sub(1)
        } else {
            self.items.len()
        };
        self.items.insert(
            insert_at,
            BookmarkItem::Folder {
                title: clean.to_owned(),
                children: Vec::new(),
            },
        );
        self.save();
        insert_at
    }

    /// Updates a bookmark's title and optionally moves it to `target_folder_idx`.
    pub fn update_bookmark(
        &mut self,
        url: &str,
        new_title: &str,
        target_folder_idx: Option<usize>,
    ) {
        self.remove_bookmark_url_no_save(url);
        self.add_bookmark(new_title, url, target_folder_idx);
    }

    fn remove_bookmark_url_no_save(&mut self, url: &str) -> bool {
        fn remove_from(list: &mut Vec<BookmarkItem>, url: &str) -> bool {
            let before = list.len();
            list.retain(|item| item.url() != Some(url));
            let mut removed = list.len() != before;
            for item in list.iter_mut() {
                if let BookmarkItem::Folder { children, .. } = item {
                    if remove_from(children, url) {
                        removed = true;
                    }
                }
            }
            removed
        }
        remove_from(&mut self.items, url)
    }

    /// Recursively removes all bookmarks matching `url` and persists.
    pub fn remove_bookmark_url(&mut self, url: &str) -> bool {
        let removed = self.remove_bookmark_url_no_save(url);
        if removed {
            self.save();
        }
        removed
    }

    /// Removes an item at `item_idx` from the bar (`folder_idx == None`) or inside a folder.
    pub fn remove_item_at(&mut self, folder_idx: Option<usize>, item_idx: usize) -> bool {
        let removed = if let Some(fidx) = folder_idx {
            if let Some(BookmarkItem::Folder { children, .. }) = self.items.get_mut(fidx) {
                if item_idx < children.len() {
                    children.remove(item_idx);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else if item_idx < self.items.len() {
            let is_all = self.items[item_idx].title() == "All Bookmarks";
            if !is_all {
                self.items.remove(item_idx);
                true
            } else {
                false
            }
        } else {
            false
        };
        if removed {
            self.save();
        }
        removed
    }

    /// Finds the current title and folder index (if inside a top-level folder) for `url`.
    pub fn find_bookmark_location(&self, url: &str) -> Option<(String, Option<usize>)> {
        for (idx, item) in self.items.iter().enumerate() {
            match item {
                BookmarkItem::Link { title, url: u, .. } if u == url => {
                    return Some((title.clone(), None));
                }
                BookmarkItem::Folder { children, .. } => {
                    if let Some(BookmarkItem::Link { title, .. }) =
                        children.iter().find(|c| c.url() == Some(url))
                    {
                        return Some((title.clone(), Some(idx)));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Renames a top-level folder at `folder_idx` and persists.
    pub fn rename_folder(&mut self, folder_idx: usize, new_title: &str) -> bool {
        let clean = new_title.trim();
        if clean.is_empty() {
            return false;
        }
        if let Some(BookmarkItem::Folder { title, .. }) = self.items.get_mut(folder_idx) {
            *title = clean.to_owned();
            self.save();
            return true;
        }
        false
    }

    /// Inserts a cloned BookmarkItem into a folder (`Some(idx)`) or top-level bar (`None`) and persists.
    pub fn insert_cloned_item(&mut self, folder_idx: Option<usize>, item: BookmarkItem) {
        if let Some(fidx) = folder_idx {
            if let Some(BookmarkItem::Folder { children, .. }) = self.items.get_mut(fidx) {
                children.push(item);
                self.save();
                return;
            }
        }
        let insert_at = if self
            .items
            .last()
            .is_some_and(|b| b.is_folder() && b.title() == "All Bookmarks")
        {
            self.items.len().saturating_sub(1)
        } else {
            self.items.len()
        };
        self.items.insert(insert_at, item);
        self.save();
    }

    /// Saves bookmarks to disk (no-op when `storage_path` is `None` or under `no_std`).
    pub fn save(&self) {
        #[cfg(feature = "std")]
        if let Some(ref path) = self.storage_path {
            let _ = Self::save_to_file(&self.items, path);
        }
    }

    #[cfg(feature = "std")]
    pub fn save_to_file(items: &[BookmarkItem], path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = Self::serialize_json(items);
        std::fs::write(path, json)
    }

    #[cfg(feature = "std")]
    pub fn load_from_file(path: &std::path::Path) -> Option<Vec<BookmarkItem>> {
        let text = std::fs::read_to_string(path).ok()?;
        Self::parse_json(&text)
    }

    #[cfg(feature = "std")]
    fn escape_json(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => {}
                c => out.push(c),
            }
        }
        out
    }

    #[cfg(feature = "std")]
    pub fn serialize_json(items: &[BookmarkItem]) -> String {
        fn write_items(items: &[BookmarkItem], out: &mut String) {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                match item {
                    BookmarkItem::Link { title, url, icon } => {
                        out.push_str(&format!(
                            "{{\"type\":\"link\",\"title\":\"{}\",\"url\":\"{}\",\"icon\":\"{}\"}}",
                            BookmarkManager::escape_json(title),
                            BookmarkManager::escape_json(url),
                            BookmarkManager::escape_json(icon)
                        ));
                    }
                    BookmarkItem::Folder { title, children } => {
                        out.push_str(&format!(
                            "{{\"type\":\"folder\",\"title\":\"{}\",\"children\":",
                            BookmarkManager::escape_json(title)
                        ));
                        write_items(children, out);
                        out.push('}');
                    }
                }
            }
            out.push(']');
        }
        let mut out = String::new();
        write_items(items, &mut out);
        out
    }

    #[cfg(feature = "std")]
    pub fn parse_json(text: &str) -> Option<Vec<BookmarkItem>> {
        fn convert(val: &aero_engine::js::JsValue) -> Option<Vec<BookmarkItem>> {
            let aero_engine::js::JsValue::Array(arr) = val else {
                return None;
            };
            let mut out = Vec::new();
            for el in arr.borrow().iter() {
                let aero_engine::js::JsValue::Object(obj) = el else {
                    continue;
                };
                let b = obj.borrow();
                let kind = b
                    .props
                    .get("type")
                    .map(|v| v.to_js_string())
                    .unwrap_or_default();
                let title = b
                    .props
                    .get("title")
                    .map(|v| v.to_js_string())
                    .unwrap_or_default();
                if kind == "folder" {
                    let children = b
                        .props
                        .get("children")
                        .and_then(convert)
                        .unwrap_or_default();
                    out.push(BookmarkItem::Folder { title, children });
                } else if kind == "link" {
                    let url = b
                        .props
                        .get("url")
                        .map(|v| v.to_js_string())
                        .unwrap_or_default();
                    let icon = b
                        .props
                        .get("icon")
                        .map(|v| v.to_js_string())
                        .unwrap_or_else(|| "★".to_owned());
                    if !url.is_empty() {
                        out.push(BookmarkItem::Link { title, url, icon });
                    }
                }
            }
            Some(out)
        }
        let parsed = aero_engine::js::vm::parse_json_str(text)?;
        let items = convert(&parsed)?;
        if items.is_empty() {
            None
        } else {
            Some(items)
        }
    }
}
