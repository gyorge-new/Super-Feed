//! Cliente HTTP síncrono compartilhado (equivalente a `requests` no Python).
//! Usa reqwest blocking com rustls (sem dependência de OpenSSL do sistema).
use encoding_rs::{Encoding, UTF_8};
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct HttpError {
    pub status: Option<u16>,
    pub message: String,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.status {
            Some(code) => write!(f, "HTTP {}", code),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for HttpError {}

pub struct Fetch {
    pub bytes: Vec<u8>,
    pub final_url: String,
    pub content_type: String,
    pub charset: Option<String>,
    pub status: u16,
}

impl Fetch {
    /// Decodifica o corpo usando o charset informado pelo servidor (padrão UTF-8).
    pub fn text(&self) -> String {
        decode_text(&self.bytes, self.charset.as_deref())
    }
}

pub fn decode_text(bytes: &[u8], charset: Option<&str>) -> String {
    let encoding = charset
        .and_then(|name| Encoding::for_label(name.as_bytes()))
        .unwrap_or(UTF_8);
    let (cow, _, _) = encoding.decode(bytes);
    cow.into_owned()
}

#[derive(Clone)]
pub struct Client {
    inner: reqwest::blocking::Client,
}

impl Client {
    pub fn new(timeout_secs: u64) -> Result<Self, String> {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .user_agent("Mozilla/5.0 (compatible; SuperFeed/1.0)")
            .build()
            .map(|inner| Self { inner })
            .map_err(|e| e.to_string())
    }

    pub fn get(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<Fetch, HttpError> {
        let mut req = self.inner.get(url);
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        let resp = req.send().map_err(|e| HttpError {
            status: e.status().map(|s| s.as_u16()),
            message: e.to_string(),
        })?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            return Err(HttpError {
                status: Some(status),
                message: format!("HTTP {}", status),
            });
        }
        let final_url = resp.url().to_string();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let charset = parse_charset(&content_type);
        let bytes = resp.bytes().map_err(|e| HttpError {
            status: None,
            message: e.to_string(),
        })?;
        Ok(Fetch {
            bytes: bytes.to_vec(),
            final_url,
            content_type,
            charset,
            status,
        })
    }
}

fn parse_charset(content_type: &str) -> Option<String> {
    for part in content_type.split(';').skip(1) {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("charset=") {
            return Some(value.trim_matches('"').trim_matches('\'').to_string());
        }
    }
    None
}
