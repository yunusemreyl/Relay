use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En = 0,
    Tr = 1,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn detect_system_lang() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let lower = val.trim().to_ascii_lowercase();
            if lower.is_empty() || lower == "c" || lower == "posix" {
                continue;
            }
            if lower.starts_with("tr") {
                return Lang::Tr;
            }
            return Lang::En;
        }
    }
    Lang::En
}

pub fn set_language(code: &str) {
    let lang = match code.trim().to_ascii_lowercase().as_str() {
        "en" => Lang::En,
        "tr" => Lang::Tr,
        _ => detect_system_lang(),
    };
    CURRENT_LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn current_lang() -> Lang {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => Lang::Tr,
        _ => Lang::En,
    }
}

#[inline]
pub fn tr<'a>(en: &'a str, tr: &'a str) -> &'a str {
    match current_lang() {
        Lang::En => en,
        Lang::Tr => tr,
    }
}
