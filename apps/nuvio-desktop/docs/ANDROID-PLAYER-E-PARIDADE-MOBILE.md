# Player Android + paridade com o NuvioMobile (`cmp-rewrite`)

Documento das mudanças feitas nesta sessão no **Nuvio Desktop (Rust/Tauri)**, com foco na
versão Android e no que foi trazido da referência **NuvioMobile (Kotlin/Compose Multiplatform)**.

---

## 1. Bugs relatados e a causa de cada um

### 1.1 Player nunca ficava estendido / celular não virava

**Causa:** o workflow `.github/workflows/android-apk.yml` injetava
`android:screenOrientation="portrait"` na `MainActivity` gerada pelo Tauri. Isso travava a
Activity inteira em retrato — o player, o app, tudo.

**Correção:**
- `android:screenOrientation="fullSensor"` → a tela acompanha a rotação do celular.
- `android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|keyboardHidden|uiMode|density|keyboard|navigation"`
  → a Activity **não é recriada** ao girar. Sem isso, girar destruía o WebView e o vídeo
  (o player "fechava" sozinho ao virar o celular).
- `android:supportsPictureInPicture="true"` + `android:resizeableActivity="true"`.
- O JS agora pede `screen.orientation.lock('landscape')` ao abrir o player e solta no fechar
  (quando a WebView suporta). Onde não suporta, a rotação manual funciona por causa do
  `fullSensor`.

### 1.2 Botões de voltar não funcionavam (tinha que fechar o app)

**Causa raiz:** `getWebviewVideoEl()` e `teardownWebviewVideo()` estavam declaradas **dentro**
do bloco `try` do `requestAnimationFrame(async () => { ... })` em `startInAppPlayback()`.
O código era sintaticamente válido (por isso nunca apareceu erro no build), mas essas funções
ficavam presas ao escopo daquele bloco. Resultado: `closeEmbeddedPlayer()` chamava
`teardownWebviewVideo()` → **ReferenceError** e o player nunca fechava. O mesmo valia para
`mountWebviewHtml5Player()`. É exatamente o "erro de reference" visto no celular.

**Correção:** todo o bloco de helpers do player (`getWebviewVideoEl`, `teardownWebviewVideo`,
`mountWebviewHtml5Player` e os novos helpers Android) foi movido para o escopo global do
`app.js`. O fluxo `player_play` → `if (mode === ...)` ficou contíguo, como deveria ser.

### 1.3 Botão voltar do sistema (gesto/botão físico)

**Causa:** o app registrava `core.addPluginListener('app', 'back-button', ...)`, que não é a
API do Tauri v2. O Tauri 2.9+ expõe `app.onBackButtonPress(handler)`.

**Correção:** `registerAndroidBackButton()` usa `window.__TAURI__.app.onBackButtonPress`
e só cai para `addPluginListener` (tentando `back-button` e `backButton`) se a API nova não
existir. A navegação resultado continua em `handleBackNavigation()` (fecha modais, sai do
player, sai de detalhes, volta de configurações, fecha o mini player).

### 1.4 Botão de ajustes do player

Não existia um ajuste **dentro** do player no Android (o player webview só tinha os selects de
áudio/legenda/velocidade). Foi criado o botão ⚙ no topo do player, abrindo o painel
**Ajustes do player** (ver 1.5 e 1.6).

### 1.5 Legendas dentro do player (com negrito)

O Android usa o player HTML5 do WebView (libmpv só existe no desktop), e o WebView **não**
tinha nenhuma renderização de legenda — as legendas de addon eram aplicadas por comandos do
mpv, que no Android são inócuas.

**Agora:** ao escolher uma legenda de addon no seletor do player, as falas são carregadas por
`player_load_subtitle_cues` e desenhadas numa camada própria (`#player-subtitle-overlay`)
respeitando o estilo salvo:

- **negrito** (o pedido principal),
- tamanho da fonte,
- cor do texto, cor do contorno e fundo,
- contorno/sombra,
- deslocamento vertical,
- atraso de legenda já existente (`subtitleDelayMs`).

O painel de ajustes do player permite ligar/desligar **negrito** e aumentar/diminuir o
tamanho na hora; o valor é salvo em `subtitle_style` (mesma preferência da tela
Ajustes → Reprodução → Legendas).

### 1.6 PiP (mini player)

O WebView do Android não implementa `video.requestPictureInPicture()`; PiP nativo exige a
Activity (`enterPictureInPictureMode`), que não é exposta pelo Tauri em Rust.

Implementado o equivalente funcional **dentro do app**: o botão de PiP transforma o player numa
janela flutuante no canto (o vídeo continua tocando e você navega no app), com
**⤢ expandir** e **× fechar**. O botão voltar do Android sai do mini player e volta ao player
normal.

O manifest já vai com `supportsPictureInPicture="true"`, então um PiP nativo pode ser ligado
depois sem mexer no build.

### 1.7 Tela cheia

`btn-player-fullscreen` chamava `window_toggle_fullscreen` (comando de janela do desktop), que
no Android não faz nada. No celular ele agora gira para o modo estendido (e tenta fullscreen da
WebView).

---

### 1.8 Girar a tela de verdade + layout em paisagem (Android)

O botão **Girar** não funcionava de fato por dois motivos independentes:

1. **`screen.orientation.lock()` não existe no WebView do Android.** Nada acontecia ao tocar em Girar.
   Solução: comando novo `player_set_orientation` que chama `Activity.setRequestedOrientation`
   via JNI (`jni` + `ndk-context`, já eram dependências), sempre na thread principal:
   `landscape` → `SCREEN_ORIENTATION_SENSOR_LANDSCAPE` (6), `portrait` → 7, `auto` → 4 (sensor).
   O JS usa esse comando primeiro e só cai no `requestFullscreen` se ele responder `false`
   (desktop). Ao fechar o player volta para `auto`.
2. **O layout do celular só valia até 720 px de largura.** Com o aparelho deitado (ex.: 850×390 CSS px)
   o player caía no layout de desktop: barra superior de 56 px, barra inferior de 88 px, selects grandes
   — a tela ficava espremida/cortada. Agora o bloco mobile também casa com
   `(hover: none) and (pointer: coarse)`, ou seja, celular/tablet em **qualquer orientação**, e há um
   bloco específico de paisagem: barras em gradiente sobre o vídeo, botões de 44/58 px, selects
   compactos e `object-fit: contain` no vídeo.

### 1.9 PiP de verdade (janela do Android, fora do app)

O botão de PiP só ativava o **mini player dentro do app** (`miniPlayerActive`), que continua dentro do Nuvio.
Agora, no Android, o botão chama `player_enter_pip`, que entra no **Picture-in-Picture do sistema** via JNI:

- API 26+: monta `PictureInPictureParams` com proporção **16:9** (`android.util.Rational`) e chama
  `enterPictureInPictureMode(params)`.
- API 24/25 (ou se o builder falhar): cai no método antigo sem parâmetros.
- Tudo na thread principal; exceções JNI são limpas para não travar a próxima chamada.
- Manifest: `supportsPictureInPicture` + `resizeableActivity` (já vinham do 0.1.0).

Quando o WebView encolhe para a janela do PiP, o JS adiciona `.pip-mode` no `player-shell`: barras,
botões centrais, painel ⚙ e legendas somem e o vídeo ocupa a janela inteira (`object-fit: contain`).
No desktop o comando responde `false` e o mini player interno continua sendo usado.

## 2.7 Página de streams no celular (layout do print do NuvioMobile)

A tela de streams do celular segue agora o desenho do NuvioMobile:

- **Full screen**: com `body.streams-screen-open` (já existia) a barra de navegação inferior
  (`#desktop-sidebar`) some no celular — a tela tem só o botão voltar, como no app original.
- **Hero**: arte do episódio nos 40% do topo com `opacity: 0.94` e degradê para o preto; por cima
  entram o kicker (`T1 E1`), o título do episódio (34 px) e o nome da série. Sem arte, fundo preto.
- **Retomar**: pílula com o tempo no formato do mobile (`0:13`, sem zero à esquerda).
- **Filtros**: botão de atualizar + pílulas por addon, com a ativa branca e texto preto.
- **Grupos**: cabeçalho do addon em 17 px com “Buscando…” à direita; o aviso global “Buscando nos
  addons…” some no celular e as linhas de scraper duplicadas são filtradas (mesmo nome do addon).
- **Cards**: fundo levemente elevado, raio 18, título 20 px e cada linha da descrição do addon em
  14,5 px (é o que traz `1418`, `T01 EP01`, emojis de torrent etc.); o chip `TAMANHO …` fica no rodapé
  do card. A linha de provider dentro do card saiu — o addon já é o cabeçalho do grupo.
- Scrollbar do painel escondido (no Android já não aparece, mas em tablet/WebView aparecia).

A barra “Áudio de outra fonte” (recurso de desktop) também fica oculta em largura de celular.

## 2. Arquivos alterados

| Arquivo | O que mudou |
| --- | --- |
| `.github/workflows/android-apk.yml` | manifest: `portrait` → `fullSensor`, `configChanges`, `supportsPictureInPicture`, `resizeableActivity` + checagens no CI |
| `apps/nuvio-desktop/ui/index.html` | botões ⚙ (ajustes) e PiP no player, camada de legenda, controles do mini player, painel de ajustes |
| `apps/nuvio-desktop/ui/app.js` | helpers Android (orientação, legenda estilizada, mini player, ajustes), correção do escopo do player, API nova do voltar, botão tela cheia, versão em Ajustes |
| `apps/nuvio-desktop/ui/styles.css` | estilos da legenda, do painel de ajustes, dos botões do player e do mini player, coleções/GIFs/perfis |
| `apps/nuvio-desktop/ui/collections.js` | formato dos cards, GIF da pasta animando sozinho no celular, crossfade das capas, fontes TMDB e diagnóstico de falhas |
| `apps/nuvio-desktop/src/services.rs` + `crates/nuvio-integrations/src/tmdb.rs` | comando `tmdb_folder_items` e `TmdbClient::get` |
| `apps/nuvio-desktop/src/player.rs` | `audio-add` do mpv para tocar o vídeo de uma fonte com o áudio de outra |
| `apps/nuvio-desktop/src/lib.rs` (`player_set_orientation`) | gira a Activity no Android via JNI |
| `apps/nuvio-desktop/src/lib.rs` | idiomas principal/secundário, modo noturno, SDH e `audio_url` no `player_play` |
| `apps/nuvio-desktop/ui/detail-layout.js` | ordem/visibilidade das seções da tela de detalhes e estilo dos episódios (lista/horizontal) |
| `apps/nuvio-desktop/ui/library-status.js` | status nativos da biblioteca, seções, troca de seção e espelhamento no Simkl |
| `apps/nuvio-desktop/src/lib.rs` | comandos `library_status_map` / `set_library_status` (KV por perfil) |
| `apps/nuvio-desktop/ui/app.js` / `index.html` | detalhes montados por seções configuráveis, toggle Lista/Cards, grupo “Tela de detalhes” em Layout |
| `apps/nuvio-desktop/ui/index.html` | painel do player + linha "Versão" em Rede & Sistema |
| `apps/nuvio-desktop/src/lib.rs` | `get_diagnostics` passa a devolver a versão do app (`CARGO_PKG_VERSION`) |
| `apps/nuvio-desktop/docs/ANDROID-PLAYER-E-PARIDADE-MOBILE.md` | este documento |

---

## 2.1 Coleções, GIFs (coleção e perfil), versão e animações

### Como o NuvioMobile faz

- **Coleções** (`features/collection`): cada pasta tem `focusGifUrl`, `focusGifEnabled`,
  `mobileFocusGifEnabled`, `tileShape` (`poster`/`landscape`/`square`), `coverEmoji` e
  `titleLogoUrl`.
- **GIF da coleção**: em `HomeCollectionRowSection.collectionFolderCardImageUrl()` o
  `focusGifUrl` **é a imagem do card** no mobile (não é só um efeito de hover). A animação só
  roda com `LocalScreenActive` (tela visível) e `mobileFocusGifEnabled` ligado; a mídia remota
  é carregada pelo Coil (que tem `coil-gif` — toca GIF e WebP animado — e também aceita
  `.mp4`/`.webm`). As capas entram com crossfade.
- **GIF de perfil**: `AsyncImage` do Coil com `coil-gif`; o avatar é só uma URL, então GIF/WebP
  animado roda normalmente. O fundo de perfil (`ProfileBackgroundPicker`) usa `ImageRequest`
  com `crossfade`.
- **Versão**: `AboutSettingsPage` mostra o formato `versão (build)` a partir de
  `AppVersionConfig.VERSION_NAME` e `VERSION_CODE`.
- **Animações**: `animateDpAsState` (elevação do card ao arrastar), `AnimatedVisibility`
  (perfis/PIN), `PosterNavigationMotion`/`PosterNavigationTransition` (transição compartilhada
  pôster → detalhe), `NuvioCardDepth` (borda/elevação) e crossfade de imagens.

### O que foi portado para o seu Nuvio

1. **Formato dos cards**: `collectionTileShape` tratava `poster` como landscape; agora
   `poster`/`portrait` → retrato (2:3), `square` → 1:1 e `landscape` → 16:9, igual ao mobile.
2. **GIF da pasta no celular**: respeita `mobileFocusGifEnabled` e o GIF passa a ser a imagem
   do card, tocando **sozinho** quando o card entra na tela (`IntersectionObserver`, 35%) e
   pausando ao sair. No desktop continua no hover, como antes. Com
   `prefers-reduced-motion` ligado nada anima.
3. **Crossfade**: capa e GIF entram com fade suave (equivalente ao crossfade do Coil), e o
   card tem `press scale` + easing `cubic-bezier(.22, 1, .36, 1)`.
4. **GIFs de perfil**: avatares de perfil já rodavam porque são `<img>` (GIF/WebP animado);
   ganharam entrada suave e anel no perfil ativo do seletor.
5. **Versão**: `get_diagnostics` devolve `version` e **Ajustes → Rede & Sistema** mostra
   `Versão v0.0.9`, o equivalente ao About do mobile (`nome + build`).
6. **Suavidade**: scroll horizontal suave nas prateleiras, `scroll-behavior`, easing único e
   respeito a `prefers-reduced-motion` em todas as animações novas.

### O que ficou de fora (do mobile)

- **Fundo de perfil animado** (`ProfileBackgroundPicker`): o seu app não tem catálogo de
  fundos de perfil; é o próximo passo natural para GIFs de perfil.
- **Editor de coleções** com arrastar + elevação (`CollectionEditorScreen`).
- **Transição compartilhada pôster → detalhe** (`PosterNavigationTransition`).

---

## 2.2 Tela de detalhes configurável (seções + lista/horizontal)

### Como o NuvioMobile faz

- `MetaScreenSectionKey` define as seções da tela de detalhes: **ACTIONS, OVERVIEW,
  PRODUCTION, CAST, COMMENTS, TRAILERS, EPISODES, DETAILS, COLLECTION, MORE_LIKE_THIS**.
- `MetaScreenSettingsRepository` guarda, para cada seção, `enabled` + `order` (+ `tabGroup`),
  e a tela de configuração é `MetaScreenSettingsPage` (Ajustes → Layout → **Tela de detalhes**),
  com lista reordenável (arrastar) e visibilidade por seção, além de “Restaurar padrão”.
- `MetaEpisodeCardStyle` alterna os episódios entre **Horizontal** (cartões com miniatura) e
  **List** (linhas compactas). O padrão do mobile é `Horizontal`.

### O que foi portado

- Novo arquivo `ui/detail-layout.js` com as definições das seções, a ordem/visibilidade salvas
  e a renderização do corpo da tela de detalhes na ordem configurada (`orderedDetailHtml`).
  Seções vazias continuam sendo puladas automaticamente.
- **Ajustes → Layout → Tela de detalhes** (novo grupo) com:
  - **Estilo dos episódios**: `Horizontal` / `Lista` (segmented);
  - **Seções da tela de detalhes**: lista numerada com ↑/↓, olho para mostrar/ocultar e
    **Restaurar padrão**. Ações e Visão geral ficam fixas no topo (são o cabeçalho), como no
    mobile, onde elas também não entram no modo de abas.
- **Atalho na própria tela de detalhes**: botão `Lista`/`Cards` na barra de episódios, ao lado
  de “Ordenar”, que alterna na hora e já grava a preferência.
- **Persistência** em `DesktopSettings` (`src/lib.rs`): `detail_sections` (ordem),
  `detail_hidden_sections` (ocultas) e `episode_card_style` (`horizontal`/`list`), com defaults
  que preservam o comportamento atual.
- **CSS**: `.nv-segment`, `.nv-order-list`/`.nv-order-row` e `.episodes-grid.is-list`
  (linhas com miniatura à esquerda, ou só a etiqueta T1 E1 quando não há imagem).

### Comentários (COMMENTS) — não implementado

O NuvioMobile tem uma seção de **comentários** (Simkl/Trakt). Este app não tem provedor de
comentários nem comando de reviews no Rust, então a seção não aparece. Para ter paridade seria
necessário um comando novo (ex.: reviews do TMDB) + a seção no `detail-layout.js`.

---

## 2.3 Biblioteca nativa com status + sincronização de rastreamento

### O problema

A Biblioteca era uma lista plana (“Salvo”) organizada por Filmes/Séries. Não havia como marcar um
título como **planejando assistir / assistindo / concluído / em espera / cancelado**, nem mover
entre essas seções (só remover), e terminar um título não movia nada nos serviços conectados.

### O que foi implementado

**Status nativos da biblioteca** (`ui/library-status.js` + Rust):

- Cinco estados: `planned` (Planejando assistir), `watching` (Assistindo), `completed` (Concluído),
  `on_hold` (Em espera), `dropped` (Cancelado).
- Persistidos no KV local, **por perfil**, em `library_status` (mapa JSON `content_id|type → status`)
  via novos comandos `library_status_map` e `set_library_status` — sem depender do schema do
  servidor da conta e funcionando offline.
- A Biblioteca (“Salvo”) agora mostra **seções por status**, com bolinha colorida e contador;
  “Assistindo” só aparece quando existe algo assistindo.
- **Mover entre seções**: no menu de contexto do card (clique direito / toque longo) há um seletor
  “Seção” com os cinco estados; a mudança vale na hora e também é enviada aos serviços conectados.
- **Adicionar à biblioteca** entra como “Planejando assistir”; remover limpa o status.

**Transições automáticas:**

- Começou a reproduzir um título que está na biblioteca → vai para **Assistindo** (se estava em
  Planejando/Em espera).
- Terminou um **filme** no player (`ended`) → vai para **Concluído**.
- Marcou como assistido (filme ou série inteira, sem episódio) → **Concluído**.
  Séries não concluem a cada episódio, só quando você marca o título inteiro.

**Sincronização com rastreamento:**

- Toda mudança de status é espelhada no **Simkl** (`library_add` com `to` =
  `plantowatch` / `watching` / `completed` / `hold` / `dropped`), seguida de `sync`.
  Mapa: planned→plantowatch, watching→watching, completed→completed, on_hold→hold, dropped→dropped.
- Ao adicionar um título no Simkl como fonte de biblioteca, continua entrando como `plantowatch`.

### Limitações

- **Trakt não existe neste app** (só Simkl e MDBList foram implementados no código). Onde houver
  um cliente Trakt, o mesmo `pushLibraryStatusToTrackers` é o ponto de extensão.
- **MDBList** continua agrupado por tipo (o MDBList trabalha com listas, não com status).
- O status nativo não é enviado ao servidor da conta (Supabase) — fica local por perfil. Se quiser
  status sincronizados entre dispositivos, é preciso uma coluna/tabela no servidor.

---

## 2.4 Pastas de coleção: fontes TMDB e diagnóstico de falhas

### Causa das pastas que “não abriam”

`resolveCollectionSources()` só aceitava `provider === 'addon'` e descartava todo o resto em
silêncio. Pastas criadas com fontes **TMDB** (o editor do NuvioMobile oferece presets TMDB) ou
com addon desativado/catálogo renomeado abriam um toast “Nenhum catálogo de addon ativo nesta
pasta” e nada mais — a pasta parecia quebrada.

### O que foi feito

- **Fontes TMDB**: novo comando `tmdb_folder_items` (`src/services.rs`) + `TmdbClient::get()`
  (`crates/nuvio-integrations/src/tmdb.rs`). Suporta `TmdbCollectionSourceType`:
  - `COLLECTION` → `/collection/{id}` (partes da coleção)
  - `LIST` → `/list/{id}`
  - `PERSON` → `/discover/{movie,tv}?with_cast=`
  - `DIRECTOR` → `/discover/...?with_crew=`
  - `COMPANY` → `/discover/movie?with_companies=`
  - `NETWORK` → `/discover/tv?with_networks=`
  - `DISCOVER` → `/discover/{movie,tv}` com `sort_by`, gênero e ano
  - Paginação: `skip` vira `page` (20 por página) e o “Carregar mais” funciona igual aos addons.
- **Chips de fonte no cabeçalho da pasta**: nome de cada addon “•” avisos em amarelo
  (`addon X não está ativo`, `catálogo Y não existe em Z`, `Trakt ainda não é suportado`).
- **Nenhuma pasta morre em silêncio**: com zero fontes a própria página abre e diz o motivo;
  se uma fonte falha, os títulos das outras aparecem e o erro fica listado no rodapé.
- **Cabeçalho com capa**: se a pasta tem `coverImageUrl`/`heroBackdropUrl`, a capa entra como
  fundo do topo da página com scrim (antes a página era só título + grade).

### Ainda não feito

- **Trakt** como fonte de pasta (não existe cliente Trakt no app).
- **Modos de visualização** do mobile (`TABBED_GRID`, `ROWS`, `FOLLOW_LAYOUT`) na pasta.

---

## 2.5 Reprodução → Áudio e Legendas (paridade com o NuvioMobile)

O que antes era um grupo único “Player & idiomas” com dois campos de texto livre virou três
grupos dentro de **Reprodução**, seguindo `PlaybackAudioSettings.kt` e
`PlaybackSubtitleSettings.kt` do mobile:

**Player** — player externo, overlay de pausa, cartão de próximo episódio, segurar para
acelerar, velocidade ao segurar, caminho do player externo.

**Áudio**

| Ajuste | Chave salva | O que faz no mpv |
| --- | --- | --- |
| Idioma preferido de áudio | `preferred_audio_lang` | `alang` (lista de prioridade) |
| Idioma secundário de áudio | `secondary_preferred_audio_lang` | entra depois do principal no `alang` |
| Modo noturno (Baixo/Médio/Alto) | `night_mode` | `--af=dynaudnorm=…` (normaliza volume) |

**Legendas**

| Ajuste | Chave salva | O que faz no mpv |
| --- | --- | --- |
| Idioma preferido de legenda | `preferred_sub_lang` | `slang` |
| Idioma secundário de legenda | `secondary_preferred_sub_lang` | entra depois no `slang` |
| Selecionar legenda automaticamente | `auto_subtitle_select` | desligado → `--sub-auto=no` |
| Remover marcações SDH | `subtitle_strip_sdh` | `--sub-filter-sdh` |

As opções **Padrão**, **Idioma do dispositivo**, **Original**, **Nenhuma** e **Apenas forçadas**
são traduzidas antes de salvar: “dispositivo” vira o idioma do sistema, “original/forçadas/nenhuma”
viram lista vazia (o mpv escolhe sozinho). Valores antigos como `por` ou `pt-br` continuam válidos
e aparecem selecionados; se algum código desconhecido estiver salvo, ele é adicionado ao select em
vez de sumir.

---

## 2.6 Áudio de outra fonte (vídeo 4K de um provedor + áudio pt-BR de outro)

**Dá sim — no desktop.** O player integrado é libmpv, que toca o vídeo de um arquivo/stream e
adiciona a trilha de áudio de outro com o comando `audio-add`. Não existe muxing/remux: o mpv
mantém dois demuxers abertos e usa o áudio do segundo. É a mesma técnica do `--audio-file` do mpv.

Como usar: na tela de streams, escolha **“Áudio de outra fonte”** acima da lista (aparece quando
há 2+ streams com URL, e some no Android), selecione a stream cujo áudio você quer, e clique no
card da stream de vídeo. A chamada ao backend vai com dois campos:

```jsonc
{ "url": "https://provedor-a/filme-4k.m3u8", "audioUrl": "https://provedor-b/filme-720p-ptbr.mkv" }
```

No Rust, `player_play` recebe `audio_url`, e `PlayerInner::play` roda:

```rust
mpv_cmd(&api, handle, &["loadfile", url, "replace"])?;
if let Some(audio) = audio_url { mpv_cmd(&api, handle, &["audio-add", audio, "select"])?; }
```

**Limites reais dessa abordagem**

- **Só desktop.** No Android o player é HTML5 no WebView: sincronizar dois `<video>` por JS seria
  instável e o ExoPlayer não aceita faixa de áudio de outra URL em HLS sem remux. Fica de fora.
- Precisa que a segunda fonte tenha **áudio em faixa separável** (mkv/mp4 ou HLS com áudio) e que
  as duas tenham a **mesma duração/edição**; se uma for o corte de cinema e a outra o estendido, o
  áudio desalinha (dá para corrigir com o atraso de legenda/áudio do player, mas manualmente).
- O player externo (`external_player_enabled`) ignora `audioUrl` — só o integrado suporta.
- Drift de timestamp entre os dois demuxers pode aparecer em seeks longos; o mpv recompensa, mas
  não é perfeito.

---

## 3. Como testar

### No CI (recomendado)

1. Commit + push em `main` (ou rode o workflow `Build Android APK` manualmente).
2. Instale `dist-apk/Nuvio-Android-arm64.apk`.

Checklist no celular:

1. Abrir um filme → o player deve entrar em paisagem; virar o celular deve funcionar sem
   perder o vídeo.
2. Botão **voltar** (do app e do sistema) dentro do player → volta para a tela anterior.
3. ⚙ → **Legenda em negrito** ligado; escolher uma legenda de addon no seletor do topo →
   as falas aparecem em negrito.
4. ⚙ → **Girar** e **Mini player (PiP)**.
5. Gesto/botão voltar com o mini player aberto → volta ao player normal.

### Localmente

Precisa de Android SDK + NDK 27 e das 4 targets Rust do Android; o procedimento é o mesmo do
workflow (`cargo tauri android init --ci`, depois os patches de manifest, depois
`cargo tauri android build --apk`). Sem SDK instalado não é possível gerar o APK aqui.

---

## 4. Sobre "rodar o NuvioMobile em HTML"

Não é possível: o projeto `NuvioMobile-cmp-rewrite` só compila para **Android e iOS**
(`androidTarget`/`iosArm64`/`iosSimulatorArm64` no `composeApp/build.gradle.kts`). Não existe
target `js`/`wasmJs`/`jvm`. O player móvel depende de ExoPlayer/media3, libmpv, libass e
código nativo Android/iOS — um build web exigiria reescrever o player inteiro.

O que foi feito no lugar:

- a **UI real deste repositório** (que é HTML) foi executada num navegador com a API do Tauri
  simulada, para revisar tela inicial, busca, detalhes, player e configurações e validar as
  correções acima;
- as telas do app móvel foram levantadas direto do código Kotlin (inventário abaixo).

---

## 5. Inventário do NuvioMobile (`cmp-rewrite`) x este projeto

| Tela / área | NuvioMobile | Nuvio Rust | Situação |
| --- | --- | --- | --- |
| Início | `HomeScreen` + `HomeHeroSection`, prateleiras por addon, Coleções, Continuar Assistindo, shuffle de episódios | hero + prateleiras + continuar assistindo + coleções | equivalente |
| Busca | `SearchScreen` + catálogos de descoberta + histórico | busca + descoberta + buscas recentes | equivalente |
| Detalhes | `MetaDetailsScreen` (cast, trailers, comentários, temporadas, avaliações por episódio, pessoa) | detalhes com elenco, temporadas, trailers e rastreamento | equivalente |
| Player | `PlayerScreen` + overlays, faixas, estilo de legenda, PiP, gestos (brilho/volume), capítulos, pular abertura | player mpv no desktop; **WebView no Android** | Android agora com legenda estilizada + negrito, painel de ajustes, mini player/PiP e rotação |
| Configurações | ~20 páginas (`SettingsRootPage`, Homescreen, MetaScreen, ContinueWatching, Layout, NavBar, Appearance, Playback, SubtitleAppearance, Streams, Servers, Usenet, Debrid, Addons/Plugins, Integrations/Tracking, Notifications, Advanced, About, Licenses) | 11 seções (Conta, Aparência, Layout, Reprodução, Coleções, Addons, Plugins, Integrações, Rastreamento, Nuvio Cloud, Rede & Sistema) | base equivalente; **faltam** ajustes por tela (home/detalhes/continuar assistindo), painel completo de aparência de legenda e servidores de mídia (Plex/Emby/Jellyfin) |
| Servidores de mídia | `features/servers` (Jellyfin, Plex, Emby, Silo) | não | pendente |
| Usenet / Debrid | `features/usenet`, `features/debrid` | Debrid em integrações; usenet não | pendente |
| Downloads | `features/downloads` | só download de atualização do app | pendente |

### Próximos passos sugeridos (não implementados)

1. **PiP nativo** de verdade: pequeno plugin Kotlin/Tauri chamando
   `enterPictureInPictureMode()` na Activity (o manifest já está preparado).
2. **HLS no WebView**: o `<video>` do Android não toca `.m3u8` nativamente. É a causa mais
   provável de "erro no player que depois roda sozinho" em streams HLS — o caminho é embutir
   `hls.js` no `ui/` e usá-lo quando `video.canPlayType('application/vnd.apple.mpegurl')` for
   vazio.
3. Gestos de brilho/volume e painel de aparência de legenda completo (fonte, contorno, fundo)
   iguais ao `SubtitleStylePanel.kt`.
4. Ajustes por tela (`HomescreenSettingsPage`, `MetaScreenSettingsPage`,
   `ContinueWatchingSettingsPage`).

---

## 6. Limitações desta entrega

- Não há Android SDK/NDK nesta máquina: o APK **não foi compilado nem instalado** aqui. As
  mudanças de manifest foram validadas aplicando o script Python do workflow a um manifest de
  exemplo (XML válido, atributos corretos). O Rust foi validado com `cargo check -p nuvio-desktop`
  (passou).
- A UI foi validada no navegador com a API do Tauri simulada (abrir/fechar player, voltar,
  painel de ajustes, negrito/tamanho de legenda, atraso, mini player, cards de coleção com
  `poster`/`landscape`/`square`, GIF tocando sozinho, GIF desligado por
  `mobileFocusGifEnabled`, e a linha de versão em Rede & Sistema). O comportamento real de
  rotação, PiP e reprodução precisa ser conferido no aparelho.
