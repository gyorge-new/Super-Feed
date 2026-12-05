"""Baixa as mídias (imagens) de um artigo para uma pasta local."""
from __future__ import annotations

import re
from pathlib import Path
from urllib.parse import urlparse

import requests
from io import BytesIO
from PIL import Image

TIMEOUT = 15
CHUNK = 1024 * 64
SAFE_RE = re.compile(r"[^a-zA-Z0-9._-]+")

def convert_to_png(image_data: bytes) -> bytes:
    image = Image.open(BytesIO(image_data))

    if image.format == "PNG":
        return image_data

    output = BytesIO()
    image.save(output, format="PNG")
    return output.getvalue()

def _slugify(value: str, max_len: int = 60) -> str:
    value = SAFE_RE.sub("-", value).strip("-")
    return value[:max_len] or "sem-nome"


def _filename_for(url: str, index: int) -> str:
    path = urlparse(url).path
    name = Path(path).name
    if not name or "." not in name:
        name = f"{index}.jpg"
    else:
        name = f"{index}_{_slugify(name)}"
    return name

def download_image(
    url: str,
    dest_dir: Path,
    index: int,
    session: requests.Session | None = None,
) -> Path | None:
    """Baixa uma imagem, converte para PNG e retorna o Path."""
    session = session or requests
    dest_dir.mkdir(parents=True, exist_ok=True)
    dest_path = dest_dir / f"{index}.png"

    if dest_path.exists() and dest_path.stat().st_size > 0:
        return dest_path

    try:
        resp = session.get(url, timeout=TIMEOUT, stream=True, headers={
            "User-Agent": "Mozilla/5.0 (compatible; rss-reader/1.0)"
        })
        resp.raise_for_status()

        image_data = b"".join(resp.iter_content(CHUNK))
        image_data = convert_to_png(image_data)

        with open(dest_path, "wb") as f:
            f.write(image_data)

        return dest_path

    except (requests.RequestException, ValueError, OSError) as exc:
        print(f"  [media] falha ao baixar {url}: {exc}")
        dest_path.unlink(missing_ok=True)
        return None