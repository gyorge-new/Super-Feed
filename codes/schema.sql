-- ============================================================================
-- Esquema do leitor de RSS (SQLite)
--
-- Modelo entidade-relacionamento:
--
--   categories 1───* feed_mapping *───1 feeds 1───* articles 1───1 article_contents
--                                                        │
--                                                        └───* media
--
-- - categories     : categorias que agrupam feeds (ex: "Youtube", "Noticias")
-- - feeds          : os feeds/URLs que serão lidos (RSS/Atom)
-- - feed_mapping   : relação N:N entre feeds e categories (com ordenação)
-- - articles       : artigos/itens extraídos de cada feed
-- - article_contents: conteúdo (HTML/texto) de cada artigo (1:1 com articles)
-- - media          : imagens/mídias encontradas em cada artigo, com o caminho
--                     relativo do arquivo baixado em disco (1:N com articles)
-- ============================================================================

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS categories (
    category_id TEXT PRIMARY KEY,          -- uuid4
    label       TEXT NOT NULL UNIQUE,
    opened      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS feeds (
    feed_id       TEXT PRIMARY KEY,        -- normalmente a própria feed_url
    label         TEXT,
    website       TEXT,
    feed_url      TEXT NOT NULL UNIQUE,
    icon_url      TEXT,
    error_count   INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    last_fetched_at TEXT                   -- ISO-8601, última leitura bem sucedida
);

CREATE TABLE IF NOT EXISTS feed_mapping (
    feed_id     TEXT NOT NULL,
    category_id TEXT NOT NULL,
    sort_index  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (feed_id, category_id),
    FOREIGN KEY (feed_id)     REFERENCES feeds(feed_id)         ON DELETE CASCADE,
    FOREIGN KEY (category_id) REFERENCES categories(category_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS articles (
    article_id   TEXT PRIMARY KEY,         -- uuid5 derivado da URL do artigo
    feed_id      TEXT NOT NULL,
    title        TEXT,
    url          TEXT NOT NULL UNIQUE,
    author       TEXT,
    published_at TEXT,                     -- ISO-8601
    fetched_at   TEXT NOT NULL,            -- ISO-8601, quando foi importado
    summary      TEXT,
    read         BOOLEAN DEFAULT 0,
    starred      BOOLEAN DEFAULT 0,
    FOREIGN KEY (feed_id) REFERENCES feeds(feed_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_articles_feed_id ON articles(feed_id);

CREATE TABLE IF NOT EXISTS article_contents (
    article_id   TEXT PRIMARY KEY,
    content_html TEXT,
    content_text TEXT,
    FOREIGN KEY (article_id) REFERENCES articles(article_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS media (
    media_id      TEXT PRIMARY KEY,        -- uuid5 derivado de (article_id, original_url)
    article_id    TEXT NOT NULL,
    media_type    TEXT NOT NULL,           -- 'thumbnail' | 'image' | 'enclosure'
    original_url  TEXT NOT NULL,
    relative_path TEXT,                    -- caminho relativo em disco (ex: media/<feed>/<artigo>/0.jpg)
    downloaded_at TEXT,                    -- ISO-8601, NULL se ainda não baixado / falhou
    UNIQUE (article_id, original_url),
    FOREIGN KEY (article_id) REFERENCES articles(article_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_media_article_id ON media(article_id);
