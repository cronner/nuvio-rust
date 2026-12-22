# Changelog

Alle vigtige ændringer i Nuvio-rust står her.
Formatet følger [Keep a Changelog](https://keepachangelog.com/da/1.1.0/).

## [2026.12.0] - 2026-12-22

Versionsnummeret følger nu datoen som Sharkord-klienten og Home Assistant.

### Ændret

- Versionsnumre bruger formatet `YYYY.M.PATCH`: første release i en måned
  ender på `.0`, og hver senere release i samme måned øger det sidste tal.
  Første dato-version er `2026.12.0`. Den forrige release var `0.1.13`.

## [0.1.13] - 2026-12-22

Opdateringer og forbedringer siden 0.1.12.

### Tilføjet

- Næste afsnit i afspilleren: en "Næste afsnit"-knap i kontrolbaren og et
  kort med næste afsnit, der kommer frem i de sidste 1 % af et afsnit (over
  60 s, officiel standardgrænse 99 %) og i fuldskærm, og som bliver stående,
  når afsnittet er slut. Kortet har officiel størrelse (292 px) med billede,
  "S1 E2 • titel" og en "Se"-knap. Et klik på knappen, kortet eller N
  (Shift+N) mens afsnittet spiller viser kortet med "Finder kilde…", mens der
  søges efter næste afsnits streams. En stream i samme binge group (samme
  udgivelse) starter efter en nedtælling på 3 s ("Afspiller via … om 3s…");
  ellers åbner streamlisten for næste afsnit. Et svip til højre (60 px)
  skjuler kortet for dette afsnit. Et afsnit, der ikke har haft premiere,
  viser "Ikke udsendt" og "Sendes <dato>". Kortet følger indstillingen
  `next_episode_enabled` (standard: til). Knappen vises, når næste afsnit har
  haft premiere.
- Set-markering på plakater: et hak i øverste højre hjørne af plakaten,
  når filmen eller serien er markeret som set.
- Nyt menupunkt "Fortsæt" i sidepanelet: en selvstændig side med alle titler,
  du er i gang med, i et fuldt grid. Fortsæt henter nu op til 300
  igangværende titler. Listen viste før højst 20 kort.
- Automatisk opdatering fra GitHub-repoet `cronner/nuvio-rust`: appen tjekker
  for en ny release ved opstart. Er der en ny version, viser den en bjælke
  øverst med "Opdater" og "Senere", og Indstillinger → Om viser status og
  knapper. Opdater henter exe'en, udskifter den og genstarter appen.
  `NUVIO_DISABLE_UPDATES=1` slår opdatering fra.

### Ændret

- UI'et er løftet til den moderne Nuvio-stil: JetBrains Sans overalt, officielle
  SVG-ikoner (10 s spring, lyd fra, hastighed, bogmærke, spinner m.m.),
  animerede hover-effekter på kort og knapper, runde knapper og pills i
  afspilleren, centrerede transportknapper, egen lydstyrke-bar med mute, lys
  tidslinje med buffer og menuer med ikoner og hvide valgte rækker. Sidebaren
  har fået et kontokort, som er en knap: et klik på det fører til login-siden
  for gæster og logger indloggede ud. Indstillinger → Konto har de samme
  handlinger som knapper.

### Rettet

- Synkronisering med Nuvio-kontoen henter nu hele set-historikken (alle
  sider à 900), ikke kun de første 250. Derefter bruges serverens
  delta-kursor, så ændringer og sletninger fra andre enheder kommer med.
  Fejlede set- og slette-kald gemmes som ventende og sendes igen ved næste
  synkronisering.
- Biblioteket hentes nu i sider à 500 ved opstart og login, og en tom
  serverliste rydder ikke længere lokale rester. Tilføjelser sendes med
  serverens felter (`name`, `poster_shape`, `added_at`, `imdb_rating` m.m.)
  i stedet for `title`, og ventende ændringer sendes igen.
- Cloud-addons hentes nu ved login og opstart, så en ny enhed får kontoens
  addons uden at åbne Addons-siden. Er cloud-listen tom, sendes de lokale
  addons op.
- "Fortsæt med at se" gemmer nu cloud-fremskridtene lokalt, så detaljesiden
  viser samme fortsæt-position efter genstart og på tværs af enheder.
  Sletninger fra andre enheder kommer med, når cloud-listen er komplet, og
  fejlede fremskridt-kald gemmes som ventende.
- Ved skift af Nuvio-konto ryddes lokale sync-data (set, bibliotek, fremskridt
  og addons), så de ikke følger med til en anden konto. En tom cloud-konto
  får lokale data sendt op første gang i stedet for at blive ryddet, og
  fejlede addon-kald gemmes som ventende.
- Kontrolbaren er ikke længere et separat vindue, der bliver hængende:
  den er nu et ejet vindue til hovedvinduet og er ikke altid øverst. Den
  følger vinduet under flytning og resize (bredde og bund kant for kant),
  skjules når hovedvinduet minimeres, og ligger ikke over andre programmer.
  Kontrolbaren skjules også, når et andet program er det aktive vindue, så
  den ikke ligger over andre vinduer. Den kommer frem igen, når afspilleren
  bliver aktiv igen (pauset, indlæser, åben menu eller ny aktivitet).
- Tastaturgenvejene i afspilleren (Space, piletaster, M, F, Esc) virker nu
  også, når kontrolbaren eller hovedvinduet har fokus, f.eks. efter brug af
  lydstyrken eller Alt+Tab tilbage til appen. Alt+F4 på kontrolbaren lukker
  nu hele appen i stedet for at skjule kontrolbaren, mens videoen fortsatte.
- Afspillerens kontroller forsvinder ikke længere under resize: musebevægelse
  over videoen samt flytning og størrelsesændring af vinduet viser
  kontrolbaren igen, mens videoen spiller, og videosurface følger vinduets
  klientstørrelse. Kontrolbarens rækker og knapper er vertikalt centreret, og
  transportknapperne står i en egen midtercelle, så de er præcis centreret.
- "Fortsæt" bruger nu 16:9-landskabskort som officiel Nuvio (maks. 345 × 194
  px) i stedet for høje plakater, og plakatgrids har fast Nuvio-bredde
  (176 px) med ombrydning, så kort ikke bliver enorme i maksimerede vinduer.
- Streams-listen: play-knappen er nu centreret lodret sammen med de øvrige
  kolonner (før sad den fast i toppen af rækken).
- Streams-siden deler nu listen op i kvalitetskategorier: filterknapper øverst
  (Alle, 4K, 1440p, 1080p, 720p, SD, Andet med antal), en overskrift pr.
  kategori og et kvalitetsmærke på rækken (undtagen Andet). Teksten bliver
  ikke længere klippet midt i ord: navnet får mere plads og ombrydes over
  to linjer, filnavnet ombrydes på ord, og størrelse og sprog står på en
  egen linje.
- Klik på videoen skifter nu mellem play og pause med en rigtig mus. Video-
  fladen gav før klik og musebevægelser videre til vinduet under sig, så de
  aldrig nåede afspilleren. Dobbeltklik skifter fuldskærm uden at ændre
  play/pause.
- Kontrolbaren bliver nu liggende, så længe musen er over videoen i et
  almindeligt vindue. I fuldskærm vises kontrolbaren, når musen rører sig, og
  skjules igen efter 4 sekunder uden bevægelse.
- Kontrolbarens knapper følger nu med, mens man trækker vinduet bredere eller
  smallere med afspilleren åben. Før blev de stående i den gamle bredde, til
  man slippede musknappen. Esc fortryder trækket, mens man holder musen nede.
  Trækket bruger en egen løkke, så vinduet klæber ikke til skærmkanten, når
  man trækker i kanten, mens afspilleren er åben.
- Ikonerne på knapperne til at spole 10 sekunder tilbage og frem er tegnet
  om, så tallet "10" står frit inde i cirklen og er tydeligt at læse. Før
  lå tallet oven på pilen. Ikonerne er nu 26 px, som i den officielle
  afspiller.
- "Fortsæt" viser nu navn og billede for kort, der er gemt med et TMDB-id
  (`tmdb:273207`) fra en anden enhed. Appen finder IMDb-id'et via TMDB API
  (når nøgle er sat) eller Wikidata (med QLever som reserve) og henter
  derefter meta fra Cinemeta. Findes der ingen episode-still eller svarer
  dens adresse 404, bruges baggrundsbilledet i stedet.
- Afspilleren: mens man trækker i tidslinjen, viser tiden den position, man
  trækker til, og markøren glider jævnt frem mellem opdateringerne under
  afspilning. Fuldskærm-knappen skifter til "Forlad fuldskærm" med et eget
  ikon, og undertekstforsinkelsen nulstilles ved ny afspilning.
- Afspilleren bruger mindre tid på UI-arbejde: listerne over lydspor,
  undertekster og hastighed bygges kun om, når indholdet ændrer sig (før
  fem gange i sekundet under afspilning, så menuen blev lagt ud igen hver
  gang). Afspillerens tilstand går direkte til UI'et uden en JSON-omvej fem
  gange i sekundet, Win32-kald i tick deles, og Linux-overlayets JS-streng
  bygges ikke længere på Windows.
- Afspillerlinjen: knapperne i fuldskærm og compact-visning skalerer nu
  hele bredden med størrelsen, og midterfeltet har lidt luft ved smalle
  vinduer.

## [0.1.12] - 2026-12-21

Første GitHub-release af den native klient.

### Tilføjet

- Nativt Slint-UI i Rust (ingen WebView) med mørkt tema, ikoner i sidebar,
  knapper og afspiller.
- SVG-ikoner i `ui-native/icons/` og `Ico`-global i Slint.
- Crash-beskyttelse: Slint-kald og timer-tick kører i `guard(...)`, så en
  panic logges i `crash.log` uden at lukke appen. Mutex-låse tåler nu en
  forgiftet lås.
- Mediekontroller (Windows SMTC), medietaster og musens sideknapper.
- Afspiller-kontrolbar: play/pause, ±10 s, lydstyrke, lydspor, undertekster,
  hastighed, undertekstforsinkelse, Auto Sync, fuldskærm og luk.
- Søgehistorik, bibliotek og set-markering.
- Dansk og engelsk UI på alle skærme, fejl og statuslinjer.
- Buffer-indstillinger under Indstillinger → Buffer: bufferstørrelse
  (36–768 MB) og forspring (10–60 s). Standard er 192 MB og 30 s. Værdierne
  sendes til mpv som `demuxer-max-bytes`, `demuxer-max-back-bytes`,
  `demuxer-readahead-secs` og `cache-secs`, så forspringet også gælder for
  netværksstreams. 384/768 MB dækker 4K-remux med høj datatakt.
- `AGENTS.md`, `CHANGELOG.md`, CI og release-workflow til Windows.

### Ændret

- Afspilleren sender handlinger fra UI-tråden (pause, seek, lyd, spor m.m.) som
  asynkrone mpv-kommandoer, så et langsomt seek ikke kan blokere vinduet.
- Den indlejrede afspiller giver netværksstreams en fast timeout på 20 s, og
  mpv genoptager korte afbrydelser automatisk.
- Den byggede Windows-exe hedder nu `nuvio-rust.exe` (før `nuvio-desktop.exe`).
  CI og release-workflowet bruger det nye navn.
- Alle direkte Rust-biblioteker er nu på nyeste version. Større spring:
  tokio 1.55, rusqlite 0.44, redb 5.0.1, rquickjs 0.15, rfd 0.18, rand 0.10,
  base64 0.23, sha2 0.11, hmac 0.13, pbkdf2 0.13, aes-gcm 0.11, aes 0.9 og
  cbc/ecb 0.2; desuden bl.a. serde 1.0.230, serde_json 1.0.157 og url 2.5.9.
  Kryptokoden bruger den nye RustCrypto-API, og plugin-runtime bruger
  `Ctx::drain_jobs` i rquickjs 0.15.
- Udviklings-DLL'en `libs/libmpv-2.dll` er opdateret til nyeste shinchiro-build
  (2026-12-10, mpv v0.42.0 + 269 commits). Release-workflowet henter fortsat
  nyeste build ved hver release.

### Rettet

- Fejl- og statusbeskeder følger sprogskiftet.
- Appens navn og gæstenavn vises korrekt på begge sprog.
- Afspiller-vinduets titel oversættes.
