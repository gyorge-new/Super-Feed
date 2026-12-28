//! CLI de importação de feeds (equivalente a `python codes/feeder.py`).
use std::path::PathBuf;
use superfeed::commun::{data_dir, db_path, media_dir};
use superfeed::db::Database;
use superfeed::feeder;
use superfeed::http::Client;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut db_arg = db_path().to_string_lossy().into_owned();
    let mut media_arg = media_dir().to_string_lossy().into_owned();
    let mut feed = None;
    let mut limit = None;
    let mut skip_media = false;
    let mut remove = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--db" => {
                i += 1;
                if let Some(v) = args.get(i) { db_arg = v.clone(); }
            }
            "--media-dir" => {
                i += 1;
                if let Some(v) = args.get(i) { media_arg = v.clone(); }
            }
            "--feed" => {
                i += 1;
                feed = args.get(i).cloned();
            }
            "--limit" => {
                i += 1;
                limit = args.get(i).and_then(|v| v.parse::<usize>().ok());
            }
            "--skip-media" => skip_media = true,
            "--remove" => {
                i += 1;
                remove = args.get(i).cloned();
            }
            "--help" | "-h" => {
                println!("Uso: feeder [--db CAMINHO] [--media-dir PASTA] [--feed ID] [--limit N] [--skip-media] [--remove DATA]");
                return;
            }
            other => println!("Argumento ignorado: {}", other),
        }
        i += 1;
    }

    let db_file = PathBuf::from(&db_arg);
    if let Some(parent) = db_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let media_root = PathBuf::from(&media_arg);
    let _ = std::fs::create_dir_all(&media_root);
    let _ = std::fs::create_dir_all(data_dir());

    let database = Database::open(&db_file).expect("Não foi possível abrir o banco");
    database.init_db().expect("Não foi possível criar o schema");

    if let Some(date) = remove {
        feeder::remove_articles(&database, &media_root, &date).expect("Erro ao remover artigos");
        println!("\nConcluído.");
        return;
    }

    let mut feeds = database.list_feeds().expect("Erro ao listar feeds");
    if let Some(fid) = feed {
        feeds.retain(|f| f.feed_id == fid);
        if feeds.is_empty() {
            println!("Feed '{}' não encontrado na tabela feeds.", fid);
            return;
        }
    }
    if feeds.is_empty() {
        println!("Nenhum feed cadastrado na tabela `feeds`.");
        return;
    }

    let client = Client::new(20).expect("Não foi possível criar o cliente HTTP");
    for feed_row in &feeds {
        if let Err(e) = feeder::process_feed(&database, feed_row, &media_root, &client, limit, skip_media) {
            println!("  [erro] {}", e);
        }
    }
    println!("\nConcluído.");
}
