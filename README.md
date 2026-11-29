# SuperFeed

Leitor de feeds RSS e Atom com interface em Python, PySide6 e QML.

## Recursos

- Criação de categorias e agrupamento de feeds.
- Descoberta de feeds a partir de um endereço de site ou canal do YouTube.
- Seção virtual **Sem categoria** para feeds sem vínculo no banco.
- Atualização dos artigos e mídias dos feeds cadastrados.
- Filtros de artigos, leitura e favoritos.

## Executar

Instale Python 3.10 ou superior e as dependências usadas pelo projeto (`PySide6`, `requests`, `beautifulsoup4`, `feedparser` e `platformdirs`), então execute:

```bash
python main.py
```

O banco SQLite `rss.db` e as mídias são salvos na pasta de dados padrão do sistema para o usuário atual (via `platformdirs`). A primeira sincronização pode demorar conforme a quantidade de feeds e imagens.
