#pragma once

#include <QtCore/QAbstractListModel>
#include <QtCore/QByteArray>
#include <QtCore/QHash>
#include <QtCore/QModelIndex>
#include <QtCore/QObject>
#include <QtCore/QString>
#include <QtCore/QVariant>
#include <QtGui/QImage>
#include <QtQuick/QQuickImageProvider>

#include <cstdint>

extern "C" {
// Valor devolvido pelo Rust para um role de um QAbstractListModel.
// type: 0 = vazio/null, 1 = QString (UTF-8), 2 = int, 3 = bool
struct RustValue {
    int32_t type;
    int32_t int_val;
    char* str_val;
};

// Mapa { "error": ..., "feed_id"/"article_id": ... } devolvido pelo Rust.
struct RustResult {
    char* first;
    char* second;
};

extern int32_t rs_model_row_count(int32_t kind, int32_t category);
extern RustValue rs_model_data(int32_t kind, int32_t category, int32_t row, int32_t role);
extern void rs_free_string(char* ptr);
extern void rs_on_ui_refresh();

extern void rs_init_app();
extern void rs_start_scheduler();
extern void rs_stop_scheduler();
extern char* rs_icons_dir();

extern void rs_new_category(const char* name);
extern RustResult rs_add_feed(const char* address, const char* label, const char* category_id);
extern RustResult rs_add_youtube_video(const char* address);
extern char* rs_refresh_feed(const char* feed_id);
extern char* rs_refresh_all();
extern void rs_rm_category(const char* name);
extern void rs_rename_category(const char* category_id, const char* name);
extern void rs_delete_category(const char* category_id);
extern void rs_rename_feed(const char* feed_id, const char* name);
extern void rs_delete_feed(const char* feed_id);
extern void rs_move_feed_to_category(const char* feed_id, const char* category_id);
extern void rs_set_opened(bool opened, const char* category_id);
extern int32_t rs_total_unread();

extern void rs_mark_all_read();
extern void rs_mark_feed_read(const char* feed_id);
extern void rs_mark_category_read(const char* category_id);
extern void rs_set_read(const char* article_id, bool value);
extern void rs_set_starred(const char* article_id, bool value);
extern void rs_copy_link(const char* url);
extern void rs_update_articles(const char* where, const char* like, const bool* filters, int32_t filters_len);
}

// Direção C++ -> Rust
extern "C" {
void qt_post_ui_event(int32_t kind, int32_t a, int32_t b, int32_t c, int32_t roles_mask);
void qt_set_clipboard(const char* text);
int qt_run_app(int argc, char** argv, const char* qml_path);
}

enum ModelKind {
    KIND_ARTICLES = 0,
    KIND_FEED_LABELS = 1,
    KIND_FEED = 2
};

enum UiEventKind {
    UI_RESET_ARTICLES = 1,
    UI_RESET_LABELS = 2,
    UI_RESET_FEED_MODEL = 3,
    UI_DATA_CHANGED_ARTICLES = 4,
    UI_DATA_CHANGED_LABELS = 5,
    UI_DATA_CHANGED_FEEDS = 6,
    UI_TOTAL_UNREAD_CHANGED = 7,
    UI_REFRESH_FROM_DISK = 8
};

class RustListModel : public QAbstractListModel {
    Q_OBJECT
public:
    explicit RustListModel(int32_t kind, int32_t category, QObject* parent = nullptr);

    int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    QVariant data(const QModelIndex& index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    void notifyReset();
    void notifyDataChanged(int first, int last, int roles_mask);
    void setCategory(int32_t category) { m_category = category; }

private:
    int32_t m_kind;
    int32_t m_category;
};

class RustFeedModel : public RustListModel {
    Q_OBJECT
public:
    explicit RustFeedModel(int32_t category, QObject* parent = nullptr);
};

class RustArticlesModel : public RustListModel {
    Q_OBJECT
public:
    explicit RustArticlesModel(QObject* parent = nullptr);

    Q_INVOKABLE void markAllRead();
    Q_INVOKABLE void markFeedRead(const QString& feed_id);
    Q_INVOKABLE void markCategoryRead(const QString& category_id);
    Q_INVOKABLE void setRead(const QString& article_id, bool value);
    Q_INVOKABLE void setStarred(const QString& article_id, bool value);
    Q_INVOKABLE void copyLink(const QString& url);
    Q_INVOKABLE void updateArticles(const QString& where, const QString& like, const QVariantList& filtrosRaw);
};

class RustFeedLabelsModel : public RustListModel {
    Q_OBJECT
    Q_PROPERTY(int totalUnread READ totalUnread NOTIFY totalUnreadChanged)
public:
    explicit RustFeedLabelsModel(QObject* parent = nullptr);

    int totalUnread() const;
    void resetLabelsAndModels();

Q_SIGNALS:
    void totalUnreadChanged();

public:
    Q_INVOKABLE void newCategory(const QString& name);
    Q_INVOKABLE QVariantMap addFeed(const QString& address, const QString& label, const QString& category_id);
    Q_INVOKABLE QVariantMap addYoutubeVideo(const QString& address);
    Q_INVOKABLE QString refreshFeed(const QString& feed_id);
    Q_INVOKABLE QString refreshAll();
    Q_INVOKABLE void rmCategory(const QString& name);
    Q_INVOKABLE void renameCategory(const QString& category_id, const QString& name);
    Q_INVOKABLE void deleteCategory(const QString& category_id);
    Q_INVOKABLE void renameFeed(const QString& feed_id, const QString& name);
    Q_INVOKABLE void deleteFeed(const QString& feed_id);
    Q_INVOKABLE void moveFeedToCategory(const QString& feed_id, const QString& category_id);
    Q_INVOKABLE void setOpened(bool valueBool, const QString& category_id);
};

class UiRelay : public QObject {
    Q_OBJECT
public:
    explicit UiRelay(QObject* parent = nullptr);
protected:
    bool event(QEvent* e) override;
};

class RustSvgImageProvider : public QQuickImageProvider {
public:
    explicit RustSvgImageProvider(const QString& svg_dir);
    QImage requestImage(const QString& id, QSize* size, const QSize& requestedSize) override;
private:
    QString m_svg_dir;
};
