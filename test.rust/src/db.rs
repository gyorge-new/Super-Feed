//! Camada de acesso ao SQLite: criação do schema e helpers de leitura/escrita.
//! Espelha `codes/db.py` e `codes/schema.sql` do projeto Python.
use chrono::Utc;
use rusqlite::{params, Connection, Row};
use std::collections::HashSet;
use std::path::Path;
use uuid::Uuid;

const SCHEMA_SQL: &str = include_str!("schema.sql");

pub fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

/// Gera um UUID5 estável a partir de uma ou mais strings (NAMESPACE_URL).
pub fn uuid5_for(parts: &[&str]) -> String {
    let name = parts.join("|");
    Uuid::new_v5(&Uuid::NAMESPACE_URL, name.as_bytes()).to_string()
}

#[derive(Clone, Debug)]
pub struct FeedRow {
    pub feed_id: String,
    pub label: Option<String>,
    pub website: Option<String>,
    pub feed_url: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArticleRow {
    pub article_id: String,
    pub feed_id: String,
    pub title: Option<String>,
    pub url: String,
    pub author: Option<String>,
    pub published_at: Option<String>,
    pub fetched_at: String,
    pub summary: Option<String>,
    pub read: i32,
    pub starred: i32,
    // Colunas do JOIN com feeds / feed_mapping
    pub label: Option<String>,
    pub icon_url: Option<String>,
    pub category_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CategoryWithFeed {
    pub category_id: String,
    pub opened: i32,
    pub category_label: String,
    pub feed_id: Option<String>,
    pub icon_url: Option<String>,
    pub feed_label: Option<String>,
}

#[derive(Clone, Debug)]
pub struct UncategorizedFeed {
    pub feed_id: String,
    pub feed_label: Option<String>,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct UnreadCount {
    pub feed_id: String,
    pub unread_count: i32,
}

#[derive(Clone, Debug)]
pub struct MediaPath {
    pub relative_path: Option<String>,
}

pub struct Database {
    pub conn: Connection,
}

impl Database {
    pub fn open<P: AsRef<Path>>(db_path: P) -> Result<Self, String> {
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| e.to_string())?;
        Ok(Self { conn })
    }

    pub fn init_db(&self) -> Result<(), String> {
        self.conn.execute_batch(SCHEMA_SQL).map_err(|e| e.to_string())
    }

    pub fn commit(&self) -> Result<(), String> {
        self.conn.execute_batch("COMMIT;").or_else(|e| {
            if e.to_string().contains("cannot commit - no transaction") {
                Ok(())
            } else {
                Err(e.to_string())
            }
        })
    }

    pub fn rollback(&self) -> Result<(), String> {
        self.conn.execute_batch("ROLLBACK;").or_else(|e| {
            if e.to_string().contains("cannot rollback - no transaction") {
                Ok(())
            } else {
                Err(e.to_string())
            }
        })
    }

    // -----------------------------------------------------------------------
    // categories / feeds
    // -----------------------------------------------------------------------

    pub fn upsert_category(&self, label: &str) -> Result<String, String> {
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT category_id FROM categories WHERE label = ?1",
                params![label],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let category_id = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO categories (category_id, label) VALUES (?1, ?2)",
                params![category_id, label],
            )
            .map_err(|e| e.to_string())?;
        Ok(category_id)
    }

    pub fn delete_category(&self, category_id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM categories WHERE category_id = ?1", params![category_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_category_by_label(&self, label: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM categories WHERE label = ?1", params![label])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_category_opened(&self, category_id: &str, opened: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE categories SET opened = ?1 WHERE category_id = ?2",
                params![i32::from(opened), category_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rename_category(&self, category_id: &str, label: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE categories SET label = ?1 WHERE category_id = ?2",
                params![label, category_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_feed(&self, feed_id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM feeds WHERE feed_id = ?1", params![feed_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_feed_category_mappings(&self, feed_id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM feed_mapping WHERE feed_id = ?1", params![feed_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rename_feed(&self, feed_id: &str, label: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE feeds SET label = ?1 WHERE feed_id = ?2",
                params![label, feed_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn upsert_feed(
        &self,
        feed_url: &str,
        label: Option<&str>,
        website: Option<&str>,
        icon_url: Option<&str>,
        feed_id: Option<&str>,
    ) -> Result<String, String> {
        let feed_id = feed_id.unwrap_or(feed_url).to_string();
        self.conn
            .execute(
                "INSERT INTO feeds (feed_id, label, website, feed_url, icon_url)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(feed_id) DO UPDATE SET
                     label = COALESCE(excluded.label, feeds.label),
                     website = COALESCE(excluded.website, feeds.website),
                     icon_url = COALESCE(excluded.icon_url, feeds.icon_url)",
                params![feed_id, label, website, feed_url, icon_url],
            )
            .map_err(|e| e.to_string())?;
        Ok(feed_id)
    }

    pub fn map_feed_to_category(
        &self,
        feed_id: &str,
        category_id: &str,
        sort_index: i32,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO feed_mapping (feed_id, category_id, sort_index)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(feed_id, category_id)
                 DO UPDATE SET sort_index = excluded.sort_index",
                params![feed_id, category_id, sort_index],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_feeds(&self) -> Result<Vec<FeedRow>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT feed_id, label, website, feed_url, icon_url FROM feeds ORDER BY feed_url")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(FeedRow {
                    feed_id: row.get(0)?,
                    label: row.get(1)?,
                    website: row.get(2)?,
                    feed_url: row.get(3)?,
                    icon_url: row.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn list_uncategorized_feeds(&self) -> Result<Vec<UncategorizedFeed>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT f.feed_id, f.label AS feed_label, f.icon_url
                 FROM feeds AS f
                 LEFT JOIN feed_mapping AS fm ON fm.feed_id = f.feed_id
                 WHERE fm.feed_id IS NULL
                 ORDER BY f.label",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(UncategorizedFeed {
                    feed_id: row.get(0)?,
                    feed_label: row.get(1)?,
                    icon_url: row.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn feed_icon_url(&self, feed_id: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT icon_url FROM feeds WHERE feed_id = ?1",
                params![feed_id],
                |row| row.get(0),
            )
            .optional()
            .map(|opt| opt.flatten())
            .map_err(|e| e.to_string())
    }

    pub fn mark_feed_success(&self, feed_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE feeds SET error_count = 0, error_message = NULL, last_fetched_at = ?1
                 WHERE feed_id = ?2",
                params![now_iso(), feed_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_feed_error(&self, feed_id: &str, message: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE feeds SET error_count = error_count + 1, error_message = ?1
                 WHERE feed_id = ?2",
                params![message, feed_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // articles / article_contents / media
    // -----------------------------------------------------------------------

    pub fn article_exists(&self, article_id: &str) -> Result<bool, String> {
        let found: Option<i32> = self
            .conn
            .query_row(
                "SELECT 1 FROM articles WHERE article_id = ?1",
                params![article_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn upsert_article(
        &self,
        feed_id: &str,
        url: &str,
        title: Option<&str>,
        author: Option<&str>,
        published_at: Option<&str>,
        summary: Option<&str>,
    ) -> Result<String, String> {
        let article_id = uuid5_for(&[url]);
        self.conn
            .execute(
                "INSERT INTO articles (
                    article_id, feed_id, title, url, author, published_at, fetched_at, summary
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(article_id) DO UPDATE SET
                     title = excluded.title,
                     author = excluded.author,
                     published_at = COALESCE(excluded.published_at, articles.published_at),
                     summary = excluded.summary",
                params![
                    article_id,
                    feed_id,
                    title,
                    url,
                    author,
                    published_at,
                    now_iso(),
                    summary
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(article_id)
    }

    pub fn upsert_article_content(
        &self,
        article_id: &str,
        content_html: Option<&str>,
        content_text: Option<&str>,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO article_contents (article_id, content_html, content_text)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(article_id) DO UPDATE SET
                     content_html = excluded.content_html,
                     content_text = excluded.content_text",
                params![article_id, content_html, content_text],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_article_feed(&self, article_id: &str, feed_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE articles SET feed_id = ?1 WHERE article_id = ?2",
                params![feed_id, article_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_article_read(&self, article_id: &str, is_read: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE articles SET read = ?1 WHERE article_id = ?2",
                params![i32::from(is_read), article_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_article_starred(&self, article_id: &str, is_starred: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE articles SET starred = ?1 WHERE article_id = ?2",
                params![i32::from(is_starred), article_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_all_articles_read(&self) -> Result<(), String> {
        self.conn
            .execute("UPDATE articles SET read = 1", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_feed_articles_read(&self, feed_id: &str) -> Result<(), String> {
        self.conn
            .execute("UPDATE articles SET read = 1 WHERE feed_id = ?1", params![feed_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_category_articles_read(&self, category_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE articles SET read = 1
                 WHERE feed_id IN (SELECT feed_id FROM feed_mapping WHERE category_id = ?1)",
                params![category_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_category_feed_ids(&self, category_id: &str) -> Result<HashSet<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT feed_id FROM feed_mapping WHERE category_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![category_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<HashSet<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn media_already_tracked(
        &self,
        article_id: &str,
        original_url: &str,
    ) -> Result<bool, String> {
        let found: Option<i32> = self
            .conn
            .query_row(
                "SELECT 1 FROM media WHERE article_id = ?1 AND original_url = ?2",
                params![article_id, original_url],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn insert_media(
        &self,
        article_id: &str,
        media_type: &str,
        original_url: &str,
        relative_path: Option<&str>,
    ) -> Result<String, String> {
        let media_id = uuid5_for(&[article_id, original_url]);
        let downloaded_at = if relative_path.is_some() {
            Some(now_iso())
        } else {
            None
        };
        self.conn
            .execute(
                "INSERT INTO media (
                    media_id, article_id, media_type, original_url, relative_path, downloaded_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(article_id, original_url) DO UPDATE SET
                     relative_path = excluded.relative_path,
                     downloaded_at = excluded.downloaded_at",
                params![
                    media_id,
                    article_id,
                    media_type,
                    original_url,
                    relative_path,
                    downloaded_at
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(media_id)
    }

    pub fn delete_articles_by_date(&self, data_iso: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM articles WHERE published_at <= ?1 AND starred = 0",
                params![data_iso],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn return_media_by_date(&self, data_iso: &str) -> Result<Vec<MediaPath>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT media.relative_path
                 FROM articles
                 JOIN media ON media.article_id = articles.article_id
                 WHERE articles.published_at <= ?1 AND starred = 0",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![data_iso], |row| {
                Ok(MediaPath {
                    relative_path: row.get(0)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    // -----------------------------------------------------------------------
    // Consultas de artigos, categorias e contadores
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn list_articles(
        &self,
        feed_id: Option<&str>,
        category_id: Option<&str>,
        starred_only: bool,
        unread_only: bool,
        read_only: bool,
    ) -> Result<Vec<ArticleRow>, String> {
        let mut conditions: Vec<String> = Vec::new();
        let mut parameters: Vec<String> = Vec::new();

        if let Some(fid) = feed_id {
            conditions.push("articles.feed_id = ?".to_string());
            parameters.push(fid.to_string());
        }
        if let Some(cid) = category_id {
            if cid.is_empty() {
                conditions.push("category_id IS NULL".to_string());
            } else {
                conditions.push("category_id = ?".to_string());
                parameters.push(cid.to_string());
            }
        }
        if starred_only {
            conditions.push("articles.starred = 1".to_string());
        }
        if unread_only {
            conditions.push("articles.read = 0".to_string());
        }
        if read_only {
            conditions.push("articles.read = 1".to_string());
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };
        let sql = format!(
            "SELECT feeds.label, feeds.icon_url, articles.*, feed_mapping.category_id
             FROM articles
             INNER JOIN feeds ON articles.feed_id = feeds.feed_id
             LEFT JOIN feed_mapping ON feed_mapping.feed_id = articles.feed_id
             {}
             ORDER BY published_at DESC",
            where_clause
        );

        let mut stmt = self.conn.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(parameters.iter()), article_from_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn get_categories_with_feeds(&self) -> Result<Vec<CategoryWithFeed>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT c.category_id, c.opened, c.label AS category_label,
                        f.feed_id, f.icon_url, f.label AS feed_label
                 FROM categories c
                 LEFT JOIN feed_mapping fm ON fm.category_id = c.category_id
                 LEFT JOIN feeds f ON f.feed_id = fm.feed_id
                 ORDER BY c.label, fm.sort_index",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(CategoryWithFeed {
                    category_id: row.get(0)?,
                    opened: row.get(1)?,
                    category_label: row.get(2)?,
                    feed_id: row.get(3)?,
                    icon_url: row.get(4)?,
                    feed_label: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn get_unread_count_by_feed(
        &self,
        feed_id: Option<&str>,
    ) -> Result<Vec<UnreadCount>, String> {
        let sql = "SELECT feed_id, COUNT(*) AS unread_count FROM articles WHERE read = 0";
        let rows = if let Some(fid) = feed_id {
            let mut stmt = self
                .conn
                .prepare(&format!("{} AND feed_id = ?1 GROUP BY feed_id", sql))
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![fid], unread_from_row)
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        } else {
            let mut stmt = self
                .conn
                .prepare(&format!("{} GROUP BY feed_id", sql))
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], unread_from_row)
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };
        Ok(rows)
    }

    pub fn get_total_unread_count(&self) -> Result<i32, String> {
        self.conn
            .query_row("SELECT COUNT(*) FROM articles WHERE read = 0", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn count_categories(&self) -> Result<i32, String> {
        self.conn
            .query_row("SELECT COUNT(*) FROM categories", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn count_feeds(&self) -> Result<i32, String> {
        self.conn
            .query_row("SELECT COUNT(*) FROM feeds", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn count_feed_category_links(&self) -> Result<i32, String> {
        self.conn
            .query_row("SELECT COUNT(*) FROM feed_mapping", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }
}

fn article_from_row(row: &Row<'_>) -> rusqlite::Result<ArticleRow> {
    Ok(ArticleRow {
        article_id: row.get("article_id")?,
        feed_id: row.get("feed_id")?,
        title: row.get("title")?,
        url: row.get("url")?,
        author: row.get("author")?,
        published_at: row.get("published_at")?,
        fetched_at: row.get("fetched_at")?,
        summary: row.get("summary")?,
        read: row.get("read")?,
        starred: row.get("starred")?,
        label: row.get("label")?,
        icon_url: row.get("icon_url")?,
        category_id: row.get("category_id")?,
    })
}

fn unread_from_row(row: &Row<'_>) -> rusqlite::Result<UnreadCount> {
    Ok(UnreadCount {
        feed_id: row.get(0)?,
        unread_count: row.get(1)?,
    })
}

trait OptionalRow<T> {
    fn optional(self) -> Result<Option<T>, String>;
}

impl<T> OptionalRow<T> for Result<T, rusqlite::Error> {
    fn optional(self) -> Result<Option<T>, String> {
        match self {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
}
