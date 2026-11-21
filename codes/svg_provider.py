
from pathlib import Path
from urllib.parse import urlparse, parse_qs

from PySide6.QtQuick import QQuickImageProvider
from PySide6.QtGui import QImage, QPainter, QColor
from PySide6.QtSvg import QSvgRenderer
from PySide6.QtCore import QByteArray


class SvgProvider(QQuickImageProvider):
    def __init__(self):
        super().__init__(QQuickImageProvider.Image)
        self.svg_dir = Path(__file__).resolve().parent.parent / "icons"

    def requestImage(self, image_id, size, requested_size):
        parsed = urlparse(image_id)
        params = parse_qs(parsed.query)

        svg_path = (self.svg_dir / parsed.path).resolve()

        if not svg_path.is_relative_to(self.svg_dir.resolve()):
            return QImage()

        if not svg_path.is_file():
            return QImage()

        colors = {
            "PRIMARY": params.get("primary", ["#ffffff"])[0],
            "SECONDARY": params.get("secondary", ["#000000"])[0]
        }

        print("Arquivo:", svg_path)
        print("Existe:", svg_path.is_file())
        print("Cores:", colors)


        for color in colors.values():
            if not QColor(color).isValid():
                return QImage()

        svg = svg_path.read_text(encoding="utf-8")
        print("SVG:", svg)

        for name, color in colors.items():
            svg = svg.replace(f"#{name}", color)

        renderer = QSvgRenderer(QByteArray(svg.encode("utf-8")))

        if not renderer.isValid():
            return QImage()

        image_size = (
            requested_size
            if requested_size.isValid()
            else renderer.defaultSize()
        )

        image = QImage(
            image_size,
            QImage.Format.Format_ARGB32_Premultiplied
        )
        image.fill(QColor("transparent"))

        painter = QPainter(image)
        renderer.render(painter)
        painter.end()

        size.setWidth(image.width())
        size.setHeight(image.height())

        return image
