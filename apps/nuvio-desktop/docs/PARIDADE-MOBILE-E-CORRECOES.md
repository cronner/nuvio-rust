# Auditoria NuvioMobile (`cmp-rewrite`) x NuvioDesktop-Rust e Correções

Documento de comparação tela a tela com `/home/onomed/Downloads/NuvioMobile-cmp-rewrite` e registro das correções aplicadas no Android, Windows e Linux.

---

## 1. Sobre rodar o `NuvioMobile-cmp-rewrite` em HTML

O projeto `/home/onomed/Downloads/NuvioMobile-cmp-rewrite` (`settings.gradle.kts` e `composeApp/build.gradle.kts`) possui módulos apenas para `:composeApp` (alvos `android` e `iosArm64` / `iosSimulatorArm64`), `:androidApp` e `:baselineprofile`, sem alvo `js` ou `wasmJs` configurado e com dependências nativas Android (`androidx.media3`, `mpv-android-lib`, `nuvio-libass`, `sherpa-onnx`, `okhttp3`). Por isso não é possível executá-lo diretamente como página HTML estática; toda a interface e comportamento foram auditados diretamente nos arquivos Kotlin Compose.

---

## 2. Comparativo por Tela (`NuvioMobile-cmp-rewrite` -> `NuvioDesktop-Rust`)

| Tela | Referência no `NuvioMobile-cmp-rewrite` | Situação no `NuvioDesktop-Rust` |
| --- | --- | --- |
| **Início (`HomeScreen.kt`)** | Carrossel Hero em 2 linhas de metadados (`Tipo • Gênero • Duração`, pílula `[classificação \| status] • IMDb • idioma`), clique direto sem botão "Ver Detalhes", Continuar Assistindo (`card`/`poster`), pastas de Coleções com capa/logo/emoji/GIF de foco e fileiras de catálogos. | Paridade aplicada no Hero, Continuar Assistindo, Coleções sincronizadas via `sync_push_collections` / `sync_pull_collections` e trava de 1 GIF ativo no desktop / 2 no celular para conter RAM. |
| **Busca (`SearchScreen.kt`)** | Título dinâmico (`Buscar` no topo -> `Descobrir` ao rolar), campo fixo com botão limpar, histórico de buscas recentes com remoção individual, filtros em pílula (`Tipo`, `Catálogo`, `Gênero`) e rolagem infinita. | Paridade completa em `#tab-search` e `#discover-section`, dropdowns customizados arredondados (`.nv-dropdown-menu`), e atualização dinâmica do título `Busca` -> `Descobrir` ao rolar sem termo digitado. |
| **Detalhes (`MetaDetailsScreen.kt`)** | Fundo em parallax com degradê lateral/inferior, logo com fallback para título, sinopse retrátil acima de 4 linhas, ações `[Assistir]`, `[+]` e `[⋯]` (`Assistido`, `Aleatório`, `Trailer`), seções reordenáveis (`detail-layout.js`), episódios em lista horizontal/vertical. | Paridade completa em `renderDetailsScreen()` e `detail-layout.js`. |
| **Biblioteca (`LibraryScreen.kt`)** | Abas `Salvo`, `Nuvem` e `Seguindo`, chips de filtro em modal bottom-sheet, prateleiras por status (`Assistindo`, `Para assistir`, `Em espera`, `Concluído`) e botão `>` "ver todos", mantendo modo `Clássico` opcional no PC. | Padrão `"mobile"` no PC/Android com alternância instantânea para `"classic"` via `#btn-library-style` e `#set-library-style`. |
| **Fontes (`StreamsScreen.kt`)** | Cabeçalho com arte/título em 40% do topo no celular, botão retomar, pílulas por addon, grupos com indicador individual de busca e cartões limpos com tamanho e flags. | Layout espelhado para celular e painel lateral translúcido no PC. |
| **Player (`PlayerControls.kt` + `SubtitleStylePanel.kt`)** | Abertura automática em paisagem (`SENSOR_LANDSCAPE`), restauração de orientação ao sair, PiP nativo, gestos touch (toque simples chrome, duplo ±10s, pressionar 2x, arraste horizontal busca, verticais brilho/volume), bloqueio de toque, pausa com metadados e painel de Estilo de Legenda (Negrito, Fonte, Tamanho, Cores, Contorno, Sombra, Altura, Auto Sync). | Corrigido Android `Activity` via `window.with_webview().jni_handle()`, PiP nativo + mini-player fallback multiplataforma, aba dedicada **Estilo** dentro do modal de legendas em todas as plataformas e `sub-ass-override` ativo no `libmpv` (Linux/Windows). |
| **Configurações (`SettingsScreen.kt`)** | Painéis agrupados, cards retráteis fechados por padrão para Simkl e MDBList, seletores no estilo visual do app, seção de sistema/diagnóstico e atualizador. | Cards `.tracker-card` iniciam fechados (`startOpen = false`) e seletores de Ajustes usam `.nv-dropdown-menu` com alinhamento à direita. |

---

## 3. Bugs Encontrados e Corrigidos

### 3.1 Orientação travada em retrato e PiP inoperante no Android (`src/lib.rs`, `.github/workflows/android-apk.yml`)
- **Causa:** `player_set_orientation` e `player_enter_pip` usavam `ndk_context::android_context().context()`. No `tao` (`ndk_glue.rs`), esse ponteiro é o `ApplicationContext`, não a `Activity`. Chamar `setRequestedOrientation` e `enterPictureInPictureMode` nele gerava `NoSuchMethodError` silencioso em Java e ainda retornava `Ok(true)`.
- **Correção:** Ambos os comandos viraram `async fn` usando `window.with_webview(|wv| wv.jni_handle().exec(|env, activity, _| ...))`, executando diretamente na `Activity` real na UI thread do Android e retornando o booleano real de sucesso.
- **Comportamento:** Fora do player o manifest usa `screenOrientation="unspecified"` (mantendo o app vertical quando o bloqueio do sistema está ativo); ao abrir o vídeo entra em `SENSOR_LANDSCAPE` (`6`), o botão de girar/tela cheia alterna entre paisagem e retrato e ao fechar o player restaura `unspecified` (`-1`). No PiP, quando `player_enter_pip` falha ou está no desktop, entra automaticamente no mini-player flutuante dentro do app (`enterMiniPlayer()`).

### 3.2 Erro no WebView antes de começar a tocar ("reference webview") e abertura indevida do overlay de abertura
- **Causa:** Ao recriar/desmontar o `<video>` HTML5 em `teardownWebviewVideo()`, eventos assíncronos de erro do elemento antigo ou erros transitórios antes do primeiro frame podiam gravar `playbackErrorMessage`, e qualquer buffering durante o filme (`waiting`) reexibia o `#openingOverlay` em tela cheia bloqueando todos os botões centrais (Pausar/Play, Legendas, etc.).
- **Correção:** Adicionada guarda `videoDisposed` por instância do `<video>`, limpeza de `playbackErrorMessage` quando `loadedmetadata`/`loadeddata`/`canplay`/`playing` dispara e controle via `ctx.hadFirstFrame` para que o buffering pós-início use apenas o spinner discreto sem ocultar os controles.

### 3.3 Botões de Voltar e Pausar / Controles Touch (`app.js`, `controls.js`)
- **Causa:** `previousTab` escalar criava ciclos (por exemplo `details` <-> `person`) ao voltar; modais internos do player (`iframeModalOpen`) não eram fechados antes do player no botão voltar do Android; e em `controls.js`, `isControlsSurfaceEvent()` retornava `false` sempre que `state.controlsVisible` fosse `false`, fazendo o reconhecedor de gestos capturar toques em botões de `#openingOverlay` (`#openingBackButton`, `#openingFullscreenButton`) e `#playbackErrorAction`.
- **Correção:** Implementada pilha real `navHistory` (`navigateBackTab()`), suporte a `Escape`/`GoBack`/`BrowserBack` no iframe e priorização de `.opening-actions`, `.playback-error`, `.touch-locked-overlay` e botões em `isControlsSurfaceEvent()`.

### 3.4 Legenda em Negrito e Estilo completo dentro do Player (Linux, Windows e Android)
- **Desktop (`src/player.rs`):** `sub-ass-override` estava fixado em `"no"`, anulando `sub-bold`, `sub-font-size`, `sub-color`, `sub-border-color`, `sub-back-color` e `sub-shadow-offset` em faixas ASS/SSA. Agora usa `"force"` quando há estilo customizado (negrito, cores, tamanho, fonte ou sem contorno) e `"yes"` no padrão, além de restaurar `sub-font` para `"JetBrains Sans"` ao voltar à fonte padrão.
- **Player UI (`controls.html`, `controls.css`, `controls.js`, `app.js`):** O painel **Estilo** (`#subtitleStyleRail`) agora permanece sempre visível mesmo antes de selecionar faixa e ganhou botões de aba **Faixas** | **Estilo** no cabeçalho de `#subtitleModal` para acesso direto em telas pequenas/touch a **Negrito**, **Fonte**, **Tamanho**, **Cores**, **Contorno**, **Fundo**, **Sombra**, **Altura** e **Auto Sync**.
