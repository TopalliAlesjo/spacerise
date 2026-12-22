// Italian names, descriptions and notes of the bundled cleaning rules (core/rules/*.toml),
// by rule id. `en` is the English name, used to translate texts that mention a rule.
// Rules without an entry (user rule files) are shown in English.

export interface RuleText {
  en: string;
  name: string;
  description: string;
  note?: string;
}

const REDOWNLOADED = "Vengono scaricati di nuovo quando servono.";

export const RULES_IT: Record<string, RuleText> = {
  // ── Common ──
  "common.node-modules": {
    en: "node_modules",
    name: "node_modules",
    description:
      "Dipendenze JavaScript installate. Esegui `npm install` (o pnpm/yarn) nel progetto per riaverle.",
  },
  "common.rust-target": {
    en: "Rust build output (target/)",
    name: "Compilazione Rust (target/)",
    description: "Codice Rust compilato. `cargo build` lo ricrea; la prossima compilazione del progetto sarà più lenta.",
  },
  "common.python-pycache": {
    en: "Python bytecode (__pycache__)",
    name: "Bytecode Python (__pycache__)",
    description: "File Python compilati. Python li ricrea da solo.",
  },
  "common.python-venv": {
    en: "Python virtual environments (.venv)",
    name: "Ambienti virtuali Python (.venv)",
    description:
      "Installazioni Python locali al progetto. Si ricreano con `python -m venv .venv` reinstallando i pacchetti.",
    note: "I pacchetti installati a mano, non elencati nei requirements, andranno reinstallati.",
  },
  "common.gradle-project": {
    en: "Gradle project cache (.gradle)",
    name: "Cache di progetto Gradle (.gradle)",
    description: "Cache Gradle del singolo progetto. Gradle la ricrea alla prossima compilazione.",
  },
  "common.next-build": {
    en: "Next.js build cache (.next)",
    name: "Cache di build Next.js (.next)",
    description: "Risultato della build dei progetti Next.js. `next build` o `next dev` la ricreano.",
  },
  "common.dart-tool": {
    en: "Dart/Flutter tool cache (.dart_tool)",
    name: "Cache degli strumenti Dart/Flutter (.dart_tool)",
    description: "Generata da `dart pub get` / `flutter pub get`, che la ricreano.",
  },
  "common.cocoapods-pods": {
    en: "CocoaPods dependencies (Pods)",
    name: "Dipendenze CocoaPods (Pods)",
    description: "Dipendenze CocoaPods installate. `pod install` le riporta.",
  },
  "common.svelte-kit": {
    en: "SvelteKit build cache (.svelte-kit)",
    name: "Cache di build SvelteKit (.svelte-kit)",
    description: "Generata da SvelteKit. `vite dev` o `vite build` la ricreano.",
  },
  "common.nuxt-build": {
    en: "Nuxt build cache (.nuxt)",
    name: "Cache di build Nuxt (.nuxt)",
    description: "Generata da Nuxt. `nuxt dev` o `nuxt build` la ricreano.",
  },
  "common.turbo-cache": {
    en: "Turborepo cache (.turbo)",
    name: "Cache di Turborepo (.turbo)",
    description: "Cache locale dei risultati di Turborepo. La prossima esecuzione ricrea ciò che serve.",
  },
  "common.parcel-cache": {
    en: "Parcel cache (.parcel-cache)",
    name: "Cache di Parcel (.parcel-cache)",
    description: "Cache di build del bundler Parcel. La prossima build la ricrea.",
  },
  "common.angular-cache": {
    en: "Angular CLI cache (.angular)",
    name: "Cache di Angular CLI (.angular)",
    description: "Cache di build di Angular CLI. La prossima build la ricrea.",
  },
  "common.bower-components": {
    en: "Bower dependencies (bower_components)",
    name: "Dipendenze Bower (bower_components)",
    description: "Pacchetti Bower installati. `bower install` li riporta.",
  },
  "common.gradle-build": {
    en: "Gradle build output (build/)",
    name: "Compilazione Gradle (build/)",
    description: "Risultato compilato dei progetti Gradle (Android, Java, Kotlin). La prossima build lo ricrea.",
  },
  "common.flutter-build": {
    en: "Flutter build output (build/)",
    name: "Compilazione Flutter (build/)",
    description: "Risultato compilato dei progetti Flutter. `flutter build` o `flutter run` lo ricreano.",
  },
  "common.swift-build": {
    en: "Swift package build (.build)",
    name: "Build dei pacchetti Swift (.build)",
    description: "Risultato della build dei pacchetti Swift. `swift build` lo ricrea.",
  },
  "common.haskell-stack-work": {
    en: "Haskell Stack build (.stack-work)",
    name: "Build Haskell Stack (.stack-work)",
    description: "Risultato della build dei progetti Haskell Stack. `stack build` lo ricrea.",
  },
  "common.elixir-build": {
    en: "Elixir build output (_build)",
    name: "Compilazione Elixir (_build)",
    description: "Risultato compilato dei progetti Mix. `mix compile` lo ricrea.",
  },
  "common.zig-cache": {
    en: "Zig build cache (.zig-cache)",
    name: "Cache di build Zig (.zig-cache)",
    description: "Cache di build dei progetti Zig. La prossima build la ricrea.",
  },
  "common.elm-stuff": {
    en: "Elm build cache (elm-stuff)",
    name: "Cache di build Elm (elm-stuff)",
    description: "Creata dal compilatore Elm. `elm make` la ricrea.",
  },
  "common.pytest-cache": {
    en: "pytest cache (.pytest_cache)",
    name: "Cache di pytest (.pytest_cache)",
    description: "Cache di pytest tra un'esecuzione e l'altra. pytest la ricrea.",
  },
  "common.mypy-cache": {
    en: "mypy cache (.mypy_cache)",
    name: "Cache di mypy (.mypy_cache)",
    description: "Cache del controllo dei tipi di mypy. mypy la ricrea.",
  },
  "common.ruff-cache": {
    en: "Ruff cache (.ruff_cache)",
    name: "Cache di Ruff (.ruff_cache)",
    description: "Cache di analisi di Ruff. Ruff la ricrea.",
  },
  "common.tox": {
    en: "tox environments (.tox)",
    name: "Ambienti tox (.tox)",
    description: "Ambienti di test creati da tox. `tox` li ricrea reinstallando i pacchetti.",
  },
  "common.cargo-registry": {
    en: "Cargo registry cache",
    name: "Cache del registro Cargo",
    description: "Crate Rust scaricati. Cargo li scarica di nuovo quando un progetto ne ha bisogno.",
  },
  "common.gradle-caches": {
    en: "Gradle global cache",
    name: "Cache globale di Gradle",
    description: "Dipendenze scaricate da Gradle per tutti i progetti. Vengono riscaricate alla prossima compilazione.",
    note: "La prossima compilazione di ogni progetto Gradle scaricherà di nuovo le dipendenze.",
  },
  "common.maven-repository": {
    en: "Maven local repository",
    name: "Repository locale di Maven",
    description: "Dipendenze scaricate da Maven. Vengono riscaricate alla prossima compilazione.",
    note: "Vengono rimossi anche gli artefatti installati in locale con `mvn install`.",
  },
  "common.bun-cache": {
    en: "Bun cache",
    name: "Cache di Bun",
    description: `Pacchetti scaricati da Bun. ${REDOWNLOADED}`,
  },
  "common.composer-cache": {
    en: "Composer cache",
    name: "Cache di Composer",
    description: "Pacchetti PHP scaricati da Composer.",
  },
  "common.nuget-packages": {
    en: "NuGet packages",
    name: "Pacchetti NuGet",
    description: "Pacchetti scaricati da NuGet per i progetti .NET. Vengono riscaricati al prossimo restore.",
    note: "La prossima compilazione di ogni progetto .NET scaricherà di nuovo i pacchetti.",
  },
  "common.gradle-wrapper": {
    en: "Gradle wrapper downloads",
    name: "Download del wrapper Gradle",
    description: "Versioni di Gradle scaricate da `gradlew`. Il wrapper riscarica la versione che serve a un progetto.",
  },
  "common.android-cache": {
    en: "Android SDK cache",
    name: "Cache dell'SDK Android",
    description: "Cache dei download degli strumenti dell'SDK Android.",
  },
  "common.puppeteer-browsers": {
    en: "Puppeteer browsers",
    name: "Browser di Puppeteer",
    description: "Browser scaricati da Puppeteer per i test. Puppeteer li riscarica alla prossima installazione.",
  },
  "common.npm-logs": {
    en: "npm logs",
    name: "Log di npm",
    description: "Log di debug scritti da npm. Sono proposti solo quelli più vecchi di 7 giorni.",
  },
  "common.slack-cache": {
    en: "Slack cache",
    name: "Cache di Slack",
    description:
      "Immagini, file e codice che Slack tiene per aprirsi più in fretta. Slack li riscarica; messaggi, impostazioni e accesso restano.",
    note: "Chiudi prima Slack.",
  },
  "common.discord-cache": {
    en: "Discord cache",
    name: "Cache di Discord",
    description:
      "Immagini, video e codice che Discord tiene per aprirsi più in fretta. Discord li riscarica; impostazioni e accesso restano.",
    note: "Chiudi prima Discord.",
  },
  "common.teams-cache": {
    en: "Microsoft Teams cache",
    name: "Cache di Microsoft Teams",
    description:
      "Immagini, file e codice che Teams tiene per aprirsi più in fretta. Teams li riscarica, quindi il prossimo avvio è più lento; chat e impostazioni restano.",
    note: "Chiudi prima Teams, anche dall'icona vicino all'orologio.",
  },
  "common.vscode-cache": {
    en: "Visual Studio Code cache",
    name: "Cache di Visual Studio Code",
    description:
      "Codice compilato, pagine web e pacchetti di estensioni scaricati che VS Code tiene per avviarsi più in fretta. VS Code li ricrea; impostazioni, estensioni installate e file non salvati restano.",
    note: "Chiudi prima Visual Studio Code.",
  },
  "common.cursor-cache": {
    en: "Cursor cache",
    name: "Cache di Cursor",
    description:
      "Codice compilato, pagine web e pacchetti di estensioni scaricati che Cursor tiene per avviarsi più in fretta. Cursor li ricrea; impostazioni, chat, estensioni installate e file non salvati restano.",
    note: "Chiudi prima Cursor.",
  },
  "common.jetbrains-logs": {
    en: "JetBrains IDEs and Android Studio logs",
    name: "Log degli IDE JetBrains e di Android Studio",
    description:
      "File di log degli IDE, una cartella per versione. Sono proposti solo quelli non modificati da 14 giorni.",
  },
  "common.gradle-daemon-logs": {
    en: "Old Gradle daemon logs",
    name: "Vecchi log del daemon di Gradle",
    description:
      "Log del processo in background di Gradle, una cartella per versione. Sono proposte solo le versioni non usate da 14 giorni; Gradle ricrea la cartella quando serve.",
  },
  "common.android-emulator-snapshots": {
    en: "Android emulator snapshots",
    name: "Snapshot dell'emulatore Android",
    description:
      "Stati salvati che fanno partire in fretta gli emulatori Android. Gli emulatori, le loro app e i loro dati restano; il prossimo avvio sarà completo.",
    note: "Gli snapshot salvati da te vanno persi. Chiudi prima l'emulatore.",
  },
  "common.huggingface-models": {
    en: "Hugging Face models and datasets",
    name: "Modelli e dataset di Hugging Face",
    description:
      "Modelli di IA e dataset scaricati dagli strumenti di Hugging Face, elencati uno per uno. Un programma che ne ha bisogno li riscarica: possono essere molti gigabyte.",
    note: "Tieni i modelli che non sono più online o a cui non hai più accesso.",
  },
  "common.ollama-models": {
    en: "Ollama models",
    name: "Modelli di Ollama",
    description:
      "Tutti i modelli di IA scaricati da Ollama. Non vengono riscaricati da soli: esegui `ollama pull` per ognuno che rivuoi.",
    note: "I modelli creati da te con `ollama create` vanno persi. Per toglierne uno solo usa `ollama rm`.",
  },
  "common.lmstudio-models": {
    en: "LM Studio models",
    name: "Modelli di LM Studio",
    description:
      "Modelli di IA scaricati da LM Studio, raggruppati per autore. Non vengono riscaricati da soli: devi cercarli di nuovo in LM Studio.",
    note: "Sono compresi i file di modelli copiati lì da te. Chiudi prima LM Studio.",
  },
  "common.torch-hub": {
    en: "PyTorch Hub models",
    name: "Modelli di PyTorch Hub",
    description:
      "Modelli di IA scaricati da PyTorch. Un programma che ne ha bisogno li riscarica.",
    note: "Tieni i file che hai messo lì tu.",
  },
  "common.docker": {
    en: "Docker unused data",
    name: "Dati Docker inutilizzati",
    description:
      "Container fermi, immagini inutilizzate, cache di build e volumi inutilizzati, come riportati da `docker system df`. Compare solo se Docker è installato e in esecuzione.",
    note: "Docker li elimina definitivamente: non vanno nel Cestino. I volumi inutilizzati possono contenere dati e sono segnati come Attenzione.",
  },
  "common.trash": {
    en: "Trash",
    name: "Cestino",
    description: "File che hai già spostato nel Cestino.",
    note: "Svuotare il Cestino è definitivo.",
  },
  "common.app-leftovers": {
    en: "Leftovers of uninstalled apps",
    name: "Resti di app disinstallate",
    description:
      "Dati lasciati dalle app quando sono state rimosse: impostazioni, cache e documenti che tenevano per sé. Sono elencate solo cartelle di app non più installate; tutto ciò che appartiene a un'app ancora installata, o a un'altra app dello stesso produttore, viene lasciato stare.",
    note: "Controlla i nomi: se pensi di reinstallare l'app, le sue impostazioni andranno perse.",
  },

  // ── macOS ──
  "macos.user-caches": {
    en: "App caches",
    name: "Cache delle app",
    description:
      "Cache che le app tengono in ~/Library/Caches. Le app le ricreano quando servono; il primo avvio dopo può essere più lento.",
    note: "Chiudi le app prima di pulire le loro cache.",
  },
  "macos.temp": {
    en: "Temporary files",
    name: "File temporanei",
    description: "La tua cartella temporanea. Sono proposti solo gli elementi non toccati da 3 giorni.",
  },
  "macos.browser-caches": {
    en: "Browser caches",
    name: "Cache dei browser",
    description:
      "Copie di pagine web e immagini tenute dai browser (Chrome, Edge, Brave, Firefox, Opera, Vivaldi, Arc). Vengono riscaricate mentre navighi, quindi le prime visite sono più lente. Preferiti, cronologia, cookie, password e schede aperte non vengono toccati.",
    note: "Chiudi prima il browser.",
  },
  "macos.spotify-cache": {
    en: "Spotify cache",
    name: "Cache di Spotify",
    description:
      "Musica e immagini che Spotify conserva dopo l'ascolto. Spotify le riscarica quando ascolti.",
    note: "Chiudi prima Spotify. I brani scaricati per l'ascolto offline sono altrove, ma alcune versioni potrebbero doverli riscaricare.",
  },
  "macos.device-updates": {
    en: "iPhone and iPad system updates",
    name: "Aggiornamenti di sistema di iPhone e iPad",
    description:
      "File di installazione di iOS e iPadOS (.ipsw) scaricati per aggiornare o ripristinare un dispositivo da questo computer, vecchi di almeno 14 giorni. Il dispositivo non viene toccato; il file viene riscaricato se serve.",
  },
  "macos.xcode-derived-data": {
    en: "Xcode DerivedData",
    name: "DerivedData di Xcode",
    description:
      "Prodotti di build e indici di Xcode. Xcode li ricrea; la prossima build di ogni progetto sarà più lenta.",
  },
  "macos.xcode-device-support": {
    en: "Xcode device support files",
    name: "File di supporto dispositivi di Xcode",
    description:
      "Simboli di debug copiati dagli iPhone e iPad che hai collegato. Xcode li copia di nuovo quando ricolleghi il dispositivo.",
  },
  "macos.xcode-archives": {
    en: "Xcode archives",
    name: "Archivi di Xcode",
    description:
      "Build delle app archiviate per la distribuzione. Servono per simbolicare i crash report di quelle build.",
  },
  "macos.ios-simulators": {
    en: "Unavailable iOS simulators",
    name: "Simulatori iOS non disponibili",
    description:
      "Simulatori il cui runtime iOS non è più installato, quindi non possono comunque funzionare. Rimossi con `xcrun simctl delete unavailable`.",
    note: "Eliminati definitivamente dallo strumento simctl di Xcode.",
  },
  "macos.npm-cache": {
    en: "npm cache",
    name: "Cache di npm",
    description: `Pacchetti scaricati da npm. ${REDOWNLOADED}`,
  },
  "macos.pnpm-store": {
    en: "pnpm store",
    name: "Archivio di pnpm",
    description:
      "Archivio condiviso dei pacchetti di pnpm. I progetti installati continuano a funzionare; pnpm riscarica i pacchetti per le nuove installazioni.",
  },
  "macos.yarn-cache": { en: "Yarn cache", name: "Cache di Yarn", description: "Pacchetti scaricati da Yarn." },
  "macos.pip-cache": { en: "pip cache", name: "Cache di pip", description: "Pacchetti Python scaricati da pip." },
  "macos.homebrew-cache": {
    en: "Homebrew downloads",
    name: "Download di Homebrew",
    description: "Programmi di installazione scaricati da Homebrew. Le formule installate non vengono toccate.",
  },
  "macos.cocoapods-cache": {
    en: "CocoaPods cache",
    name: "Cache di CocoaPods",
    description: "Pod scaricati da CocoaPods.",
  },
  "macos.go-build-cache": {
    en: "Go build cache",
    name: "Cache di build di Go",
    description: "Pacchetti Go compilati. `go build` li ricrea.",
  },
  "macos.xcode-cache": {
    en: "Xcode caches",
    name: "Cache di Xcode",
    description: "Cache di Xcode e del Simulatore iOS. Xcode le ricrea quando servono.",
    note: "Chiudi prima Xcode.",
  },
  "macos.playwright-browsers": {
    en: "Playwright browsers",
    name: "Browser di Playwright",
    description: "Browser scaricati da Playwright per i test. `npx playwright install` li riscarica.",
  },
  "macos.python-uv-poetry": {
    en: "uv and Poetry caches",
    name: "Cache di uv e Poetry",
    description: "Pacchetti Python scaricati da uv e Poetry.",
  },
  "macos.deno-cache": { en: "Deno cache", name: "Cache di Deno", description: "Moduli scaricati da Deno." },
  "macos.user-logs": {
    en: "App logs",
    name: "Log delle app",
    description: "File di log scritti dalle app in ~/Library/Logs. Sono proposti solo quelli più vecchi di 7 giorni.",
  },
  "macos.crash-reports": {
    en: "Crash reports",
    name: "Rapporti di arresto anomalo",
    description: "Rapporti salvati quando le app si sono chiuse in modo anomalo. Sono proposti solo quelli più vecchi di 7 giorni.",
  },
  "macos.downloaded-installers": {
    en: "Installers in Downloads",
    name: "Programmi di installazione in Download",
    description:
      "Immagini disco e pacchetti di installazione (.dmg, .pkg, .xip) scaricati più di 14 giorni fa. Una volta installata l'app, il programma di installazione non serve più.",
    note: "Tieni i programmi di installazione delle app che non potresti riscaricare.",
  },

  // ── Linux ──
  "linux.user-cache": {
    en: "App caches",
    name: "Cache delle app",
    description:
      "Cache che le app tengono nella cartella cache XDG (di solito ~/.cache). Le app le ricreano quando servono.",
    note: "Chiudi le app prima di pulire le loro cache.",
  },
  "linux.thumbnails": {
    en: "Thumbnails",
    name: "Miniature",
    description: "Anteprime create dal file manager. Vengono ricreate quando sfogli le cartelle.",
  },
  "linux.temp": {
    en: "Temporary files",
    name: "File temporanei",
    description:
      "I tuoi file nella cartella temporanea non toccati da 7 giorni. I file degli altri utenti non vengono mai toccati.",
  },
  "linux.browser-caches": {
    en: "Browser caches",
    name: "Cache dei browser",
    description:
      "Copie di pagine web e immagini tenute dai browser (Chrome, Chromium, Edge, Brave, Firefox, Opera, Vivaldi). Vengono riscaricate mentre navighi, quindi le prime visite sono più lente. Preferiti, cronologia, cookie, password e schede aperte non vengono toccati.",
    note: "Chiudi prima il browser.",
  },
  "linux.spotify-cache": {
    en: "Spotify cache",
    name: "Cache di Spotify",
    description:
      "Musica e immagini che Spotify conserva dopo l'ascolto. Spotify le riscarica quando ascolti.",
    note: "Chiudi prima Spotify. I brani scaricati per l'ascolto offline sono altrove, ma alcune versioni potrebbero doverli riscaricare.",
  },
  "linux.steam-shader-cache": {
    en: "Steam shader cache",
    name: "Cache degli shader di Steam",
    description:
      "Shader grafici compilati, una cartella per gioco. Steam li riscarica o li ricrea; il primo avvio di un gioco dopo può essere più lento e avere brevi scatti. Per i giochi Windows la cartella può contenere anche video convertiti: finché Steam non li riscarica, alcune scene potrebbero non vedersi.",
    note: "Chiudi prima Steam. Giochi e salvataggi non vengono toccati.",
  },
  "linux.zoom-logs": {
    en: "Zoom logs",
    name: "Log di Zoom",
    description:
      "File di log scritti da Zoom. Sono proposti solo quelli più vecchi di 7 giorni.",
  },
  "linux.npm-cache": {
    en: "npm cache",
    name: "Cache di npm",
    description: `Pacchetti scaricati da npm. ${REDOWNLOADED}`,
  },
  "linux.pnpm-store": {
    en: "pnpm store",
    name: "Archivio di pnpm",
    description:
      "Archivio condiviso dei pacchetti di pnpm. I progetti installati continuano a funzionare; pnpm riscarica i pacchetti per le nuove installazioni.",
  },
  "linux.yarn-cache": { en: "Yarn cache", name: "Cache di Yarn", description: "Pacchetti scaricati da Yarn." },
  "linux.pip-cache": { en: "pip cache", name: "Cache di pip", description: "Pacchetti Python scaricati da pip." },
  "linux.homebrew-cache": {
    en: "Homebrew downloads",
    name: "Download di Homebrew",
    description: "Programmi di installazione scaricati da Homebrew su Linux. Le formule installate non vengono toccate.",
  },
  "linux.go-build-cache": {
    en: "Go build cache",
    name: "Cache di build di Go",
    description: "Pacchetti Go compilati. `go build` li ricrea.",
  },
  "linux.playwright-browsers": {
    en: "Playwright browsers",
    name: "Browser di Playwright",
    description: "Browser scaricati da Playwright per i test. `npx playwright install` li riscarica.",
  },
  "linux.python-uv-poetry": {
    en: "uv and Poetry caches",
    name: "Cache di uv e Poetry",
    description: "Pacchetti Python scaricati da uv e Poetry.",
  },
  "linux.deno-cache": { en: "Deno cache", name: "Cache di Deno", description: "Moduli scaricati da Deno." },
  "linux.composer-cache": {
    en: "Composer cache (XDG)",
    name: "Cache di Composer (XDG)",
    description: "Pacchetti PHP scaricati da Composer.",
  },
  "linux.xsession-errors": {
    en: "Old X session logs",
    name: "Vecchi log della sessione X",
    description: "Log delle sessioni grafiche precedenti.",
  },
  "linux.downloaded-packages": {
    en: "Packages in Downloads",
    name: "Pacchetti in Download",
    description:
      "Pacchetti software (.deb, .rpm) scaricati più di 14 giorni fa. Una volta installato il pacchetto, il file scaricato non serve più.",
    note: "Tieni i pacchetti che non potresti riscaricare.",
  },

  // ── Windows ──
  "windows.temp": {
    en: "Temporary files",
    name: "File temporanei",
    description:
      "La tua cartella temporanea (%TEMP%). Sono proposti solo gli elementi non toccati da 2 giorni; i file in uso vengono saltati.",
  },
  "windows.thumbnail-cache": {
    en: "Explorer thumbnail cache",
    name: "Cache delle miniature di Esplora file",
    description: "Anteprime create da Esplora file. Windows le ricrea quando sfogli le cartelle.",
    note: "I file in uso da Esplora file vengono saltati.",
  },
  "windows.directx-shader-cache": {
    en: "DirectX shader cache",
    name: "Cache degli shader DirectX",
    description:
      "Shader grafici compilati. Giochi e app li ricreano; il primo avvio dopo può avere brevi scatti.",
  },
  "windows.browser-caches": {
    en: "Browser caches",
    name: "Cache dei browser",
    description:
      "Copie di pagine web e immagini tenute dai browser (Chrome, Edge, Brave, Firefox, Opera, Vivaldi). Vengono riscaricate mentre navighi, quindi le prime visite sono più lente. Preferiti, cronologia, cookie, password e schede aperte non vengono toccati.",
    note: "Chiudi prima il browser.",
  },
  "windows.spotify-cache": {
    en: "Spotify cache",
    name: "Cache di Spotify",
    description:
      "Musica e immagini che Spotify conserva dopo l'ascolto. Spotify le riscarica quando ascolti.",
    note: "Chiudi prima Spotify. I brani scaricati per l'ascolto offline sono altrove, ma alcune versioni potrebbero doverli riscaricare.",
  },
  "windows.zoom-logs": {
    en: "Zoom logs",
    name: "Log di Zoom",
    description:
      "File di log scritti da Zoom. Sono proposti solo quelli più vecchi di 7 giorni.",
  },
  "windows.squirrel-temp": {
    en: "App installer leftovers (SquirrelTemp)",
    name: "Resti di installazioni di app (SquirrelTemp)",
    description:
      "File temporanei lasciati dal programma di installazione che Slack, Discord e altre app usano per installarsi e aggiornarsi. Sono proposti solo gli elementi non toccati da 14 giorni; le app installate non vengono toccate.",
  },
  "windows.device-updates": {
    en: "iPhone and iPad system updates",
    name: "Aggiornamenti di sistema di iPhone e iPad",
    description:
      "File di installazione di iOS e iPadOS (.ipsw) scaricati per aggiornare o ripristinare un dispositivo da questo computer, vecchi di almeno 14 giorni. Il dispositivo non viene toccato; il file viene riscaricato se serve.",
  },
  "windows.npm-cache": {
    en: "npm cache",
    name: "Cache di npm",
    description: `Pacchetti scaricati da npm. ${REDOWNLOADED}`,
  },
  "windows.pnpm-store": {
    en: "pnpm store",
    name: "Archivio di pnpm",
    description:
      "Archivio condiviso dei pacchetti di pnpm. I progetti installati continuano a funzionare; pnpm riscarica i pacchetti per le nuove installazioni.",
  },
  "windows.yarn-cache": { en: "Yarn cache", name: "Cache di Yarn", description: "Pacchetti scaricati da Yarn." },
  "windows.pip-cache": { en: "pip cache", name: "Cache di pip", description: "Pacchetti Python scaricati da pip." },
  "windows.go-build-cache": {
    en: "Go build cache",
    name: "Cache di build di Go",
    description: "Pacchetti Go compilati. `go build` li ricrea.",
  },
  "windows.gpu-shader-caches": {
    en: "Graphics driver shader caches",
    name: "Cache degli shader dei driver grafici",
    description:
      "Shader compilati dai driver NVIDIA e AMD. I giochi li ricreano; il primo avvio dopo può avere brevi scatti.",
  },
  "windows.playwright-browsers": {
    en: "Playwright browsers",
    name: "Browser di Playwright",
    description: "Browser scaricati da Playwright per i test. `npx playwright install` li riscarica.",
  },
  "windows.python-uv-poetry": {
    en: "uv and Poetry caches",
    name: "Cache di uv e Poetry",
    description: "Pacchetti Python scaricati da uv e Poetry.",
  },
  "windows.deno-cache": { en: "Deno cache", name: "Cache di Deno", description: "Moduli scaricati da Deno." },
  "windows.crash-dumps": {
    en: "Crash dumps",
    name: "Dump di arresto anomalo",
    description: "Dump di memoria salvati quando le app si sono chiuse in modo anomalo.",
  },
  "windows.error-reports": {
    en: "Windows Error Reporting files",
    name: "File di Segnalazione errori Windows",
    description: "Rapporti di errore già inviati o in coda in Segnalazione errori Windows per il tuo utente.",
  },
  "windows.downloaded-installers": {
    en: "Installers in Downloads",
    name: "Programmi di installazione in Download",
    description:
      "Programmi di installazione e pacchetti (.msi, .msix, file .exe di installazione) scaricati più di 14 giorni fa. Una volta installata l'app, il programma di installazione non serve più.",
    note: "Tieni i programmi di installazione delle app che non potresti riscaricare.",
  },
};

/** Why a startup program is suggested, by its name in core/rules/startup.toml. */
export const STARTUP_IT: Record<string, string> = {
  "Xbox Game Bar": "Sovrapposizione di gioco per registrare e chattare. Non serve se non registri o trasmetti giochi.",
  "Xbox app": "Serve solo mentre usi l'app Xbox o PC Game Pass.",
  Calculator: "Funziona allo stesso modo quando la apri; non ha bisogno di restare in background.",
  "Phone Link": "Collega un telefono Android o un iPhone. Non serve se non lo usi.",
  "Tips and Get Help": "Suggerimenti di Windows e app Assistenza. Si aprono senza problemi quando ti servono.",
  Cortana: "Assistente vocale ritirato. Puoi tenerlo spento senza problemi.",
  "Microsoft Teams (personal)": "Avvia Teams all'accesso. Spegnilo se lo apri solo per le riunioni.",
  Skype: "Skype è stato ritirato. Puoi impedirne l'avvio senza problemi.",
  "Microsoft Edge startup boost": "Precarica Edge all'accesso. Edge si apre normalmente anche senza.",
  OneDrive: "Mantiene sincronizzati i tuoi file. Spegnilo solo se non usi OneDrive.",
  "Adobe background services":
    "Aggiornamenti di Adobe e servizi di Creative Cloud. Ripartono quando apri un'app Adobe.",
  "Google updater":
    "Tiene aggiornati Chrome e le altre app Google, correzioni di sicurezza comprese. Chrome si aggiorna anche mentre è aperto.",
  "Microsoft AutoUpdate":
    "Cerca aggiornamenti di Office in background. Le app di Office possono comunque cercarli quando sono aperte.",
  "Zoom helper": "Servizio in background di Zoom. Zoom funziona lo stesso quando lo apri.",
  "Tracker file indexer": "Indicizza i tuoi file per la ricerca. Senza, la ricerca diventa più lenta.",
  "Software updates notifier": "Cerca aggiornamenti in background. Puoi sempre aggiornare a mano.",
  "Evolution reminders": "Promemoria del calendario di Evolution. Non serve se non usi il calendario di Evolution.",
  Spotify: "Apre Spotify all'accesso. Si avvia normalmente quando lo apri.",
  Discord: "Apre Discord all'accesso. Si avvia normalmente quando lo apri.",
  Steam: "Apre Steam all'accesso, soprattutto per aggiornare i giochi in background.",
  "Epic Games Launcher": "Apre il launcher di Epic all'accesso. Si avvia normalmente quando lo apri.",
  Dropbox: "Mantiene sincronizzati i tuoi file. Spegnilo solo se non usi Dropbox.",
};
