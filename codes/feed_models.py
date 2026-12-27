"""Qt list models for feed categories, feeds and unread counts."""
from PySide6.QtCore import QAbstractListModel, QByteArray, QModelIndex, Property, Qt, Signal, Slot
import requests

from codes.commun import DB_PATH, MEDIA_DIR
from codes.db import Database
from codes.feed_discovery import discover_feed, discover_icon
from codes.feeder import process_feed
from codes.youtube_oembed import add_youtube_video

class FeedModel(QAbstractListModel):

    def __init__(self, feeds, unread):
        super().__init__()

        self.feeds = feeds

        self.unread = {
            row["feed_id"]: row["unread_count"]
            for row in unread
        }

    def rowCount(self, parent=QModelIndex()):
        return len(self.feeds)

    def roleNames(self):
        return {
            Qt.UserRole + 1: QByteArray(b"feedlabel"),
            Qt.UserRole + 2: QByteArray(b"feedId"),
            Qt.UserRole + 3: QByteArray(b"unread"),
            Qt.UserRole + 4: QByteArray(b"icon_url"),
        }

    def data(self, index, role):
        if not index.isValid():
            return None

        feed = self.feeds[index.row()]
        feed_id = feed["feed_id"]

        if role == Qt.UserRole + 1:
            return feed["label"]

        if role == Qt.UserRole + 2:
            return feed_id

        if role == Qt.UserRole + 3:
            return self.unread.get(feed_id, 0)
        
        if role == Qt.UserRole + 4:
            return feed["icon_url"]

        return None

    def update_unread(self, feed_id, count):
        self.unread[feed_id] = count
        for row, feed in enumerate(self.feeds):
            if feed["feed_id"] == feed_id:
                index = self.index(row, 0)
                self.dataChanged.emit(index, index, [Qt.UserRole + 3])

    def replace_unread_counts(self, counts):
        self.unread = counts.copy()
        if self.feeds:
            self.dataChanged.emit(
                self.index(0, 0), self.index(len(self.feeds) - 1, 0),
                [Qt.UserRole + 3]
            )

    def contains_feed(self, feed_id):
        return any(feed["feed_id"] == feed_id for feed in self.feeds)

    def unread_total(self):
        return sum(self.unread.get(feed["feed_id"], 0) for feed in self.feeds)



class FeedLabels(QAbstractListModel):
    totalUnreadChanged = Signal()

    def __init__(self):
        super().__init__()
        self.articles_model = None
        self._total_unread = 0
        self.reload()

    @Property(int, notify=totalUnreadChanged)
    def totalUnread(self):
        return self._total_unread

    def _set_total_unread(self, count):
        count = int(count)
        if count != self._total_unread:
            self._total_unread = count
            self.totalUnreadChanged.emit()

    def set_articles_model(self, model):
        self.articles_model = model
        model.unreadRefreshRequested.connect(self._on_unread_refresh_requested)

    @Slot(str)
    def _on_unread_refresh_requested(self, feed_id):
        if feed_id:
            self._refresh_feed_unread(feed_id)
        else:
            self._refresh_all_unread()

    def _refresh_articles(self):
        if self.articles_model is not None:
            self.articles_model.updateArticles(*self.articles_model.modelDefault)

    def reload(self):
        with Database(str(DB_PATH)) as db:
            db.init_db()
            rows = db.get_categories_with_feeds()
            unread_rows = db.get_unread_count_by_feed()
            total_unread = db.get_total_unread_count()

        self._set_total_unread(total_unread)

        self.categories = []
        categories = {}

        for row in rows:
            category_id = row["category_id"]
            categoryOpened = row["opened"]

            if category_id not in categories:
                categories[category_id] = {
                    "label": row["category_label"],
                    "category_id": category_id,
                    "categoryOpened": categoryOpened,
                    "feeds": []
                }

            if row["feed_id"] is not None:
                categories[category_id]["feeds"].append({
                    "label": row["feed_label"],
                    "icon_url": row["icon_url"],
                    "feed_id": row["feed_id"]
                })

        for category in categories.values():
            category["feeds"] = FeedModel(category["feeds"],unread_rows)
            category["unread"] = category["feeds"].unread_total()
            self.categories.append(category)

        with Database(str(DB_PATH)) as db:
            unassigned = db.list_uncategorized_feeds()
        if unassigned:
            unassigned_model = FeedModel(
                [{"label": row["feed_label"], "icon_url": row["icon_url"], "feed_id": row["feed_id"]} for row in unassigned],
                unread_rows,
            )
            self.categories.append({
                "label": "Sem categoria", "category_id": "",
                "feeds": unassigned_model,
                "unread": unassigned_model.unread_total(),
            })

    def _refresh_feed_unread(self, feed_id):
        with Database(str(DB_PATH)) as db:
            rows = db.get_unread_count_by_feed(feed_id)
            total_unread = db.get_total_unread_count()

        count = rows[0]["unread_count"] if rows else 0

        for row, category in enumerate(self.categories):
            feeds_model = category["feeds"]
            feeds_model.update_unread(feed_id, count)
            if feeds_model.contains_feed(feed_id):
                category["unread"] = feeds_model.unread_total()
                category_index = self.index(row, 0)
                self.dataChanged.emit(category_index, category_index, [Qt.UserRole + 5])
        self._set_total_unread(total_unread)

    def _refresh_all_unread(self):
        with Database(str(DB_PATH)) as db:
            unread_rows = db.get_unread_count_by_feed()
            total_unread = db.get_total_unread_count()
        unread = {row["feed_id"]: row["unread_count"] for row in unread_rows}
        for row, category in enumerate(self.categories):
            feeds_model = category["feeds"]
            feeds_model.replace_unread_counts(unread)
            category["unread"] = feeds_model.unread_total()
            category_index = self.index(row, 0)
            self.dataChanged.emit(category_index, category_index, [Qt.UserRole + 5])
        self._set_total_unread(total_unread)

    @Slot(str)
    def newCategory(self, name):
        name = name.strip()
        if not name:
            return
        with Database(str(DB_PATH)) as db:
            db.upsert_category(name)
            db.commit()
        self._reload_labels()

    @Slot(str, str, str, result="QVariantMap")
    def addFeed(self, address, label, category_id):
        address = address.strip()
        if not address:
            return {"error": "Informe o endereço do site ou feed.", "feed_id": ""}
        feed_url = discover_feed(address)
        if not feed_url:
            return {"error": "Não foi possível encontrar um feed nesse endereço.", "feed_id": ""}
        icon_url = discover_icon(address)
        try:
            with Database(str(DB_PATH)) as db:
                feed_id = db.upsert_feed(feed_url=feed_url, label=label.strip() or address, website=address, icon_url=icon_url)
                if category_id:
                    db.map_feed_to_category(feed_id, category_id)
                db.commit()
        except Exception as exc:
            return {"error": f"Não foi possível adicionar o feed: {exc}", "feed_id": ""}
        self._reload_labels()
        return {"error": "", "feed_id": feed_id}

    @Slot(str, result="QVariantMap")
    def addYoutubeVideo(self, address):
        address = address.strip()
        if not address:
            return {"error": "Informe o link do vídeo do YouTube.", "article_id": ""}

        try:
            with Database(str(DB_PATH)) as db:
                article_id = add_youtube_video(db, address, MEDIA_DIR)
        except (ValueError, RuntimeError, OSError, requests.RequestException) as exc:
            return {"error": str(exc), "article_id": ""}

        self._reload_labels()
        self._refresh_all_unread()
        self._refresh_articles()
        return {"error": "", "article_id": article_id}

    def _refresh_feeds(self, feed_id=None):
        try:
            with Database(str(DB_PATH)) as db:
                db.init_db()
                session = requests.Session()
                feeds = db.list_feeds()
                if feed_id is not None:
                    feeds = [feed for feed in feeds if feed["feed_id"] == feed_id]
                for feed in feeds:
                    process_feed(db, feed, MEDIA_DIR, session, None, False)
            if feed_id is None:
                self._refresh_all_unread()
            else:
                self._refresh_feed_unread(feed_id)
            self._refresh_articles()
        except Exception as exc:
            return str(exc)
        return ""

    @Slot(str, result=str)
    def refreshFeed(self, feed_id):
        return self._refresh_feeds(feed_id)

    @Slot(result=str)
    def refreshAll(self):
        return self._refresh_feeds()

    @Slot(str)
    def rmCategory(self, name):
        with Database(str(DB_PATH)) as db:
            db.delete_category_by_label(name)
            db.commit()
        self._reload_labels()

    def _reload_labels(self):
        self.beginResetModel()
        self.reload()
        self.endResetModel()

    @Slot(str, str)
    def renameCategory(self, category_id, name):
        name = name.strip()
        if not name:
            return
        with Database(str(DB_PATH)) as db:
            db.rename_category(category_id, name)
            db.commit()
        self._reload_labels()

    @Slot(str)
    def deleteCategory(self, category_id):
        with Database(str(DB_PATH)) as db:
            db.delete_category(category_id)
            db.commit()
        self._reload_labels()

    @Slot(str, str)
    def renameFeed(self, feed_id, name):
        name = name.strip()
        if not name:
            return
        with Database(str(DB_PATH)) as db:
            db.rename_feed(feed_id, name)
            db.commit()
        self._reload_labels()

    @Slot(str)
    def deleteFeed(self, feed_id):
        with Database(str(DB_PATH)) as db:
            db.delete_feed(feed_id)
            db.commit()
        self._reload_labels()
        self._refresh_all_unread()
        self._refresh_articles()

    @Slot(str, str)
    def moveFeedToCategory(self, feed_id, category_id):
        with Database(str(DB_PATH)) as db:
            db.remove_feed_category_mappings(feed_id)
            if category_id:
                db.map_feed_to_category(feed_id, category_id)
            db.commit()
        self._reload_labels()

    @Slot(bool,str)
    def setOpened(self,valueBool,categoryId):
        with Database(str(DB_PATH)) as db:
            db.set_category_opened(categoryId, valueBool)
            db.commit()

    def rowCount(self, parent=QModelIndex()):
        return len(self.categories)

    def roleNames(self):
        return {
            Qt.UserRole + 1: QByteArray(b"categoryLabel"),
            Qt.UserRole + 2: QByteArray(b"categoryId"),
            Qt.UserRole + 3: QByteArray(b"feeds"),
            Qt.UserRole + 4: QByteArray(b"categoryOpened"),
            Qt.UserRole + 5: QByteArray(b"categoryUnread"),
        }

    def data(self, index, role):
        if not index.isValid():
            return None

        category = self.categories[index.row()]

        if role == Qt.UserRole + 1:
            return category["label"]

        if role == Qt.UserRole + 2:
            return category["category_id"]

        if role == Qt.UserRole + 3:
            return category["feeds"]
        
        if role == Qt.UserRole + 4:
            return category.get("categoryOpened", 1)

        if role == Qt.UserRole + 5:
            return category["unread"]

        return None
    
