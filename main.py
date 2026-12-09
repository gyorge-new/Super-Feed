"""SuperFeed application startup."""
import sys
from pathlib import Path

from PySide6.QtWidgets import QApplication
from PySide6.QtQml import QQmlApplicationEngine

from codes.article_model import Articles
from codes.feed_models import FeedLabels
from codes.svg_provider import SvgProvider


import threading
import time

def iniciar_agendamento(minha_funcao: function):
    def loop():
        while True:
            time.sleep(15 * 60)
            try:
                minha_funcao()
                print("ATUALIZANDO FEEDS")
            except Exception as e:
                print(f"Erro na tarefa: {e}")


    thread = threading.Thread(target=loop, daemon=True)
    thread.start()

    return thread



def main() -> int:
    app = QApplication(sys.argv)
    app.setApplicationName("SuperFeed")

    engine = QQmlApplicationEngine()
    feed_labels = FeedLabels()
    articles_model = Articles()
    feed_labels.set_articles_model(articles_model)

    iniciar_agendamento(feed_labels._refresh_feeds)
    
    engine.rootContext().setContextProperty("FeedLabels", feed_labels)
    engine.rootContext().setContextProperty("Articles", articles_model)
    engine.addImageProvider("svg", SvgProvider())
    engine.load(Path(__file__).with_name("Main.qml"))

    if not engine.rootObjects():
        return -1

    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
