use gettextrs::{bind_textdomain_codeset, bindtextdomain, gettext, setlocale, textdomain, LocaleCategory};
use std::path::{Path, PathBuf};
use std::sync::Once;

const DOMAIN: &str = "ui-workspace";

static INIT: Once = Once::new();

pub fn init() {
    INIT.call_once(|| {
        unsafe {
            setlocale(LocaleCategory::LcAll, "");
        }
        let dir = locale_dir();
        let _ = bindtextdomain(DOMAIN, dir);
        let _ = bind_textdomain_codeset(DOMAIN, "UTF-8");
        let _ = textdomain(DOMAIN);
    });
}

pub fn tr(msgid: &str) -> String {
    init();
    gettext(msgid)
}

pub fn trf(msgid: &str, pairs: &[(&str, &str)]) -> String {
    let mut text = tr(msgid);
    for (key, value) in pairs {
        text = text.replace(&format!("{{{key}}}"), value);
    }
    text
}

pub fn panel_title() -> String {
    tr("Agents")
}

fn locale_dir() -> PathBuf {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("TEXTDOMAINDIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            candidates.push(bin.join("locale"));
            candidates.push(bin.join("../share/locale"));
            candidates.push(bin.join("../../locale"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("locale"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/share/locale"));
    }
    candidates.push(PathBuf::from("/usr/local/share/locale"));
    candidates.push(PathBuf::from("/usr/share/locale"));

    candidates
        .into_iter()
        .find(|dir| has_catalog(dir))
        .unwrap_or_else(|| PathBuf::from("/usr/share/locale"))
}

fn has_catalog(dir: &Path) -> bool {
    ["en", "pl", "de"].iter().any(|lang| {
        dir.join(lang)
            .join("LC_MESSAGES")
            .join(format!("{DOMAIN}.mo"))
            .is_file()
    })
}
