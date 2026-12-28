//! Importação de feeds RSS/Atom para o SQLite + download de mídias.
//! Espelha `codes/feeder.py`.
use crate::commun::slugify;
use crate::db::{Database, FeedRow};
use crate::feed_parser;
use crate::html::html_to_text;
use crate::http::{Client, HttpError};
use crate::media_downloader;
use crate::youtube_oembed::YOUTUBE_FEED_ID;
use std::path::Path;

const USER_AGENT: &str = "Mozilla/5.0 (compatible; rss-reader/1.0)";

pub fn fetch_feed_bytes(url: &str, client: &Client) -> Result<Vec<u8>, HttpError> {
    client.get(url, &[("User-Agent", USER_AGENT)]).map(|f| f.bytes)
}

pub fn process_feed(
    database: &Database,
    feed_row: &FeedRow,
    media_root: &Path,
    client: &Client,
    limit: Option<usize>,
    skip_media: bool,
) -> Result<(), String> {
    let feed_id = &feed_row.feed_id;
    let feed_url = &feed_row.feed_url;

    // Feed sintético de vídeos avulsos: não possui URL de RSS.
    if feed_id == YOUTUBE_FEED_ID {
        return Ok(());
    }

    println!(
        "\n[feed] {} -> {}",
        feed_row.label.as_deref().unwrap_or(feed_id),
        feed_url
    );

    let parsed = match fetch_feed_bytes(feed_url, client)
        .map_err(|e| e.to_string())
        .and_then(|raw| feed_parser::parse_feed(&raw))
    {
        Ok(parsed) => parsed,
        Err(exc) => {
            println!("  [erro] {}", exc);
            database.mark_feed_error(feed_id, &exc)?;
            database.commit()?;
            return Ok(());
        }
    };

    let entries = match limit {
        Some(n) => parsed.entries.into_iter().take(n).collect::<Vec<_>>(),
        None => parsed.entries,
    };
    let feed_slug = slugify(feed_row.label.as_deref().unwrap_or(feed_id), 50);

    for entry in entries {
        let article_id = database.upsert_article(
            feed_id,
            &entry.url,
            entry.title.as_deref(),
            entry.author.as_deref(),
            entry.published_at.as_deref(),
            entry.summary.as_deref(),
        )?;

        let text = entry
            .content_html
            .as_deref()
            .or(entry.summary.as_deref())
            .map(html_to_text);
        database.upsert_article_content(
            &article_id,
            entry.content_html.as_deref(),
            text.as_deref(),
        )?;

        println!("  [artigo] {}", entry.title.as_deref().unwrap_or(&entry.url));

        if !skip_media {
            let article_dir = media_root.join(&feed_slug).join(&article_id);
            for (idx, image_url) in entry.image_urls().iter().enumerate() {
                if database.media_already_tracked(&article_id, image_url)? {
                    continue;
                }
                let media_type = if Some(image_url) == entry.thumbnail_url.as_ref() {
                    "thumbnail"
                } else {
                    "image"
                };
                let downloaded = media_downloader::download_image(
                    image_url,
                    &article_dir,
                    idx,
                    client,
                );
                let relative_path = downloaded
                    .and_then(|p| {
                        p.strip_prefix(media_root.parent()?).ok().map(|rel| {
                            rel.to_string_lossy().replace('\\', "/")
                        })
                    });
                database.insert_media(
                    &article_id,
                    media_type,
                    image_url,
                    relative_path.as_deref(),
                )?;
                if let Some(rel) = &relative_path {
                    println!("    [media] {}", rel);
                }
            }
        }
        database.commit()?;
    }

    database.mark_feed_success(feed_id)?;
    database.commit()?;
    Ok(())
}

/// Exclui artigos antigos (não favoritos) e seus arquivos de mídia.
pub fn remove_articles(database: &Database, media_root: &Path, date: &str) -> Result<(), String> {
    let old_medias = database.return_media_by_date(date)?;
    database.delete_articles_by_date(date)?;
    database.commit()?;

    let parent_root = media_root.parent().unwrap_or(media_root);
    for media in old_medias {
        let Some(relative_path) = media.relative_path else { continue };
        let media_path = parent_root.join(&relative_path);
        let _ = std::fs::remove_file(&media_path);

        let mut parent = media_path.parent().map(|p| p.to_path_buf());
        while let Some(dir) = parent {
            if dir == parent_root {
                break;
            }
            match std::fs::remove_dir(&dir) {
                Ok(()) => parent = dir.parent().map(|p| p.to_path_buf()),
                Err(_) => break,
            }
        }
    }
    Ok(())
}
