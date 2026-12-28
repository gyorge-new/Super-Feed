//! Descoberta de feeds RSS/Atom, ícones de sites e favicon do YouTube.
//! Espelha `codes/feed_discovery.py`.
use crate::html::{decode_entities, scan_tags};
use crate::http::{decode_text, Client, HttpError};
use regex::Regex;
use url::Url;

pub const RSS_FMT: &str = "https://www.youtube.com/feeds/videos.xml?channel_id={}";
pub const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome Safari";
const FEEDRSS_UA: &str = "FeedRSS/1.0";

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("regex inválida")
}

pub fn channel_id_re() -> Regex {
    regex(r"^UC[-_A-Za-z0-9]{20,}$")
}

fn direct_channel_url_re() -> Regex {
    regex(r"(?i)/channel/(UC[-_A-Za-z0-9]{20,})")
}

fn html_patterns() -> Vec<Regex> {
    vec![
        regex(r#"(?i)itemprop="channelId"\s+content="(UC[-_A-Za-z0-9]{20,})""#),
        regex(
            r#"(?i)<link\s+rel="canonical"\s+href="https://www\.youtube\.com/channel/(UC[-_A-Za-z0-9]{20,})""#,
        ),
        regex(r#"(?i)"channelId":"(UC[-_A-Za-z0-9]{20,})""#),
        regex(r#"(?i)"browseId":"(UC[-_A-Za-z0-9]{20,})""#),
    ]
}

pub fn normalize_input(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Empty input.".to_string());
    }
    if channel_id_re().is_match(s) {
        return Ok(s.to_string());
    }
    if s.starts_with('@') && s.len() > 2 {
        return Ok(format!("https://www.youtube.com/{}", s));
    }
    if !regex(r"(?i)^https?://").is_match(s) {
        if regex(r"(?i)^(www\.)?youtube\.com/").is_match(s)
            || regex(r"(?i)^youtu\.be/").is_match(s)
        {
            return Ok(format!("https://{}", s.trim_start_matches('/')));
        }
        if regex(r"^[\w.-]{2,}$").is_match(s) {
            return Ok(format!("https://www.youtube.com/@{}", s));
        }
    }
    Ok(s.to_string())
}

fn fetch_text(url: &str, client: &Client, headers: &[(&str, &str)]) -> Result<String, HttpError> {
    let fetch = client.get(url, headers)?;
    Ok(decode_text(&fetch.bytes, fetch.charset.as_deref()))
}

fn fetch_yt(url: &str, client: &Client) -> Result<String, HttpError> {
    fetch_text(
        url,
        client,
        &[("User-Agent", USER_AGENT), ("Accept-Language", "en-US,en;q=0.9")],
    )
}

pub fn extract_channel_id_from_html(html: &str) -> Option<String> {
    for pat in html_patterns() {
        if let Some(caps) = pat.captures(html) {
            return caps.get(1).map(|m| m.as_str().to_string());
        }
    }
    None
}

pub fn resolve_channel_id(input_value: &str, client: &Client) -> Result<(String, String), String> {
    let norm = normalize_input(input_value)?;
    if channel_id_re().is_match(&norm) {
        return Ok((norm, "direct-id".to_string()));
    }
    if let Some(caps) = direct_channel_url_re().captures(&norm) {
        return Ok((caps[1].to_string(), "channel-url".to_string()));
    }

    let html = fetch_yt(&norm, client).map_err(|e| match e.status {
        Some(code) => format!(
            "YouTube returned HTTP {}. Try the channel page URL or @handle instead.",
            code
        ),
        None => format!("Network error: {}", e.message),
    })?;

    if let Some(id) = extract_channel_id_from_html(&html) {
        return Ok((id, "html-scan".to_string()));
    }

    if let Ok(parsed) = Url::parse(&norm) {
        if !parsed.host_str().unwrap_or("").is_empty()
            && parsed.host_str() != Some("www.youtube.com")
        {
            let mut alt = parsed;
            let _ = alt.set_host(Some("www.youtube.com"));
            if let Ok(html2) = fetch_yt(alt.as_str(), client) {
                if let Some(id) = extract_channel_id_from_html(&html2) {
                    return Ok((id, "html-scan-alt-host".to_string()));
                }
            }
        }
    }

    Err("Couldn't find a Channel ID in the page HTML. Try the channel's main page URL or @handle instead.".to_string())
}

pub fn get_rss_url(input_value: &str, client: &Client) -> Result<String, String> {
    let (channel_id, _) = resolve_channel_id(input_value, client)?;
    Ok(RSS_FMT.replace("{}", &channel_id))
}

// ---------------------------------------------------------------------------
// Parsers de <link> / <meta> do <head>
// ---------------------------------------------------------------------------

/// Coleta `<link rel="alternate" type="...rss/atom/json...">`.
pub fn find_alternate_feeds(html: &str) -> Vec<String> {
    scan_tags(html)
        .into_iter()
        .filter(|tag| tag.name == "link")
        .filter(|tag| {
            let rel = tag.rels();
            let tipo = tag.attr("type").unwrap_or("").to_ascii_lowercase();
            rel.contains(&"alternate")
                && (tipo.contains("rss") || tipo.contains("atom") || tipo.contains("json"))
        })
        .filter_map(|tag| tag.attr("href").map(decode_entities))
        .collect()
}

/// Coleta favicons `(prioridade, href)` e imagens `<meta property="og:image">` etc.
pub fn parse_icons_and_meta(html: &str) -> (Vec<(i32, String)>, Vec<String>) {
    let mut icons = Vec::new();
    let mut meta_images = Vec::new();
    for tag in scan_tags(html) {
        if tag.name == "link" {
            let rel = tag.rels();
            if let Some(href) = tag.attr("href") {
                if rel.iter().any(|v| *v == "icon" || *v == "shortcut") {
                    let priority = if rel.contains(&"icon") { 0 } else { 1 };
                    icons.push((priority, decode_entities(href)));
                }
            }
        } else if tag.name == "meta" {
            let key = tag
                .attr("property")
                .or_else(|| tag.attr("name"))
                .or_else(|| tag.attr("itemprop"))
                .unwrap_or("")
                .to_ascii_lowercase();
            if let Some(content) = tag.attr("content") {
                if matches!(key.as_str(), "og:image" | "twitter:image" | "thumbnailurl") {
                    meta_images.push(decode_entities(content));
                }
            }
        }
    }
    (icons, meta_images)
}

/// Coleta `<link rel="icon">` do <head>, priorizando os PNGs maiores.
fn favicon_candidates(html: &str) -> Vec<(i32, i32, String)> {
    let mut icons = Vec::new();
    for tag in scan_tags(html) {
        if tag.name != "link" {
            continue;
        }
        let rel = tag.rels();
        let Some(href) = tag.attr("href") else { continue };
        if !rel.iter().any(|v| *v == "icon" || *v == "apple-touch-icon") {
            continue;
        }
        let mut size = 0;
        for part in tag.attr("sizes").unwrap_or("").split_whitespace() {
            if let Some((w, _)) = part.split_once('x') {
                if let Ok(n) = w.parse::<i32>() {
                    size = size.max(n);
                }
            }
        }
        let priority = if rel.contains(&"shortcut") { 1 } else { 0 };
        icons.push((priority, size, decode_entities(href)));
    }
    icons
}

pub fn urljoin(base: &str, href: &str) -> Option<String> {
    Url::parse(base).ok()?.join(href).ok().map(|u| u.to_string())
}

fn is_youtube_host(url: &str) -> bool {
    let host = Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .unwrap_or_default();
    host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com")
}

pub fn discover_icon(url: &str, client: &Client) -> Option<String> {
    discover_icon_inner(url, client, 0)
}

fn discover_icon_inner(url: &str, client: &Client, depth: usize) -> Option<String> {
    if depth > 3 {
        return None;
    }
    let result = (|| -> Result<Option<String>, String> {
        if channel_id_re().is_match(url) || is_youtube_host(url) {
            let (channel_id, _) = resolve_channel_id(url, client)?;
            let page_url = format!("https://www.youtube.com/channel/{}", channel_id);
            let html = fetch_yt(&page_url, client).map_err(|e| e.to_string())?;
            let (_, meta_images) = parse_icons_and_meta(&html);
            return Ok(meta_images.into_iter().next());
        }

        let page_url = if url.contains("://") {
            url.to_string()
        } else {
            format!("https://{}", url)
        };
        let fetch = client.get(&page_url, &[("User-Agent", FEEDRSS_UA)]).map_err(|e| e.to_string())?;
        let html = decode_text(&fetch.bytes, fetch.charset.as_deref());
        let (icons, _) = parse_icons_and_meta(&html);
        if icons.is_empty() {
            let parts: Vec<&str> = url.split('/').collect();
            if parts.len() >= 3 {
                let url_base = parts[..3].join("/");
                if !url_base.is_empty() {
                    return Ok(discover_icon_inner(&url_base, client, depth + 1));
                }
            }
        }
        let mut sorted = icons;
        sorted.sort_by_key(|item| item.0);
        Ok(urljoin(&fetch.final_url, &sorted[0].1))
    })();

    match result {
        Ok(icon) => icon,
        Err(exc) => {
            println!("Erro ao obter ícone de {}: {}", url, exc);
            None
        }
    }
}

/// Retorna o favicon declarado no `<head>` da página inicial do YouTube.
pub fn discover_youtube_favicon(client: &Client) -> Option<String> {
    let page_url = "https://www.youtube.com/";
    let result = (|| -> Result<Option<String>, String> {
        let html = fetch_yt(page_url, client).map_err(|e| e.to_string())?;
        let mut icons = favicon_candidates(&html);
        if icons.is_empty() {
            return Ok(None);
        }
        icons.sort_by_key(|item| (item.0, -item.1));
        Ok(urljoin(page_url, &icons[0].2))
    })();
    match result {
        Ok(icon) => icon,
        Err(exc) => {
            println!("Erro ao obter favicon do YouTube: {}", exc);
            None
        }
    }
}

pub fn discover_feed(url: &str, client: &Client) -> Option<String> {
    let result = (|| -> Result<Option<String>, String> {
        let with_scheme = if url.contains("://") {
            url.to_string()
        } else {
            format!("https://{}", url)
        };
        let parsed = Url::parse(&with_scheme).map_err(|e| e.to_string())?;
        let url = parsed.as_str();
        let domain = parsed.host_str().unwrap_or("").to_ascii_lowercase();

        if domain == "youtube.com" || domain.ends_with(".youtube.com") || domain == "youtu.be" {
            return Ok(Some(get_rss_url(url, client)?));
        }

        let fetch = client.get(url, &[("User-Agent", FEEDRSS_UA)]).map_err(|e| e.to_string())?;
        let content_type = fetch
            .content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if matches!(
            content_type.as_str(),
            "application/rss+xml"
                | "application/atom+xml"
                | "application/feed+json"
                | "application/xml"
        ) {
            return Ok(Some(fetch.final_url));
        }
        println!("Tipo de rss: {} {}  Pode não estar registrado no codigo", url, content_type);
        let html = decode_text(&fetch.bytes, fetch.charset.as_deref());
        let feeds = find_alternate_feeds(&html);
        Ok(feeds.first().and_then(|href| urljoin(&fetch.final_url, href)))
    })();

    match result {
        Ok(feed) => feed,
        Err(e) => {
            println!("Erro ao descobrir feed de {}: {}", url, e);
            None
        }
    }
}
