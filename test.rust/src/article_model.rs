//! Modelo Qt de artigos e ações de leitura/favorito (espelha `codes/article_model.py`).
use crate::bridge::{roles_mask, Outbox, RustValue, UiEvent, ROLE_ARTICLE_READ, ROLE_ARTICLE_STARRED, UI_RESET_ARTICLES};
use crate::commun::{format_date, slugify};
use crate::db::{ArticleRow, Database};
use std::path::Path;

pub struct ArticleModel {
    pub table: Vec<ArticleRow>,
    pub model_default: (String, String, [bool; 3]),
}

impl ArticleModel {
    pub fn new(db: &Database) -> Result<Self, String> {
        let table = db.list_articles(None, None, false, false, false)?;
        Ok(Self {
            table,
            model_default: ("1".to_string(), "1".to_string(), [false, false, false]),
        })
    }

    fn update_cached_article(
        &mut self,
        article_id: &str,
        field: &str,
        value: i32,
        role: i32,
        outbox: &mut Outbox,
    ) {
        for (row, article) in self.table.iter_mut().enumerate() {
            if article.article_id == article_id {
                match field {
                    "read" => article.read = value,
                    "starred" => article.starred = value,
                    _ => {}
                }
                let mut ev = UiEvent::new(crate::bridge::UI_DATA_CHANGED_ARTICLES);
                ev.a = row as i32;
                ev.b = row as i32;
                ev.roles = roles_mask(&[role]);
                outbox.push(ev);
                break;
            }
        }
    }

    pub fn feed_for_article(&self, article_id: &str) -> Option<String> {
        self.table
            .iter()
            .find(|a| a.article_id == article_id)
            .map(|a| a.feed_id.clone())
    }

    pub fn mark_all_read(&mut self, db: &Database, outbox: &mut Outbox) -> Result<(), String> {
        db.mark_all_articles_read()?;
        db.commit()?;
        for article in &mut self.table {
            article.read = 1;
        }
        if !self.table.is_empty() {
            let mut ev = UiEvent::new(crate::bridge::UI_DATA_CHANGED_ARTICLES);
            ev.a = 0;
            ev.b = (self.table.len() - 1) as i32;
            ev.roles = roles_mask(&[ROLE_ARTICLE_READ]);
            outbox.push(ev);
        }
        Ok(())
    }

    pub fn mark_feed_read(
        &mut self,
        db: &Database,
        feed_id: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        db.mark_feed_articles_read(feed_id)?;
        db.commit()?;
        let mut affected = Vec::new();
        for (row, article) in self.table.iter_mut().enumerate() {
            if article.feed_id == feed_id {
                article.read = 1;
                affected.push(row);
            }
        }
        if let (Some(&first), Some(&last)) = (affected.first(), affected.last()) {
            let mut ev = UiEvent::new(crate::bridge::UI_DATA_CHANGED_ARTICLES);
            ev.a = first as i32;
            ev.b = last as i32;
            ev.roles = roles_mask(&[ROLE_ARTICLE_READ]);
            outbox.push(ev);
        }
        Ok(())
    }

    pub fn mark_category_read(
        &mut self,
        db: &Database,
        category_id: &str,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        db.mark_category_articles_read(category_id)?;
        let feed_ids = db.list_category_feed_ids(category_id)?;
        db.commit()?;
        for article in &mut self.table {
            if feed_ids.contains(&article.feed_id) {
                article.read = 1;
            }
        }
        let affected: Vec<usize> = self
            .table
            .iter()
            .enumerate()
            .filter(|(_, a)| feed_ids.contains(&a.feed_id))
            .map(|(i, _)| i)
            .collect();
        if let (Some(&first), Some(&last)) = (affected.first(), affected.last()) {
            let mut ev = UiEvent::new(crate::bridge::UI_DATA_CHANGED_ARTICLES);
            ev.a = first as i32;
            ev.b = last as i32;
            ev.roles = roles_mask(&[ROLE_ARTICLE_READ]);
            outbox.push(ev);
        }
        Ok(())
    }

    pub fn set_read(
        &mut self,
        db: &Database,
        article_id: &str,
        value: bool,
        outbox: &mut Outbox,
    ) -> Result<Option<String>, String> {
        let feed_id = self.feed_for_article(article_id);
        db.set_article_read(article_id, value)?;
        db.commit()?;
        self.update_cached_article(
            article_id,
            "read",
            i32::from(value),
            ROLE_ARTICLE_READ,
            outbox,
        );
        Ok(feed_id)
    }

    pub fn set_starred(
        &mut self,
        db: &Database,
        article_id: &str,
        value: bool,
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        db.set_article_starred(article_id, value)?;
        db.commit()?;
        self.update_cached_article(
            article_id,
            "starred",
            i32::from(value),
            ROLE_ARTICLE_STARRED,
            outbox,
        );
        Ok(())
    }

    /// Recarrega a lista com o filtro/categoria atualmente ativo na UI.
    pub fn update_articles(
        &mut self,
        db: &Database,
        where_clause: &str,
        like: &str,
        filtros: [bool; 3],
        outbox: &mut Outbox,
    ) -> Result<(), String> {
        let filter_by_feed = where_clause == "articles.feed_id";
        let filter_by_category = where_clause == "category_id";
        let feed_id = if filter_by_feed { Some(like) } else { None };
        let category_id = if filter_by_category { Some(like) } else { None };
        let starred_only = where_clause == "articles.starred" || filtros[2];
        if !matches!(
            where_clause,
            "1" | "articles.feed_id" | "articles.starred" | "category_id"
        ) {
            return Err(format!("Filtro de artigos não suportado: {}", where_clause));
        }
        self.table = db.list_articles(
            feed_id,
            category_id,
            starred_only,
            filtros[0],
            filtros[1],
        )?;
        outbox.push(UiEvent::new(UI_RESET_ARTICLES));
        self.model_default = (where_clause.to_string(), like.to_string(), filtros);
        Ok(())
    }

    pub fn row_count(&self) -> i32 {
        self.table.len() as i32
    }

    pub fn data(&self, row: i32, role: i32, media_root: &Path) -> RustValue {
        let Some(article) = self.table.get(row as usize) else {
            return RustValue::null();
        };
        match role - crate::bridge::QT_USER_ROLE {
            1 => RustValue::int(article.read),
            2 => RustValue::string(article.summary.clone().unwrap_or_default()),
            3 => RustValue::string(format_date(article.published_at.as_deref(), true)),
            4 => RustValue::string(article.author.clone().unwrap_or_default()),
            5 => RustValue::string(article.title.clone().unwrap_or_default()),
            6 => RustValue::string(article.article_id.clone()),
            7 => {
                let thumb_file = media_root
                    .join(slugify(article.label.as_deref().unwrap_or(""), 50))
                    .join(&article.article_id)
                    .join("0.png");
                if thumb_file.is_file() {
                    RustValue::string(thumb_file.to_string_lossy().into_owned())
                } else {
                    RustValue::bool(false)
                }
            }
            8 => RustValue::string(article.icon_url.clone().unwrap_or_default()),
            9 => RustValue::int(article.starred),
            10 => RustValue::string(article.url.clone()),
            11 => RustValue::string(article.feed_id.clone()),
            _ => RustValue::null(),
        }
    }
}
