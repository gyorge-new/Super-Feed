"""Qt list model for articles and their read/starred actions."""
from pathlib import Path

from PySide6.QtCore import QAbstractListModel, QByteArray, QModelIndex, Qt, Signal, Slot
from PySide6.QtWidgets import QApplication

from codes.commun import DB_PATH, MEDIA_DIR
from codes.db import Database
from codes.commun import format_date, slugify

class Articles(QAbstractListModel):
    unreadRefreshRequested = Signal(str)

    def __init__(self):
        super().__init__()

        with Database(str(DB_PATH)) as db:
            db.init_db()
            table = db.list_articles()

        self.table = table

    def _update_cached_article(self, article_id, field, value, role):
        for row, article in enumerate(self.table):
            if article["article_id"] == article_id:
                article[field] = int(value)

                idx = self.index(row, 0)
                self.dataChanged.emit(idx, idx, [role])
                break

    def _feed_for_article(self, article_id):
        return next(
            (article["feed_id"] for article in self.table if article["article_id"] == article_id),
            None,
        )

    @Slot()
    def markAllRead(self):
        with Database(str(DB_PATH)) as db:
            db.mark_all_articles_read()
            db.commit()

        for article in self.table:
            article["read"] = 1
        if self.table:
            self.dataChanged.emit(self.index(0, 0), self.index(len(self.table) - 1, 0), [Qt.UserRole + 1])
        self.unreadRefreshRequested.emit("")

    @Slot(str)
    def markFeedRead(self, feed_id):
        with Database(str(DB_PATH)) as db:
            db.mark_feed_articles_read(feed_id)
            db.commit()

        affected_rows = []
        for row, article in enumerate(self.table):
            if article["feed_id"] == feed_id:
                article["read"] = 1
                affected_rows.append(row)
        if affected_rows:
            self.dataChanged.emit(
                self.index(affected_rows[0], 0),
                self.index(affected_rows[-1], 0),
                [Qt.UserRole + 1],
            )
        self.unreadRefreshRequested.emit(feed_id)

    @Slot(str)
    def markCategoryRead(self, category_id):
        with Database(str(DB_PATH)) as db:
            db.mark_category_articles_read(category_id)
            feed_ids = db.list_category_feed_ids(category_id)
            db.commit()

        for article in self.table:
            if article["feed_id"] in feed_ids:
                article["read"] = 1
        self._emit_read_state_changed(feed_ids)
        self.unreadRefreshRequested.emit("")

    def _emit_read_state_changed(self, feed_ids):
        affected = [
            row for row, article in enumerate(self.table)
            if article["feed_id"] in feed_ids
        ]
        if affected:
            self.dataChanged.emit(
                self.index(affected[0], 0),
                self.index(affected[-1], 0),
                [Qt.UserRole + 1],
            )

    @Slot(str, bool)
    def setRead(self, article_id, value):
        feed_id = self._feed_for_article(article_id)
        with Database(str(DB_PATH)) as db:
            db.set_article_read(article_id, value)
            db.commit()
        self._update_cached_article(article_id, "read", value, Qt.UserRole + 1)
        if feed_id is not None:
            self.unreadRefreshRequested.emit(feed_id)

    @Slot(str, bool)
    def setStarred(self, article_id, value):
        with Database(str(DB_PATH)) as db:
            db.set_article_starred(article_id, value)
            db.commit()
        self._update_cached_article(article_id, "starred", value, Qt.UserRole + 9)

    @Slot(str)
    def copyLink(self, url):
        QApplication.clipboard().setText(url)

    modelDefault = ["1", "1", [False, False, False]]
    @Slot(str, str, list)
    def updateArticles(self, where, like, filtrosRaw):
        filter_by_feed = where == "articles.feed_id"
        filter_by_category = where == "category_id"
        feed_id = like if filter_by_feed else None
        category_id = like if filter_by_category else None
        starred_only = where == "articles.starred" or filtrosRaw[2]
        if where not in ("1", "articles.feed_id", "articles.starred", "category_id"):
            raise ValueError(f"Filtro de artigos não suportado: {where}")
        with Database(str(DB_PATH)) as db:
            table = db.list_articles(
                feed_id=feed_id,
                category_id=category_id,
                starred_only=starred_only,
                unread_only=bool(filtrosRaw[0]),
                read_only=bool(filtrosRaw[1]),
            )

        self.beginResetModel()
        self.table = table
        self.endResetModel()
        self.modelDefault = [where, like, filtrosRaw]

    def rowCount(self, parent=QModelIndex()):
        return len(self.table)

    def roleNames(self):
        return {
            Qt.UserRole +  1: QByteArray(b"read"),
            Qt.UserRole +  2: QByteArray(b"summary"),
            Qt.UserRole +  3: QByteArray(b"published_at"),
            Qt.UserRole +  4: QByteArray(b"author"),
            Qt.UserRole +  5: QByteArray(b"title"), 
            Qt.UserRole +  6: QByteArray(b"article_id"),
            Qt.UserRole +  7: QByteArray(b"thumb_path"),
            Qt.UserRole +  8: QByteArray(b"icon_url"),
            Qt.UserRole +  9: QByteArray(b"starred"),
            Qt.UserRole + 10: QByteArray(b"url"),
            Qt.UserRole + 11: QByteArray(b"feed_id"),
        }

    def data(self, index, role):
        if not index.isValid():
            return None

        article = self.table[index.row()]

        if role == Qt.UserRole + 1:
            return article["read"]

        if role == Qt.UserRole + 2:
            return article["summary"]

        if role == Qt.UserRole + 3:
            return format_date(article["published_at"])
        
        if role == Qt.UserRole + 4:
            return article["author"]
 
        if role == Qt.UserRole + 5:
            return article["title"]
 
        if role == Qt.UserRole + 6:
            return article["article_id"]
        
        if role == Qt.UserRole + 7:
            thumb_file = MEDIA_DIR / slugify(article['label']) / article['article_id'] / "0.png"
            if Path(thumb_file).is_file():
                return str(thumb_file)
            return False
        
        if role == Qt.UserRole + 8:
            return article["icon_url"]
 
        if role == Qt.UserRole + 9:
            return article["starred"]
        
        if role == Qt.UserRole + 10:
            return article["url"]

        if role == Qt.UserRole + 11:
            return article["feed_id"]
        
        return None
    
