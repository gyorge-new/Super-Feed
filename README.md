# SuperFeed

Leitor de feeds RSS e Atom com interface em Python, PySide6 e QML.

## Recursos

- Você pode agrupar todos os seus principais feeds em um único app
- Descoberta automática de feeds apartir de um link
- Agrupar feeds em categorias
- Otimizado para youtube
- Suporte a adição de vídeos únicos do youtube

## O que ainda falta

 Atualmente os arquivos de configuração ficam salvos em ~/.local/share/SuperFeed/ no Linux e %LOCALAPPDATA%\SuperFeed\ no windows, e as medias da pasta media/ ainda não são 100% sincronizadas com as mudanças do banco de dados, mudar um feed de nome ou remover um feed não modifica as imagens baixadas, ou seja, mudar um feed de nome faz todos os artigos perderem as imagens de thumb, e remover um feed pela interfaça mantem o media/ do feed, o que oculpa espaço inútil.
 Adicionar um vídeo único do Youtube cria um novo feed sintético "youtube". O feed do Youtube só disponibiliza os últimos 15 vídeos dos canais/playlists, então quero que essa função de vídeos únicos também possa servir para adicionar vídeos aintigos de feeds ja existentes.

## Python vs Rust
 Fiz o programa todo em QML e Python, boa parte do codigo foi eu que digitei, com ajudas pontuais de alguns tipos de IA/LLMs que foram conferidos por mim, porém os binários para Windows e Linux foram compilados em Rust, eu não consegui fazer um binário em Python que não houvese bugs, então pedi para o OpenCode recriar o app em Rust, nunca mexi com Rust, mas pelo menos os binários finais funcionam, então por enquanto vai continuar assim.

:)
