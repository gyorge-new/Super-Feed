#include "bridge.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QEvent>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QThread>
#include <QtCore/QUrlQuery>
#include <QtCore/QVector>
#include <QtGui/QClipboard>
#include <QtGui/QColor>
#include <QtGui/QPainter>
#include <QtQml/QQmlApplicationEngine>
#include <QtWidgets/QApplication>
#include <QtQml/QQmlContext>
#include <QtSvg/QSvgRenderer>

#include <algorithm>
#include <vector>

static RustArticlesModel* g_articles = nullptr;
static RustFeedLabelsModel* g_labels = nullptr;
static UiRelay* g_relay = nullptr;
static std::vector<RustFeedModel*> g_feed_models;

// ---------------------------------------------------------------------------
// Conversões Rust <-> Qt
// ---------------------------------------------------------------------------

static QString take_qstring(char* ptr) {
    if (!ptr) return QString();
    QString result = QString::fromUtf8(ptr);
    rs_free_string(ptr);
    return result;
}

static QVariant to_qvariant(const RustValue& value) {
    switch (value.type) {
        case 1:
            return QVariant(take_qstring(value.str_val));
        case 2:
            return QVariant(value.int_val);
        case 3:
            return QVariant(value.int_val != 0);
        default:
            return QVariant();
    }
}

static QVector<int> roles_from_mask(int32_t mask) {
    QVector<int> roles;
    for (int i = 1; i <= 16; ++i) {
        if (mask & (1 << i)) {
            roles << (Qt::UserRole + i);
        }
    }
    return roles;
}

// ---------------------------------------------------------------------------
// RustListModel
// ---------------------------------------------------------------------------

RustListModel::RustListModel(int32_t kind, int32_t category, QObject* parent)
    : QAbstractListModel(parent), m_kind(kind), m_category(category) {}

int RustListModel::rowCount(const QModelIndex& parent) const {
    if (parent.isValid()) return 0;
    return static_cast<int>(rs_model_row_count(m_kind, m_category));
}

QVariant RustListModel::data(const QModelIndex& index, int role) const {
    if (!index.isValid()) return QVariant();
    const int row = index.row();

    // O modelo de categorias devolve os QAbstractListModel* das listas de feeds.
    if (m_kind == KIND_FEED_LABELS && role == Qt::UserRole + 3) {
        if (row < 0 || row >= static_cast<int>(g_feed_models.size())) return QVariant();
        return QVariant::fromValue<QAbstractListModel*>(g_feed_models[row]);
    }

    RustValue value = rs_model_data(m_kind, m_category, row, role);
    return to_qvariant(value);
}

QHash<int, QByteArray> RustListModel::roleNames() const {
    QHash<int, QByteArray> names;
    if (m_kind == KIND_ARTICLES) {
        names[Qt::UserRole + 1] = "read";
        names[Qt::UserRole + 2] = "summary";
        names[Qt::UserRole + 3] = "published_at";
        names[Qt::UserRole + 4] = "author";
        names[Qt::UserRole + 5] = "title";
        names[Qt::UserRole + 6] = "article_id";
        names[Qt::UserRole + 7] = "thumb_path";
        names[Qt::UserRole + 8] = "icon_url";
        names[Qt::UserRole + 9] = "starred";
        names[Qt::UserRole + 10] = "url";
        names[Qt::UserRole + 11] = "feed_id";
    } else if (m_kind == KIND_FEED_LABELS) {
        names[Qt::UserRole + 1] = "categoryLabel";
        names[Qt::UserRole + 2] = "categoryId";
        names[Qt::UserRole + 3] = "feeds";
        names[Qt::UserRole + 4] = "categoryOpened";
        names[Qt::UserRole + 5] = "categoryUnread";
    } else {
        names[Qt::UserRole + 1] = "feedlabel";
        names[Qt::UserRole + 2] = "feedId";
        names[Qt::UserRole + 3] = "unread";
        names[Qt::UserRole + 4] = "icon_url";
    }
    return names;
}

void RustListModel::notifyReset() {
    beginResetModel();
    endResetModel();
}

void RustListModel::notifyDataChanged(int first, int last, int roles_mask) {
    if (first < 0 || last < first || rowCount() == 0) return;
    last = std::min(last, rowCount() - 1);
    QVector<int> roles = roles_from_mask(roles_mask);
    dataChanged(index(first, 0), index(last, 0), roles);
}

RustFeedModel::RustFeedModel(int32_t category, QObject* parent)
    : RustListModel(KIND_FEED, category, parent) {}

// ---------------------------------------------------------------------------
// Q_INVOKABLEs -> Rust
// ---------------------------------------------------------------------------

RustArticlesModel::RustArticlesModel(QObject* parent)
    : RustListModel(KIND_ARTICLES, 0, parent) {}

void RustArticlesModel::markAllRead() { rs_mark_all_read(); }
void RustArticlesModel::markFeedRead(const QString& feed_id) {
    rs_mark_feed_read(feed_id.toUtf8().constData());
}
void RustArticlesModel::markCategoryRead(const QString& category_id) {
    rs_mark_category_read(category_id.toUtf8().constData());
}
void RustArticlesModel::setRead(const QString& article_id, bool value) {
    rs_set_read(article_id.toUtf8().constData(), value);
}
void RustArticlesModel::setStarred(const QString& article_id, bool value) {
    rs_set_starred(article_id.toUtf8().constData(), value);
}
void RustArticlesModel::copyLink(const QString& url) {
    rs_copy_link(url.toUtf8().constData());
}
void RustArticlesModel::updateArticles(const QString& where, const QString& like, const QVariantList& filtrosRaw) {
    bool filters[3] = {false, false, false};
    for (int i = 0; i < 3 && i < filtrosRaw.size(); ++i) {
        filters[i] = filtrosRaw[i].toBool();
    }
    rs_update_articles(where.toUtf8().constData(), like.toUtf8().constData(), filters, 3);
}

RustFeedLabelsModel::RustFeedLabelsModel(QObject* parent)
    : RustListModel(KIND_FEED_LABELS, 0, parent) {}

int RustFeedLabelsModel::totalUnread() const {
    return static_cast<int>(rs_total_unread());
}

void RustFeedLabelsModel::newCategory(const QString& name) {
    rs_new_category(name.toUtf8().constData());
}
QVariantMap RustFeedLabelsModel::addFeed(const QString& address, const QString& label, const QString& category_id) {
    RustResult result = rs_add_feed(address.toUtf8().constData(), label.toUtf8().constData(), category_id.toUtf8().constData());
    QVariantMap map;
    map.insert("error", take_qstring(result.first));
    map.insert("feed_id", take_qstring(result.second));
    return map;
}
QVariantMap RustFeedLabelsModel::addYoutubeVideo(const QString& address) {
    RustResult result = rs_add_youtube_video(address.toUtf8().constData());
    QVariantMap map;
    map.insert("error", take_qstring(result.first));
    map.insert("article_id", take_qstring(result.second));
    return map;
}
QString RustFeedLabelsModel::refreshFeed(const QString& feed_id) {
    return take_qstring(rs_refresh_feed(feed_id.toUtf8().constData()));
}
QString RustFeedLabelsModel::refreshAll() {
    return take_qstring(rs_refresh_all());
}
void RustFeedLabelsModel::rmCategory(const QString& name) {
    rs_rm_category(name.toUtf8().constData());
}
void RustFeedLabelsModel::renameCategory(const QString& category_id, const QString& name) {
    rs_rename_category(category_id.toUtf8().constData(), name.toUtf8().constData());
}
void RustFeedLabelsModel::deleteCategory(const QString& category_id) {
    rs_delete_category(category_id.toUtf8().constData());
}
void RustFeedLabelsModel::renameFeed(const QString& feed_id, const QString& name) {
    rs_rename_feed(feed_id.toUtf8().constData(), name.toUtf8().constData());
}
void RustFeedLabelsModel::deleteFeed(const QString& feed_id) {
    rs_delete_feed(feed_id.toUtf8().constData());
}
void RustFeedLabelsModel::moveFeedToCategory(const QString& feed_id, const QString& category_id) {
    rs_move_feed_to_category(feed_id.toUtf8().constData(), category_id.toUtf8().constData());
}
void RustFeedLabelsModel::setOpened(bool valueBool, const QString& category_id) {
    rs_set_opened(valueBool, category_id.toUtf8().constData());
}

// ---------------------------------------------------------------------------
// Eventos de atualização da UI (seguros entre threads)
// ---------------------------------------------------------------------------

class UiEvent : public QEvent {
public:
    UiEvent(int32_t k, int32_t a_, int32_t b_, int32_t c_, int32_t mask)
        : QEvent(type()), kind(k), a(a_), b(b_), c(c_), roles_mask(mask) {}

    static QEvent::Type type() {
        static const QEvent::Type t = static_cast<QEvent::Type>(QEvent::registerEventType());
        return t;
    }

    int32_t kind;
    int32_t a;
    int32_t b;
    int32_t c;
    int32_t roles_mask;
};

static void sync_feed_models() {
    if (!g_labels) return;
    const int count = static_cast<int>(rs_model_row_count(KIND_FEED_LABELS, 0));
    // Nunca destrói modelos já expostos ao QML: reutiliza cada instância e apenas
    // atualiza a categoria associada. Os QObjects são filhos de g_labels e são
    // liberados quando a aplicação Qt encerra.
    while (static_cast<int>(g_feed_models.size()) < count) {
        int idx = static_cast<int>(g_feed_models.size());
        g_feed_models.push_back(new RustFeedModel(idx, g_labels));
    }
    for (int idx = 0; idx < static_cast<int>(g_feed_models.size()); ++idx) {
        g_feed_models[idx]->setCategory(idx);
    }
}

void RustFeedLabelsModel::resetLabelsAndModels() {
    beginResetModel();
    sync_feed_models();
    endResetModel();
}

static void apply_ui_event(int32_t kind, int32_t a, int32_t b, int32_t c, int32_t roles_mask) {
    switch (kind) {
        case UI_RESET_ARTICLES:
            if (g_articles) g_articles->notifyReset();
            break;
        case UI_RESET_LABELS:
            if (g_labels) g_labels->resetLabelsAndModels();
            break;
        case UI_RESET_FEED_MODEL:
            if (a >= 0 && a < static_cast<int>(g_feed_models.size())) {
                g_feed_models[a]->notifyReset();
            }
            break;
        case UI_DATA_CHANGED_ARTICLES:
            if (g_articles) g_articles->notifyDataChanged(a, b, roles_mask);
            break;
        case UI_DATA_CHANGED_LABELS:
            if (g_labels) g_labels->notifyDataChanged(a, b, roles_mask);
            break;
        case UI_DATA_CHANGED_FEEDS:
            if (a >= 0 && a < static_cast<int>(g_feed_models.size())) {
                g_feed_models[a]->notifyDataChanged(b, c, roles_mask);
            }
            break;
        case UI_TOTAL_UNREAD_CHANGED:
            if (g_labels) Q_EMIT g_labels->totalUnreadChanged();
            break;
        case UI_REFRESH_FROM_DISK:
            rs_on_ui_refresh();
            break;
        default:
            break;
    }
}

UiRelay::UiRelay(QObject* parent) : QObject(parent) {}

bool UiRelay::event(QEvent* e) {
    if (e->type() == UiEvent::type()) {
        UiEvent* ev = static_cast<UiEvent*>(e);
        apply_ui_event(ev->kind, ev->a, ev->b, ev->c, ev->roles_mask);
        return true;
    }
    return QObject::event(e);
}

extern "C" void qt_post_ui_event(int32_t kind, int32_t a, int32_t b, int32_t c, int32_t roles_mask) {
    if (QCoreApplication::instance() &&
        QThread::currentThread() == QCoreApplication::instance()->thread()) {
        apply_ui_event(kind, a, b, c, roles_mask);
    } else if (g_relay) {
        QCoreApplication::postEvent(g_relay, new UiEvent(kind, a, b, c, roles_mask));
    }
}

extern "C" void qt_set_clipboard(const char* text) {
    if (QGuiApplication::clipboard()) {
        QGuiApplication::clipboard()->setText(QString::fromUtf8(text ? text : ""));
    }
}

// ---------------------------------------------------------------------------
// Image provider de SVGs (substitui codes/svg_provider.py)
// ---------------------------------------------------------------------------

RustSvgImageProvider::RustSvgImageProvider(const QString& svg_dir)
    : QQuickImageProvider(QQuickImageProvider::Image), m_svg_dir(svg_dir) {}

QImage RustSvgImageProvider::requestImage(const QString& id, QSize* size, const QSize& requestedSize) {
    const int q = id.indexOf('?');
    const QString path = q < 0 ? id : id.left(q);
    const QString queryStr = q < 0 ? QString() : id.mid(q + 1);
    const QUrlQuery query(queryStr);

    QString primary = query.queryItemValue("primary", QUrl::FullyDecoded);
    QString secondary = query.queryItemValue("secondary", QUrl::FullyDecoded);
    if (primary.isEmpty()) primary = "#ffffff";
    if (secondary.isEmpty()) secondary = "#000000";

    for (const QString& color : {primary, secondary}) {
        if (color != "none" && !QColor(color).isValid()) return QImage();
    }

    const QDir root(m_svg_dir);
    const QString svgPath = QFileInfo(root, path).canonicalFilePath();
    if (root.canonicalPath().isEmpty() || svgPath.isEmpty()) return QImage();
    const QString relative = root.relativeFilePath(svgPath);
    if (relative.startsWith("..") || QDir::isAbsolutePath(relative)) return QImage();

    QFile file(svgPath);
    if (!file.open(QIODevice::ReadOnly)) return QImage();
    QString svg = QString::fromUtf8(file.readAll());
    svg.replace("#PRIMARY", primary);
    svg.replace("#SECONDARY", secondary);

    QSvgRenderer renderer(svg.toUtf8());
    if (!renderer.isValid()) return QImage();

    const QSize imageSize = requestedSize.isValid() ? requestedSize : renderer.defaultSize();
    QImage image(imageSize, QImage::Format_ARGB32_Premultiplied);
    image.fill(QColor("transparent"));
    QPainter painter(&image);
    renderer.render(&painter);
    painter.end();

    if (size) *size = image.size();
    return image;
}

// ---------------------------------------------------------------------------
// Inicialização da aplicação Qt
// ---------------------------------------------------------------------------

extern "C" int qt_run_app(int argc, char** argv, const char* qml_path) {
    // QApplication (QtWidgets) é necessário para que o platform theme do KDE/GTK
    // e o estilo do sistema (Breeze, qt6ct, etc.) forneçam a paleta ao QML,
    // exatamente como no Python (PySide6.QtWidgets.QApplication).
    QApplication app(argc, argv);
    app.setApplicationName("SuperFeed");

    RustArticlesModel articles;
    RustFeedLabelsModel labels;
    UiRelay relay;
    g_articles = &articles;
    g_labels = &labels;
    g_relay = &relay;

    rs_init_app();

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("FeedLabels", &labels);
    engine.rootContext()->setContextProperty("Articles", &articles);
    char* icons_dir = rs_icons_dir();
    engine.addImageProvider("svg", new RustSvgImageProvider(QString::fromUtf8(icons_dir ? icons_dir : "")));
    rs_free_string(icons_dir);
    engine.load(QUrl::fromLocalFile(QString::fromUtf8(qml_path)));

    if (engine.rootObjects().isEmpty()) {
        g_articles = nullptr;
        g_labels = nullptr;
        g_relay = nullptr;
        g_feed_models.clear();
        return -1;
    }

    rs_start_scheduler();
    const int result = app.exec();
    rs_stop_scheduler();

    // Os modelos de feeds são filhos de `labels` e serão destruídos com ela.
    g_feed_models.clear();
    g_articles = nullptr;
    g_labels = nullptr;
    g_relay = nullptr;
    return result;
}
