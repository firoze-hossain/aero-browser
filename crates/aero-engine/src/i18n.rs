//! # Aero Localization (Bengali + Multi-Language UI), RTL Mirroring & IME Support
//!
//! `no_std + alloc` compatible localization catalog and IME composition state.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::string::String;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    EnUs,
    BnBd,
    ArSa,
    EsEs,
    JaJp,
}

impl Locale {
    pub fn code(&self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::BnBd => "bn-BD",
            Self::ArSa => "ar-SA",
            Self::EsEs => "es-ES",
            Self::JaJp => "ja-JP",
        }
    }

    pub fn is_rtl(&self) -> bool {
        matches!(self, Self::ArSa)
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "bn" | "bn-bd" | "bengali" => Self::BnBd,
            "ar" | "ar-sa" | "arabic" => Self::ArSa,
            "es" | "es-es" | "spanish" => Self::EsEs,
            "ja" | "ja-jp" | "japanese" => Self::JaJp,
            _ => Self::EnUs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiStringKey {
    NewTab,
    Bookmarks,
    History,
    Downloads,
    Settings,
    Shields,
    Extensions,
    FindInPage,
    TabCrashed,
    Reload,
}

pub fn tr(locale: Locale, key: UiStringKey) -> &'static str {
    match (locale, key) {
        (Locale::EnUs, UiStringKey::NewTab) => "New Tab",
        (Locale::EnUs, UiStringKey::Bookmarks) => "Bookmarks",
        (Locale::EnUs, UiStringKey::History) => "History",
        (Locale::EnUs, UiStringKey::Downloads) => "Downloads",
        (Locale::EnUs, UiStringKey::Settings) => "Settings",
        (Locale::EnUs, UiStringKey::Shields) => "Shields",
        (Locale::EnUs, UiStringKey::Extensions) => "Extensions",
        (Locale::EnUs, UiStringKey::FindInPage) => "Find in page",
        (Locale::EnUs, UiStringKey::TabCrashed) => "Tab Crashed",
        (Locale::EnUs, UiStringKey::Reload) => "Reload",

        (Locale::BnBd, UiStringKey::NewTab) => "নতুন ট্যাব",
        (Locale::BnBd, UiStringKey::Bookmarks) => "বুকমার্ক",
        (Locale::BnBd, UiStringKey::History) => "ইতিহাস",
        (Locale::BnBd, UiStringKey::Downloads) => "ডাউনলোড",
        (Locale::BnBd, UiStringKey::Settings) => "সেটিংস",
        (Locale::BnBd, UiStringKey::Shields) => "সুরক্ষা",
        (Locale::BnBd, UiStringKey::Extensions) => "এক্সটেনশন",
        (Locale::BnBd, UiStringKey::FindInPage) => "পৃষ্ঠায় খুঁজুন",
        (Locale::BnBd, UiStringKey::TabCrashed) => "ট্যাব ক্র্যাশ হয়েছে",
        (Locale::BnBd, UiStringKey::Reload) => "রিলোড",

        (Locale::ArSa, UiStringKey::NewTab) => "علامة تبويب جديدة",
        (Locale::ArSa, UiStringKey::Bookmarks) => "الإشارات المرجعية",
        (Locale::ArSa, UiStringKey::History) => "السجل",
        (Locale::ArSa, UiStringKey::Downloads) => "التنزيلات",
        (Locale::ArSa, UiStringKey::Settings) => "الإعدادات",
        (Locale::ArSa, UiStringKey::Shields) => "الدروع",
        (Locale::ArSa, UiStringKey::Extensions) => "الإضافات",
        (Locale::ArSa, UiStringKey::FindInPage) => "البحث في الصفحة",
        (Locale::ArSa, UiStringKey::TabCrashed) => "تعطل علامة التبويب",
        (Locale::ArSa, UiStringKey::Reload) => "إعادة تحميل",

        (Locale::EsEs, UiStringKey::NewTab) => "Nueva pestaña",
        (Locale::EsEs, UiStringKey::Bookmarks) => "Marcadores",
        (Locale::EsEs, UiStringKey::History) => "Historial",
        (Locale::EsEs, UiStringKey::Downloads) => "Descargas",
        (Locale::EsEs, UiStringKey::Settings) => "Configuración",
        (Locale::EsEs, UiStringKey::Shields) => "Escudos",
        (Locale::EsEs, UiStringKey::Extensions) => "Extensiones",
        (Locale::EsEs, UiStringKey::FindInPage) => "Buscar en la página",
        (Locale::EsEs, UiStringKey::TabCrashed) => "Pestaña bloqueada",
        (Locale::EsEs, UiStringKey::Reload) => "Recargar",

        (Locale::JaJp, UiStringKey::NewTab) => "新しいタブ",
        (Locale::JaJp, UiStringKey::Bookmarks) => "ブックマーク",
        (Locale::JaJp, UiStringKey::History) => "履歴",
        (Locale::JaJp, UiStringKey::Downloads) => "ダウンロード",
        (Locale::JaJp, UiStringKey::Settings) => "設定",
        (Locale::JaJp, UiStringKey::Shields) => "シールド",
        (Locale::JaJp, UiStringKey::Extensions) => "拡張機能",
        (Locale::JaJp, UiStringKey::FindInPage) => "ページ内検索",
        (Locale::JaJp, UiStringKey::TabCrashed) => "タブがクラッシュしました",
        (Locale::JaJp, UiStringKey::Reload) => "再読み込み",
    }
}

/// Tracks active Input Method Editor (IME) preedit composition for Bengali/CJK/dead-key input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImeCompositionState {
    pub active: bool,
    pub preedit: String,
    pub cursor_chars: usize,
    pub last_committed: Option<String>,
}

impl ImeCompositionState {
    pub fn update_preedit(&mut self, text: &str, cursor_chars: usize) {
        self.active = !text.is_empty();
        self.preedit = String::from(text);
        self.cursor_chars = cursor_chars;
    }

    pub fn commit(&mut self, text: &str) -> String {
        self.active = false;
        self.preedit.clear();
        self.cursor_chars = 0;
        let out = String::from(text);
        self.last_committed = Some(out.clone());
        out
    }
}
