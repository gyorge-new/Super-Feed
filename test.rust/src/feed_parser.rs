//! Parser de feeds RSS 2.0 / Atom / RDF, normalizando para `FeedEntry` e `ParsedFeed`.
//! Espelha `codes/feed_parser.py` usando quick-xml no lugar de feedparser.
use crate::html::decode_entities;
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use regex::Regex;
use std::collections::HashMap;

pub const IMG_TAG_RE: &str = r#"(?i)<img[^>]+src=["']([^"']+)["']"#;

#[derive(Clone, Debug)]
pub struct FeedEntry {
    pub url: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub published_at: Option<String>,
    pub summary: Option<String>,
    pub content_html: Option<String>,
    pub thumbnail_url: Option<String>,
    pub enclosure_urls: Vec<String>,
}

impl FeedEntry {
    /// Todas as URLs de imagem associadas ao artigo, sem duplicatas.
    pub fn image_urls(&self) -> Vec<String> {
        let re = Regex::new(IMG_TAG_RE).unwrap();
        let mut urls = Vec::new();
        if let Some(thumb) = &self.thumbnail_url {
            urls.push(thumb.clone());
        }
        let html = self.content_html.as_deref().or(self.summary.as_deref()).unwrap_or("");
        for caps in re.captures_iter(html) {
            urls.push(caps[1].to_string());
        }
        urls.extend(self.enclosure_urls.iter().cloned());

        let mut seen = std::collections::HashSet::new();
        urls.into_iter()
            .filter(|url| !url.is_empty() && seen.insert(url.clone()))
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct ParsedFeed {
    pub title: Option<String>,
    pub link: Option<String>,
    pub entries: Vec<FeedEntry>,
}

/// Converte strings de data variadas para ISO-8601 em UTC.
pub fn to_iso_date(value: &str) -> Option<String> {
    let raw = value.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        return Some(dt.with_timezone(&Utc).to_rfc3339());
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(&raw.replace('Z', "+00:00")) {
        return Some(dt.with_timezone(&Utc).to_rfc3339());
    }
    for fmt in [
        "%a, %d %b %Y %H:%M:%S %z",
        "%d %b %Y %H:%M:%S %z",
        "%a, %d %b %Y %H:%M:%S",
        "%d %b %Y %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%d/%m/%Y %H:%M:%S",
        "%d/%m/%Y",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(raw, fmt) {
            return Some(Utc.from_utc_datetime(&dt).to_rfc3339());
        }
        if let Ok(d) = NaiveDate::parse_from_str(raw, fmt) {
            if let Some(dt) = d.and_hms_opt(0, 0, 0) {
                return Some(Utc.from_utc_datetime(&dt).to_rfc3339());
            }
        }
    }
    // Remove parênteses com nome de fuso (ex.: "Tue, 01 Jan 2024 10:00:00 (UTC)")
    if let Some(open) = raw.find('(') {
        return to_iso_date(raw[..open].trim());
    }
    None
}

#[derive(Clone, Debug, Default)]
struct XmlNode {
    name: String, // nome completo em minúsculas (ex.: "media:thumbnail")
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn local(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or(&self.name)
    }

    fn child_text(&self, names: &[&str]) -> Option<String> {
        for child in &self.children {
            let local = child.local();
            if names.iter().any(|n| *n == local || *n == child.name) {
                let value = child.full_text();
                if !value.is_empty() {
                    return Some(value);
                }
            }
        }
        None
    }

    fn full_text(&self) -> String {
        let mut s = self.text.trim().to_string();
        for child in &self.children {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(&child.full_text().trim());
        }
        s.trim().to_string()
    }

    fn children_named(&self, name: &str) -> Vec<&XmlNode> {
        self.children
            .iter()
            .filter(|c| c.name == name || c.local() == name)
            .collect()
    }

    fn descendants_named<'a>(&'a self, name: &'a str, out: &mut Vec<&'a XmlNode>) {
        for child in &self.children {
            if child.name == name || child.local() == name {
                out.push(child);
            }
            child.descendants_named(name, out);
        }
    }
}

fn node_from_start(e: &BytesStart<'_>) -> XmlNode {
    let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
    let mut attrs = HashMap::new();
    for attr in e.attributes() {
        if let Ok(attr) = attr {
            let key = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
            let value = decode_entities(&String::from_utf8_lossy(&attr.value));
            attrs.insert(key, value);
        }
    }
    XmlNode { name, attrs, ..Default::default() }
}

fn attach(stack: &mut Vec<XmlNode>, roots: &mut Vec<XmlNode>, node: XmlNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

fn parse_xml(bytes: &[u8]) -> Result<Vec<XmlNode>, String> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_unmatched_ends = true;
    reader.config_mut().allow_dangling_amp = true;

    let mut buf = Vec::new();
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut roots: Vec<XmlNode> = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buf);
        match event {
            Ok(Event::Start(e)) => stack.push(node_from_start(&e)),
            Ok(Event::Empty(e)) => {
                let node = node_from_start(&e);
                attach(&mut stack, &mut roots, node);
            }
            Ok(Event::Text(t)) => {
                if let Some(top) = stack.last_mut() {
                    let text = t.decode().unwrap_or_default();
                    top.text.push_str(&text);
                }
            }
            // A partir do quick-xml 0.38, referências de entidade (&amp;, &#39;, ...)
            // chegam como eventos separados e precisam ser resolvidas aqui.
            Ok(Event::GeneralRef(r)) => {
                if let Some(top) = stack.last_mut() {
                    if let Ok(Some(ch)) = r.resolve_char_ref() {
                        top.text.push(ch);
                    } else {
                        let name = String::from_utf8_lossy(r.as_ref());
                        if let Some(resolved) = resolve_xml_entity(&name) {
                            top.text.push_str(resolved);
                        } else {
                            top.text.push('&');
                            top.text.push_str(&name);
                            top.text.push(';');
                        }
                    }
                }
            }
            Ok(Event::CData(c)) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&String::from_utf8_lossy(c.as_ref()));
                }
            }
            Ok(Event::End(_)) => {
                if let Some(node) = stack.pop() {
                    attach(&mut stack, &mut roots, node);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Erro ao interpretar o feed: {}", e)),
            _ => {}
        }
        buf.clear();
    }
    Ok(roots)
}

fn first_attr<'a>(node: &'a XmlNode, attr: &str) -> Option<&'a str> {
    node.attrs.get(attr).map(|s| s.as_str())
}

fn parse_entry(node: &XmlNode) -> Option<FeedEntry> {
    // Atom: <link rel="alternate" href="..."/>; RSS: texto de <link>/<id>/<guid>.
    let mut url = node
        .children_named("link")
        .into_iter()
        .find(|link| {
            link.attrs.get("rel").map(|r| r == "alternate").unwrap_or(false)
                && first_attr(link, "href").is_some()
        })
        .and_then(|link| first_attr(link, "href").map(str::to_string));
    if url.is_none() {
        url = node.child_text(&["link", "id", "guid"]);
    }
    let url = url?;

    let title = node.child_text(&["title"]);

    let mut author = node.child_text(&["author", "dc_creator", "dc:creator"]);
    if author.is_none() {
        for child in node.children_named("author") {
            author = child.child_text(&["name"]);
            if author.is_some() {
                break;
            }
        }
    }

    let published = node.child_text(&["published", "updated", "created", "dc:date", "pubdate"]);
    let published_at = published.as_deref().and_then(to_iso_date);

    let summary = node.child_text(&["summary", "description"]);
    let content_html = node
        .child_text(&["content:encoded", "encoded", "content"])
        .or_else(|| summary.clone());

    let mut thumbnail_url = None;
    let mut enclosure_urls = Vec::new();
    for child in &node.children {
        match child.name.as_str() {
            "media:thumbnail" | "thumbnail" => {
                if thumbnail_url.is_none() {
                    thumbnail_url = first_attr(child, "url").map(str::to_string);
                }
            }
            "media:group" => {
                let mut found = Vec::new();
                child.descendants_named("media:thumbnail", &mut found);
                found.into_iter().find_map(|n| first_attr(n, "url")).map(|u| {
                    if thumbnail_url.is_none() {
                        thumbnail_url = Some(u.to_string());
                    }
                });
            }
            "enclosure" => {
                let href = first_attr(child, "href").or_else(|| first_attr(child, "url"));
                let media_type = child.attrs.get("type").map(|s| s.as_str()).unwrap_or("");
                if let Some(u) = href {
                    if media_type.starts_with("image/") {
                        enclosure_urls.push(u.to_string());
                    }
                }
            }
            "media:content" => {
                let href = first_attr(child, "url").or_else(|| first_attr(child, "href"));
                let media_type = child.attrs.get("type").map(|s| s.as_str()).unwrap_or("");
                let medium = child.attrs.get("medium").map(|s| s.as_str()).unwrap_or("");
                if let Some(u) = href {
                    if media_type.starts_with("image/") || medium == "image" {
                        enclosure_urls.push(u.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    Some(FeedEntry {
        url,
        title,
        author,
        published_at,
        summary,
        content_html,
        thumbnail_url,
        enclosure_urls,
    })
}

pub fn parse_feed(content: &[u8]) -> Result<ParsedFeed, String> {
    let roots = parse_xml(content)?;
    let root = roots.first().ok_or_else(|| "Não foi possível interpretar o feed: XML vazio".to_string())?;

    let channel = root
        .children_named("channel")
        .into_iter()
        .next()
        .unwrap_or(root);

    let title = channel.child_text(&["title"]);
    let link = channel.child_text(&["link"]).or_else(|| {
        channel
            .children_named("link")
            .into_iter()
            .find_map(|l| first_attr(l, "href").map(str::to_string))
    });

    let mut item_nodes = Vec::new();
    channel.descendants_named("item", &mut item_nodes);
    channel.descendants_named("entry", &mut item_nodes);
    if item_nodes.is_empty() && channel.name != "rss" && channel.name != "feed" {
        let mut all = Vec::new();
        root.descendants_named("item", &mut all);
        root.descendants_named("entry", &mut all);
        item_nodes = all;
    }

    let entries: Vec<FeedEntry> = item_nodes
        .into_iter()
        .filter_map(parse_entry)
        .collect();

    if entries.is_empty() && title.is_none() {
        return Err("Não foi possível interpretar o feed: nenhum item encontrado".to_string());
    }

    Ok(ParsedFeed { title, link, entries })
}
