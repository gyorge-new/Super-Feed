//! Ponto de entrada do SuperFeed em Rust + Qt/QML.
//! Mantém a interface QML idêntica à versão Python; toda a lógica de banco,
//! HTTP, parse de feeds e imagens foi portada para Rust.
use superfeed::article_model::ArticleModel;
use superfeed::bridge::{
    into_c_string, read_c_string, result, Outbox, RustResult, RustValue, UiEvent, KIND_ARTICLES,
    KIND_FEED, KIND_FEED_LABELS, UI_RESET_ARTICLES, UI_RESET_LABELS, UI_TOTAL_UNREAD_CHANGED,
};
use superfeed::commun::{data_dir, db_path, icons_dir, media_dir};
use superfeed::db::Database;
use superfeed::feed_models::FeedLabels;
use superfeed::{bridge, feeder, http};
use std::ffi::CString;
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

pub struct AppState {
    pub db: Database,
    pub articles: ArticleModel,
    pub labels: FeedLabels,
    pub http: http::Client,
    pub db_file: PathBuf,
    pub media_root: PathBuf,
}

static STATE: OnceLock<Mutex<AppState>> = OnceLock::new();
static SCHEDULER_RUNNING: AtomicBool = AtomicBool::new(false);

fn state() -> &'static Mutex<AppState> {
    STATE.get_or_init(|| {
        let db_file = db_path();
        let media_root = media_dir();
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::create_dir_all(&media_root);
        println!("SuperFeed: usando banco em {}", db_file.display());
        let database = Database::open(&db_file).expect("Não foi possível abrir o banco SQLite");
        database.init_db().expect("Não foi possível inicializar o schema");
        let articles = ArticleModel::new(&database).expect("Não foi possível carregar os artigos");
        let labels = FeedLabels::new(&database).expect("Não foi possível carregar os feeds");
        let http = http::Client::new(20).expect("Não foi possível criar o cliente HTTP");
        Mutex::new(AppState {
            db: database,
            articles,
            labels,
            http,
            db_file,
            media_root,
        })
    })
}

/// Executa `f` com o estado travado e publica os eventos Qt **após** liberar o mutex,
/// evitando reentrância (QML chama `data()`/`rowCount()` de volta durante dataChanged).
fn with_state<R>(f: impl FnOnce(&mut AppState, &mut Outbox) -> R) -> R {
    let mut outbox = Outbox::new();
    let result = {
        let mut guard = state().lock().expect("mutex do estado poisoned");
        f(&mut guard, &mut outbox)
    };
    bridge::flush(outbox);
    result
}

// ---------------------------------------------------------------------------
// Modelos Qt (chamados pelo C++)
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn rs_model_row_count(kind: c_int, category: c_int) -> c_int {
    with_state(|s, _| match kind {
        KIND_ARTICLES => s.articles.row_count(),
        KIND_FEED_LABELS => s.labels.row_count(),
        KIND_FEED => s
            .labels
            .categories
            .get(category as usize)
            .map(|c| c.feeds.feeds.len() as i32)
            .unwrap_or(0),
        _ => 0,
    })
}

#[no_mangle]
pub extern "C" fn rs_model_data(kind: c_int, category: c_int, row: c_int, role: c_int) -> RustValue {
    with_state(|s, _| match kind {
        KIND_ARTICLES => s.articles.data(row, role, &s.media_root),
        KIND_FEED_LABELS => s.labels.data(row, role),
        KIND_FEED => s
            .labels
            .categories
            .get(category as usize)
            .map(|c| c.feeds.data(row, role))
            .unwrap_or_else(RustValue::null),
        _ => RustValue::null(),
    })
}

#[no_mangle]
pub extern "C" fn rs_total_unread() -> c_int {
    with_state(|s, _| s.labels.total_unread)
}

#[no_mangle]
pub extern "C" fn rs_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { drop(CString::from_raw(ptr)) };
    }
}

#[no_mangle]
pub extern "C" fn rs_icons_dir() -> *mut c_char {
    into_c_string(&icons_dir().to_string_lossy())
}

#[no_mangle]
pub extern "C" fn rs_init_app() {
    with_state(|_, outbox| {
        outbox.push(UiEvent::new(UI_RESET_ARTICLES));
        outbox.push(UiEvent::new(UI_RESET_LABELS));
        outbox.push(UiEvent::new(UI_TOTAL_UNREAD_CHANGED));
    });
}

/// Chamado pelo relay de eventos da UI na thread GUI (UI_REFRESH_FROM_DISK).
#[no_mangle]
pub extern "C" fn rs_on_ui_refresh() {
    let _ = with_state(|s, outbox| {
        s.labels
            .refresh_after_disk_change(&s.db, &mut s.articles, outbox)
    });
}

// ---------------------------------------------------------------------------
// FeedLabels
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn rs_new_category(name: *const c_char) {
    let name = unsafe { read_c_string(name) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.new_category(&s.db, &name, outbox) {
            println!("Erro ao criar categoria: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_add_feed(
    address: *const c_char,
    label: *const c_char,
    category_id: *const c_char,
) -> RustResult {
    let (address, label, category_id) = unsafe {
        (read_c_string(address), read_c_string(label), read_c_string(category_id))
    };
    let (error, feed_id) = with_state(|s, outbox| {
        s.labels.add_feed(
            &s.db,
            &s.http,
            &address,
            &label,
            &category_id,
            outbox,
        )
    });
    result(&error, &feed_id)
}

#[no_mangle]
pub extern "C" fn rs_add_youtube_video(address: *const c_char) -> RustResult {
    let address = unsafe { read_c_string(address) };
    let (error, article_id) = with_state(|s, outbox| {
        let (error, article_id) =
            s.labels
                .add_youtube_video(&s.db, &s.http, &s.media_root, &address, outbox);
        if error.is_empty() {
            let (where_clause, like, filtros) = s.articles.model_default.clone();
            let _ = s.articles.update_articles(&s.db, &where_clause, &like, filtros, outbox);
        }
        (error, article_id)
    });
    result(&error, &article_id)
}

fn refresh_feeds_sync(feed_id_filter: Option<String>) -> String {
    with_state(|s, outbox| {
        let err = s.labels.refresh_feeds(
            &s.db,
            &s.http,
            &s.media_root,
            feed_id_filter.as_deref(),
            outbox,
        );
        let (where_clause, like, filtros) = s.articles.model_default.clone();
        let _ = s.articles.update_articles(
            &s.db,
            &where_clause,
            &like,
            filtros,
            outbox,
        );
        err
    })
}

#[no_mangle]
pub extern "C" fn rs_refresh_feed(feed_id: *const c_char) -> *mut c_char {
    let feed_id = unsafe { read_c_string(feed_id) };
    let err = refresh_feeds_sync(Some(feed_id));
    into_c_string(&err)
}

#[no_mangle]
pub extern "C" fn rs_refresh_all() -> *mut c_char {
    let err = refresh_feeds_sync(None);
    into_c_string(&err)
}

#[no_mangle]
pub extern "C" fn rs_rm_category(name: *const c_char) {
    let name = unsafe { read_c_string(name) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.rm_category(&s.db, &name, outbox) {
            println!("Erro ao remover categoria: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_rename_category(category_id: *const c_char, name: *const c_char) {
    let (category_id, name) = unsafe { (read_c_string(category_id), read_c_string(name)) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.rename_category(&s.db, &category_id, &name, outbox) {
            println!("Erro ao renomear categoria: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_delete_category(category_id: *const c_char) {
    let category_id = unsafe { read_c_string(category_id) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.delete_category(&s.db, &category_id, outbox) {
            println!("Erro ao excluir categoria: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_rename_feed(feed_id: *const c_char, name: *const c_char) {
    let (feed_id, name) = unsafe { (read_c_string(feed_id), read_c_string(name)) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.rename_feed(&s.db, &feed_id, &name, outbox) {
            println!("Erro ao renomear feed: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_delete_feed(feed_id: *const c_char) {
    let feed_id = unsafe { read_c_string(feed_id) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.delete_feed(&s.db, &feed_id, outbox) {
            println!("Erro ao excluir feed: {}", e);
        }
        let (w, l, f) = s.articles.model_default.clone();
        let _ = s.articles.update_articles(&s.db, &w, &l, f, outbox);
    });
}

#[no_mangle]
pub extern "C" fn rs_move_feed_to_category(feed_id: *const c_char, category_id: *const c_char) {
    let (feed_id, category_id) = unsafe { (read_c_string(feed_id), read_c_string(category_id)) };
    with_state(|s, outbox| {
        if let Err(e) = s.labels.move_feed_to_category(&s.db, &feed_id, &category_id, outbox) {
            println!("Erro ao mover feed: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_set_opened(opened: bool, category_id: *const c_char) {
    let category_id = unsafe { read_c_string(category_id) };
    with_state(|s, _| {
        if let Err(e) = s.labels.set_opened(&s.db, opened, &category_id) {
            println!("Erro ao salvar estado da categoria: {}", e);
        }
    });
}

// ---------------------------------------------------------------------------
// Articles
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn rs_mark_all_read() {
    with_state(|s, outbox| {
        if let Err(e) = s.articles.mark_all_read(&s.db, outbox) {
            println!("Erro ao marcar tudo como lido: {}", e);
            return;
        }
        let _ = s.labels.refresh_all_unread(&s.db, outbox);
    });
}

#[no_mangle]
pub extern "C" fn rs_mark_feed_read(feed_id: *const c_char) {
    let feed_id = unsafe { read_c_string(feed_id) };
    with_state(|s, outbox| {
        if let Err(e) = s.articles.mark_feed_read(&s.db, &feed_id, outbox) {
            println!("Erro ao marcar feed como lido: {}", e);
            return;
        }
        let _ = s.labels.refresh_feed_unread(&s.db, &feed_id, outbox);
    });
}

#[no_mangle]
pub extern "C" fn rs_mark_category_read(category_id: *const c_char) {
    let category_id = unsafe { read_c_string(category_id) };
    with_state(|s, outbox| {
        if let Err(e) = s.articles.mark_category_read(&s.db, &category_id, outbox) {
            println!("Erro ao marcar categoria como lida: {}", e);
            return;
        }
        let _ = s.labels.refresh_all_unread(&s.db, outbox);
    });
}

#[no_mangle]
pub extern "C" fn rs_set_read(article_id: *const c_char, value: bool) {
    let article_id = unsafe { read_c_string(article_id) };
    with_state(|s, outbox| match s.articles.set_read(&s.db, &article_id, value, outbox) {
        Ok(Some(feed_id)) => {
            let _ = s.labels.refresh_feed_unread(&s.db, &feed_id, outbox);
        }
        Ok(None) => {}
        Err(e) => println!("Erro ao marcar artigo: {}", e),
    });
}

#[no_mangle]
pub extern "C" fn rs_set_starred(article_id: *const c_char, value: bool) {
    let article_id = unsafe { read_c_string(article_id) };
    with_state(|s, outbox| {
        if let Err(e) = s.articles.set_starred(&s.db, &article_id, value, outbox) {
            println!("Erro ao favoritar artigo: {}", e);
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_copy_link(url: *const c_char) {
    let url = unsafe { read_c_string(url) };
    bridge::set_clipboard(&url);
}

#[no_mangle]
pub extern "C" fn rs_update_articles(
    where_clause: *const c_char,
    like: *const c_char,
    filters: *const bool,
    filters_len: c_int,
) {
    let where_clause = unsafe { read_c_string(where_clause) };
    let like = unsafe { read_c_string(like) };
    let mut filtros = [false; 3];
    if !filters.is_null() {
        for i in 0..(filters_len as usize).min(3) {
            filtros[i] = unsafe { *filters.add(i) };
        }
    }
    with_state(|s, outbox| {
        if let Err(e) = s.articles.update_articles(&s.db, &where_clause, &like, filtros, outbox) {
            println!("Erro ao filtrar artigos: {}", e);
        }
    });
}

// ---------------------------------------------------------------------------
// Agendamento automático (15 minutos, Like `main.py:iniciar_agendamento`)
// ---------------------------------------------------------------------------

fn background_refresh(feed_id_filter: Option<String>) -> Result<(), String> {
    let (db_file, media_root, http) = {
        let s = state().lock().expect("mutex do estado poisoned");
        (s.db_file.clone(), s.media_root.clone(), s.http.clone())
    };
    let database = Database::open(&db_file)?;
    database.init_db()?;
    let mut feeds = database.list_feeds()?;
    if let Some(fid) = &feed_id_filter {
        feeds.retain(|feed| &feed.feed_id == fid);
    }
    for feed in &feeds {
        feeder::process_feed(&database, feed, &media_root, &http, None, false)?;
    }
    with_state(|s, outbox| {
        if let Some(fid) = &feed_id_filter {
            let _ = s.labels.refresh_feed_unread(&s.db, fid, outbox);
        }
        s.labels
            .refresh_after_disk_change(&s.db, &mut s.articles, outbox)
    })
}

#[no_mangle]
pub extern "C" fn rs_start_scheduler() {
    if SCHEDULER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        loop {
            thread::sleep(Duration::from_secs(15 * 60));
            if !SCHEDULER_RUNNING.load(Ordering::SeqCst) {
                break;
            }
            println!("ATUALIZANDO FEEDS");
            if let Err(e) = background_refresh(None) {
                println!("Erro na tarefa: {}", e);
            }
        }
    });
}

#[no_mangle]
pub extern "C" fn rs_stop_scheduler() {
    SCHEDULER_RUNNING.store(false, Ordering::SeqCst);
}

// ---------------------------------------------------------------------------
// Startup
// ---------------------------------------------------------------------------

fn find_qml_path() -> PathBuf {
    if let Ok(path) = std::env::var("SUPERFEED_QML") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("Main.qml"));
            candidates.push(parent.join("../Main.qml"));
            candidates.push(parent.join("../../Main.qml"));
            candidates.push(parent.join("../../../Main.qml"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("Main.qml"));
        candidates.push(cwd.join("../Main.qml"));
    }
    for candidate in candidates {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("Main.qml")
}

fn setup_qt_env() {
    if let Some(plugins) = option_env!("SUPERFEED_QT_PLUGINS") {
        if std::env::var_os("QT_PLUGIN_PATH").is_none() && Path::new(plugins).is_dir() {
            std::env::set_var("QT_PLUGIN_PATH", plugins);
        }
    }
    if let Some(qml) = option_env!("SUPERFEED_QT_QML") {
        if Path::new(qml).is_dir() {
            if std::env::var_os("QML2_IMPORT_PATH").is_none() {
                std::env::set_var("QML2_IMPORT_PATH", qml);
            }
            if std::env::var_os("QML_IMPORT_PATH").is_none() {
                std::env::set_var("QML_IMPORT_PATH", qml);
            }
        }
    }
}

fn main() {
    setup_qt_env();

    let qml_path = find_qml_path()
        .to_string_lossy()
        .into_owned();
    let qml_c = CString::new(qml_path.replace('\0', "")).unwrap();
    let args: Vec<CString> = std::env::args_os()
        .map(|a| CString::new(a.to_string_lossy().replace('\0', "")).unwrap())
        .collect();
    let mut argv: Vec<*mut c_char> = args.iter().map(|a| a.as_ptr() as *mut c_char).collect();
    argv.push(std::ptr::null_mut());

    let code = unsafe {
        bridge::qt_run_app(args.len() as c_int, argv.as_mut_ptr(), qml_c.as_ptr())
    };
    std::process::exit(code);
}
