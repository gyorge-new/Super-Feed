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
    
    def rm_category(self, label: str):
        self.conn.execute(
            """
                DELETE FROM categories
                WHERE label = ?;
            """,
            (label),
        )

    def rename_category(self, category_id: str, label: str) -> None:
        self.conn.execute("UPDATE categories SET label = ? WHERE category_id = ?", (label, category_id))

    def delete_feed(self, feed_id: str) -> None:
        self.conn.execute("DELETE FROM feeds WHERE feed_id = ?", (feed_id,))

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
    # Leitura de feeds
    # -----------------------------------------------------------------------

    def get_column(self, table: str, column: str) -> dict:
        rows = self.conn.execute(
            f"SELECT {column} FROM {table}"
        ).fetchall()

        return {
            column: [row[column] for row in rows]
        }
    
    def get_table(self, table: str, columns: str = "*", plus: str = "") -> list:
        cursor = self.conn.cursor()
        cursor.row_factory = lambda cur, row: {col[0]: row[idx] for idx, col in enumerate(cur.description)}
        return cursor.execute(f"SELECT {columns} FROM {table} {plus}").fetchall()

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

    def get_unread_count_by_feed(self) -> list[sqlite3.Row]:
        query = """
            SELECT
                feed_id,
                COUNT(*) AS unread_count
            FROM articles
            WHERE read = 0
            GROUP BY feed_id
        """

        return self.conn.execute(query).fetchall()
    
    # -----------------------------------------------------------------------
    # Interação com banco e interface
    # -----------------------------------------------------------------------

    def update_value(self, table: str, column: str, value: int, where: str, where_value: str):
        self.conn.execute(
                f"UPDATE {table} SET {column} = ? WHERE {where} = ?",
                (value, where_value)
            )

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
