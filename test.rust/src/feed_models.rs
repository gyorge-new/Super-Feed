//! Modelos Qt de categorias, feeds e contadores de não lidos (espelha `codes/feed_models.py`).
use crate::bridge::{
    roles_mask, Outbox, RustValue, UiEvent, ROLE_CATEGORY_UNREAD, ROLE_FEED_UNREAD,
    UI_DATA_CHANGED_FEEDS, UI_DATA_CHANGED_LABELS, UI_RESET_LABELS,
    UI_TOTAL_UNREAD_CHANGED,
};
use crate::db::{Database, UncategorizedFeed, UnreadCount};
use crate::feed_discovery;
use crate::feeder;
use crate::http::Client;
use crate::youtube_oembed::{self, YOUTUBE_FEED_ID};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct FeedInfo {
    pub label: Option<String>,
    pub icon_url: Option<String>,
    pub feed_id: String,
}

#[derive(Clone, Debug, Default)]
pub struct FeedModelData {
    pub feeds: Vec<FeedInfo>,
    pub unread: HashMap<String, i32>,
}

impl FeedModelData {
    fn new(feeds: Vec<FeedInfo>, unread_rows: &[UnreadCount]) -> Self {
        let unread = unread_rows
            .iter()
            .map(|row| (row.feed_id.clone(), row.unread_count))
            .collect();
        Self { feeds, unread }
    }

    fn unread_total(&self) -> i32 {
        self.feeds
            .iter()
            .map(|f| self.unread.get(&f.feed_id).copied().unwrap_or(0))
            .sum()
    }

    fn contains_feed(&self, feed_id: &str) -> bool {
        self.feeds.iter().any(|f| f.feed_id == feed_id)
    }

    fn update_unread(&mut self, feed_id: &str, count: i32, category: i32, outbox: &mut Outbox) {
        self.unread.insert(feed_id.to_string(), count);
        for (row, feed) in self.feeds.iter().enumerate() {
            if feed.feed_id == feed_id {
                let mut ev = UiEvent::new(UI_DATA_CHANGED_FEEDS);
                ev.a = category;
                ev.b = row as i32;
                ev.c = row as i32;
                ev.roles = roles_mask(&[ROLE_FEED_UNREAD]);
                outbox.push(ev);
            }
        }
    }

    fn replace_unread_counts(&mut self, counts: &HashMap<String, i32>, category: i32, outbox: &mut Outbox) {
        self.unread = counts.clone();
        if !self.feeds.is_empty() {
            let mut ev = UiEvent::new(UI_DATA_CHANGED_FEEDS);
            ev.a = category;
            ev.b = 0;
            ev.c = (self.feeds.len() - 1) as i32;
            ev.roles = roles_mask(&[ROLE_FEED_UNREAD]);
            outbox.push(ev);
        }
    }

    pub fn data(&self, row: i32, role: i32) -> RustValue {
        let Some(feed) = self.feeds.get(row as usize) else {
            return RustValue::null();
        };
        match role - crate::bridge::QT_USER_ROLE {
            1 => RustValue::string(feed.label.clone().unwrap_or_default()),
            2 => RustValue::string(feed.feed_id.clone()),
            3 => RustValue::int(self.unread.get(&feed.feed_id).copied().unwrap_or(0)),
            4 => RustValue::string(feed.icon_url.clone().unwrap_or_default()),
            _ => RustValue::null(),
        }
    }
}

pub struct CategoryData {
    pub label: String,
    pub category_id: String,
    pub opened: i32,
    pub has_opened: bool,
    pub feeds: FeedModelData,
    pub unread: i32,
}

pub struct FeedLabels {
    pub categories: Vec<CategoryData>,
    pub total_unread: i32,
}

impl FeedLabels {
    pub fn new(db: &Database) -> Result<Self, String> {
        let mut labels = Self {
            categories: Vec::new(),
            total_unread: 0,
        };
        labels.reload(db)?;
        Ok(labels)
    }

    fn set_total_unread(&mut self, count: i32, outbox: &mut Outbox) {
        if count != self.total_unread {
            self.total_unread = count;
            outbox.push(UiEvent::new(UI_TOTAL_UNREAD_CHANGED));
        }
    }

    pub fn reload(&mut self, db: &Database) -> Result<(), String> {
        let rows = db.get_categories_with_feeds()?;
        let unread_rows = db.get_unread_count_by_feed(None)?;
        let total_unread = db.get_total_unread_count()?;
        self.total_unread = total_unread;

        let mut categories: Vec<CategoryData> = Vec::new();
        let mut index_by_id: HashMap<String, usize> = HashMap::new();

        for row in rows {
            let idx = if let Some(&idx) = index_by_id.get(&row.category_id) {
                idx
            } else {
                index_by_id.insert(row.category_id.clone(), categories.len());
                categories.push(CategoryData {
                    label: row.category_label,
                    category_id: row.category_id.clone(),
                    opened: row.opened,
                    has_opened: true,
                    feeds: FeedModelData::default(),
                    unread: 0,
                });
                categories.len() - 1
            };
            if let Some(feed_id) = row.feed_id {
                categories[idx].feeds.feeds.push(FeedInfo {
                    label: row.feed_label,
                    icon_url: row.icon_url,
                    feed_id,
                });
            }
        }
        for category in &mut categories {
            category.feeds.unread = unread_rows
                .iter()
                .map(|r| (r.feed_id.clone(), r.unread_count))
                .collect();
            category.unread = category.feeds.unread_total();
        }

        let unassigned: Vec<UncategorizedFeed> = db.list_uncategorized_feeds()?;
        if !unassigned.is_empty() {
            let feeds = FeedModelData::new(
                unassigned
                    .into_iter()
                    .map(|row| FeedInfo {
                        label: row.feed_label,
                        icon_url: row.icon_url,
                        feed_id: row.feed_id,
                    })
                    .collect(),
                &unread_rows,
            );
            let unread = feeds.unread_total();
            categories.push(CategoryData {
                label: "Sem categoria".to_string(),
                category_id: String::new(),
                opened: 1,
                has_opened: false,
                feeds,
                unread,
            });
        }
        self.categories = categories;
        Ok(())
    }

    fn reload_labels(&mut self, db: &Database, outbox: &mut Outbox) -> Result<(), String> {
        self.reload(db)?;
        outbox.push(UiEvent::new(UI_RESET_LABELS));
        outbox.push(UiEvent::new(UI_TOTAL_UNREAD_CHANGED));
        Ok(())
    }

    pub fn refresh_feed_unread(
        &mut self,
        db: &Database,
        feed_id: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        let rows = db.get_unread_count_by_feed(Some(feed_id))?;
        let total_unread = db.get_total_unread_count()?;
        let count = rows.first().map(|r| r.unread_count).unwrap_or(0);

        for (row, category) in self.categories.iter_mut().enumerate() {
            category.feeds.update_unread(feed_id, count, row as i32, outbox);
            if category.feeds.contains_feed(feed_id) {
                category.unread = category.feeds.unread_total();
                let mut ev = UiEvent::new(UI_DATA_CHANGED_LABELS);
                ev.a = row as i32;
                ev.b = row as i32;
                ev.roles = roles_mask(&[ROLE_CATEGORY_UNREAD]);
                outbox.push(ev);
            }
        }
        self.set_total_unread(total_unread, outbox);
        Ok(())
    }

    pub fn refresh_all_unread(&mut self, db: &Database, outbox: &mut Outbox) -> Result<(), String> {
        let unread_rows = db.get_unread_count_by_feed(None)?;
        let total_unread = db.get_total_unread_count()?;
        let unread: HashMap<String, i32> = unread_rows
            .into_iter()
            .map(|row| (row.feed_id, row.unread_count))
            .collect();

        for (row, category) in self.categories.iter_mut().enumerate() {
            category.feeds.replace_unread_counts(&unread, row as i32, outbox);
            category.unread = category.feeds.unread_total();
            let mut ev = UiEvent::new(UI_DATA_CHANGED_LABELS);
            ev.a = row as i32;
            ev.b = row as i32;
            ev.roles = roles_mask(&[ROLE_CATEGORY_UNREAD]);
            outbox.push(ev);
        }
        self.set_total_unread(total_unread, outbox);
        Ok(())
    }

    pub fn new_category(
        &mut self,
        db: &Database,
        name: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        db.upsert_category(name)?;
        db.commit()?;
        self.reload_labels(db, outbox)
    }

    pub fn add_feed(
        &mut self,
        db: &Database,
        client: &Client,
        address: &str,
        label: &str,
        category_id: &str,
        outbox: &mut Outbox,
    ) -> (String, String) {
        let address = address.trim().to_string();
        if address.is_empty() {
            return ("Informe o endereço do site ou feed.".to_string(), String::new());
        }
        let Some(feed_url) = feed_discovery::discover_feed(&address, client) else {
            return ("Não foi possível encontrar um feed nesse endereço.".to_string(), String::new());
        };
        let icon_url = feed_discovery::discover_icon(&address, client);
        let display_label = {
            let trimmed = label.trim();
            if trimmed.is_empty() { address.as_str() } else { trimmed }
        };
        let result = (|| -> Result<String, String> {
            let feed_id = db.upsert_feed(
                &feed_url,
                Some(display_label),
                Some(&address),
                icon_url.as_deref(),
                None,
            )?;
            if !category_id.is_empty() {
                db.map_feed_to_category(&feed_id, category_id, 0)?;
            }
            db.commit()?;
            Ok(feed_id)
        })();
        match result {
            Ok(feed_id) => {
                if let Err(e) = self.reload_labels(db, outbox) {
                    return (format!("Não foi possível adicionar o feed: {}", e), String::new());
                }
                (String::new(), feed_id)
            }
            Err(exc) => (format!("Não foi possível adicionar o feed: {}", exc), String::new()),
        }
    }

    pub fn add_youtube_video(
        &mut self,
        db: &Database,
        client: &Client,
        media_root: &Path,
        address: &str,
        outbox: &mut Outbox,
    ) -> (String, String) {
        let address = address.trim();
        if address.is_empty() {
            return ("Informe o link do vídeo do YouTube.".to_string(), String::new());
        }
        match youtube_oembed::add_youtube_video(db, address, media_root, client) {
            Ok(article_id) => {
                if let Err(e) = self.reload_labels(db, outbox) {
                    return (e, String::new());
                }
                let _ = self.refresh_all_unread(db, outbox);
                (String::new(), article_id)
            }
            Err(exc) => (exc, String::new()),
        }
    }

    pub fn refresh_feeds(
        &mut self,
        db: &Database,
        client: &Client,
        media_root: &Path,
        feed_id_filter: Option<&str>,
        outbox: &mut Outbox,
    ) -> String {
        let result = (|| -> Result<(), String> {
            db.init_db()?;
            let mut feeds = db.list_feeds()?;
            if let Some(fid) = feed_id_filter {
                feeds.retain(|feed| feed.feed_id == fid);
            }
            for feed in &feeds {
                feeder::process_feed(db, feed, media_root, client, None, false)?;
            }
            Ok(())
        })();
        if let Err(exc) = result {
            return exc;
        }
        if let Some(fid) = feed_id_filter {
            let _ = self.refresh_feed_unread(db, fid, outbox);
        } else {
            let _ = self.refresh_all_unread(db, outbox);
        }
        String::new()
    }

    pub fn rm_category(&mut self, db: &Database, name: &str, outbox: &mut Outbox) -> Result<(), String> {
        db.delete_category_by_label(name)?;
        db.commit()?;
        self.reload_labels(db, outbox)
    }

    pub fn rename_category(
        &mut self,
        db: &Database,
        category_id: &str,
        name: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        db.rename_category(category_id, name)?;
        db.commit()?;
        self.reload_labels(db, outbox)
    }

    pub fn delete_category(
        &mut self,
        db: &Database,
        category_id: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        db.delete_category(category_id)?;
        db.commit()?;
        self.reload_labels(db, outbox)
    }

    pub fn rename_feed(
        &mut self,
        db: &Database,
        feed_id: &str,
        name: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        db.rename_feed(feed_id, name)?;
        db.commit()?;
        self.reload_labels(db, outbox)
    }

    pub fn delete_feed(
        &mut self,
        db: &Database,
        feed_id: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        db.delete_feed(feed_id)?;
        db.commit()?;
        self.reload_labels(db, outbox)?;
        let _ = self.refresh_all_unread(db, outbox);
        Ok(())
    }

    pub fn move_feed_to_category(
        &mut self,
        db: &Database,
        feed_id: &str,
        category_id: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        db.remove_feed_category_mappings(feed_id)?;
        if !category_id.is_empty() {
            db.map_feed_to_category(feed_id, category_id, 0)?;
        }
        db.commit()?;
        self.reload_labels(db, outbox)
    }

    pub fn set_opened(&self, db: &Database, opened: bool, category_id: &str) -> Result<(), String> {
        db.set_category_opened(category_id, opened)?;
        db.commit()
    }

    pub fn row_count(&self) -> i32 {
        self.categories.len() as i32
    }

    pub fn data(&self, row: i32, role: i32) -> RustValue {
        let Some(category) = self.categories.get(row as usize) else {
            return RustValue::null();
        };
        match role - crate::bridge::QT_USER_ROLE {
            1 => RustValue::string(category.label.clone()),
            2 => RustValue::string(category.category_id.clone()),
            // role 3 ("feeds") é resolvido no C++ com o QAbstractListModel* da categoria
            4 => RustValue::int(if category.has_opened { category.opened } else { 1 }),
            5 => RustValue::int(category.unread),
            _ => RustValue::null(),
        }
    }

    /// Recalcula contadores e recarrega os artigos mantendo o filtro atual da UI.
    pub fn refresh_after_disk_change(
        &mut self,
        db: &Database,
        articles: &mut crate::article_model::ArticleModel,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        let model_default = articles.model_default.clone();
        self.refresh_all_unread(db, outbox)?;
        articles.update_articles(
            db,
            &model_default.0,
            &model_default.1,
            model_default.2,
            outbox,
        )?;
        Ok(())
    }
}

/// Verifica se um feed deve ser ignorado na atualização automática.
pub fn is_synthetic_feed(feed_id: &str) -> bool {
    feed_id == YOUTUBE_FEED_ID
}
