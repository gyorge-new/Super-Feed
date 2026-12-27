
from urllib.request import Request, urlopen
from urllib.parse import urlparse, urljoin
from html.parser import HTMLParser

"""
yt-rss-resolver — Resolve a YouTube channel's RSS feed URL from any input.

Accepts @handles, channel URLs, video URLs, bare handles, or raw UC… channel IDs.
Zero external dependencies — stdlib only.

Examples:
    $ yt-rss-resolver @veritasium
    https://www.youtube.com/feeds/videos.xml?channel_id=UCHnyfMqiRRG1u-2MsSQLbXA

    $ yt-rss-resolver https://youtu.be/dQw4w9WgXcQ
    https://www.youtube.com/feeds/videos.xml?channel_id=UCuAXFkgsw1L7xaCfnd5JJOw

    $ yt-rss-resolver --json veritasium
    {"input": "veritasium", "channel_id": "UCHnyfMqiRRG1u-2MsSQLbXA", ...}
"""

import argparse
import json
import re
import sys
import urllib.request
import urllib.error
from urllib.parse import urlparse

__version__ = "1.0.0"

RSS_FMT = "https://www.youtube.com/feeds/videos.xml?channel_id={}"

CHANNEL_ID_RE = re.compile(r"^UC[-_A-Za-z0-9]{20,}$")

# Fast-path: already a /channel/UC... URL
DIRECT_CHANNEL_URL_RE = re.compile(
    r"/channel/(UC[-_A-Za-z0-9]{20,})", re.IGNORECASE
)

# Common HTML patterns that contain the UC id
HTML_PATTERNS = [
    re.compile(
        r'itemprop="channelId"\s+content="(UC[-_A-Za-z0-9]{20,})"',
        re.IGNORECASE,
    ),
    re.compile(
        r'<link\s+rel="canonical"\s+href="https://www\.youtube\.com'
        r'/channel/(UC[-_A-Za-z0-9]{20,})"',
        re.IGNORECASE,
    ),
    re.compile(r'"channelId":"(UC[-_A-Za-z0-9]{20,})"', re.IGNORECASE),
    re.compile(r'"browseId":"(UC[-_A-Za-z0-9]{20,})"', re.IGNORECASE),
]

USER_AGENT = (
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) "
    "AppleWebKit/537.36 (KHTML, like Gecko) Chrome Safari"
)


def normalize_input(raw: str) -> str:
    """Normalize any YouTube-ish input into a fetchable URL or raw channel ID.

    Handles:
        - Raw UC… channel IDs (returned as-is)
        - @handles → https://www.youtube.com/@handle
        - Bare handles (no @) → https://www.youtube.com/@handle
        - Schemeless URLs → https:// prepended
        - Full URLs → returned as-is
    """
    s = (raw or "").strip()
    if not s:
        raise ValueError("Empty input.")

    # Raw channel id
    if CHANNEL_ID_RE.match(s):
        return s

    # @handle
    if s.startswith("@") and len(s) > 2:
        return f"https://www.youtube.com/{s}"

    # No scheme? Try to be helpful.
    if not re.match(r"^https?://", s, re.IGNORECASE):
        if re.match(r"^(www\.)?youtube\.com/", s, re.IGNORECASE) or re.match(
            r"^youtu\.be/", s, re.IGNORECASE
        ):
            return "https://" + s.lstrip("/")
        # Bare handle without "@"
        if re.match(r"^[\w.-]{2,}$", s):
            return "https://www.youtube.com/@" + s

    return s


def _fetch(url: str, timeout: int = 15) -> str:
    """Fetch a URL and return its text content."""
    req = urllib.request.Request(
        url,
        headers={
            "User-Agent": USER_AGENT,
            "Accept-Language": "en-US,en;q=0.9",
        },
        method="GET",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read().decode("utf-8", errors="ignore")


def extract_channel_id_from_html(html: str) -> str | None:
    """Scan HTML for a YouTube channel ID using known patterns."""
    for pat in HTML_PATTERNS:
        m = pat.search(html)
        if m:
            return m.group(1)
    return None


def resolve_channel_id(input_value: str) -> tuple[str, str]:
    """Resolve any YouTube input to a (channel_id, resolved_from) tuple.

    Args:
        input_value: Any YouTube identifier — @handle, URL, video URL,
                     or raw UC… channel ID.

    Returns:
        Tuple of (channel_id, method) where method is one of:
        "direct-id", "channel-url", "html-scan", "html-scan-alt-host".

    Raises:
        ValueError: If input is empty.
        RuntimeError: If the channel ID cannot be found.
    """
    norm = normalize_input(input_value)

    # Already a raw UC… id
    if CHANNEL_ID_RE.match(norm):
        return norm, "direct-id"

    # URL contains /channel/UC…
    m = DIRECT_CHANNEL_URL_RE.search(norm)
    if m:
        return m.group(1), "channel-url"

    # Fetch the page and scan HTML
    try:
        html = _fetch(norm)
    except urllib.error.HTTPError as e:
        raise RuntimeError(
            f"YouTube returned HTTP {e.code}. "
            "Try the channel page URL or @handle instead."
        ) from e
    except urllib.error.URLError as e:
        raise RuntimeError(f"Network error: {e.reason}") from e

    channel_id = extract_channel_id_from_html(html)
    if channel_id:
        return channel_id, "html-scan"

    # Retry via www.youtube.com if the original was a different host
    try:
        parsed = urlparse(norm)
        if parsed.netloc and parsed.netloc != "www.youtube.com":
            alt = parsed._replace(netloc="www.youtube.com").geturl()
            html2 = _fetch(alt)
            channel_id2 = extract_channel_id_from_html(html2)
            if channel_id2:
                return channel_id2, "html-scan-alt-host"
    except Exception:
        pass

    raise RuntimeError(
        "Couldn't find a Channel ID in the page HTML. "
        "Try the channel's main page URL or @handle instead."
    )


def get_rss_url(input_value: str) -> str:
    """Convenience: resolve input and return the RSS feed URL."""
    channel_id, _ = resolve_channel_id(input_value)
    return RSS_FMT.format(channel_id)


def main() -> None:
    ap = argparse.ArgumentParser(
        prog="yt-rss-resolver",
        description="Resolve a YouTube channel's RSS feed URL from any input.",
    )
    ap.add_argument(
        "input",
        nargs="?",
        help="YouTube @handle, channel URL, video URL, or UC… ID (or pipe via stdin)",
    )
    ap.add_argument("--id", action="store_true", help="Print only the channel ID")
    ap.add_argument(
        "--both", action="store_true", help="Print channel ID and RSS URL"
    )
    ap.add_argument("--json", action="store_true", help="Print JSON output")
    ap.add_argument(
        "--version", action="version", version=f"%(prog)s {__version__}"
    )
    args = ap.parse_args()

    inp = args.input
    if not inp:
        if not sys.stdin.isatty():
            inp = sys.stdin.read().strip()
        else:
            ap.error("Missing input. Example: yt-rss-resolver @veritasium")

    try:
        channel_id, resolved_from = resolve_channel_id(inp)
    except (ValueError, RuntimeError) as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)

    rss = RSS_FMT.format(channel_id)

    if args.json:
        print(
            json.dumps(
                {
                    "input": inp,
                    "channel_id": channel_id,
                    "rss": rss,
                    "resolved_from": resolved_from,
                },
                indent=2,
            )
        )
    elif args.both:
        print(channel_id)
        print(rss)
    elif args.id:
        print(channel_id)
    else:
        print(rss)

class FeedParser(HTMLParser):
    def __init__(self):
        super().__init__()
        self.feeds = []

    def handle_starttag(self, tag, attrs):
        if tag.lower() != "link":
            return

        attrs = dict(attrs)
        rel = attrs.get("rel", "").lower().split()
        tipo = attrs.get("type", "").lower()

        if "alternate" in rel and any(
            t in tipo for t in ("rss", "atom", "json")
        ):
            href = attrs.get("href")
            if href:
                self.feeds.append(href)


class IconParser(HTMLParser):
    def __init__(self):
        super().__init__()
        self.icons = []
        self.meta_images = []

    def handle_starttag(self, tag, attrs):
        attrs = {key.lower(): value for key, value in attrs}
        if tag.lower() == "link":
            rel = (attrs.get("rel") or "").lower().split()
            href = attrs.get("href")
            if href and any(value in rel for value in ("icon", "shortcut")):
                # Prefer a standard favicon link over alternate touch icons.
                priority = 0 if "icon" in rel else 1
                self.icons.append((priority, href))
        elif tag.lower() == "meta":
            key = (attrs.get("property") or attrs.get("name") or attrs.get("itemprop") or "").lower()
            content = attrs.get("content")
            if content and key in ("og:image", "twitter:image", "thumbnailurl"):
                self.meta_images.append(content)


def _youtube_host(url: str) -> bool:
    host = (urlparse(url).hostname or "").lower()
    return host == "youtu.be" or host == "youtube.com" or host.endswith(".youtube.com")


def discover_icon(url: str) -> str | None:
    """Return a YouTube channel avatar or a site's declared favicon URL."""
    try:
        print("DEBUG: feed_discovery linha 292:",url,CHANNEL_ID_RE.match(url),_youtube_host(url))
        if CHANNEL_ID_RE.match(url) or _youtube_host(url):
            channel_id, _ = resolve_channel_id(url)
            page_url = f"https://www.youtube.com/channel/{channel_id}"
            html = _fetch(page_url)
            parser = IconParser()
            parser.feed(html)
            return parser.meta_images[0] if parser.meta_images else None

        page_url = url if "://" in url else "https://" + url
        request = Request(page_url, headers={"User-Agent": "FeedRSS/1.0"})
        with urlopen(request, timeout=15) as response:
            final_url = response.geturl()
            charset = response.headers.get_content_charset() or "utf-8"
            html = response.read().decode(charset, errors="replace")
        parser = IconParser()
        parser.feed(html)
        if not parser.icons:
            url_base = "/".join(url.split("/")[:3])
            if url_base:
                return discover_icon(url_base)
        _, href = sorted(parser.icons, key=lambda item: item[0])[0]
        return urljoin(final_url, href)
    except Exception as exc:
        print(f"Erro ao obter ícone de {url}: {exc}")
        return None


class _FaviconParser(HTMLParser):
    """Coleta <link rel="icon"> do <head>, priorizando PNGs maiores."""

    def __init__(self):
        super().__init__()
        self.icons: list[tuple[int, int, str]] = []

    def handle_starttag(self, tag, attrs):
        if tag.lower() != "link":
            return

        attrs = {key.lower(): value for key, value in attrs}
        rel = (attrs.get("rel") or "").lower().split()
        href = attrs.get("href")

        if not href or not any(value in ("icon", "apple-touch-icon") for value in rel):
            return

        sizes = attrs.get("sizes") or ""
        try:
            size = max(int(part.split("x")[0]) for part in sizes.split() if "x" in part)
        except ValueError:
            size = 0

        # <link rel="icon"> (PNG) antes de <link rel="shortcut icon"> (ICO)
        priority = 1 if "shortcut" in rel else 0
        self.icons.append((priority, size, href))


def discover_youtube_favicon() -> str | None:
    """Retorna o favicon declarado no <head> da página inicial do YouTube."""
    page_url = "https://www.youtube.com/"
    try:
        html = _fetch(page_url)
        parser = _FaviconParser()
        parser.feed(html)
        if not parser.icons:
            return None
        priority, _, href = sorted(
            parser.icons, key=lambda item: (item[0], -item[1])
        )[0]
        return urljoin(page_url, href)
    except Exception as exc:
        print(f"Erro ao obter favicon do YouTube: {exc}")
        return None


def discover_feed(url):
    try:
        parsed = urlparse(url if "://" in url else "https://" + url)
        url = parsed.geturl()
        domain = parsed.netloc.lower()

        # YouTube
        if domain == "youtube.com" or domain.endswith(".youtube.com") or domain == "youtu.be":
            return get_rss_url(url)

        # Descoberta convencional
        request = Request(
            url,
            headers={"User-Agent": "FeedRSS/1.0"}
        )

        with urlopen(request, timeout=15) as response:
            content_type = response.headers.get_content_type()

            # Já é um feed
            if content_type in (
                "application/rss+xml",
                "application/atom+xml",
                "application/feed+json",
                "application/xml"
            ):
                return response.geturl()

            print("Tipo de rss: ",url,content_type," Pode não estar registrado no codigo")
            charset = response.headers.get_content_charset() or "utf-8"
            html = response.read().decode(charset, errors="replace")
            final_url = response.geturl()

        parser = FeedParser()
        parser.feed(html)

        if parser.feeds:
            return urljoin(final_url, parser.feeds[0])

        return None

    except Exception as e:
        print(f"Erro ao descobrir feed de {url}: {e}")
        return None
