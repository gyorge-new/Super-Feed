//! Scanner HTML tolerante (equivalente ao uso de HTMLParser/BeautifulSoup do Python).
//! Não depende de HTML bem formado e ignora conteúdo de <script>/<style>.
#[derive(Clone, Debug)]
pub struct Tag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
}

impl Tag {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn rels(&self) -> Vec<&str> {
        self.attr("rel")
            .unwrap_or("")
            .split_whitespace()
            .collect()
    }
}

/// Varre o HTML e devolve todas as tags de abertura com seus atributos.
pub fn scan_tags(html: &str) -> Vec<Tag> {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut tags = Vec::new();

    while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let start = i + 1;
        if start >= len {
            break;
        }
        // Comentários, DOCTYPE, CDATA, etc.
        if bytes[start] == b'!' || bytes[start] == b'?' {
            if let Some(end) = find_tag_end(bytes, start) {
                i = end + 1;
            } else {
                break;
            }
            continue;
        }
        if bytes[start] == b'/' {
            // Tag de fechamento: se for script/style, pula o restante já foi tratado abaixo
            if let Some(end) = find_tag_end(bytes, start) {
                i = end + 1;
            } else {
                break;
            }
            continue;
        }
        if !bytes[start].is_ascii_alphabetic() {
            i += 1;
            continue;
        }

        let Some(end) = find_tag_end(bytes, start) else {
            break;
        };
        let raw = &html[start..end];
        let tag = parse_tag(raw);
        let script_tag = tag.name == "script";
        let raw_tag = script_tag || tag.name == "style";
        tags.push(tag);
        i = end + 1;

        if raw_tag {
            let needle = if script_tag { "</script" } else { "</style" };
            if let Some(pos) = html[i..].to_ascii_lowercase().find(needle) {
                let after = i + pos + needle.len();
                if let Some(gt) = html[after..].find('>') {
                    i = after + gt + 1;
                } else {
                    break;
                }
            }
        }
    }
    tags
}

fn find_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn parse_tag(raw: &str) -> Tag {
    let mut parts = raw.split_whitespace();
    let name = parts.next().unwrap_or("").trim_end_matches('/').to_ascii_lowercase();
    let mut attrs = Vec::new();
    let text = raw[name.len()..].trim();
    let mut cursor = 0;
    let chars: Vec<char> = text.chars().collect();

    while cursor < chars.len() {
        // pula espaços
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        if cursor >= chars.len() {
            break;
        }
        let key_start = cursor;
        while cursor < chars.len()
            && !chars[cursor].is_whitespace()
            && chars[cursor] != '='
            && chars[cursor] != '/'
        {
            cursor += 1;
        }
        let key: String = chars[key_start..cursor].iter().collect();
        if key.is_empty() {
            cursor += 1;
            continue;
        }
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        let mut value = String::new();
        if cursor < chars.len() && chars[cursor] == '=' {
            cursor += 1;
            while cursor < chars.len() && chars[cursor].is_whitespace() {
                cursor += 1;
            }
            if cursor < chars.len() && (chars[cursor] == '"' || chars[cursor] == '\'') {
                let q = chars[cursor];
                cursor += 1;
                let val_start = cursor;
                while cursor < chars.len() && chars[cursor] != q {
                    cursor += 1;
                }
                value = chars[val_start..cursor].iter().collect();
                if cursor < chars.len() {
                    cursor += 1;
                }
            } else {
                let val_start = cursor;
                while cursor < chars.len() && !chars[cursor].is_whitespace() {
                    cursor += 1;
                }
                value = chars[val_start..cursor].iter().collect();
            }
        }
        attrs.push((key.to_ascii_lowercase(), value));
    }

    Tag { name, attrs }
}

pub fn decode_entities(value: &str) -> String {
    html_escape::decode_html_entities(value).into_owned()
}

/// Converte HTML em texto puro, separando blocos por espaços (BeautifulSoup.get_text(" ", strip=True)).
pub fn html_to_text(html: &str) -> String {
    let mut cleaned = String::with_capacity(html.len());
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while i < html.len() {
        if lower[i..].starts_with("<!--") {
            if let Some(end) = lower[i..].find("-->") {
                i += end + 3;
                cleaned.push(' ');
                continue;
            }
        }
        if lower[i..].starts_with("<script") || lower[i..].starts_with("<style") {
            let needle = if lower[i..].starts_with("<script") { "</script" } else { "</style" };
            if let Some(rel) = lower[i..].find(needle) {
                i += rel + needle.len();
                if let Some(gt) = html[i..].find('>') {
                    i += gt + 1;
                }
                cleaned.push(' ');
                continue;
            }
        }
        cleaned.push(html[i..].chars().next().unwrap());
        i += html[i..].chars().next().unwrap().len_utf8();
    }

    // Substitui tags por espaço
    let mut out = String::with_capacity(cleaned.len());
    let mut in_tag = false;
    for c in cleaned.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
