"""Importa um vídeo específico do YouTube via oEmbed, sem adicionar o canal.

O endpoint oEmbed do YouTube é oficial e não exige chave de API. Ele retorna
título, autor (canal), URL da thumbnail e HTML de incorporação a partir da URL
do vídeo. Como não fornece data de publicação nem descrição, usamos a data da
importação como `published_at` e o HTML de incorporação como conteúdo.

Os vídeos importados por aqui são agrupados em um feed sintético chamado
"youtube", sem categoria, que não é atualizado pelo agendamento de RSS.
"""
from __future__ import annotations

import re
from pathlib import Path
from urllib.parse import parse_qs, urlparse

import requests

try:
    from . import db, feed_discovery, media_downloader
    from .commun import slugify
except ImportError:  # execução direta: python codes/youtube_oembed.py
    import db
    import feed_discovery
    import media_downloader
    from commun import slugify


YOUTUBE_FEED_ID = "youtube:single-videos"
YOUTUBE_FEED_LABEL = "youtube"
YOUTUBE_WEBSITE = "https://www.youtube.com"
OEMBED_URL = "https://www.youtube.com/oembed"
TIMEOUT = 15

VIDEO_ID_RE = re.compile(r"^[A-Za-z0-9_-]{11}$")
SCHEMELESS_RE = re.compile(
    r"^(www\.|m\.|music\.)?youtube(-nocookie)?\.com/|^youtu\.be/",
    re.IGNORECASE,
)
VIDEO_PATH_RE = re.compile(r"^/(?:shorts|embed|live|v)/([^/?#]+)")


def extract_video_id(raw_url: str) -> str | None:
    """Extrai o ID de 11 caracteres de qualquer link comum de vídeo do YouTube."""
    value = (raw_url or "").strip()
    if not value:
        return None

    if VIDEO_ID_RE.match(value):
        return value

    if "://" not in value and SCHEMELESS_RE.match(value):
        value = "https://" + value.lstrip("/")

    parsed = urlparse(value)
    host = (parsed.hostname or "").lower()

    if host == "youtu.be":
        candidate = parsed.path.lstrip("/").split("/")[0]
    elif host == "youtube.com" or host.endswith(".youtube.com") or host.endswith(".youtube-nocookie.com"):
        query_v = parse_qs(parsed.query).get("v")
        if query_v:
            candidate = query_v[0]
        else:
            match = VIDEO_PATH_RE.match(parsed.path)
            candidate = match.group(1) if match else ""
    else:
        return None

    return candidate if VIDEO_ID_RE.match(candidate) else None


def fetch_oembed(video_url: str, session: requests.Session | None = None) -> dict:
    """Consulta o endpoint oEmbed oficial do YouTube para um vídeo."""
    http = session or requests
    resp = http.get(
        OEMBED_URL,
        params={"url": video_url, "format": "json"},
        timeout=TIMEOUT,
        headers={"User-Agent": "Mozilla/5.0 (compatible; SuperFeed/1.0)"},
    )
    resp.raise_for_status()
    data = resp.json()

    if not isinstance(data, dict) or not data.get("title"):
        raise ValueError("Resposta inválida do oEmbed do YouTube.")

    return data


def _thumbnail_candidates(thumbnail_url: str | None, video_id: str) -> list[str]:
    """Prefere a maior thumbnail disponível, mantendo a do oEmbed como fallback."""
    if not thumbnail_url:
        return []

    candidates = []
    high_res = f"https://i.ytimg.com/vi/{video_id}/maxresdefault.jpg"
    if high_res != thumbnail_url:
        candidates.append(high_res)
    candidates.append(thumbnail_url)
    return candidates


def add_youtube_video(
    database: db.Database,
    raw_url: str,
    media_root: Path,
    session: requests.Session | None = None,
) -> str:
    """Importa um vídeo via oEmbed para o feed 'youtube' e retorna o article_id."""
    video_id = extract_video_id(raw_url)
    if not video_id:
        raise ValueError("Informe um link válido de vídeo do YouTube.")

    video_url = f"https://www.youtube.com/watch?v={video_id}"

    try:
        info = fetch_oembed(video_url, session=session)
    except requests.HTTPError as exc:
        status = exc.response.status_code if exc.response is not None else None
        if status in (401, 403):
            raise RuntimeError(
                "Este vídeo não permite incorporação e não pode ser lido via oEmbed."
            ) from exc
        if status == 404:
            raise RuntimeError("Vídeo não encontrado ou indisponível.") from exc
        raise RuntimeError(f"YouTube retornou HTTP {status}.") from exc
    except requests.RequestException as exc:
        raise RuntimeError(f"Não foi possível consultar o YouTube: {exc}") from exc
    except ValueError as exc:
        raise RuntimeError(str(exc)) from exc

    existing_feed = database.conn.execute(
        "SELECT icon_url FROM feeds WHERE feed_id = ?",
        (YOUTUBE_FEED_ID,),
    ).fetchone()
    icon_url = (
        None
        if existing_feed is not None and existing_feed["icon_url"]
        else feed_discovery.discover_youtube_favicon()
    )

    feed_id = database.upsert_feed(
        feed_url=YOUTUBE_FEED_ID,
        label=YOUTUBE_FEED_LABEL,
        website=YOUTUBE_WEBSITE,
        icon_url=icon_url,
        feed_id=YOUTUBE_FEED_ID,
    )

    # oEmbed não informa published_at nem description.
    article_id = database.upsert_article(
        feed_id=feed_id,
        url=video_url,
        title=info.get("title"),
        author=info.get("author_name"),
        published_at=db.now_iso(),
        summary="",
    )
    # Se o vídeo já havia sido importado por um feed de canal, mova-o para o feed "youtube".
    database.set_article_feed(article_id, feed_id)
    database.upsert_article_content(
        article_id=article_id,
        content_html=info.get("html"),
        content_text=None,
    )

    article_dir = media_root / slugify(YOUTUBE_FEED_LABEL) / article_id
    for image_url in _thumbnail_candidates(info.get("thumbnail_url"), video_id):
        downloaded = media_downloader.download_image(
            image_url,
            article_dir,
            0,
            session=session,
        )
        if downloaded:
            relative_path = str(downloaded.relative_to(media_root.parent))
            database.insert_media(
                article_id=article_id,
                media_type="thumbnail",
                original_url=image_url,
                relative_path=relative_path,
            )
            break

    database.commit()
    return article_id
