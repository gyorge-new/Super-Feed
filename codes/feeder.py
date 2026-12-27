
#!/usr/bin/env python3
from __future__ import annotations

import argparse
import re
import unicodedata
from pathlib import Path

import requests
from bs4 import BeautifulSoup
from bs4 import MarkupResemblesLocatorWarning
import warnings
from platformdirs import user_data_dir

try:
    from . import db, feed_parser, media_downloader
    from .commun import slugify, DATA_DIR
    from .youtube_oembed import YOUTUBE_FEED_ID
except ImportError:  # execução direta: python codes/feeder.py
    import db
    import feed_parser
    import media_downloader
    from commun import slugify, DATA_DIR
    from youtube_oembed import YOUTUBE_FEED_ID


TIMEOUT = 20
SAFE_RE = re.compile(r"[^a-zA-Z0-9._-]+")

def html_to_text(html: str | None) -> str | None:
    if not html:
        return None

    warnings.filterwarnings("ignore", category=MarkupResemblesLocatorWarning)
    return BeautifulSoup(html, "html.parser").get_text(
        separator=" ",
        strip=True
    )


def fetch_feed_bytes(url: str, session: requests.Session) -> bytes:
    resp = session.get(
        url,
        timeout=TIMEOUT,
        headers={"User-Agent": "Mozilla/5.0 (compatible; rss-reader/1.0)"},
    )

    resp.raise_for_status()
    return resp.content


def process_feed(
    database: db.Database,
    feed_row,
    media_root: Path,
    session: requests.Session,
    limit: int | None,
    skip_media: bool,
) -> None:

    feed_id = feed_row["feed_id"]
    feed_url = feed_row["feed_url"]

    # Feed sintético de vídeos avulsos: não possui URL de RSS.
    if feed_id == YOUTUBE_FEED_ID:
        return

    print(f"\n[feed] {feed_row['label'] or feed_id} -> {feed_url}")

    try:
        raw = fetch_feed_bytes(feed_url, session)
        parsed = feed_parser.parse_feed(raw)

    except (requests.RequestException, ValueError) as exc:
        print(f"  [erro] {exc}")

        database.mark_feed_error(feed_id, str(exc))
        database.commit()
        return

    entries = parsed.entries[:limit] if limit else parsed.entries
    feed_slug = slugify(feed_row["label"] or feed_id)

    for entry in entries:

        article_id = database.upsert_article(
            feed_id=feed_id,
            url=entry.url,
            title=entry.title,
            author=entry.author,
            published_at=entry.published_at,
            summary=entry.summary,
        )

        database.upsert_article_content(
            article_id=article_id,
            content_html=entry.content_html,
            content_text=html_to_text(
                entry.content_html or entry.summary
            ),
        )

        print(f"  [artigo] {entry.title or entry.url}")

        if not skip_media:

            article_dir = media_root / feed_slug / article_id

            for idx, image_url in enumerate(entry.image_urls()):

                if database.media_already_tracked(article_id, image_url):
                    continue

                media_type = (
                    "thumbnail"
                    if image_url == entry.thumbnail_url
                    else "image"
                )

                downloaded = media_downloader.download_image(
                    image_url,
                    article_dir,
                    idx,
                    session=session,
                )

                relative_path = (
                    str(downloaded.relative_to(media_root.parent))
                    if downloaded
                    else None
                )

                database.insert_media(
                    article_id=article_id,
                    media_type=media_type,
                    original_url=image_url,
                    relative_path=relative_path,
                )

                if downloaded:
                    print(f"    [media] {relative_path}")

        database.commit()

    database.mark_feed_success(feed_id)
    database.commit()


def remove_articles(
    database: db.Database,
    media_root: Path,
    date: str,
) -> None:

    old_medias = database.return_media_by_date(date)

    database.delete_articles_by_date(date)
    database.commit()

    for media in old_medias:

        relative_path = media["relative_path"]

        if not relative_path:
            continue

        media_path = media_root.parent / relative_path

        media_path.unlink(missing_ok=True)

        # Remove diretórios vazios, sem remover a pasta raiz de mídias.
        parent = media_path.parent

        while parent != media_root.parent and media_root.parent in parent.parents:
            try:
                parent.rmdir()
                parent = parent.parent
            except OSError:
                break


def main() -> None:

    parser = argparse.ArgumentParser(
        description="Leitor de feeds RSS/Atom -> SQLite"
    )

    parser.add_argument(
        "--db",
        default=str(DATA_DIR / "rss.db"),
        help="caminho do banco SQLite"
    )

    parser.add_argument(
        "--media-dir",
        default=str(DATA_DIR / "media"),
        help="pasta onde salvar as imagens"
    )

    parser.add_argument(
        "--feed",
        help="processar apenas o feed_id informado"
    )

    parser.add_argument(
        "--limit",
        type=int,
        help="limite de artigos por feed (para testes)"
    )

    parser.add_argument(
        "--skip-media",
        action="store_true",
        help="não baixar imagens"
    )

    parser.add_argument(
        "--remove",
        type=str,
        help="excluir artigos antigos baseado em uma data"
    )

    args = parser.parse_args()

    Path(args.db).expanduser().resolve().parent.mkdir(parents=True, exist_ok=True)
    # Nova inicialização do banco através da classe Database.
    database = db.Database(args.db)

    try:
        database.init_db()

        media_root = Path(args.media_dir)
        media_root.mkdir(parents=True, exist_ok=True)

        if args.remove:
            remove_articles(database, media_root, args.remove)

            print("\nConcluído.")
            return

        feeds = database.list_feeds()

        if args.feed:
            feeds = [
                feed for feed in feeds
                if feed["feed_id"] == args.feed
            ]

            if not feeds:
                print(
                    f"Feed '{args.feed}' não encontrado na tabela feeds."
                )
                return

        if not feeds:
            print(
                "Nenhum feed cadastrado na tabela `feeds`. "
                "Use seed_data.py como exemplo."
            )
            return

        session = requests.Session()

        for feed_row in feeds:
            process_feed(
                database,
                feed_row,
                media_root,
                session,
                args.limit,
                args.skip_media,
            )

        session.close()

        print("\nConcluído.")

    finally:
        database.close()


if __name__ == "__main__":
    main()
