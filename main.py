import sys
from pathlib import Path

from PySide6.QtCore import (
    QAbstractListModel,
    QByteArray,
    QModelIndex,
    Qt,
    Slot
)
from PySide6.QtWidgets import QApplication
from PySide6.QtQml import QQmlApplicationEngine
from datetime import datetime
import unicodedata
import re
from platformdirs import user_data_dir

from codes.svg_provider import SvgProvider
from codes.feed_discovery import discover_feed, discover_icon
from codes.db import Database
from codes.feeder import process_feed

DATA_DIR = Path(user_data_dir("SuperFeed"))
DATA_DIR.mkdir(parents=True, exist_ok=True)
DB_PATH = DATA_DIR / "rss.db"
MEDIA_DIR = DATA_DIR / "media"

def format_date(iso_date: str, relative: bool = True) -> str:
    date = datetime.fromisoformat(iso_date.replace("Z", "+00:00"))
    now = datetime.now(date.tzinfo) if date.tzinfo else datetime.now()

    if not relative:
        return date.strftime("%d/%m/%Y às %H:%M")

    delta = date - now
    seconds = abs(delta.total_seconds())
    future = delta.total_seconds() > 0

    if seconds < 60:
        return "agora"

    if seconds < 3600:
        value = int(seconds // 60)
        unit = "minuto" if value == 1 else "minutos"

    elif seconds < 86400:
        value = int(seconds // 3600)
        unit = "hora" if value == 1 else "horas"

    elif seconds < 604800:
        value = int(seconds // 86400)
        unit = "dia" if value == 1 else "dias"

    elif seconds < 2592000:
        value = int(seconds // 604800)
        unit = "semana" if value == 1 else "semanas"

    elif seconds < 31536000:
        value = int(seconds // 2592000)
        unit = "mês" if value == 1 else "meses"

    else:
        value = int(seconds // 31536000)
        unit = "ano" if value == 1 else "anos"

    prefix = "daqui a" if future else "há"

    return f"{prefix} {value} {unit}"

def slugify(value: str, max_len: int = 50) -> str:
    SAFE_RE = re.compile(r"[^a-zA-Z0-9._-]+")
    value = unicodedata.normalize("NFKD", value or "")
    value = value.encode("ascii", "ignore").decode("ascii")
    value = SAFE_RE.sub("-", value).strip("-")

    return (value[:max_len] or "feed").lower()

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


class FeedLabels(QAbstractListModel):

    def __init__(self):
        super().__init__()
        self.reload()

    def reload(self):
        with Database(str(DB_PATH)) as db:
            rows = db.get_categories_with_feeds()
            unread_rows = db.get_unread_count_by_feed()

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
            self.categories.append(category)

        with Database(str(DB_PATH)) as db:
            unassigned = db.conn.execute("""
                SELECT f.feed_id, f.label AS feed_label, f.icon_url
                FROM feeds f LEFT JOIN feed_mapping fm ON fm.feed_id = f.feed_id
                WHERE fm.feed_id IS NULL ORDER BY f.label
            """).fetchall()
        if unassigned:
            self.categories.append({
                "label": "Sem categoria", "category_id": "",
                "feeds": FeedModel([{"label": r["feed_label"], "icon_url": r["icon_url"], "feed_id": r["feed_id"]} for r in unassigned], unread_rows)
            })

    @Slot(str,str,result=int)
    def refreshUnread(self,where = 1, like = 1):
        with Database(str(DB_PATH)) as db:
            unread_rows = db.get_unread_count_by_feed()

        unread = {
            row["feed_id"]: row["unread_count"]
            for row in unread_rows
        }

        allUnread=0
        for f in unread:
            allUnread += unread[f]

        for category in self.categories:
            model = category["feeds"]
            model.unread = unread

            if model.rowCount() > 0:
                model.dataChanged.emit(
                    model.index(0, 0),
                    model.index(model.rowCount() - 1, 0),
                    [Qt.UserRole + 3]
                )
        return allUnread

    @Slot(str)
    def newCategory(self, name):
        name = name.strip()
        if not name:
            return
        with Database(str(DB_PATH)) as db:
            db.upsert_category(name)
            db.commit()
        self.beginResetModel()
        self.reload()
        self.endResetModel()

    @Slot(str, str, str, result=str)
    def addFeed(self, address, label, category_id):
        address = address.strip()
        if not address:
            return "Informe o endereço do site ou feed."
        feed_url = discover_feed(address)
        if not feed_url:
            return "Não foi possível encontrar um feed nesse endereço."
        icon_url = discover_icon(address)
        try:
            with Database(str(DB_PATH)) as db:
                feed_id = db.upsert_feed(feed_url=feed_url, label=label.strip() or address, website=address, icon_url=icon_url)
                if category_id:
                    db.map_feed_to_category(feed_id, category_id)
                db.commit()
        except Exception as exc:
            return f"Não foi possível adicionar o feed: {exc}"
        self.beginResetModel()
        self.reload()
        self.endResetModel()
        return ""

    @Slot(result=str)
    def refreshAll(self):
        try:
            with Database(str(DB_PATH)) as db:
                db.init_db()
                import requests
                session = requests.Session()
                for feed in db.list_feeds():
                    process_feed(db, feed, MEDIA_DIR, session, None, False)
            self.refreshUnread()
            articles_model.updateArticles("1", "1", [False, False, False])
        except Exception as exc:
            return str(exc)
        return ""

    @Slot(str)
    def rmCategory(self, name):
        with Database(str(DB_PATH)) as db:
            db.rm_category(name)
            db.commit()
        self.beginResetModel()
        self.reload()
        self.endResetModel()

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
            db.conn.execute("DELETE FROM categories WHERE category_id = ?", (category_id,))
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
        self.refreshUnread()
        articles_model.updateArticles("1", "1", [False, False, False])

    @Slot(str, str)
    def moveFeedToCategory(self, feed_id, category_id):
        with Database(str(DB_PATH)) as db:
            db.conn.execute("DELETE FROM feed_mapping WHERE feed_id = ?", (feed_id,))
            if category_id:
                db.map_feed_to_category(feed_id, category_id)
            db.commit()
        self._reload_labels()

    @Slot(bool,str)
    def setOpened(self,valueBool,categoryId):
        if valueBool:
            value=1
        else:
            value=0
        with Database(str(DB_PATH)) as db:
            db.update_value("categories","opened",value,"category_id",categoryId)
            db.commit()

    def rowCount(self, parent=QModelIndex()):
        return len(self.categories)

    def roleNames(self):
        return {
            Qt.UserRole + 1: QByteArray(b"categoryLabel"),
            Qt.UserRole + 2: QByteArray(b"categoryId"),
            Qt.UserRole + 3: QByteArray(b"feeds"),
            Qt.UserRole + 4: QByteArray(b"categoryOpened"),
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
            return category["categoryOpened"]

        return None
    
class Articles(QAbstractListModel):

    def __init__(self):
        super().__init__()

        with Database(str(DB_PATH)) as db:
            db.init_db()
            table = db.get_table(
                table="articles",
                columns="feeds.label, feeds.icon_url, articles.*",
                plus="INNER JOIN feeds ON articles.feed_id = feeds.feed_id ORDER BY published_at DESC"
            )

        self.table = table

    def update_field(self, article_id, field, value, role):
        with Database(str(DB_PATH)) as db:
            db.update_value("articles", field, value, "article_id", article_id)
            db.commit()

        for row, article in enumerate(self.table):
            if article["article_id"] == article_id:
                article[field] = int(value)

                idx = self.index(row, 0)
                self.dataChanged.emit(idx, idx, [role])
                break

    @Slot(int,str,str)
    def setFeedRead(self, value, columnforfeed, feedid):
        with Database(str(DB_PATH)) as db:
            db.update_value("articles", "read", value, columnforfeed, feedid)
            db.commit()

    @Slot(str, bool)
    def setRead(self, article_id, value):
        self.update_field(
            article_id,
            "read",
            value,
            Qt.UserRole + 1
        )

    @Slot(str, bool)
    def setStarred(self, article_id, value):
        self.update_field(
            article_id,
            "starred",
            value,
            Qt.UserRole + 9
        )

    @Slot(str)
    def copyLink(self, url):
        QApplication.clipboard().setText(url)

    @Slot(str, str, list)
    def updateArticles(self, where, like, filtrosRaw):

        filtros=""
        if filtrosRaw[0] == True:
            filtros+="AND articles.read LIKE 0 "
        if filtrosRaw[1] == True:
            filtros+="AND articles.read LIKE 1 "
        if filtrosRaw[2] == True:
            filtros+="AND articles.starred LIKE 1 "

        with Database(str(DB_PATH)) as db:
            db.init_db()
            table = db.get_table(
                table="articles",
                columns="feeds.label, feeds.icon_url, articles.*",
                plus=f"INNER JOIN feeds ON articles.feed_id = feeds.feed_id WHERE {where} LIKE '{like}' {filtros} ORDER BY published_at DESC "
            )

        self.beginResetModel()
        self.table = table
        self.endResetModel()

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
        
        return None
    
app = QApplication(sys.argv)

app.setApplicationName("SuperFeed")

engine = QQmlApplicationEngine()

Labels = FeedLabels()

engine.rootContext().setContextProperty(
    "FeedLabels",
    Labels
)

articles_model = Articles()

engine.rootContext().setContextProperty(
    "Articles",
    articles_model
)

engine.addImageProvider(
    "svg",
    SvgProvider()
)

engine.load(
    Path(__file__).with_name("Main.qml")
)

if not engine.rootObjects():
    sys.exit(-1)

sys.exit(app.exec())
