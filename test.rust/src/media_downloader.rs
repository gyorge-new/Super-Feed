//! Baixa imagens de artigos e converte para PNG (equivalente a `codes/media_downloader.py`).
use crate::http::Client;
use image::{guess_format, DynamicImage, ImageFormat};
use std::io::Cursor;
use std::path::{Path, PathBuf};

const USER_AGENT: &str = "Mozilla/5.0 (compatible; rss-reader/1.0)";

pub fn convert_to_png(image_data: &[u8]) -> Result<Vec<u8>, String> {
    let image = image::load_from_memory(image_data).map_err(|e| e.to_string())?;
    if guess_format(image_data).ok() == Some(ImageFormat::Png) {
        return Ok(image_data.to_vec());
    }
    let mut output = Cursor::new(Vec::new());
    DynamicImage::write_to(&image, &mut output, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

/// Baixa uma imagem, converte para PNG e retorna o caminho `dest_dir/<index>.png`.
pub fn download_image(
    url: &str,
    dest_dir: &Path,
    index: usize,
    client: &Client,
) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(dest_dir);
    let dest_path = dest_dir.join(format!("{}.png", index));
    if dest_path.exists() && dest_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Some(dest_path);
    }

    let result = (|| -> Result<Vec<u8>, String> {
        let fetch = client.get(url, &[("User-Agent", USER_AGENT)]).map_err(|e| e.to_string())?;
        convert_to_png(&fetch.bytes)
    })();

    match result {
        Ok(png) => {
            if let Err(e) = std::fs::write(&dest_path, &png) {
                println!("  [media] falha ao salvar {}: {}", url, e);
                let _ = std::fs::remove_file(&dest_path);
                None
            } else {
                Some(dest_path)
            }
        }
        Err(exc) => {
            println!("  [media] falha ao baixar {}: {}", url, exc);
            let _ = std::fs::remove_file(&dest_path);
            None
        }
    }
}
