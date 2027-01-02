# Nuvio-rust

En let Nuvio-klient til Windows, skrevet i Rust med et nativt Slint-UI og
indbygget libmpv. Målet er lavere CPU- og RAM-forbrug end den officielle
Nuvio Desktop, som kører i en WebView.

Hjemmeside: [cronner.github.io/nuvio-rust](https://cronner.github.io/nuvio-rust) med download, funktioner, skærmbilleder, tastaturgenveje, indstillinger, opdatering og fejlfinding.

Projektet bygger på [fenixflix1/Nuvio-Rust](https://github.com/fenixflix1/Nuvio-Rust)
og bruger logik og `libmpv-2.dll` fra
[NuvioMedia/NuvioDesktop](https://github.com/NuvioMedia/NuvioDesktop).

Licens: GPL-3.0-or-later. Se `LICENSE`.

![Hjem](docs/screenshots/home.png)

| Fortsæt | Kalender |
| --- | --- |
| ![Fortsæt](docs/screenshots/continue.png) | ![Kalender](docs/screenshots/calendar.png) |
| **Detalje** | **Søg** |
| ![Detalje](docs/screenshots/detail.png) | ![Søg](docs/screenshots/search.png) |
| **Bibliotek** | **Indstillinger** |
| ![Bibliotek](docs/screenshots/library.png) | ![Indstillinger](docs/screenshots/settings.png) |
| **Addons** | **Login** |
| ![Addons](docs/screenshots/addons.png) | ![Login](docs/screenshots/login.png) |

## Funktioner

- Nativt UI i Rust med Slint. Ingen WebView, ingen browserproces.
- **Sidepanel**: menuen til venstre er altid en smal ikonbjælke (68 px) som i
  den officielle Nuvio-app; hold musen over den, og den glider ud over siden
  (192 px), så du kan se og klikke på navnene. Den lukker igen, når musen
  forlader den.
- **Hjem**: kataloger fra installerede addons og "Fortsæt med at se".
  Hver katalogsektion viser de første 20 titler (eller alle, hvis kataloget har færre) og fylder sidste række ud med flere titler fra samme katalog (op til 50 pr. sektion), så der ikke står tomme pladser til højre på brede vinduer.
- **Fortsæt**: selvstændigt menupunkt i sidepanelet med alle titler, du er i gang med, plus "Næste" (næste afsnit) og "Set" (helt sete serier inden for 90 dage). Hjem viser de første 9 kort. Fortsæt læser også den officielle Nuvio desktop-apps lokale fremskridt og set-historik på samme pc, når man er logget ind på samme konto og server. Kortene viser status øverst til højre: tid tilbage (fx "37 min tilbage" og "1 t 39 min tilbage"), "Nyt afsnit" på blå eller "Ny sæson" på ravfarvet, når et afsnit er udkommet efter det sete, og "Sendes 21. jan. 2027" for kommende afsnit. Under Indstillinger → Hjem og kalender vælger man, hvilke sektioner der vises på Hjem (Fortsæt og kataloger), og i hvilken rækkefølge. Klik på titlen på et Fortsæt-kort (fx serienavnet på et afsnitskort) for at åbne titlens detaljeside; klik på resten af kortet for at åbne afsnittets kilder (eller detaljesiden for helt sete serier), som før.
- **Kalender**: månedskalender og dagsliste med kommende afsnit for de serier, du er i gang med, og serier fra dit bibliotek. Under Indstillinger → Hjem og kalender vælger du, om Igangværende serier (standard til) og Bibliotek (standard fra) skal være med. Klik på et afsnit åbner seriens detaljeside.
- **Live TV**: M3U-lister (URL eller lokal fil), Xtream Codes og Stalker/MAG-portaler i sidepanelet. Kanalisten og TV-guiden (XMLTV) er bygget som i TiviMate: gruppeliste til venstre, kanalrækker med nummer, logo, navn, aktuel program med tidsrum og fremdriftslinje samt næste program, og en TV-guide med tidslinje, programblokke og "Nu"-linje for alle kanaler i den valgte gruppe eller søgning. Kanaler afspilles i den indbyggede afspiller med LIVE-mærke og knapper til forrige/næste kanal.
- **Søg**: søgning på film og serier med gemt søgehistorie. Fjern en enkelt
  søgning med ×-knappen på kortet.
- **Bibliotek**: søg i biblioteket mens du skriver, skift mellem standard,
  A-Å, år (nyeste først) og rating (højeste først), og se antal titler (fx
  "Viser 3 af 24"). Kortene viser ★ rating og årstal under titlen.
- **Højreklik**: højreklik på et plakatkort for at tilføje eller fjerne titlen
  fra biblioteket og for at markere den set eller uset. Højreklik på et afsnit
  på detaljesiden markerer afsnittet set eller uset, og højreklik på et
  Fortsæt-kort markerer titlen set eller fjerner kortet fra Fortsæt.
- **Opdatering**: appen tjekker GitHub for en ny release ved opstart og viser en bjælke med "Opdater".
- **Detalje**: backdrop, beskrivelse, sæsoner og afsnit, bibliotek og
  set-markering. Med TMDB-berigelse (Indstillinger → Tjenester) vises også
  land, aldersgrænse, status og studie/netværk, instruktør/skaber og
  forfattere, cast med billeder, trailere (åbner i standardbrowseren),
  eksterne vurderinger fra MDBList (og TMDB's egen vurdering, når TMDB er
  slået til) samt "Mere som dette" og filmserien fra TMDB. "Mere som dette"
  og filmserien har hver sin fane på detaljesiden sammen med "Overblik", så
  de store plakatgitre kun vises, når du vælger fanen. En linje viser
  hvor playback fortsætter (fx "Fortsæt S1E4 · 12 min tilbage"), og hvert
  afsnit har en afkrydsningsknap, så enkelte afsnit kan markeres sete.
  Fortsæt-knappen genoptager samme afsnit som linjen. Sæsonen "Ekstra"
  (specials) vises kun, når du slår "Vis Ekstra-sæson" til under
  Indstillinger → Afsnit og spring; den er slået fra som standard.
- **Tjenester**: under Indstillinger → Tjenester indtaster du din egen TMDB
  API-nøgle (v3) og/eller MDBList API-nøgle. Nøglerne gemmes kun lokalt, og
  berigelsen slås til automatisk, når en nøgle gemmes. Også uden TMDB vises
  land, instruktør/forfatter, cast og trailere fra addon'ens metadata (fx
  Cinemeta).
- Set-markerede film og serier har et hak i øverste højre hjørne af
  plakaten.
- **Streams**: streams fra addons, klar til afspilning i den indbyggede
  libmpv-afspiller. Titlen øverst på siden kan klikkes og åbner titlens
  detaljeside (serien eller filmen), så du kan vælge et andet afsnit eller se
  oplysninger; er listen åbnet fra detaljesiden, går klikket tilbage til den.
  Titlen fremhæves med temaets accentfarve, når musen er over den. Hvert kort
  viser kun den relevante info: navn, kvalitet, størrelse og sprog samt korte
  tekniske mærker som "Blu-ray", "HEVC" og "Atmos", når addon'et giver dem.
  Gentagne titel-, afsnits- og filnavnlinjer og emojis i info-linjerne
  skjules. Listen sorteres med bedste kvalitet først og renses for dubletter;
  en stream uden afspilleligt link (fx kun et torrent-hash) mærkes "Kan ikke
  afspilles". Resultatet huskes i 10 minutter, og streams hentes i baggrunden,
  når du åbner en detaljeside, eller når et afsnit nærmer sig slutningen, så
  listen er klar med det samme.
- **Afspiller**: play/pause, spring ±10 s, lydstyrke, lydspor, undertekster,
  hastighed, billedformat (Tilpas, Fyld, Zoom, Stræk),
  undertekstforsinkelse, lydforsinkelse, Auto Sync (hent
  tekstlinjer og vælg den linje der passer til tiden), Kilder, kapitler,
  fuldskærm og en kontrolbar der kan maksimeres med dobbeltklik. En knap i
  kontrolbaren springer intro, recap, outro og eftertekster over via
  IntroDB (auto-skip kan slås til pr. type i Indstillinger → Afsnit og spring).
  Videoens kapitler ligger i en Kapitler-menu. Næste afsnit kan afspilles
  automatisk ved 99 % eller 1-3 min før slut, og efter 2-6 automatisk
  afspillede afsnit kan appen spørge "Ser du stadig?" med pause
  og 60 sekunders nedtælling. Kilder viser streamlisten for det afsnit eller
  den film, der spilles, med filter pr. addon, Genindlæs og markering af den
  kilde, der spiller. Et klik på en anden kilde skifter uden at miste
  afspilningspositionen. Listen huskes, når panelet åbnes igen, og ruller
  til den aktive kilde. Billedformat-knappen i kontrolbaren viser det
  aktuelle format og åbner en menu med Tilpas, Fyld, Zoom og Stræk;
  valget huskes til næste afspilning. Hele kontrolbaren ligger på én linje:
  afspil og spring, lydstyrke, titel og afsnitsinfo, tid eller LIVE-mærket,
  menuknapper, billedformat og luk. Søgelinjen ligger som en tynd streg i
  overkanten. Kontrolbaren kan gøres gennemsigtig
  (0–80 %) under Indstillinger → Afspilning → Afspiller; menuer og «Ser du
  stadig?» forbliver synlige. Du kan også vælge størrelsen på kontrolbaren
  (Kompakt, Standard eller Stor), så hele baren skaleres. Klik på videoen skifter mellem play og pause. Kontrolbaren
  vises, når musen bevæger sig over afspilleren – også i fuldskærm og mens
  videoen er sat på pause. Den bliver stående, så længe musen er over
  kontrolbaren eller en menu er åben, og skjules straks, når musen flytter
  væk fra afspilleren, eller når et andet program bliver aktivt. Resten af
  tiden skjules den efter 4 sekunder uden musebevægelse. Musen kan også vise
  kontrolbaren over en inaktiv afspiller uden at aktivere den. Musen over
  videoen skjules også efter et valgt antal sekunder uden bevægelse, mens
  afspilleren er aktiv (standard 4 sekunder; vælg Fra, 1, 2, 3, 4, 5 eller
  10 sekunder under Indstillinger → Afspilning → Afspiller), og vises igen,
  når du flytter musen.
  Knapperne på kontrolbaren følger med, mens man trækker i vinduets kanter.
- **Undertekster og OpenSubtitles**: undertekster fra installerede
  undertekst-addons og automatisk OpenSubtitles v3, når ingen addon giver
  resultater (kræver ingen konto eller API-nøgle). OpenSubtitles-hash
  (`videoHash`, `videoSize`, `filename`) hentes fra streamets `behaviorHints`
  eller beregnes automatisk, også for streams med headers. Undertekstmenuen
  er opdelt efter sprog: vælg sprog i venstre side (med antal undertekster
  pr. sprog, eller "Fra"), og vælg derefter underteksten i højre side.
  Menuen vises som et panel til venstre (som i den officielle afspiller), og
  videoen vises til højre for panelet, så man kan se og styre afspilningen,
  fx mens man fanger en linje med Auto Sync. Kontrolbaren i bunden er
  uændret.
  Indbyggede spor viser tvunget/kodek, og addon-undertekster viser addon og
  udgivelsesnavn, så tracks i samme sprog kan skelnes.
- **Auto Sync**: pause ved en kendt replik, vælg en addon-undertekst, og tryk
  "Fang linje". Appen viser undertekstlinjerne omkring det fangede tidspunkt
  (op til 200 inden for ±5 minutter) i afspilningsrækkefølge med tidsstempel og
  tekst, så du kan trykke på den rigtige linje og sætte forsinkelsen med det
  samme. Forsinkelsen sættes til forskellen mellem det fangede tidspunkt og
  den valgte linjes start (op til ±5 minutter). Den valgte linje markeres,
  og status viser tidspunktet og den nye forsinkelse. Forsinkelsen starter
  på 0.0 s for hver ny video. Tekstlinjerne hentes med streamets headers, så
  det også virker for beskyttede undertekster.
- **GPU til video**: vælg adapter under Indstillinger → Afspilning (sendes
  til mpv som `d3d11-adapter`).
- **Buffer**: vælg bufferstørrelse (36–768 MB) og forudlæsning (10–60 s) i
  Indstillinger → Afspilning. Standard er 192 MB og 30 s; 384/768 MB dækker 4K
  med høj datatakt (remux). Større buffer giver mere ro på ustabile netværk.
  **Live TV-buffer**: vælg Fra, 5, 10, 15 eller 30 sekunder bagud (standard
  10 s), så live-afspilning starter med en fyldt buffer og undgår hak.
  Værdien er samtidig forudlæsning for live-kanalen.
- **Udseende og sprog**: vælg temaet Gold, Jade eller ArcticBlue og slå
  AMOLED-sort til under Indstillinger → Udseende og sprog. Farverne skifter
  straks i hovedvinduet. Her vælger du også sprog (dansk/engelsk) og
  beskrivelser (dansk/engelsk).
- **Video**: under Indstillinger → Afspilning vælger du hardwaredekoding
  (automatisk, sikker, fra), videoudgang (automatisk, gpu-next, gpu) og "HDR
  til skærmen". Under hardwaredekoding står der, hvad valgene gør: Automatisk
  vælger den bedste metode, Sikker bruger kun kendte, sikre metoder, og Fra
  afspiller alt i software. Under videoudgang står der, at gpu-next er nyere
  og giver bedst HDR og farver, mens gpu er ældre og virker på flere
  grafikkort. Video, GPU til video, nattilstand, nedmix og undertekstvalg
  gælder næste afspilning.
- **Indstillinger**: indstillingerne er delt op i syv undermenuer i en liste
  til venstre: Udseende og sprog, Afspilning, Undertekster, Afsnit og spring,
  Hjem og kalender, Tjenester og System. Kun den valgte undermenus kort vises,
  og valget huskes, til appen lukkes.
- **Afspilning**: under Indstillinger → Afspilning vælger du i "Sprog og
  spor" lydsprog og undertekstsprog (første og andet valg) i en vælger med
  sprognavne, så du ikke skal skrive mpv-koder. Vælgeren har alle 77 sprog:
  først vises de mest brugte sprog plus det valgte, "Vis alle sprog" viser
  hele listen, og et søgefelt filtrerer straks efter både det danske og
  engelske navn samt koder (fx "tysk", "german" eller "hr"). Valget gemmes
  straks og gælder næste afspilning. Under "Afspiller" ligger
  hold-for-hastighed (2x, mens du holder venstre museknap nede på billedet),
  skjul musen over video (fra, 1, 2, 3, 4, 5 eller 10 sekunder; standard 4),
  nedmix til stereo, husk lydforsinkelse, nattilstand (fra, lav, mellem, høj)
  og ekstern mpv med valgfri sti (feltet vises, når ekstern mpv er slået til,
  og gemmes med Gem). Video, GPU til video og Buffer har hver deres kort samme
  sted.
- **Undertekster**: under Indstillinger → Undertekster vælger du automatisk
  undertekstvalg og fjern SDH-markeringer (gælder næste afspilning), og under
  Undertekststil vælger du
  tekststørrelse (16/20/24/28), fed tekst, kant, skygge, baggrundsboks,
  tekstfarve, kantfarve, lodret placering og skrifttype; det gemmes straks og
  slår igennem med det samme.
- **Afsnit og spring**: under Indstillinger → Afsnit og spring slår du
  næste afsnit-kort og -knap til, og når den er slået til, auto-afspilning af
  næste afsnit med tærskel og "Ser du stadig?" med antal afsnit. Auto-skip af
  intro, recap og outro vises, når "Spring intro og outro over" er slået til;
  den slår også "Spring over"-knappen i afspilleren til. Her kan du også slå
  "Vis Ekstra-sæson" til, så specials vises som sæsonen "Ekstra" på
  detaljesiden (fra som standard).
- **Mediekontroller**: Windows SMTC og medietaster på tastaturet.
- **Addons**: tilføj, fjern, slå til/fra, skift rækkefølge og opdater via
  manifest-URL.
- **Konto**: log ind med Nuvio-konto eller fortsæt som gæst. Når du er logget ind,
  viser Konto-kortet under Indstillinger et grønt "Forbundet"-mærke og
  serveradressen; som gæst viser det "Ikke forbundet". Server-URL kan
  skiftes. Kontokortet nederst i sidebaren åbner en hurtig profilvælger med
  kontoens profiler og «Kontoindstillinger» (også med én profil); uden
  profiler åbner det Indstillinger → System. "Log ud" under Konto
  kræver en bekræftelse. Set-markering, "Fortsæt med at se", bibliotek og addons
  synkroniseres med kontoen (set-historik i sider à 900 med delta, bibliotek
  i sider à 500). Ændringer, der ikke kan sendes, prøves igen ved næste
  synkronisering. Afspillerens fremdrift sendes til Nuvio-serveren under
  afspilning og ved lukning, og den nyeste position hentes igen, når en
  detalje- eller streamside åbnes, og når afspilningen genoptages efter pause.
  Dermed bruges nyere fremdrift fra en anden afspiller frem for en gammel
  lokal position.
- **Profiler**: klik på kontokortet nederst i sidepanelet åbner en hurtig
  profilvælger. Profilisten hentes igen ved opstart, så profiler oprettet på
  en anden enhed også kommer med. Under Indstillinger → System →
  Konto kan du også skifte profil med ét klik. Hver profil har egne
  indstillinger og egen Live TV; bibliotek, Fortsæt, set-historik og addons
  hentes igen fra kontoen for den valgte profil. Appen gemmer valget, lukker
  afspilleren og genindlæser indholdet. Lokale mellemlagrede data ryddes ved
  skiftet, så den nye profil ikke arver den gamle profils data.
  PIN-kodebeskyttede profiler spørger endnu ikke om PIN. I profilvælgeren
  nederst i sidepanelet henter «Opdater profiler» profillisten igen uden at
  appen skal genstartes.
- **Floppy**: forbind til en selvhostet Floppy-server med server-URL og app-token under Indstillinger → Tjenester. Når du er forbundet, viser kortet et grønt "Forbundet"-mærke, serveren og en grøn synkroniseringsstatus; Forbind-formularen skjules. Afspilning og manuelle set-markeringer sendes til Floppy, og Floppy-set-status og fremskridt vises i Fortsæt og på plakater. Synkroniserer automatisk hvert minut; "Synkroniser nu" henter straks.
- **Trakt**: forbind din egen Trakt API-app (Client ID, Client Secret og valgfri Redirect URI) under Indstillinger → Tjenester. Appen viser en kode og åbner trakt.tv/activate i browseren; godkender du koden, forbindes kontoen. Mens du er forbundet, kan du slå til og fra: "Scrobble under afspilning" (start, pause og stop sendes til Trakt), "Synkroniser set-historik" (set-status hentes fra Trakt, og dine markeringer og automatiske markeringer sendes tilbage) og "Synkroniser positioner i Fortsæt" (Trakt-afspilningspositioner vises i Fortsæt). "Synkroniser nu" henter straks, og appen synkroniserer automatisk hvert minut. Konto, token og synk-tilstand gemmes pr. profil; "Afbryd" logger ud og tilbagekalder tokenet.
- **Simkl**: forbind med din egen Simkl Client ID under Indstillinger → Tjenester. Appen viser en PIN-kode og åbner simkl.com/pin; godkender du koden, forbindes kontoen. Samme tre kontakter som Trakt: scrobble under afspilning, set-historik og positioner i Fortsæt. Synkroniserer automatisk hvert minut, og "Synkroniser nu" henter straks.
- **Systembakke (Windows)**: slå "Ikon i systembakken" til under Indstillinger → System for at få et ikon i systembakken; så minimerer appen til systembakken. Slå "Luk til systembakken" til for også at skjule appen ved Luk. Venstreklik på ikonet åbner vinduet, og højreklik giver "Åbn Nuvio-rust" og "Afslut". Starter du appen igen fra proceslinje-linket eller skrivebordsgenvejen, mens den ligger i systembakken, kommer det kørende vindue frem i forgrunden.
- **Sprog**: dansk og engelsk. Dansk er standard. I dansk UI har Cinemeta-katalogerne danske navne (fx "Populært · Film"), og film- og seriebeskrivelser er danske: først fra dansk Wikipedia, ellers automatisk oversat fra engelsk. Afsnitsbeskrivelser bliver også oversat til dansk, når en sæson vises.
- **Crash-log**: panics og hændelser skrives til `crash.log`.

## Nuvio TV (Android TV)

`apps/nuvio-desktop` indeholder også en TV-app til Android TV. Den bruger samme
backend og samme `DesktopSettings` som desktop-appen og har sin egen
fjernbetjenings-UI i `ui-tv/app.slint`. Den virker på Android 8 (API 26) og
nyere på både 32- og 64-bit TV-bokse.

- **Login**: officiel server eller privat Nuvio-server (skriv serverens URL, så
  finder appen backend og nøgle), e-mail/adgangskode, opret konto og gæst.
- **Sider**: Hjem, Fortsæt, Søg, Bibliotek, Live TV, Indstillinger, Addons,
  Detaljer, Streams og Profiler. Venstre bjælke skifter side; OK vælger,
  Tilbage går tilbage.
- **Profiler**: har kontoen flere Nuvio-profiler, viser TV-appen en
  profilvælger ved start. Under Indstillinger → System → «Skift profil…» kan
  du altid skifte profil, og rækken «Opdater profiler» henter profillisten igen
  uden at appen skal genstartes. Hver profil har egne indstillinger og henter
  sit eget bibliotek, Fortsæt, set-historik og addons fra kontoen.
  PIN-kodebeskyttede profiler spørger endnu ikke om PIN.
- **Live TV**: indtast adressen til en M3U-liste (gemmes på TV'et), så hentes
  kanaler og TV-guide. Kanalrækkerne viser gruppe og aktuel udsendelse, og
  «Opdater kanaler» og «Skift M3U-URL…» henter listen igen. Xtream, Stalker og
  gruppefiltre findes indtil videre kun på Windows.
- **Indstillinger**: samme syv sektioner og tekster som desktop (Udseende og
  sprog, Afspilning, Undertekster, Afsnit og spring, Hjem og kalender,
  Tjenester, System). Mus- og Windows-valg (systembakke, skjul mus, kontrolbar,
  GPU-adapter, ekstern mpv) findes ikke på TV. Under Tjenester kan du forbinde
  Trakt (Client ID og Client Secret, kode på trakt.tv/activate), Simkl (Client
  ID, PIN på simkl.com/pin) og Floppy (server og app-token), slå scrobble,
  set-historik og positioner til/fra, synkronisere Floppy straks og afbryde igen.
  Under System kan du også hente profillisten igen med «Opdater profiler» uden
  at genstarte appen.
- **TV-afspilleren**: på Android TV åbner Streams den indbyggede afspiller, som
  bruger systemets MediaPlayer til direkte http(s)-streams med headere:
  OK = pause/spil, venstre/højre = spol 10 s, Op = skift lydspor,
  Ned = undertekster til/fra, Tilbage = stop. Efter start hentes undertekster
  fra undertekst-addons (eller OpenSubtitles) på det foretrukne sprog og vises
  med samme stil som på desktop. Lydsporet vælges efter lydsprogene. Afspilleren
  fortsætter fra den gemte position, gemmer fremskridt løbende (til Fortsæt og
  Nuvio-kontoen), markerer som set ved 90 %, sender scrobble til
  Trakt/Simkl/Floppy og starter næste afsnit automatisk, når et afsnit er slut.
  Magnetlinks og torrents virker ikke.
- **Opdatering**: appen tjekker GitHub ved start og viser en note øverst, når
  der er en ny version. Under Indstillinger → System → «Opdater app» hentes
  APK'en, og Androids installationsvindue åbnes. Første gang skal du tillade
  «Installér ukendte apps» for Nuvio TV.
- **Preview på Windows**: `cargo run --release -p nuvio-desktop --bin nuvio-tv`
  (bruger en mappe i temp, så desktop-appens data ikke røres). Dobbelklik
  `apps/nuvio-desktop/tv-preview.cmd` (eller kør `cargo run --release -p
  nuvio-desktop --bin nuvio-tv -- --demo`) for at starte i **demotilstand**
  med eksempeldata uden login og server: Hjem, Fortsæt, Søg (prøv fx «nord»
  eller «serie»), Bibliotek, Live TV, Addons, Detaljer, Streams, Profiler (tre
  eksempelprofiler) og alle indstillinger kan ses med piletaster, OK og
  Tilbage. Demotilstanden bruger en midlertidig database i temp: valg af
  demo-profil, indstillinger og skift/fjern af demo-addons virker, men kun
  der. Server-, login-, log ud-, opdaterings- og tilføj/opdater-addon-handlinger
  er slået fra med en besked. Sæt `NUVIO_TV_DEMO_PAGE` til fx `live`,
  `profiles`, `settings`, `search`, `detail` eller `streams` for at starte
  direkte på den side.

### Installér på Android TV

Den letteste vej er at bruge **Downloader** på TV'et (hentes i Google Play på
TV'et). Den faste adresse henter altid den nyeste APK:

`https://github.com/cronner/nuvio-rust/releases/latest/download/Nuvio-TV-android-tv.apk`

Skriv adressen i Downloader, eller åbn den nyeste release og vælg
`Nuvio-TV-<version>-android-tv-universal.apk` (samme fil, samme release som
Windows-filerne). Tillad installation fra ukendte kilder, når TV'et spørger.
Den samme APK indeholder både 64-bit (`arm64-v8a`) og 32-bit (`armeabi-v7a`),
så den virker på Android 8 og nyere på begge slags TV-bokse. Afviser TV'et
opdateringen på grund af en anden signeringsnøgle, så afinstaller den gamle app
først.

Har du adb på en pc på samme netværk, kan du i stedet slå netværksfejlfinding
til på TV'et og køre (på Android 11+ skal du først parre med
`adb pair <tv-ip>:<port>` med koden fra TV'et):

```bash
adb connect <tv-ip>:5555
adb install Nuvio-TV-<version>-android-tv-universal.apk
```

APK'en bygges med scriptet `android-tv/build-apk.sh` (Git Bash; kræver JDK 17,
Android SDK med platform 35, build-tools 35, NDK 29, cmake 3.22.1,
`rustup target add aarch64-linux-android` og `armv7-linux-androideabi`).
Release-workflowet bygger den automatisk ved hver ny release og lægger både
universal-APK'en og den faste kopi `Nuvio-TV-android-tv.apk` samt `SHA256SUMS`
på samme GitHub-release som Windows-filerne.

```bash
export JAVA_HOME=/sti/til/jdk-17
export ANDROID_HOME=/sti/til/android-sdk
bash apps/nuvio-desktop/android-tv/build-apk.sh
```

Scriptet bygger `.so` til begge arkitekturer med cargo, kompilerer
Java-kilderne og ressourcerne og signerer APK'en med den faste debug-nøgle i
`android-tv/debug.keystore` (kan overstyres med `NUVIO_TV_KEYSTORE`). Resultatet
er `target/nuvio-tv-<version>.apk`. Manifest, Java-kilder og ressourcer ligger i
`android-tv/` (`MainActivity` er en `NativeActivity`, `PlayerActivity` er
TV-afspilleren, og `ApkInstaller`/`ApkProvider` åbner installationsvinduet til
selvopdatering).

## Krav

- Windows 10 eller 11, x64.
- Rust stable, `x86_64-pc-windows-msvc` (låst i `rust-toolchain.toml`).
- Visual Studio 2022 Build Tools med VCTools og Windows SDK.
- `libs/libmpv-2.dll` (Windows x64). Filer kan hentes fra
  [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)
  eller kopieres fra Nuvio Desktop.

## Byg og kør

```bash
cargo build --release -p nuvio-desktop
./target/release/nuvio-rust.exe
```

`build.rs` leder efter `libs/libmpv-2.dll` og indlejrer den i exe-filen, så
den pakkes ud ved første afspilning. Vil du bruge en anden fil, så sæt
`NUVIO_EMBED_LIBMPV_PATH` til dens sti:

```bash
NUVIO_EMBED_LIBMPV_PATH=C:/sti/libmpv-2.dll cargo build --release -p nuvio-desktop
```

## Release

GitHub Actions bygger og pakker automatisk en Windows-zip, en exe, et
installationsprogram og Android TV-APK'en, når du pusher et tag `v<version>`.
Workflowet ligger i `.github/workflows/release.yml`.
Det tjekker, at tagget passer til versionen i `Cargo.toml`, og bruger afsnittet
for versionen i `CHANGELOG.md` som release-tekst.

Installationsprogrammet (`Nuvio-rust-<version>-windows-x64-setup.exe`) laves
med Inno Setup ud fra `installer/nuvio-rust.iss`. Det installerer appen for
den aktuelle bruger uden administratorrettigheder i
`%LOCALAPPDATA%\Programs\Nuvio-rust` og laver en genvej i Startmenuen samt en
valgfri genvej på skrivebordet. Appen afinstalleres fra Windows' appliste, og
den indbyggede opdatering virker også for den installerede app. Vil du hellere
køre uden installation, så brug exe-filen eller zip-filen.

Både release-workflowet og CI (`.github/workflows/ci.yml`) henter
`libmpv-2.dll` fra [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)
og bygger med `NUVIO_EMBED_LIBMPV_PATH`. Derfor har exe-filen fra både main
(CI-artefaktet) og en release den indbyggede afspiller.

Versionsnumre følger udgivelsesdatoen som Sharkord-klienten og Home
Assistant: `YYYY.M.PATCH`. Første release i en måned ender på `.0` (for
eksempel `2026.12.0`), og hver senere release i samme måned øger det sidste tal
(`2026.12.1`, `2026.12.2`, ...). Den eneste kilde er versionen i `Cargo.toml`.
Appen, exe-filen og release-filerne bruger den. Et tag hedder `v<version>`, for
eksempel `v2026.12.0`.

Sådan laver du en release:

1. Ret versionsnummeret i `Cargo.toml` under `[workspace.package]` efter
   reglen ovenfor.
2. Skriv ændringerne i `CHANGELOG.md` under `## [<version>]`.
3. Opdatér versionsnummer og downloadlinks i `docs/index.html`, og opdatér
   versionen og antallet af unit tests i `AGENTS.md`.
4. Byg med `cargo build --release -p nuvio-desktop` (det opdaterer også
   `Cargo.lock`), og kør de relevante tests.
5. Commit og push til `main`.
6. Opret og push tagget `v<version>`. Workflowet bygger og publicerer releasen
   med `Nuvio-rust-<version>-windows-x64.exe`, `.zip` og
   `Nuvio-rust-<version>-windows-x64-setup.exe` samt Android TV-APK'erne
   `Nuvio-TV-<version>-android-tv-universal.apk` og `Nuvio-TV-android-tv.apk`
   og `SHA256SUMS`.
7. Jobbet `update-website` i release-workflowet opdaterer selv version, dato,
   links og filstørrelser i `docs/index.html` på `main`; tjek at det er kørt,
   og ret noget kun hvis det fejlede.

## Tastatur og mus

Afspilleren (video og kontrolbar). Tastaturgenvejene virker, uanset om
videoen, kontrolbaren eller hovedvinduet har fokus. Mus virker kun på
videoen:

| Handling | Effekt |
| --- | --- |
| Klik eller Space | Play/pause |
| Hold venstre museknap | Afspil i 2x, mens du holder (kan slås fra i Indstillinger → Afspilning) |
| ← / → | Spring −10 s / +10 s |
| ↑ / ↓ | Lydstyrke +5 % / −5 % |
| M | Slå lyd fra/til |
| N eller Shift+N | Næste afsnit (søger kilde, ellers streamlisten) |
| Page Up / Page Down | Live TV: forrige / næste kanal |
| F eller Enter | Fuldskærm |
| Esc | Luk afspilleren |
| Højreklik | Vis kontrolbaren |
| Dobbeltklik | Fuldskærm |
| Musehjul | Lydstyrke |

Kontrolbaren vises, når musen bevæger sig over afspilleren – både i et almindeligt vindue og i fuldskærm, og også mens videoen er sat på pause eller over en inaktiv afspiller. Den bliver stående, så længe musen er over kontrolbaren eller en menu er åben, og skjules straks, når musen flytter væk fra afspilleren, eller når et andet program bliver aktivt. Resten af tiden skjules den efter 4 sekunder uden musebevægelse. Musen over videoen skjules også efter et valgt antal sekunder uden bevægelse, mens afspilleren er aktiv (standard 4 sekunder), og vises igen, når du flytter musen. Vælg Fra, 1, 2, 3, 4, 5 eller 10 sekunder under Indstillinger → Afspilning → Afspiller.

Hovedvinduet:

| Handling | Effekt |
| --- | --- |
| Esc | Tilbage, eller luk afspilleren hvis den er åben |
| Musens sideknapper | Tilbage / frem |
| Ctrl+F | Åbn Søg med markøren i søgefeltet |
| Ctrl+1…6 | Skift side: Hjem, Søg, Bibliotek, Fortsæt, Kalender, Indstillinger |
| Alt+← | Tilbage |

AltGr-tegn som @ på et dansk tastatur går til det aktive tekstfelt. Genvejene
Ctrl+F og Ctrl+1…6 kræver Ctrl uden Alt.

## Opdateringer

Appen tjekker GitHub-repoet `cronner/nuvio-rust` for en ny release ved opstart.
Er der en ny version, viser den en bjælke øverst på alle sider, også
login-skærmen, med "Opdater" og "Senere". Fejler tjekket (fx uden
netforbindelse), prøver appen igen hvert 30. sekund, mens login-skærmen
er åben.
Om-kortet under Indstillinger → System viser status og knapper. "Opdater" henter den nye exe,
udskifter den og genstarter appen. Repoet skal være offentligt, og der skal
være en publiceret GitHub Release. Ved en ny udgivelse skal versionen i
`Cargo.toml` hæves efter dato-reglen ovenfor, og der skal pushes et tag
`v<version>`, så release-workflowen bygger den rigtige exe. Sæt
`NUVIO_DISABLE_UPDATES=1` for at slå opdatering fra.

På **Nuvio TV** (Android TV) tjekker appen også GitHub ved start og viser en
note øverst, når der er en ny version. Under Indstillinger → System →
«Opdater app» hentes den nye APK, og Androids installationsvindue åbnes.
Første gang skal «Installér ukendte apps» tillades for Nuvio TV.

## Data og log

- Database og indstillinger: `%APPDATA%\NuvioRust\nuvio.sqlite3`
- Cache: `%LOCALAPPDATA%\NuvioRust\Cache`
- Udpakket libmpv: `%LOCALAPPDATA%\NuvioDesktop\runtime\<version>\libmpv-2.dll`
- Crash-log: `%LOCALAPPDATA%\NuvioRust\crash.log`

## Fejlfinding

- **Ingen billede eller lyd ved afspilning**: tjek at `libmpv-2.dll` blev
  fundet under byg (ellers står der en cargo-warning), og at GPU-valget i
  Indstillinger passer til maskinen.
- **Appen lukker uventet**: åbn `%LOCALAPPDATA%\NuvioRust\crash.log` og se den
  sidste `PANIC`-blok med fil, linje og backtrace.
- **Intet indhold på Hjem**: tjek at der er mindst ét aktivt addon under
  Indstillinger → Tjenester.

## Hjemmeside

Hjemmesiden ligger i `docs/` og udgives med GitHub Pages fra `main` / `docs`
på https://cronner.github.io/nuvio-rust. Den er ren HTML, CSS og JavaScript
uden eksterne afhængigheder; versionsnummer, udgivelsesdato og downloadlinks
hentes fra seneste GitHub Release, og statiske links står i `docs/index.html`
som reserve. Skærmbillederne ligger både som PNG (til README) og WebP (til
siden) i `docs/screenshots/`.

## Udvikling

Se `AGENTS.md` for retningslinjer for både mennesker og AI-agenter, og
`PLAN.md` for status og næste skridt. Ændringer står i `CHANGELOG.md`.
