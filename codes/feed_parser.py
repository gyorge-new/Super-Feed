"""
Parser de feeds RSS/Atom usando a biblioteca feedparser.

Normaliza RSS 2.0 e Atom para as estruturas FeedEntry e ParsedFeed,
usadas pelo restante do projeto.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from datetime import datetime, timezone

import feedparser
from dateutil import parser


IMG_TAG_RE = re.compile(
    r'<img[^>]+src=["\']([^"\']+)["\']',
    re.IGNORECASE,
)


def to_iso_date(value) -> str | None:
    """
    Converte uma data para ISO 8601 em UTC.

    Aceita:
    - datetime
    - string de data
    - None
    """

    if value is None:
        return None

    if isinstance(value, datetime):
        dt = value

    elif isinstance(value, str):
        dt = parser.parse(value)

    else:
        raise TypeError(
            f"Tipo de data não suportado: {type(value).__name__}"
        )

    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)

    dt = dt.astimezone(timezone.utc)

    return dt.isoformat()


@dataclass
class FeedEntry:
    url: str
    title: str | None = None
    author: str | None = None
    published_at: str | None = None
    summary: str | None = None
    content_html: str | None = None
    thumbnail_url: str | None = None
    enclosure_urls: list[str] = field(default_factory=list)

    def image_urls(self) -> list[str]:
        """
        Retorna todas as imagens associadas ao artigo:

        - thumbnail
        - imagens encontradas no HTML
        - enclosures
        """

        urls: list[str] = []

        if self.thumbnail_url:
            urls.append(self.thumbnail_url)

        html = self.content_html or self.summary or ""

        urls.extend(IMG_TAG_RE.findall(html))
        urls.extend(self.enclosure_urls)

        # Remove duplicadas preservando a ordem.
        seen = set()
        unique = []

        for url in urls:
            if url and url not in seen:
                seen.add(url)
                unique.append(url)

        return unique


@dataclass
class ParsedFeed:
    title: str | None
    link: str | None
    entries: list[FeedEntry]


def _get_first(entry, *keys):
    """
    Retorna o primeiro valor existente e não vazio.
    """

    for key in keys:
        value = entry.get(key)

        if value:
            return value

    return None


def _get_content_html(entry) -> str | None:
    """
    Obtém o conteúdo HTML do artigo.

    feedparser normalmente coloca:
        entry.content = [
            {
                "value": "...",
                "type": "text/html"
            }
        ]

    Mas alguns feeds podem fornecer apenas summary/description.
    """

    content = entry.get("content")

    if content:
        for item in content:
            value = item.get("value")

            if value:
                return value

    return _get_first(entry, "summary", "description")


def _get_thumbnail(entry) -> str | None:
    """
    Obtém a thumbnail fornecida pelo Media RSS.
    """

    thumbnails = entry.get("media_thumbnail")

    if thumbnails:
        for thumbnail in thumbnails:
            url = thumbnail.get("url")

            if url:
                return url

    return None


def _get_enclosures(entry) -> list[str]:
    """
    Obtém URLs de imagens presentes em enclosures
    e Media RSS.
    """

    urls = []

    # RSS <enclosure>
    for enclosure in entry.get("enclosures", []):
        url = enclosure.get("href") or enclosure.get("url")
        media_type = enclosure.get("type", "")

        if url and media_type.startswith("image/"):
            urls.append(url)

    # Media RSS <media:content>
    for media in entry.get("media_content", []):
        url = media.get("url") or media.get("href")
        media_type = media.get("type", "")
        medium = media.get("medium")

        if url and (
            media_type.startswith("image/")
            or medium == "image"
        ):
            urls.append(url)

    return urls


def _parse_entry(entry) -> FeedEntry | None:
    """
    Converte uma entrada do feedparser para FeedEntry.
    """

    url = _get_first(
        entry,
        "link",
        "id",
        "guid",
    )

    if not url:
        return None

    title = entry.get("title")

    author = _get_first(
        entry,
        "author",
        "dc_creator",
    )

    published = _get_first(
        entry,
        "published",
        "updated",
        "created",
    )

    published_at = (
        to_iso_date(published)
        if published
        else None
    )

    summary = _get_first(
        entry,
        "summary",
        "description",
    )

    content_html = _get_content_html(entry)

    thumbnail_url = _get_thumbnail(entry)

    enclosure_urls = _get_enclosures(entry)

    return FeedEntry(
        url=url,
        title=title,
        author=author,
        published_at=published_at,
        summary=summary,
        content_html=content_html or summary,
        thumbnail_url=thumbnail_url,
        enclosure_urls=enclosure_urls,
    )


def parse_feed(content: bytes) -> ParsedFeed:
    """
    Faz o parse de um RSS ou Atom.

    feedparser identifica automaticamente o formato.
    """

    parsed = feedparser.parse(content)

    # feedparser não necessariamente lança exceção
    # para feeds inválidos, então verificamos bozo.
    if parsed.bozo and not parsed.entries:
        raise ValueError(
            f"Não foi possível interpretar o feed: "
            f"{parsed.bozo_exception}"
        )

    feed_info = parsed.feed

    title = feed_info.get("title")
    link = feed_info.get("link")

    entries: list[FeedEntry] = []

    for entry in parsed.entries:
        parsed_entry = _parse_entry(entry)

        if parsed_entry is not None:
            entries.append(parsed_entry)

    return ParsedFeed(
        title=title,
        link=link,
        entries=entries,
    )
