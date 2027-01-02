# Changelog

Alle vigtige ændringer i Nuvio-rust står her.
Formatet følger [Keep a Changelog](https://keepachangelog.com/da/1.1.0/).

## [Unreleased]

## [2027.1.2] - 2027-01-02

### Ændret

- **Lavere RAM-forbrug i Windows-appen**: forsidens, søgningens,
  bibliotekets, detaljesidens og «Fortsæt»-sidens plakater fylder ikke længere
  i hukommelsen hele tiden. Når man forlader en side, slippes dens dekodede
  billeder (både i visningen og i billedcachen), og de hentes igen fra
  diskcachen, når siden vises igen. «Fortsæt» henter kun 500 px-billeder til de
  ni kort på forsiden; resten hentes først på «Fortsæt»-siden. Sene
  billedsvar til en side, man er gået væk fra, bliver kasseret.
- **Lavere RAM-forbrug i Nuvio TV**: TV'et henter kun plakater til de rækker
  og kort, der er synlige på skærmen (plus et lille forspring), i stedet for
  alle kort i alle rækker på én gang. Billederne dekodes i skærmens faktiske
  plakatbredde (højst 360 px), der er en grænse på 140 plakater i hukommelsen
  (de ældste ryger først), og plakaterne frigives helt ved profilskift, log ud
  og når man åbner en side uden plakater (fx afspilleren).

## [2027.1.1] - 2027-01-02

### Tilføjet

- **Nuvio TV på Android 8 og både 32- og 64-bit**: APK'en er nu en
  universal-APK med både 64-bit (`arm64-v8a`) og 32-bit (`armeabi-v7a`), så
  den samme fil virker på ældre og nyere Android TV-bokse (Android 8/API 26
  og nyere). Release-filen heder `Nuvio-TV-<version>-android-tv-universal.apk`,
  og der lægges også en fast kopi `Nuvio-TV-android-tv.apk`, så adressen
  `releases/latest/download/Nuvio-TV-android-tv.apk` altid henter den nyeste.
- **Opdatering direkte på TV'et**: Nuvio TV tjekker GitHub ved start, viser en
  note øverst, når der er en ny version, og henter og åbner Androids
  installationsvindue under Indstillinger → System → «Opdater app». Første gang
  skal «Installér ukendte apps» tillades for Nuvio TV.
- **TV-afspilleren**: viser undertekster hentet fra undertekst-addons (eller
  OpenSubtitles) ud fra de foretrukne sprog og med samme stil som på desktop
  (størrelse, farver, kant, skygge, placering og skrifttype), vælger lydspor
  efter lydsprogene, skifter lydspor med Op og slår undertekster til/fra med
  Ned. Afspilleren fortsætter fra den gemte position og gemmer fremskridt
  løbende til Fortsæt og Nuvio-kontoen (det manglende led mellem TV og
  serveren), markerer afsnit/film som set ved 90 % og starter næste afsnit
  automatisk, når et afsnit er slut.
- **Live TV på TV'et**: ny side i venstre bjælke med kanaler fra en M3U-liste
  (URL gemmes på TV'et), aktuel udsendelse fra TV-guiden, «Opdater kanaler»,
  «Skift M3U-URL…» og afspilning af kanaler i den indbyggede afspiller.
- **Trakt, Simkl og Floppy på TV'et**: under Indstillinger → Tjenester kan du
  skrive Trakt Client ID/Client Secret og Simkl Client ID, forbinde med kode
  eller PIN, slå scrobble, set-historik og positioner til/fra, forbinde og
  synkronisere Floppy samt afbryde tjenesterne. TV-afspilleren sender
  scrobble og Floppy-hændelser, og tjenesterne synkroniseres automatisk hvert
  minut.
- **Opdater profiler uden genstart**: på TV'et under Indstillinger → System (og i profilvælgeren når
  kontoen har flere profiler) rækken «Opdater profiler», som
  henter profillisten igen fra kontoen. På Windows er «Opdater profiler» lagt
  i profilvælgeren nederst i sidepanelet. Profillisten hentes fortsat også
  automatisk ved opstart.
- **32-bit byg i release-workflowet**: Android-jobbet bygger nu både
  `aarch64-linux-android` og `armv7-linux-androideabi`, lægger `SHA256SUMS`
  på releasen og opdaterer automatisk `docs/index.html` med version, dato,
  links og filstørrelser efter hver udgivelse.

### Ændret

- **Hjemmesiden**: ny sektion om Nuvio TV med download af APK'en (32- og
  64-bit, Android 8+), Downloader/adb-vejledning og den faste APK-adresse.
- **Release-workflowet** uploader nu både universal-APK'en og den faste APK-kopi
  sammen med Windows-filerne og opdaterer hjemmesiden bagefter.

### Rettet

- **TV-fremskridt**: Nuvio-serveren har hele tiden gemt fremskridt, men
  TV-afspilleren sendte aldrig positionen tilbage. Nu gør den.

## [2027.1.0] - 2027-01-01

### Tilføjet

- **Skift profil på Windows og TV**: på Windows åbner klik på kontokortet
  nederst i sidepanelet en hurtig profilvælger med kontoens profiler og
  «Kontoindstillinger»; under Indstillinger → System → Konto kan du også skifte profil
  med ét klik. På Nuvio TV vises profilvælgeren ved start, når kontoen har
  flere profiler, og Indstillinger → System har «Skift profil…». Appen gemmer
  valget, lukker afspilleren og genindlæser indstillinger, sprog, tema, Hjem,
  Fortsæt, bibliotek, set-historik, Live TV og addons for den nye profil.
  Lokale mellemlagrede data ryddes ved skiftet, og forældede svar fra den
  gamle profil ignoreres. Profilisten hentes igen ved opstart, så profiler
  oprettet på en anden enhed også kommer med. PIN-kodebeskyttede profiler
  spørger endnu ikke om PIN.
- **Nuvio TV (Android TV)**: ny TV-app i `apps/nuvio-desktop` med en
  fjernbetjenings-UI (`ui-tv/app.slint`): venstre navigation, fokusramme og
  D-pad (OK vælger, Tilbage går tilbage). Appen bruger samme backend som
  desktop-appen og virker med både den officielle og en privat Nuvio-server
  (skriv serverens URL på loginskærmen eller under Indstillinger → System →
  Skift server). Den har Hjem, Fortsæt, Søg, Bibliotek, Addons, Detaljer og
  Streams samt Indstillinger med de samme syv sektioner og tekster som
  desktop: Udseende og sprog, Afspilning, Undertekster, Afsnit og spring,
  Hjem og kalender, Tjenester og System. Indstillingerne gemmes i de samme
  `DesktopSettings`. På Android TV findes en indbygget afspiller til direkte
  streams. TV-UI'et kan testes på Windows med `cargo run --release -p
  nuvio-desktop --bin nuvio-tv`.
- **Nuvio TV-demotilstand**: Windows-previewen (`nuvio-tv`) kan startes med
  `--demo` eller `NUVIO_TV_DEMO=1` og viser så hele TV-appen med eksempeldata
  uden login og uden server: Hjem, Fortsæt, Søg, Bibliotek, Addons, Detaljer,
  Streams, Profiler og Indstillinger. Lokalt tegnede plakater bruges i stedet for
  netbilleder. `apps/nuvio-desktop/tv-preview.cmd` starter previewen med
  eksempeldata. `NUVIO_TV_DEMO_PAGE` (fx `profiles`, `settings`, `search`,
  `detail` eller `streams`) starter direkte på en bestemt side. Demotilstanden
  bruger en midlertidig database i temp (kun indstillinger og demo-addons gemmes der)
  og slår server-, login-, log ud- og tilføj/opdater-addon-handlinger fra.

### Ændret

- **Android TV-APK med hver release**: release-workflowet bygger nu også
  Android TV-APK'en og lægger den på samme GitHub-release som Windows-filerne
  (`Nuvio-TV-<version>-android-tv-arm64.apk`). Signeringsnøglen ligger fast i
  `apps/nuvio-desktop/android-tv/debug.keystore`, så en ny APK kan opdatere en
  ældre installation på TV'et. README har fået en kort vejledning til
  installering på Android TV.

## [2026.12.8] - 2026-12-31

### Tilføjet

- **Video-forklaringer**: under Indstillinger → Afspilning → Video står der
  nu en kort forklaring under hardwaredekoding og videoudgang. For
  hardwaredekoding forklares Automatisk, Sikker (kun kendte, sikre metoder) og
  Fra (alt i software). For videoudgang forklares gpu-next (nyere med bedst
  HDR-støtte), gpu (ældre og virker på flere grafikkort) og Automatisk.

### Rettet

- **Fortsæt**: samme serie eller film gemt under to forskellige id'er (fx
  `tmdb:` og `tt`) vises nu som ét kort i stedet for to ens kort. Det gælder
  både igangværende afsnit og «Næste»/«Set»-kort, så fx samme afsnit ikke
  står to gange.

## [2026.12.7] - 2026-12-31

### Tilføjet

- **Live TV-buffer**: under Indstillinger → Afspilning → Buffer kan du vælge,
  hvor mange sekunder live-afspilning starter bagud i forhold til live: Fra,
  5, 10, 15 eller 30 sekunder (standard 10 s). Bufferen fyldes op, før
  billedet kommer, så udsving i netværket ikke giver hak. Værdien er samtidig
  forudlæsningen for live-kanalen, så en større værdi giver mere ro, men
  længere ventetid ved kanalskift. Gælder den indbyggede afspiller og næste
  kanal.
- **Skjul musen over video**: musen skjules, når den hviler over videoen et
  antal sekunder uden bevægelse, mens afspilleren er aktiv, og vises igen, når
  du flytter musen. Vælg Fra, 1, 2, 3, 4, 5 eller 10 sekunder under
  Indstillinger → Afspilning → Afspiller. Standard er 4 sekunder.
- **Gennemsigtighed på kontrolbaren**: kontrolbaren over videoen kan gøres
  mere eller mindre gennemsigtig. Vælg 0, 10, 20, 30, 40, 50, 60, 70 eller
  80 % under Indstillinger → Afspilning → Afspiller. Standard er 0 % (helt
  solid). Åbne menuer og «Ser du stadig?» forbliver synlige.
- **Størrelse på kontrolbaren**: vælg Kompakt (80 %), Standard (100 %) eller
  Stor (120 %) under Indstillinger → Afspilning → Afspiller. Hele
  kontrolbaren skaleres med, inklusive knapper, menuer og højden, og
  størrelsen følger stadig med, når vinduet skifter størrelse. Standard er
  100 %, og en stor bar skifter til runde ikonknapper tidligere end en
  standardbar, så knapperne ikke løber ud over kanten.
- **Stream-resultater huskes**: en søgning for en film eller et afsnit kører
  videre i baggrunden, når du forlader siden, og resultatet gemmes i 10
  minutter. Åbner du den samme film eller det samme afsnit igen, vises listen
  straks uden at spørge udgiverne igen. Kommer svar senere end 7 sekunder,
  kommer de stadig ind på listen og i cachen.
- **Forhåndshent af streams**: når du åbner en detaljeside, hentes streams
  allerede i baggrunden for filmen eller det afsnit, som Afspil-knappen
  starter. Ved 90 % af et afsnit hentes næste afsnits streams også, så
  næste-afsnit-kortet og listen er klar med det samme.
- **Kilder fra stream-listen**: åbner du Kilder inde i afspilleren, er de
  streams, du lige valgte fra listen, nu med som kilder, så du kan skifte
  mellem dem uden en ny søgning.

### Ændret

- **Portugisisk helt ud**: alle portugisiske standardvalg og rester er væk.
  Lydsprog og undertekstsprog starter nu på dansk, og sprogvælgeren har 77
  sprog. TMDB-tekst hentes på engelsk, plugin-cachen bruger ikke længere
  portugisiske URL'er, og den gamle portugisiske standardregex er fjernet.
  Gemte portugisiske sprogvalg bliver erstattet af dansk ved indlæsning.
- **Indstillinger ryddet op**: «Udseende» hedder nu «Udseende og sprog».
  «Nedmix til stereo» ligger under Afspiller. Underknapper til næste afsnit og
  auto-skip skjules, når hovedknappen er slået fra. Video, GPU, nattilstand,
  nedmix og undertekstvalg har noten «Gælder næste afspilning». Gemt-status og
  fejl vises ét sted ved overskriften, versionsnavnet viser ikke længere
  «(Slint)», og Floppy-noten henviser ikke længere til det forkerte sted.
- **Stream-listen sorteres og renses**: bedste kvalitet først, derefter
  foretrukket udgivelsesgruppe, cache/debrid, dansk eller dual lyd, direkte
  link og større fil. Dubletter med samme torrent-hash eller samme link
  fjernes.
- **Magnet-links kan ikke afspilles**: streams med kun et torrent-hash vises
  stadig på listen, men mærkes «Kan ikke afspilles» i stedet for at give en
  fejl, når du klikker.
- **Status på streams-siden**: mens der søges, viser statuslinjen hvilke
  scrapere der kører, hvor mange der har svaret, og hvor mange der fejlede.
- **Genindlæs i Kilder-menuen**: vælger du Genindlæs, spørger appen udgiverne
  igen i stedet for at vise det gemte resultat.
- **Kontrolbaren på én linje**: når du afspiller video, ligger hele
  kontrolbaren nu på én linje: afspil og spring, lydstyrke, titel og info,
  tid eller LIVE-mærket, menuknapper, billedformat og luk. Søgelinjen ligger
  fortsat som en tynd streg i overkanten. Baren er nu 60 px høj i stedet for
  148 px, så videoen fylder mere. På vinduer under 1160 px bliver menuknapperne
  runde ikoner.

### Rettet

- **«Foreslå næste afsnit» virker straks**: slår du den til eller fra i
  Indstillinger, ændrer kortet, knappen i kontrolbaren og auto-afspilning sig
  med det samme i den igangværende afspilning.
- **Næste afsnit-knap**: knappen i kontrolbaren vises ikke længere, når
  «Foreslå næste afsnit» er slået fra.
- **Kun én app ad gangen**: starter du Nuvio-rust igen, mens appen kører (fx
  fra proceslinje-linket eller skrivebordsgenvejen, når vinduet ligger i
  systembakken), kommer det kørende vindue nu frem i forgrunden. Før fejlede
  den nye kopi på den låste cache-fil og lukkede uden at vise noget.
- **Kilder og næste afsnit**: starter næste-afsnit-søgningen, mens Kilder
  stadig henter, fortsætter Kilder-søgningen uforstyrret, så listen ikke
  bliver hængende i «indlæser».
- **Live-buffer ved afvist pause**: hvis mpv afviser at slippe pausen, prøver
  appen igen ved næste tjek i stedet for at blive stående på pause.
- **Sprog og henvisninger**: gemte danske sprognavne med store bogstaver (fx
  «GRÆSK») bliver nu genkendt, og fejler gemningen ved et sprogskift, vises
  fejlen nu i statuslinjen uden at sproget skifter. Tomme sider på Hjem og i
  Kalender henviser nu til «Indstillinger → Hjem og kalender», som er det
  rigtige navn.

## [2026.12.6] - 2026-12-28

### Ændret

- **Faner på detaljesiden**: «Overblik» viser beskrivelsen, vurderinger,
  afsnit (for serier), trailere og cast, mens «Mere som dette» og filmserien
  nu har hver sin fane. De store plakatgitre fylder derfor ikke længere siden
  og skubber ikke afsnittene væk; de vises kun, når du selv vælger fanen.
  Afsnittene står nu også lige under vurderingerne, før trailere og cast, så
  du hurtigt kan vælge det, du vil se.

## [2026.12.5] - 2026-12-28

### Rettet

- **Opdateringer på login-skærmen**: bjælken med «Opdater» og «Senere» vises
  nu også på login-skærmen, så du kan se og hente en ny version uden at
  logge ind først. Login-kortet bliver mere kompakt, når vinduet er lavt, så
  alt stadig er synligt ved mindste vinduesstørrelse. Fejler tjekket ved
  opstart (fx uden netforbindelse), prøver appen igen hvert 30. sekund, mens
  login-skærmen er åben.

## [2026.12.4] - 2026-12-27

### Tilføjet

- **Hjemmeside**: [cronner.github.io/nuvio-rust](https://cronner.github.io/nuvio-rust)
  samler download af installationsprogram, exe og zip, kom i gang, funktioner,
  skærmbilleder, tastaturgenveje, indstillinger, opdatering og fejlfinding på
  ét sted. Siden ligger i `docs/` og udgives med GitHub Pages; versionsnummer
  og downloadlinks hentes fra seneste GitHub Release.

- **Streams**: klik på titlen øverst på streams-siden (fx serienavnet) for at
  åbne titlens detaljeside, så du kan vælge et andet afsnit eller se
  oplysninger om serien eller filmen. Er listen åbnet fra detaljesiden, går
  klikket tilbage til den. Titlen fremhæves med temaets accentfarve, når
  musen er over den.

- **Detaljeside**: sæsonen "Ekstra" (specials) vises ikke længere under
  Afsnit som standard. Under Indstillinger → Afsnit og spring kan du slå
  "Vis »Ekstra«-sæson" til, så specials vises i sæsonlisten og er med i
  rækkefølgen for Afspil og næste afsnit.

### Ændret

- **Log ud**: kontokortet nederst til venstre i sidebaren logger ikke længere
  ud med det samme. Et klik åbner nu Indstillinger → System med Konto-kortet.
  Her kræver "Log ud" en bekræftelse: første klik viser spørgsmålet "Er du
  sikker på, at du vil logge ud?" med knapperne "Log ud" og "Annuller".
  Mens appen logger ud, bliver boksen stående med "Logger ud…" og låste
  knapper, til login-siden vises.

### Rettet

- **AltGr-tegn (@)**: på et dansk tastatur skrives @ med AltGr+2. Appen tog
  AltGr+2 som genvejen Ctrl+2 (Søg), så tegnet forsvandt i stedet for at
  blive skrevet i fx e-mail-feltet eller søgefeltet. Ctrl+1…6 og Ctrl+F
  virker stadig, men når AltGr (Ctrl+Alt) holdes nede, går tasten til det
  aktive tekstfelt.

- **Kildeskift**: skifter du kilde, mens den nye kilde stadig indlæser, blev
  afsnittet startet fra 0:00 i stedet for fra den position, du var nået til.
  Afspilleren husker nu startpositionen, mens kilden indlæser, og fortsætter
  fra samme sted, også hvis du skifter kilde igen under indlæsningen.

## [2026.12.3] - 2026-12-27

### Tilføjet

- **Billedformat i afspilleren**: kontrolbaren har fået en knap, der viser
  det aktuelle billedformat og åbner en menu med Tilpas (hele billedet med
  sorte kanter), Fyld og Zoom (beskærer kanterne, så billedet fylder
  vinduet) og Stræk (fylder hele vinduet, også hvis billedet forvrænges).
  Valget virker straks under afspilning og huskes til næste afspilning.

- **Fortsæt**: klik på titlen på et Fortsæt-kort (fx serienavnet på et
  afsnitskort) åbner titlens side, så serien eller filmen kommer frem.
  Resten af kortet virker som før og åbner afsnittets kilder (eller
  detaljesiden for helt sete serier).

### Ændret

- **Undertekst-menu**: menuen er nu et panel til venstre (som i den
  officielle Nuvio-afspiller) i stedet for at dække hele billedet. Videoen
  vises til højre for panelet og kan styres som normalt (klik for
  play/pause, dobbeltklik for fuldskærm, musehjul for lydstyrke), så man kan
  se, hvad der bliver afspillet, mens man fanger tekst med Auto Sync.
  Kontrolbaren i bunden er uændret.
- **Kontrolbar**: kontrolbaren skjules nu straks, når musen flytter væk
  fra afspilleren (videoen, kontrolbaren og næste afsnit-kortet), hvis
  musen var over afspilleren. Mens musen er over videoen, eller når
  kontrolbaren blev vist med tastatur eller højreklik uden musen over
  afspilleren, skjules den fortsat efter 4 sekunder uden bevægelse. En
  åben menu, indlæsning, "Ser du stadig?" og træk i tidslinjen eller i
  vinduets kanter holder den stadig fremme.

## [2026.12.2] - 2026-12-26

### Tilføjet

- **Installationsprogram**: Windows-installationsprogrammet
  `Nuvio-rust-<version>-windows-x64-setup.exe` installerer appen for den
  aktuelle bruger uden administratorrettigheder (i
  `%LOCALAPPDATA%\Programs\Nuvio-rust`) med genvej i Startmenuen og en
  valgfri genvej på skrivebordet. Appen afinstalleres fra Windows' appliste,
  og den indbyggede opdatering virker også for den installerede app.
  Installationsprogrammet laves med Inno Setup og bygges automatisk sammen
  med zip-filen og exe-filen ved hver release.
- **Trakt og Simkl**: forbind under Indstillinger → Tjenester med din egen
  Trakt API-app (Client ID, Client Secret og valgfri Redirect URI; koden
  godkendes på trakt.tv/activate) eller Simkl Client ID (PIN-koden godkendes
  på simkl.com/pin). For hver tjeneste kan du slå til og fra: "Scrobble under
  afspilning" (start, pause og stop sendes under afspilning), "Synkroniser
  set-historik" (set-status hentes, og manuelle og automatiske markeringer
  sendes tilbage) og "Synkroniser positioner i Fortsæt" (afspilningspositioner
  vises i Fortsæt). "Synkroniser nu" henter straks, og appen synkroniserer
  automatisk hvert minut. Konto, token og synk-tilstand gemmes pr. profil;
  "Afbryd" logger ud. Fejl og forbindelsesstatus vises på dansk og engelsk.
- **Live TV**: ny side i sidepanelet til M3U-lister (URL eller lokal fil),
  Xtream Codes og Stalker/MAG-portaler samt TV-guide fra XMLTV. Kanaler kan
  søges og filtreres på gruppe, favoritter og seneste, og favoritter
  (bogmærke) og de seneste kanaler huskes pr. profil. "Opdater" henter
  listen og guiden igen. Kilden gemmes kun lokalt pr. profil.
- **Afspiller i live-tilstand**: live-kanaler afspilles i den indbyggede
  afspiller uden tidslinje, spring og næste afsnit. I stedet vises et
  LIVE-mærke og knapper til forrige/næste kanal, der skifter gennem den
  viste kanalliste. Live afspilning gemmer ikke fremdrift og slår ikke
  undertekster, IntroDB eller næste afsnit til. Kanaler fra Stalker-portaler
  henter et friskt afspillerlink ved hvert kanalskift.
- **Lydudgang i afspilleren**: i afspillerens Lyd-menu kan du vælge
  lydudgang: "Standard (Windows)", som følger Windows' standardlyd (og
  skifter med den), eller en bestemt enhed som højttalere eller headset.
  Valget skifter lyden med det samme og huskes til næste afspilning.
  "Standard (Windows)" slår følgningen af Windows' standardenhed til igen.

### Ændret

- **Undertekstmenu i fuld højde**: undertekstmenuen fylder nu hele
  afspilleren fra øverste kant ned til kontrolbaren, som i den officielle
  Nuvio-desktop, så sproglisten og undertekstlisten har plads fra toppen.
- **Live TV i TiviMate-stil**: kanallisten viser nu kanalnummer, logo,
  kanalnavn, det aktuelle program med tidsrum og en fremdriftslinje samt
  næste program, og grupperne (Alle, Favoritter, Seneste og hver gruppe)
  står i en liste til venstre. TV-guiden er nu et samlet
  programgrid for alle kanaler i den valgte gruppe eller søgning: tidslinje
  med halve timer, "Nu"-linje og -mærke, programblokke i forskellig bredde
  efter længde, aktuelle programmer med fremdrift, tidligere programmer
  dæmpet og "Ingen programinformation" på kanaler uden EPG. Guiden kan
  trækkes med musen på tidslinjen, rulles vandret og flyttes med pile og
  "Nu", og både liste og guide opdateres hvert minut.
- **Indstillinger i undermenuer**: indstillingerne er nu delt op i syv
  undermenuer i en liste til venstre: Udseende, Afspilning, Undertekster,
  Afsnit og spring, Hjem og kalender, Tjenester og System. Højre side viser
  kun den valgte undermenus kort. Den lange afspilningsside er delt i "Sprog
  og spor", "Afspiller", "Video", "GPU til video" og "Buffer", og
  undertekster, næste afsnit/spring over og tjenester har fået hver sin side.
  Den valgte undermenu huskes, til appen lukkes, og gem-beskeden vises ved
  overskriften "Indstillinger".
- **Venstre menu**: menuen til venstre er nu altid en smal ikonbjælke (68 px)
  som i den officielle Nuvio-app på alle sider; den glider ud over siden
  (192 px), når musen er over den, og lukker igen, når musen forlader den.
  Siderne får dermed mere plads hele tiden, og ikonerne bliver stående på
  samme plads, mens menuen åbner og lukker.
- **Undertekstmenu efter sprog**: undertekstvalget er nu opdelt i en
  sprogliste ("Fra" og hvert sprog med antal undertekster) og en liste med
  det valgte sprogs undertekster. Indbyggede spor og addon-undertekster med
  samme sprog (fx `dan`, `da` og `dansk`) samles under ét sprog, med dansk og
  engelsk øverst og ukendt sprog sidst. Hver undertekst viser kilde (Indbygget
  eller addon), titel og eventuelt Tvunget/kodek eller udgivelsesnavn.

### Rettet

- **Lydudgang**: afspilleren følger nu Windows' standard-lydenhed, når den
  skifter (fx mellem højttalere og headset). Lyden flyttes med over på den
  nye enhed uden at afspilningen stopper, og har du selv valgt en enhed i en
  custom mpv.conf, respekteres det.
- **Kilder i afspilleren**: listen hopper ikke længere til toppen, når du
  ruller, eller mens den indlæses. Rækkerne bliver nu stående og opdateres
  ét ad gangen, når svarerne kommer ind, i stedet for at hele listen bygges
  om, så den ikke blinker eller hopper rundt. Den ruller kun til den
  afspillede kilde, når menuen åbnes med et indlæst resultat (straks, uden
  et hop bagefter); indlæses listen først, står den stille ved toppen.
  "Henter kilder…" vises i overskriften, mens der er rækker, så listen ikke
  flytter sig, når indlæsningen slutter.
  Det samme gælder kortene på Kilder-siden.
- **Rullepanel**: listen over kilder og spillerens menuer (kilder, lyd,
  hastighed, kapitler og undertekster) holder nu afstand til rullepanelet i
  højre kant, så panelet ikke lægger sig oven på afspilningsknappen og
  markeringerne.
- **Dansk sprog**: kommende afsnit viser nu "Sendes i dag", "Sendes i
  morgen", "Sendes om 3 dage" og "Sendes 21. jan. 2027" i stedet for
  "Udsendes …", og en episode, der ikke er sendt endnu, hedder "Ikke sendt
  endnu". "Husker du stadig ser du?" hedder nu "Ser du stadig?", og
  indstillingerne hedder "Forudlæsning" og "Nedmix til stereo". Floppy-kortet
  henviser til den rigtige menu (Indstillinger → Tjenester).
- **Live TV (Xtream)**: svarer Xtream-serveren med HTTP 401 eller 403 ved
  forkert brugernavn eller adgangskode, viser Live TV nu "Serveren afviste
  login. Tjek brugernavn og adgangskode." i stedet for den generelle
  HTTP-besked.
- **Auto Sync**: listen viser nu undertekstlinjerne omkring det fangede
  tidspunkt (op til 200 inden for ±5 minutter) i afspilningsrækkefølge i
  stedet for kun de fem nærmeste, så der også er linjer nok, når
  underteksten er mere end et par minutter ude af sync. Forsinkelsen sættes
  til forskellen mellem det fangede tidspunkt og den valgte linjes start
  (op til ±5 minutter) uden det faste 300 ms-afslag, så den valgte replik
  lander ved det tidspunkt, hvor den blev fanget.

## [2026.12.1] - 2026-12-25

Opdateringer og forbedringer siden 2026.12.0.

### Tilføjet

- **Temaer, AMOLED og udseende**: vælg mellem temaerne Gold, Jade og
  ArcticBlue under Indstillinger → Udseende, og slå AMOLED-sort til for en
  helt sort baggrund. Farverne skifter straks i hovedvinduet.
- **Undertekststil**: vælg baggrundsboks, tekstfarve (hvid, gul, grøn,
  lyseblå), kantfarve (sort, hvid), lodret placering (lav, mellem, høj) og
  skrifttype (standard, Segoe UI, Arial, Verdana). Ændringer gemmes og slår
  igennem med det samme.
- **Videoindstillinger**: hardwaredekoding (automatisk, sikker, fra),
  videoudgang (automatisk, gpu-next, gpu), mix til stereo, HDR til skærmen
  og hold museknappen nede på videoen for at afspille i 2x, mens du holder
  (kan slås fra). Valgene gælder næste afspilning og sendes også til ekstern
  mpv.
- **Tastaturgenveje i hovedvinduet**: Ctrl+F åbner Søg med markøren i
  søgefeltet, Ctrl+1…6 skifter side (Hjem, Søg, Bibliotek, Fortsæt,
  Kalender, Indstillinger), og Alt+Venstre går tilbage.
- **Afspiller – intro/outro, kapitler, lydforsinkelse og næste afsnit**:
  IntroDB slår intro, recap, outro og eftertekster op, og en knap i
  kontrolbaren springer over ("Spring intro over", "Spring recap over",
  "Spring outro over", "Spring eftertekster over"). Under Indstillinger →
  Afspilning slås auto-skip til for intro, recap og outro hver for sig.
  Videoens kapitler vises i en Kapitler-menu, og et klik hopper til
  kapitlet. Lydforsinkelse (-0,5/+0,5 s og Nulstil) ligger i Lyd-menuen og
  huskes mellem afspilninger (kan slås fra). Næste afsnit kan afspilles
  automatisk ved 99 %, 1, 2 eller 3 min før slut; findes ingen stream i
  samme gruppe, bliver afsnittet i gang, og kortet står klar. Efter 2-6
  automatisk afspillede afsnit kan appen spørge "Husker du stadig ser
  du?" med pause og 60 sekunders nedtælling. Alt findes på dansk og
  engelsk.
- **Højreklik-menuer**: højreklik på et plakatkort (Hjem, Søg,
  Bibliotek, "Mere som dette" og filmserien) for at tilføje eller fjerne
  titlen fra biblioteket og markere den som set eller uset. Højreklik på
  et afsnit på detaljesiden markerer afsnittet set eller uset, og højreklik
  på et Fortsæt-kort markerer titlen set eller fjerner kortet fra Fortsæt.
  Menupunkterne skifter navn efter tilstanden (fx "Markér som uset", når
  titlen allerede er set), og kortene opdateres straks uden at rulle listen.
  Et kort, der er fjernet fra Fortsæt, kommer ikke tilbage, når Floppy
  synkroniserer igen. Menuen bruger appens mørke tema.
- **Detalje**: en linje med "Fortsæt S1E4 · 12 min tilbage" (eller
  "Fortsæt · 12 min tilbage" for en film), og en afkrydsningsknap på hvert
  afsnit, så enkelte afsnit kan markeres sete eller usete. Afsnitslisten
  beholder sin plads, når man sætter flueben. Fortsæt-knappen genoptager det
  samme afsnit som linjen (sete afsnit springes over). TMDB's egen vurdering
  vises også som rating-pille, selv uden MDBList.
- **Afspilning**: andet lyd- og undertekstsprog samt undertekststil
  (tekststørrelse 16/20/24/28, fed tekst, kant og skygge) i Indstillinger →
  Afspilning.
- **Bibliotek**: sortering efter år og rating samt en tæller ("24 titler" /
  "Viser 3 af 24"), der følger søgningen. Kortene viser ★ rating og årstal
  under titlen, så sorteringen kan ses.
- **Søg**: fjern en enkelt søgning fra historikken med ×-knappen på kortet.
- **Indstillinger → Afspilning**: lydsprog og undertekstsprog (første valg)
  vælges i lister med sprognavne, automatisk undertekstvalg, fjern
  SDH-markeringer, nattilstand (fra, lav, mellem, høj), næste afsnit-kort og
  -knap samt ekstern mpv med valgfri sti. Skifter og nattilstand gemmes
  straks; mpv-stien (vises, når ekstern mpv er slået til) gemmes med Gem.
  Alt gælder næste afspilning.
- **Søgning og sortering i Bibliotek**: filtrér titler mens du skriver, og
  vælg mellem standardrækkefølgen og A-Å.
- **Detaljeside med TMDB og MDBList**: detaljesiden viser nu flere data, når
  berigelsen er slået til: land, aldersgrænse, status og studie/netværk,
  instruktør/skaber og forfattere, eksterne vurderinger som små mærkater
  (fx IMDb 8.2 og Rotten Tomatoes 85 %), trailere der åbner i
  standardbrowseren samt "Mere som dette" og filmserien fra TMDB. Cast vises
  med billede, navn og rolle. Under Indstillinger → Tjenester indtaster man
  sin egen TMDB API-nøgle (v3) og/eller MDBList API-nøgle; nøglerne gemmes
  kun lokalt, og berigelsen slås til automatisk, når en nøgle gemmes. Også
  uden TMDB vises land, instruktør/forfatter, cast og trailere fra
  addon'ens metadata (fx Cinemeta).
- **Kilder i afspilleren**: kontrolbaren har nu en "Kilder"-knap ligesom
  Nuvio-afspilleren. Den åbner en liste over streams til det afsnit eller den
  film, der spilles, med afsnittets titel, filtre pr. addon, "Genindlæs" og
  markering af den kilde, der spiller. Man kan skifte kilde uden at miste
  afspilningspositionen; lydstyrke, hastighed og pause bevares. Listen
  huskes, når panelet åbnes igen, og ruller til den aktive kilde.
- **OpenSubtitles**: undertekster fra installerede undertekst-addons og
  automatisk OpenSubtitles v3, når ingen addon giver resultater (ingen konto
  eller API-nøgle). OpenSubtitles-hash og filoplysninger (`videoHash`,
  `videoSize`, `filename`) hentes fra streamets `behaviorHints` eller
  beregnes automatisk (første og sidste 64 KiB, også med streamets headers og
  en tidsgrænse). Undertekstmenuen viser sprognavne (fx "Engelsk") og
  udgivelsesnavn fra OpenSubtitles, så tracks i samme sprog kan skelnes.
- **Auto Sync i undertekstmenuen**: "Fang linje" gemmer tidspunktet i videoen
  og viser de fem nærmeste undertekstlinjer med tidsstempel og tekst (op til
  to linjer), så man kan vælge den linje, der passer til det, man hører.
  Valget sætter forsinkelsen og markeres, og status viser både det fangede
  tidspunkt og den nye forsinkelse. Tekstlinjerne hentes med streamets
  headers, og SRT, WebVTT, ASS (også egne `Format:`-kolonner) og TTML
  understøttes.
- "Fortsæt" viser nu også næste afsnit ("Næste") for serier, hvor man er
  færdig med det seneste afsnit, og "Set" for serier, der er helt set eller
  ajourført inden for de seneste 90 dage. Næste afsnit skal være udsendt; et
  nyt afsnit i samme sæson vises også før premieren, og et sæsonskift vises
  kun inden for 7 dage (samme regel som officiel Nuvio). Et klik på "Næste"
  starter næste afsnit fra starten, og et klik på "Set" åbner seriens
  detaljeside. Set-historikkens tidsstempler gemmes og synkroniseres med
  Nuvio-kontoen (én fuld synkronisering første gang).
- Hjem viser de første 9 kort i "Fortsæt"; siden Fortsæt viser hele listen.
- Indstillinger → Hjem: vælg hvilke sektioner der vises på Hjem (Fortsæt og
  addon-kataloger), skjul dem enkeltvis, flyt dem op og ned, og nulstil til
  standardrækkefølgen. Hjem viser højst 18 katalogsektioner; rækker over
  grænsen står som "Vises ikke (maks. 18)" i indstillingerne.
- Cinemeta-kataloger har danske navne i dansk UI ("Populært", "Nyt",
  "Udvalgte", "Seneste videoer", "Kalendervideoer"), og Hjem viser typen
  efter navnet ("Populært · Film", "Populært · Serie"). Andre addons beholder
  deres egne navne. Cinemeta selv har kun engelske navne.
- Film- og seriebeskrivelser er nu også danske, når der ikke findes en dansk
  Wikipedia-artikel: appen oversætter da den engelske beskrivelse automatisk
  til dansk og gemmer oversættelsen i 30 dage. Afsnitsbeskrivelser
  bliver også oversat til dansk, når en sæson vises.
- "Fortsæt" læser nu også den officielle Nuvio desktop-apps lokale fremskridt
  og set-historik på samme pc, når man er logget ind på samme konto og
  server. Den
  officielle app gemmer fremskridt lokalt, og de når ikke altid frem til
  kontoen i skyen. Så viser Fortsæt de samme igangværende titler som den
  officielle app.
- Floppy-synkronisering: under Indstillinger → Floppy kan man forbinde
  appen til en selvhostet Floppy-server med server-URL og app-token.
  Afspilning sender start, pause og stop til Floppy og markerer titlen set
  ved 90 %, og manuelle set-markeringer sendes også. Floppy sender
  set-status og fremskridt tilbage til Fortsæt og hakket på plakater.
  Kortet viser et tydeligt "Forbundet"-mærke, serveren og en grøn
  synkroniseringsstatus, når forbindelsen er aktiv; Forbind-formularen
  skjules, så man kun ser "Synkroniser nu" og "Afbryd". Ved fejl viser
  mærket "Forbindelsesfejl", og statuslinjen bliver rød eller gul.
  Forbindelsen viser antal forbindelser og eventuelle fejl; diagnosen hentes
  også efter genstart og efter hver synkronisering. Set-status og
  fremskridt fra Floppy bevares, når Nuvio-kontoen synkroniseres.
  Automatisk synkronisering kører hvert minut, og "Synkroniser nu" henter
  straks. Floppy-biblioteket synkroniseres ikke.
- Systembakke (Windows): under Indstillinger → Systembakke kan man slå et ikon i
  systembakken til. Så lægger Minimér appen i systembakken i stedet for
  proceslinjen. En ekstra indstilling lader Luk skjule vinduet i
  systembakken, så appen kører videre. Venstreklik på ikonet åbner vinduet
  igen, og højreklik viser en menu med "Åbn Nuvio-rust" og "Afslut".
- **Kalender**: nyt menupunkt i sidepanelet viser en månedskalender og en
  liste for den valgte dag med kommende afsnit for de serier, man er i gang
  med eller har i sit bibliotek. Under Indstillinger → Kalender vælger man,
  om kalenderen skal vise Igangværende serier (slået til som standard),
  Bibliotek (slået fra som standard) eller begge dele. Afsnittene kommer fra
  addon'ernes /meta (fx Cinemeta) med
  udsendelsesdato, sæson, afsnit og titel. Man kan skifte måned, trykke
  "I dag", hoppe til næste afsnit og trykke "Opdater", som henter friske
  data fra addon'et. Et klik på et afsnit åbner seriens detaljeside. Data
  hentes igen, når serierne ændrer sig, eller efter 5 minutter. Serier, hvis
  udsendelsesdatoer ikke kan hentes, tælles med i oversigten. På smalle
  vinduer står dagslisten under kalenderen.

### Ændret

- **Fortsæt-badges**: kortene viser nu status øverst til højre som den officielle app. I gang-kort viser tiden tilbage (fx "37 min tilbage" og "1 t 39 min tilbage"; hele timer vises som "1 t 0 min tilbage"), og når varigheden er ukendt, vises intet mærke (ikke en procent). Når næste afsnit er udkommet efter det sete afsnit inden for 60 dage, vises "Nyt afsnit" på blå baggrund (#1D4ED8) eller "Ny sæson" på ravfarvet (#B45309). Kommende afsnit viser "Udsendes 21. jan. 2027" (i dag, i morgen eller om N dage inden for en uge), og ellers vises "Næste" eller "Set". Alt findes på både dansk og engelsk.
- **Sprogvalg i Afspilning**: lydsprog og undertekstsprog (første og andet
  valg) vælges nu i en vælger med sprognavne i stedet for at skrive mpv-koder
  som `por` og `pt-br`. Vælgeren har alle 79 sprog fra undertekstlisten (fx
  dansk, engelsk, kroatisk, persisk og kantonesisk). Før man søger, vises de
  mest brugte sprog plus det valgte sprog, og knappen "Vis alle sprog" viser
  hele listen. Et søgefelt viser straks de sprog, der matcher, mens man
  skriver; søgningen virker på både det danske og det engelske navn samt
  koder og ældre aliaser (fx "tysk", "german", "hr" og "pob"), og æ kan
  skrives som ae.
  "Automatisk"/"Ingen" står øverst. Valget gemmes straks og vises med
  sprognavn; gamle værdier og aliaser som `pob`, `en` og `pt` markeres
  stadig korrekt. Kun mpv-stien (som nu kun vises, når ekstern mpv er slået
  til) gemmes med Gem. Alt gælder næste afspilning.
- **Streamlisten**: hvert stream-kort viser nu kun den relevante info i
  stedet for addon'ens rå linjer, der gentog titel, afsnit og filnavn.
  Gentagne linjer fjernes, og udgivelseslinjer vises som korte tekniske
  mærker (fx "Blu-ray · REMUX · HEVC · HDR · Atmos"). Korte noter fra
  addon'et beholdes, og emojis i info-linjerne erstattes af ren tekst, fx
  "2.74 GB · English". Det gælder også Kilder-panelet i afspilleren.
- **UI**: fælles farver, radier og knapstørrelser ligger nu i
  `ui-native/theme.slint`, og Konto/Floppy deler statusmærket `StatusBadge`.
  Kalenderkortene bruger samme stil som Indstillingerne, og den dobbelte
  indlæsningsspinner ved første indlæsning er væk. Addon-kortene viser kun
  statusmærket ved kontakten, og flytrepilene er deaktiveret i hver sin ende.
  Kontrasten på addon-URL'er og "Skjult" i Hjem-layoutet er forbedret.
- Minimumsvinduet er hævet fra 640×440 til 960×620, så siderne ikke klippes.
  Login-kortet og addon-kortene tilpasser sig den nye størrelse.
- Billedindlæsning og UI-timeren er optimeret: ventende billeder ligger i en
  kø, billedopdateringer slår direkte op på kortet i stedet for at gennemgå
  alle sektioner, og timeren kører 33 ms ved aktivitet og ellers 200 ms.
- Streamsøgning er gjort hurtigere: plugin-scrapere starter uden at vente på
  TMDB-opslag, næste afsnit går i gang med nedtællingen, så snart en passende
  stream er fundet, og streamlisten opdateres samlet i stedet for for hver
  kilde. En sjælden fastlåsning i DNS- og TMDB-opslag er også rettet.
- Når "Næste" ikke finder en stream i samme gruppe, åbner streamlisten nu
  med de resultater, der allerede er fundet, og lader søgningen fortsætte i
  stedet for at starte en ny. Gamle streamsøgninger stoppes, når en ny
  begynder, eller når man forlader listen.
- Et afsnit tæller som færdigt ved 90 % (før 95 %), som i officiel Nuvio.
  Det nyeste afsnit af en serie bestemmer: er det færdigt, kommer ældre
  delvist sete afsnit ikke tilbage i Fortsæt.
- **Konto**: Konto-kortet under Indstillinger viser et grønt "Forbundet"-mærke
  og serveradressen, når man er logget ind på en Nuvio-konto. Som gæst viser
  kortet "Ikke forbundet" og knappen "Log ind".

### Rettet

- **Hjem**: hver katalogsektion fylder nu sidste række ud, så der ikke står tomme pladser til højre på brede vinduer. Sektionen viser de første 20 titler (eller alle, hvis kataloget har færre), men bruger flere titler fra samme katalog (op til 50 pr. sektion) til at fylde rækken, når de første 20 ikke går op. Antallet af kort pr. række følger vinduesbredden, også når vinduet ændres.
- **Fortsæt-billeder**: "Næste"-kort bruger nu seriens baggrundsbillede eller plakat, når næste afsnit ikke har et afsnitsbillede endnu – fx udkommende afsnit som Ghosts sæson 6, Eternally Yours sæson 1 og For All Mankind sæson 6 ("TBA"). Afsnitsbilleder, der giver 404, giver også automatisk plads til baggrunden eller plakaten i stedet for et tomt kort.
- **Fortsæt**: når fremdriften er hentet (lokalt eller fra kontoen), bygges listen nu straks ud fra lokale data og cache og vises i ét samlet skift, så billederne ikke længere rykker et felt til venstre og tilbage igen, når listen opdateres – fx når man trykker Fortsæt. Metadata, der mangler eller er forældet, hentes i baggrunden og fyldes ind i det samme kort uden at flytte de andre kort, så en langsom metadata-hentning ikke holder hele listen tilbage. En fejlet metadata-hentning beholder det viste kort. Første gang efter opdateringen kan "Næste"/"Set"-kort, der endnu ikke er cachede, komme i ét samlet skift, når de er slået op; derefter ligger de i cachen. En uændret liste tegnes slet ikke om.
- **Kvalitetsfiltre på streams**: antallet står nu i en dæmpet parentes efter kvaliteten, fx "4K (5)" og "Alle (17)", i stedet for "4K 5", så tallet ikke ligner en del af kvaliteten.
- **Fremdrift til Nuvio-serveren**: afspilleren gemmer og sender kun
  fremdrift, når positionen ændrer sig, så en pauset afspiller ikke
  overskriver nyere fremdrift fra en anden afspiller med et gammelt
  tidspunkt. Fremdriften gemmes, og køede opdateringer sendes, når appen
  lukkes. Nuvio-rust henter serverens nyeste position, når en detalje- eller
  streamside åbnes, og når afspilningen genoptages efter pause; er en anden
  afspiller nået længere frem, flyttes afspilningen dertil. Nyere fremdrift
  fra den officielle Nuvio-app på samme pc bliver også sendt til serveren.
- **Afspiller**: kontrolbaren vises nu, når musen bevæger sig over
  afspilleren – også i fuldskærm, mens videoen er sat på pause, og når et
  andet program er aktivt uden at afspilleren bliver aktiv. Den skjules efter
  4 sekunder uden musebevægelse, også når musen står stille over videoen,
  eller straks når et andet program bliver aktivt, og bliver stående, så
  længe musen er over kontrolbaren, eller en menu er åben.
- **Login**: den ubrugte enheds-login (device flow) og ubrugte
  oversættelser er fjernet.
- **Kalender**: månedskalenderen strækkes ikke længere ud over hele højden i
  maksimerede vinduer. Ugerne beholder deres højde, og kortet tilpasser sig
  indholdet, mens dagslisten fortsat fylder panelet. Tomme dage og tomme
  lister står øverst i panelet.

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
