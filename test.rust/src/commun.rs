//! Caminhos de dados e funções de formatação compartilhadas pelos modelos Qt.
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use std::path::PathBuf;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// Diretório de dados do usuário, equivalente a `platformdirs.user_data_dir("SuperFeed")`.
/// Linux: ~/.local/share/SuperFeed | macOS: ~/Library/Application Support/SuperFeed
/// Windows: %LOCALAPPDATA%\SuperFeed\SuperFeed (o platformdirs repete o appname como appauthor)
pub fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::var("SUPERFEED_DATA_DIR")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                dirs::data_local_dir().map(|d| {
                    #[cfg(windows)]
                    {
                        d.join("SuperFeed").join("SuperFeed")
                    }
                    #[cfg(not(windows))]
                    {
                        d.join("SuperFeed")
                    }
                })
            })
            .unwrap_or_else(|| PathBuf::from("SuperFeed"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

pub fn db_path() -> PathBuf {
    data_dir().join("rss.db")
}

pub fn media_dir() -> PathBuf {
    data_dir().join("media")
}

/// Diretório dos ícones SVG (ao lado do executável ou do projeto).
pub fn icons_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SUPERFEED_ICONS_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("icons"));
            candidates.push(parent.join("../icons"));
            candidates.push(parent.join("../../icons"));
            candidates.push(parent.join("../../../icons"));
            candidates.push(parent.join("../../../../icons"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("icons"));
        candidates.push(cwd.join("../icons"));
    }
    for candidate in candidates {
        if candidate.join("add_feed.svg").is_file() {
            return candidate;
        }
    }
    PathBuf::from("icons")
}

fn parse_date(raw: &str) -> Option<(NaiveDateTime, bool)> {
    let cleaned = raw.trim().replace('Z', "+00:00");
    if let Ok(dt) = DateTime::parse_from_rfc3339(&cleaned) {
        return Some((dt.naive_utc(), true));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%a, %d %b %Y %H:%M:%S %z",
        "%d %b %Y %H:%M:%S %z",
        "%d/%m/%Y %H:%M:%S",
        "%d/%m/%Y",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(&cleaned, fmt) {
            return Some((dt, false));
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(&cleaned, "%Y-%m-%d") {
        return Some((d.and_hms_opt(0, 0, 0)?, false));
    }
    // Remove sufixos entre parênteses (ex.: "(UTC)") e tenta de novo.
    if let Some(open) = cleaned.find('(') {
        let shorter = cleaned[..open].trim();
        return parse_date(shorter);
    }
    None
}

/// Formata uma data ISO-8601 em português, relativa ou absoluta.
pub fn format_date(iso_date: Option<&str>, relative: bool) -> String {
    let Some(raw) = iso_date else {
        return String::new();
    };
    let Some((date, aware)) = parse_date(raw) else {
        return String::new();
    };

    if !relative {
        return date.format("%d/%m/%Y às %H:%M").to_string();
    }

    let now = if aware {
        Utc::now().naive_utc()
    } else {
        Local::now().naive_local()
    };
    let delta = (date - now).num_seconds();
    let seconds = delta.unsigned_abs();
    let future = delta > 0;

    let (value, unit) = if seconds < 60 {
        return "agora".to_string();
    } else if seconds < 3600 {
        let v = seconds / 60;
        (v, if v == 1 { "minuto" } else { "minutos" })
    } else if seconds < 86400 {
        let v = seconds / 3600;
        (v, if v == 1 { "hora" } else { "horas" })
    } else if seconds < 604800 {
        let v = seconds / 86400;
        (v, if v == 1 { "dia" } else { "dias" })
    } else if seconds < 2592000 {
        let v = seconds / 604800;
        (v, if v == 1 { "semana" } else { "semanas" })
    } else if seconds < 31536000 {
        let v = seconds / 2592000;
        (v, if v == 1 { "mês" } else { "meses" })
    } else {
        let v = seconds / 31536000;
        (v, if v == 1 { "ano" } else { "anos" })
    };

    let prefix = if future { "daqui a" } else { "há" };
    format!("{} {} {}", prefix, value, unit)
}

/// Normaliza um rótulo para uso como nome de pasta (equivalente a `slugify` do Python).
pub fn slugify(value: &str, max_len: usize) -> String {
    let ascii: String = value
        .nfkd()
        .filter(|c| c.is_ascii())
        .collect();
    let safe = Regex::new(r"[^a-zA-Z0-9._-]+").unwrap();
    let clean = safe.replace_all(&ascii, "-");
    let trimmed = clean.trim_matches('-');
    let taken: String = trimmed.chars().take(max_len).collect();
    let result = taken.to_lowercase();
    if result.is_empty() { "feed".to_string() } else { result }
}
