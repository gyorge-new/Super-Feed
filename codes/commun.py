"""Small formatting helpers shared by the Qt models."""
"""Paths used to store SuperFeed data in the operating system's user area."""
from datetime import datetime
import re
import unicodedata
from pathlib import Path
from platformdirs import user_data_dir

DATA_DIR = Path(user_data_dir("SuperFeed"))
DATA_DIR.mkdir(parents=True, exist_ok=True)
DB_PATH = DATA_DIR / "rss.db"
MEDIA_DIR = DATA_DIR / "media"

def format_date(iso_date: str, relative: bool = True) -> str:
    date = datetime.fromisoformat(iso_date.replace("Z", "+00:00"))
    now = datetime.now(date.tzinfo) if date.tzinfo else datetime.now()

    if not relative:
        return date.strftime("%d/%m/%Y às %H:%M")

    delta = date - now
    seconds = abs(delta.total_seconds())
    future = delta.total_seconds() > 0

    if seconds < 60:
        return "agora"

    if seconds < 3600:
        value = int(seconds // 60)
        unit = "minuto" if value == 1 else "minutos"

    elif seconds < 86400:
        value = int(seconds // 3600)
        unit = "hora" if value == 1 else "horas"

    elif seconds < 604800:
        value = int(seconds // 86400)
        unit = "dia" if value == 1 else "dias"

    elif seconds < 2592000:
        value = int(seconds // 604800)
        unit = "semana" if value == 1 else "semanas"

    elif seconds < 31536000:
        value = int(seconds // 2592000)
        unit = "mês" if value == 1 else "meses"

    else:
        value = int(seconds // 31536000)
        unit = "ano" if value == 1 else "anos"

    prefix = "daqui a" if future else "há"

    return f"{prefix} {value} {unit}"

def slugify(value: str, max_len: int = 50) -> str:
    SAFE_RE = re.compile(r"[^a-zA-Z0-9._-]+")
    value = unicodedata.normalize("NFKD", value or "")
    value = value.encode("ascii", "ignore").decode("ascii")
    value = SAFE_RE.sub("-", value).strip("-")

    return (value[:max_len] or "feed").lower()

