//! Importa um vídeo específico do YouTube via oEmbed, sem adicionar o canal.
//! Espelha `codes/youtube_oembed.py`.
use crate::commun::slugify;
use crate::db::Database;
use crate::feed_discovery;
use crate::http::{Client, HttpError};
use crate::media_downloader;
use regex::Regex;
use std::path::Path;
use url::Url;

pub const YOUTUBE_FEED_ID: &str = "youtube:single-videos";
pub const YOUTUBE_FEED_LABEL: &str = "youtube";
pub const YOUTUBE_WEBSITE: &str = "https://www.youtube.com";
pub const OEMBED_URL: &str = "https://www.youtube.com/oembed";
const USER_AGENT: &str = "Mozilla/5.0 (compatible; SuperFeed/1.0)";

fn video_id_re() -> Regex {
    Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap()
}

fn schemeless_re() -> Regex {
    Regex::new(r"(?i)^(www\.|m\.|music\.)?youtube(-nocookie)?\.com/|^youtu\.be/").unwrap()
}

fn video_path_re() -> Regex {
    Regex::new(r"^/(?:shorts|embed|live|v)/([^/?#]+)").unwrap()
}

/// Extrai o ID de 11 caracteres de qualquer link comum de vídeo do YouTube.
pub fn extract_video_id(raw_url: &str) -> Option<String> {
    let mut value = raw_url.trim().to_string();
    if value.is_empty() {
        return None;
    }
    if video_id_re().is_match(&value) {
        return Some(value);
    }
    if !value.contains("://") && schemeless_re().is_match(&value) {
        value = format!("https://{}", value.trim_start_matches('/'));
    }
    let parsed = Url::parse(&value).ok()?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let candidate = if host == "youtu.be" {
        parsed.path().trim_start_matches('/').split('/').next().unwrap_or("").to_string()
    } else if host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host.ends_with(".youtube-nocookie.com")
    {
        let query_v = parsed
            .query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned());
        if let Some(v) = query_v {
            v
        } else {
            video_path_re()
                .captures(parsed.path())
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .unwrap_or_default()
        }
    } else {
        return None;
    };
    if video_id_re().is_match(&candidate) {
        Some(candidate)
    } else {
        None
    }
}

pub enum OembedError {
    Http(HttpError),
    Invalid(String),
}

/// Consulta o endpoint oEmbed oficial do YouTube para um vídeo.
pub fn fetch_oembed(video_url: &str, client: &Client) -> Result<serde_json::Value, OembedError> {
    let mut url = Url::parse(OEMBED_URL).expect("OEMBED_URL inválida");
    url.query_pairs_mut()
        .append_pair("url", video_url)
        .append_pair("format", "json");
    let fetch = client
        .get(url.as_str(), &[("User-Agent", USER_AGENT)])
        .map_err(OembedError::Http)?;
    let data: serde_json::Value = serde_json::from_slice(&fetch.bytes)
        .map_err(|_| OembedError::Invalid("Resposta inválida do oEmbed do YouTube.".to_string()))?;
    if !data.is_object()
        || data.get("title").and_then(|v| v.as_str()).unwrap_or("").is_empty()
    {
        return Err(OembedError::Invalid(
            "Resposta inválida do oEmbed do YouTube.".to_string(),
        ));
    }
    Ok(data)
}

fn thumbnail_candidates(thumbnail_url: Option<&str>, video_id: &str) -> Vec<String> {
    let Some(thumb) = thumbnail_url else { return Vec::new() };
    let mut candidates = Vec::new();
    let high_res = format!("https://i.ytimg.com/vi/{}/maxresdefault.jpg", video_id);
    if high_res != thumb {
        candidates.push(high_res);
    }
    candidates.push(thumb.to_string());
    candidates
}

fn str_field<'a>(info: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    info.get(key).and_then(|v| v.as_str())
}

/// Importa um vídeo via oEmbed para o feed "youtube" e retorna o `article_id`.
pub fn add_youtube_video(
    database: &Database,
    raw_url: &str,
    media_root: &Path,
    client: &Client,
) -> Result<String, String> {
    let video_id = extract_video_id(raw_url)
        .ok_or_else(|| "Informe um link válido de vídeo do YouTube.".to_string())?;
    let video_url = format!("https://www.youtube.com/watch?v={}", video_id);

    let info = match fetch_oembed(&video_url, client) {
        Ok(info) => info,
        Err(OembedError::Http(exc)) => {
            return Err(match exc.status {
                Some(401) | Some(403) => {
                    "Este vídeo não permite incorporação e não pode ser lido via oEmbed.".to_string()
                }
                Some(404) => "Vídeo não encontrado ou indisponível.".to_string(),
                Some(status) => format!("YouTube retornou HTTP {}.", status),
                None => format!("Não foi possível consultar o YouTube: {}", exc.message),
            });
        }
        Err(OembedError::Invalid(msg)) => return Err(msg),
    };

    let existing_icon = database.feed_icon_url(YOUTUBE_FEED_ID)?;
    let icon_url = if existing_icon.as_deref().unwrap_or("").is_empty() {
        feed_discovery::discover_youtube_favicon(client)
    } else {
        None
    };

    let feed_id = database.upsert_feed(
        YOUTUBE_FEED_ID,
        Some(YOUTUBE_FEED_LABEL),
        Some(YOUTUBE_WEBSITE),
        icon_url.as_deref(),
        Some(YOUTUBE_FEED_ID),
    )?;

    let article_id = database.upsert_article(
        &feed_id,
        &video_url,
        str_field(&info, "title"),
        str_field(&info, "author_name"),
        Some(&crate::db::now_iso()),
        Some(""),
    )?;
    // Se o vídeo já havia sido importado por um feed de canal, mova-o para o feed "youtube".
    database.set_article_feed(&article_id, &feed_id)?;
    database.upsert_article_content(&article_id, str_field(&info, "html"), None)?;

    let article_dir = media_root.join(slugify(YOUTUBE_FEED_LABEL, 50)).join(&article_id);
    for image_url in thumbnail_candidates(str_field(&info, "thumbnail_url"), &video_id) {
        let downloaded = media_downloader::download_image(&image_url, &article_dir, 0, client);
        if let Some(path) = downloaded {
            let relative_path = path
                .strip_prefix(media_root.parent().unwrap_or(media_root))
                .ok()
                .map(|rel| rel.to_string_lossy().replace('\\', "/"));
            database.insert_media(
                &article_id,
                "thumbnail",
                &image_url,
                relative_path.as_deref(),
            )?;
            break;
        }
    }

    database.commit()?;
    Ok(article_id)
}
