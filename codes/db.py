"""Camada de acesso ao SQLite: criação do schema e helpers de leitura/escrita."""
from __future__ import annotations

import sqlite3
import uuid
from pathlib import Path
from datetime import datetime, timezone


SCHEMA_PATH = Path(__file__).parent / "schema.sql"


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def uuid5_for(*parts: str) -> str:
    """Gera um UUID5 estável a partir de uma ou mais strings."""
    name = "|".join(parts)
    return str(uuid.uuid5(uuid.NAMESPACE_URL, name))


class Database:
    def __init__(self, db_path: str):
        self.conn = sqlite3.connect(db_path)
        self.conn.row_factory = sqlite3.Row
        self.conn.execute("PRAGMA foreign_keys = ON;")

    def close(self) -> None:
        self.conn.close()

    def init_db(self) -> None:
        """Cria as tabelas caso não existam."""
        with open(SCHEMA_PATH, "r", encoding="utf-8") as f:
            self.conn.executescript(f.read())

        self.conn.commit()

    # -----------------------------------------------------------------------
    # categories / feeds - Ler feed e escrever no banco
    # -----------------------------------------------------------------------

    def upsert_category(self, label: str) -> str:
        row = self.conn.execute(
            "SELECT category_id FROM categories WHERE label = ?",
            (label,),
        ).fetchone()

        if row:
            return row["category_id"]

        category_id = str(uuid.uuid4())

        self.conn.execute(
            "INSERT INTO categories (category_id, label) VALUES (?, ?)",
            (category_id, label),
        )

        return category_id
    
    def delete_category(self, category_id: str) -> None:
        self.conn.execute("DELETE FROM categories WHERE category_id = ?", (category_id,))

    def delete_category_by_label(self, label: str) -> None:
        self.conn.execute("DELETE FROM categories WHERE label = ?", (label,))

    def set_category_opened(self, category_id: str, opened: bool) -> None:
        self.conn.execute(
            "UPDATE categories SET opened = ? WHERE category_id = ?",
            (int(opened), category_id),
        )

    def rename_category(self, category_id: str, label: str) -> None:
        self.conn.execute("UPDATE categories SET label = ? WHERE category_id = ?", (label, category_id))

    def delete_feed(self, feed_id: str) -> None:
        self.conn.execute("DELETE FROM feeds WHERE feed_id = ?", (feed_id,))

    def remove_feed_category_mappings(self, feed_id: str) -> None:
        self.conn.execute("DELETE FROM feed_mapping WHERE feed_id = ?", (feed_id,))

    def rename_feed(self, feed_id: str, label: str) -> None:
        self.conn.execute("UPDATE feeds SET label = ? WHERE feed_id = ?", (label, feed_id))

    def upsert_feed(
        self,
        feed_url: str,
        label: str | None = None,
        website: str | None = None,
        icon_url: str | None = None,
        feed_id: str | None = None,
    ) -> str:
        feed_id = feed_id or feed_url

        self.conn.execute(
            """
            INSERT INTO feeds (
                feed_id,
                label,
                website,
                feed_url,
                icon_url
            )
            VALUES (?, ?, ?, ?, ?)

            ON CONFLICT(feed_id) DO UPDATE SET
                label = COALESCE(excluded.label, feeds.label),
                website = COALESCE(excluded.website, feeds.website),
                icon_url = COALESCE(excluded.icon_url, feeds.icon_url)
            """,
            (
                feed_id,
                label,
                website,
                feed_url,
                icon_url,
            ),
        )

        return feed_id

    def map_feed_to_category(
        self,
        feed_id: str,
        category_id: str,
        sort_index: int = 0,
    ) -> None:
        self.conn.execute(
            """
            INSERT INTO feed_mapping (
                feed_id,
                category_id,
                sort_index
            )
            VALUES (?, ?, ?)

            ON CONFLICT(feed_id, category_id)
            DO UPDATE SET
                sort_index = excluded.sort_index
            """,
            (
                feed_id,
                category_id,
                sort_index,
            ),
        )

    def list_feeds(self) -> list[sqlite3.Row]:
        return self.conn.execute(
            "SELECT * FROM feeds ORDER BY feed_url"
        ).fetchall()

    def list_uncategorized_feeds(self) -> list[sqlite3.Row]:
        return self.conn.execute(
            """
            SELECT f.feed_id, f.label AS feed_label, f.icon_url
            FROM feeds AS f
            LEFT JOIN feed_mapping AS fm ON fm.feed_id = f.feed_id
            WHERE fm.feed_id IS NULL
            ORDER BY f.label
            """
        ).fetchall()

    def mark_feed_success(self, feed_id: str) -> None:
        self.conn.execute(
            """
            UPDATE feeds
            SET
                error_count = 0,
                error_message = NULL,
                last_fetched_at = ?
            WHERE feed_id = ?
            """,
            (
                now_iso(),
                feed_id,
            ),
        )

    def mark_feed_error(
        self,
        feed_id: str,
        message: str,
    ) -> None:
        self.conn.execute(
            """
            UPDATE feeds
            SET
                error_count = error_count + 1,
                error_message = ?
            WHERE feed_id = ?
            """,
            (
                message,
                feed_id,
            ),
        )

    # -----------------------------------------------------------------------
    # articles / article_contents / media - Ler feed e escrever no banco
    # -----------------------------------------------------------------------

    def article_exists(self, article_id: str) -> bool:
        return (
            self.conn.execute(
                """
                SELECT 1
                FROM articles
                WHERE article_id = ?
                """,
                (article_id,),
            ).fetchone()
            is not None
        )

    def upsert_article(
        self,
        feed_id: str,
        url: str,
        title: str | None,
        author: str | None,
        published_at: str | None,
        summary: str | None,
    ) -> str:
        article_id = uuid5_for(url)

        self.conn.execute(
            """
            INSERT INTO articles (
                article_id,
                feed_id,
                title,
                url,
                author,
                published_at,
                fetched_at,
                summary
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)

            ON CONFLICT(article_id) DO UPDATE SET
                title = excluded.title,
                author = excluded.author,
                published_at = COALESCE(
                    excluded.published_at,
                    articles.published_at
                ),
                summary = excluded.summary
            """,
            (
                article_id,
                feed_id,
                title,
                url,
                author,
                published_at,
                now_iso(),
                summary,
            ),
        )

        return article_id

    def upsert_article_content(
        self,
        article_id: str,
        content_html: str | None,
        content_text: str | None,
    ) -> None:
        self.conn.execute(
            """
            INSERT INTO article_contents (
                article_id,
                content_html,
                content_text
            )
            VALUES (?, ?, ?)

            ON CONFLICT(article_id) DO UPDATE SET
                content_html = excluded.content_html,
                content_text = excluded.content_text
            """,
            (
                article_id,
                content_html,
                content_text,
            ),
        )

    def set_article_feed(self, article_id: str, feed_id: str) -> None:
        self.conn.execute(
            "UPDATE articles SET feed_id = ? WHERE article_id = ?",
            (feed_id, article_id),
        )

    def set_article_read(self, article_id: str, is_read: bool) -> None:
        self.conn.execute(
            "UPDATE articles SET read = ? WHERE article_id = ?",
            (int(is_read), article_id),
        )

    def set_article_starred(self, article_id: str, is_starred: bool) -> None:
        self.conn.execute(
            "UPDATE articles SET starred = ? WHERE article_id = ?",
            (int(is_starred), article_id),
        )

    def mark_all_articles_read(self) -> None:
        self.conn.execute("UPDATE articles SET read = 1")

    def mark_feed_articles_read(self, feed_id: str) -> None:
        self.conn.execute("UPDATE articles SET read = 1 WHERE feed_id = ?", (feed_id,))

    def mark_category_articles_read(self, category_id: str) -> None:
        self.conn.execute(
            """
            UPDATE articles SET read = 1
            WHERE feed_id IN (
                SELECT feed_id FROM feed_mapping WHERE category_id = ?
            )
            """,
            (category_id,),
        )

    def list_category_feed_ids(self, category_id: str) -> set[str]:
        rows = self.conn.execute(
            "SELECT feed_id FROM feed_mapping WHERE category_id = ?",
            (category_id,),
        ).fetchall()
        return {row["feed_id"] for row in rows}

    def media_already_tracked(
        self,
        article_id: str,
        original_url: str,
    ) -> bool:
        return (
            self.conn.execute(
                """
                SELECT 1
                FROM media
                WHERE article_id = ?
                AND original_url = ?
                """,
                (
                    article_id,
                    original_url,
                ),
            ).fetchone()
            is not None
        )

    def insert_media(
        self,
        article_id: str,
        media_type: str,
        original_url: str,
        relative_path: str | None,
    ) -> str:
        media_id = uuid5_for(
            article_id,
            original_url,
        )

        self.conn.execute(
            """
            INSERT INTO media (
                media_id,
                article_id,
                media_type,
                original_url,
                relative_path,
                downloaded_at
            )
            VALUES (?, ?, ?, ?, ?, ?)

            ON CONFLICT(article_id, original_url)
            DO UPDATE SET
                relative_path = excluded.relative_path,
                downloaded_at = excluded.downloaded_at
            """,
            (
                media_id,
                article_id,
                media_type,
                original_url,
                relative_path,
                now_iso() if relative_path else None,
            ),
        )

        return media_id

    def delete_articles_by_date(
        self,
        data_iso: str,
    ) -> None:
        self.conn.execute(
            """
            DELETE FROM articles
            WHERE published_at <= ?
            AND starred = 0
            """,
            (data_iso,),
        )

    def return_media_by_date(
        self,
        data_iso: str,
    ) -> list[sqlite3.Row]:
        cursor = self.conn.execute(
            """
            SELECT media.relative_path
            FROM articles
            JOIN media
                ON media.article_id = articles.article_id
            WHERE articles.published_at <= ?
            AND starred = 0
            """,
            (data_iso,),
        )

        return cursor.fetchall()

    # -----------------------------------------------------------------------
    # Consultas de artigos, categorias e contadores
    # -----------------------------------------------------------------------

    def list_articles(
        self,
        *,
        feed_id: str | None = None,
        category_id: str | None = None,
        starred_only: bool = False,
        unread_only: bool = False,
        read_only: bool = False,
    ) -> list[dict]:
        conditions = []
        parameters = []

        if feed_id is not None:
            conditions.append("articles.feed_id = ?")
            parameters.append(feed_id)
        if category_id is not None:
            if category_id == '':
                conditions.append("category_id IS NULL")
            else:
                conditions.append("category_id = ?")
                parameters.append(category_id)
        if starred_only:
            conditions.append("articles.starred = 1")
        if unread_only:
            conditions.append("articles.read = 0")
        if read_only:
            conditions.append("articles.read = 1")

        where = f"WHERE {' AND '.join(conditions)}" if conditions else ""
        cursor = self.conn.execute(
            f"""
            SELECT
                feeds.label,
                feeds.icon_url,
                articles.*,
                feed_mapping.category_id
            FROM articles
            INNER JOIN feeds
                ON articles.feed_id = feeds.feed_id
            LEFT JOIN feed_mapping
                ON feed_mapping.feed_id = articles.feed_id
            {where}
            ORDER BY published_at DESC
            """,
            parameters,
        )
        return [dict(row) for row in cursor.fetchall()]

    def get_categories_with_feeds(self) -> list[sqlite3.Row]:
        query = """
            SELECT
                c.category_id,
                c.opened,
                c.label AS category_label,
                f.feed_id,
                f.icon_url,
                f.label AS feed_label
            FROM categories c
            LEFT JOIN feed_mapping fm
                ON fm.category_id = c.category_id
            LEFT JOIN feeds f
                ON f.feed_id = fm.feed_id
            ORDER BY c.label, fm.sort_index
        """

        return self.conn.execute(query).fetchall()

    def get_unread_count_by_feed(self, feed_id: str | None = None) -> list[sqlite3.Row]:
        query = """
            SELECT feed_id, COUNT(*) AS unread_count
            FROM articles
            WHERE read = 0
        """
        if feed_id is not None:
            query += " AND feed_id = ?"
            return self.conn.execute(query + " GROUP BY feed_id", (feed_id,)).fetchall()
        return self.conn.execute(query + " GROUP BY feed_id").fetchall()

    def get_total_unread_count(self) -> int:
        row = self.conn.execute("SELECT COUNT(*) FROM articles WHERE read = 0").fetchone()
        return int(row[0])

    def count_categories(self) -> int:
        return int(self.conn.execute("SELECT COUNT(*) FROM categories").fetchone()[0])

    def count_feeds(self) -> int:
        return int(self.conn.execute("SELECT COUNT(*) FROM feeds").fetchone()[0])

    def count_feed_category_links(self) -> int:
        return int(self.conn.execute("SELECT COUNT(*) FROM feed_mapping").fetchone()[0])

    # -----------------------------------------------------------------------
    # transaction
    # -----------------------------------------------------------------------

    def commit(self) -> None:
        self.conn.commit()

    def rollback(self) -> None:
        self.conn.rollback()

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc_value, traceback):
        if exc_type is not None:
            self.conn.rollback()
        self.close()
