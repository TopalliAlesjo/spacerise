<div align="center">

<img src="app/app-icon.svg" width="96" alt="Logo di Spacerise">

# Spacerise

**Guarda cosa riempie il disco. Libera spazio senza rompere niente.**

[![CI](https://github.com/TopalliAlesjo/spacerise/actions/workflows/ci.yml/badge.svg)](https://github.com/TopalliAlesjo/spacerise/actions/workflows/ci.yml)
[![Licenza: MIT](https://img.shields.io/badge/licenza-MIT-blue.svg)](LICENSE)
![macOS · Windows · Linux](https://img.shields.io/badge/piattaforme-macOS%20·%20Windows%20·%20Linux-informational)

[![Read in English](https://img.shields.io/badge/Read_in-English-2f6fed?style=for-the-badge)](README.md)

**🔒 100% offline · nessuna telemetria · nessun account · niente esce dal tuo computer**

</div>

---

Spacerise è un programma gratuito e open source per pulire il disco su **macOS, Windows e Linux**, con
un'app desktop (in inglese e italiano) e uno strumento da riga di comando basati sullo stesso motore in Rust.

- **Guarda** cosa occupa spazio con una mappa interattiva e un elenco ordinabile. Analizza
  un milione di file in circa due secondi su un SSD moderno. Trova qualsiasi cosa per nome e vedi cosa è
  cresciuto dall'ultima analisi.
- **Controlla tutto con un clic:** file inutili, applicazioni, file grandi, duplicati in Download e
  vecchi screenshot, riassunti in una sola pagina.
- **Cosa è cambiato:** app installate, aggiornate, rimosse o cresciute, e programmi che hanno iniziato ad
  avviarsi da soli, senza un servizio in background.
- **Trova** cosa si può rimuovere in sicurezza: cache delle app, `node_modules`, `target/` di Rust, DerivedData
  di Xcode, cache dei gestori di pacchetti, residui di Docker, vecchi log, file grandi e vecchi,
  duplicati e cartelle vuote.
- **Libera** spazio sapendo esattamente cosa succederà. I file vanno nel cestino, ogni pulizia ha
  un'anteprima e le cartelle di sistema non vengono mai toccate. Hai cambiato idea? **Annulla** rimette tutto a posto.
- **Disinstalla le app:** ogni app installata con la sua dimensione, i suoi dati e quando l'hai usata l'ultima volta. Su
  macOS Spacerise sposta l'app, e i dati che sono sicuramente suoi, nel cestino dopo la
  consueta anteprima. Su Windows un
  clic e una conferma avviano il programma di disinstallazione dell'app, o rimuovono un'app dello Store; poi Spacerise
  propone di rimuovere le cartelle di dati rimaste. Su Linux apre
  il tuo gestore del software.
- **Pulisci dopo le app disinstallate:** trova le cartelle di dati che le app hanno lasciato quando le
  hai rimosse, con prudenza (niente di un'app ancora installata).
- **Di chi è questa DLL?** Spacerise non rimuove mai DLL e driver, ma ti aiuta a verificarli:
  produttore, prodotto, versione, processore, presenza di una firma, app o progetto a cui appartiene la
  cartella e programmi vicini che la usano. Il file viene solo letto, mai caricato.
- **Tieni d'occhio lo spazio libero:** guarda come è cambiato nel tempo su ogni disco ed esporta la mappa dello spazio
  in CSV.
- **Libera memoria** in modo onesto: guarda quali app usano la RAM e chiudi quelle che non ti
  servono, in modo che possano ancora chiederti di salvare (macOS e Windows). Disattiva i programmi
  che si avviano da soli (Xbox Game Bar, programmi di aggiornamento, app di chat, ...), in modo reversibile.

## Installazione

Scarica il file per il tuo sistema dalla
[pagina delle release](https://github.com/TopalliAlesjo/spacerise/releases/latest).

| Sistema | App desktop | Riga di comando |
|---|---|---|
| **macOS** (Apple Silicon) | `Spacerise_*_aarch64.dmg` | `spacerise-cli-*-aarch64-apple-darwin.tar.gz` |
| **macOS** (Intel) | `Spacerise_*_x64.dmg` | `spacerise-cli-*-x86_64-apple-darwin.tar.gz` |
| **Windows** | `Spacerise_*_x64-setup.exe` o `.msi` | `spacerise-cli-*-x86_64-pc-windows-msvc.zip` |
| **Linux** | `.AppImage`, `.deb` o `.rpm` | `spacerise-cli-*-x86_64-unknown-linux-gnu.tar.gz` |

Ogni release contiene anche un file `SHA256SUMS.txt`. Per verificare un download, metti entrambi nella stessa cartella ed esegui
`shasum -a 256 --ignore-missing -c SHA256SUMS.txt` (macOS) o
`sha256sum --ignore-missing -c SHA256SUMS.txt` (Linux).

Per ogni release vengono generati anche i manifest per Homebrew, winget e Scoop (vedi
[packaging/README.md](packaging/README.md)), ma non sono ancora pubblicati in un tap, in un bucket o su winget.

> [!NOTE]
> Spacerise non è autenticato da Apple, quindi macOS lo blocca la prima volta. Aprilo una volta e scegli
> **Fine** (non **Sposta nel Cestino**). Poi apri **Impostazioni di Sistema → Privacy e sicurezza**, scorri fino a
> **Sicurezza** e fai clic su **Apri comunque** accanto a Spacerise: il pulsante compare solo dopo che hai provato ad
> aprire l'app. Dopo un aggiornamento potresti dover riattivare l'Accesso completo al disco.
>
> Se macOS dice che la versione 0.6.0 o una precedente è **danneggiata**, installa una versione più recente.
>
> Windows SmartScreen potrebbe chiederti di fare clic su **Ulteriori informazioni → Esegui comunque**.

## Perché è sicuro

Gli strumenti di pulizia possono fare danni. Spacerise è costruito in modo che la strada sicura sia l'unica
facile.

1. **Prima il cestino.** File e cartelle vengono spostati nel cestino di sistema, quindi puoi
   ripristinarli. Spacerise può anche rimettere a posto un'intera pulizia: **Annulla** subito dopo una pulizia o nella
   Cronologia, oppure `spacerise undo`. Non sostituisce mai ciò che nel frattempo si trova nella posizione originale.
   L'eliminazione definitiva è una scelta separata, e per confermarla devi scrivere `ELIMINA`. Dopo una
   pulizia puoi anche liberarne subito lo spazio: prima ti viene chiesta conferma, e viene eliminato solo ciò che quella pulizia
   ha spostato nel cestino.
2. **Vedi sempre il piano.** Prima che succeda qualcosa ricevi l'elenco esatto di percorsi e
   dimensioni, e puoi espandere ogni cartella per vedere tutti i file. Una **simulazione** mostra il risultato
   senza cambiare niente.
3. **Un elenco di protezioni che non si può aggirare.** Ogni percorso passa da un controllo di sicurezza,
   e la pulizia accetta solo i percorsi approvati (lo impone il sistema di tipi di Rust).
   Il controllo guarda dentro ogni cartella, a qualsiasi profondità, e viene ripetuto subito prima di ogni
   eliminazione. Non tocca mai:
   - **DLL e driver** (`.dll`, `.ocx`, `.sys`, `.drv`, `.cpl`), su qualsiasi sistema. Altri programmi
     potrebbero averne bisogno, quindi sta a te verificarli: una cartella che ne contiene anche uno solo resta intera ed è
     elencata come "da verificare", e un cestino che ne contiene uno non viene svuotato
   - cartelle di sistema: `/System`, `/usr`, `/etc`, `C:\Windows`, `Program Files`, …
   - file di altri utenti
   - password e chiavi: portachiavi, `~/.ssh`, `~/.gnupg`, token delle CLI cloud, …
   - librerie di foto e musica, Mail, Messaggi, iCloud Drive
   - altri dischi, e cartelle con dentro un disco montato o una cartella illeggibile
   - dati delle app, tranne le cartelle di cache indicate da una regola di pulizia e, quando disinstalli
     un'app, le cartelle che hanno esattamente il suo nome
   - app di Apple, app in esecuzione e app installate per tutti gli utenti
   - tutto ciò che in un repository git non è ignorato da `.gitignore`, e `.git` stesso
   - tutto ciò che è cambiato da quando l'hai controllato: per ciò che scegli a mano e per gli elementi **Da controllare**
     e **Attenzione**, il numero di file, la dimensione totale e la data più recente devono essere gli
     stessi dell'anteprima. Le cache indicate come **Sicuro** cambiano di continuo mentre le app sono in uso, quindi per
     quelle si confronta solo la data dell'elemento (e la dimensione, per un singolo file)
   - ogni cartella che proteggi tu nelle Impostazioni (`spacerise protect add <cartella>`)

   Se lo vuoi davvero, l'opzione per **forzare** (un clic e una conferma, o `--force`) pulisce gli elementi
   saltati perché si trovano in un repository git (o ne contengono uno), sono dati di app, sono cambiati o
   sono solo nel cloud. Le altre protezioni, DLL comprese, non si possono mai scavalcare, e
   nella disinstallazione di un'app non si può forzare né eliminare in modo definitivo.
4. **Analisi prudente.** I collegamenti simbolici non vengono mai seguiti. Gli hard link si contano una volta sola.
   Non si entra negli altri dischi montati dentro una cartella. I file cloud (iCloud, OneDrive,
   Dropbox) che non sono sul disco **non vengono mai scaricati**: sono indicati come "solo nel cloud".
5. **Livelli di rischio.** Ogni regola di pulizia è indicata come **Sicuro**, **Da controllare** o **Attenzione**. Solo
   gli elementi Sicuri sono già selezionati, e le azioni definitive (come il prune di Docker) non lo sono mai.
6. **Un registro di ogni pulizia.** Cosa, quando e quanto, conservato sul tuo computer (`spacerise history`).
   C'è anche una pulizia interrotta da un arresto anomalo o da un'interruzione di corrente, e si può annullare.
7. **Mai diritti di amministratore.** Spacerise non chiede mai `sudo` né l'accesso come amministratore. Su Windows
   può chiederlo il programma di disinstallazione di un'app.

Le scelte di progetto alla base di tutto questo sono in [DECISIONS.md](DECISIONS.md), e i test di
sicurezza sono in [`core/tests/safety.rs`](core/tests/safety.rs).

## Privacy

Spacerise funziona **100% offline**. Non ha **telemetria, statistiche di utilizzo, segnalazione degli arresti anomali
né controllo degli aggiornamenti**, e **non invia dati** ad alcun server.

Gli unici programmi che avvia sono:

- Finder, Esplora file o il tuo gestore di file, Impostazioni di Sistema, la pagina di Windows delle app installate o
  il gestore del software di Linux, quando fai clic su un pulsante che li apre
- su Windows, il programma di disinstallazione di un'app, quando confermi di volerla disinstallare
- Docker e `simctl` di Xcode (tramite `xcrun`), per chiedere informazioni sui loro dati e pulirli se
  lo decidi
- su macOS, `mdfind` di Spotlight, per elencare le app installate, quando le hai usate l'ultima volta e le altre copie di
  un'app (se non risponde, i dati dell'app che disinstalli restano)
- su Linux, `dpkg-query` o `rpm`, per sapere da quale pacchetto arriva un'app
- quando chiudi o fermi un programma, o attivi e disattivi un programma all'avvio: `osascript` e `launchctl`
  (macOS), `taskkill` (Windows), `systemctl --user` (Linux)

Ciò che conserva resta sul tuo computer:

- il registro delle pulizie, con la posizione di ogni elemento nel cestino, per poterlo rimettere a posto
- le dimensioni delle cartelle più grandi dopo ogni analisi, per mostrare cosa è cambiato
- le tue app con versione e dimensione, e i programmi all'avvio, ogni volta che vengono elencati, e cosa
  è cambiato tra due elenchi (conservato 90 giorni)
- lo spazio libero di ogni disco (al massimo un valore ogni 6 ore, conservato 400 giorni), per disegnare l'andamento
- le tue impostazioni, come le cartelle che hai protetto

La cronologia delle analisi, i cambiamenti e lo spazio libero si possono disattivare ed eliminare nelle Impostazioni.

## Riga di comando

```bash
spacerise scan ~/Projects               # cosa occupa spazio, ad albero, e cosa è cambiato
spacerise scan ~ --find '*.iso'         # trova file e cartelle per nome, dal più grande
spacerise disks                         # spazio totale, usato e libero per disco
spacerise analyze                       # cosa potrebbe liberare la Pulizia intelligente (non elimina niente)
spacerise clean --category node_modules --dry-run
spacerise clean --category package-cache          # chiede prima di spostare nel cestino
spacerise duplicates ~/Pictures
spacerise large ~ --min-size 1GB --type video
spacerise old --months 6                # Download e Scrivania
spacerise screenshots --days 90         # vecchi screenshot: Scrivania, Immagini, Download
spacerise empty ~/Documents             # cartelle senza niente dentro
spacerise remove ~/Downloads/old.iso    # con anteprima, spostato nel cestino
spacerise inspect helper.dll            # a chi appartiene una DLL o un driver
spacerise apps                          # app installate, dalla più grande
spacerise uninstall "Some App" --dry-run          # cosa verrebbe rimosso: l'app e i suoi dati
spacerise uninstall com.vendor.App      # macOS: nel cestino; Windows: avvia la sua disinstallazione
spacerise changes                       # app installate, aggiornate, rimosse o cresciute
spacerise memory                        # uso della RAM e app che ne usano di più
spacerise startup list                  # programmi che si avviano da soli
spacerise startup disable <id>          # ne disattiva uno (reversibile: startup enable)
spacerise history                       # pulizie passate, i loro id e cosa si può rimettere a posto
spacerise undo                          # rimette a posto ciò che l'ultima pulizia ha spostato nel cestino
spacerise purge                         # ne libera lo spazio: elimina per sempre ciò che ha spostato lì
spacerise undo 3a63ea79 --yes           # un'altra pulizia, senza chiedere
```

Ogni comando accetta `--json` per gli script. `clean`, `remove`, `uninstall`, `undo`
e `purge` richiedono `--yes` quando non sono eseguiti in un terminale. `clean` e `remove` saltano il cestino con
`--permanent`. DLL e driver sono elencati come
"da verificare" e non vengono mai rimossi, qualunque sia l'opzione.

Codici di uscita: `0` quando il comando ha fatto ciò che è stato chiesto (anteprime comprese), `1` quando non è riuscito, quando
la pulizia di un elemento non è riuscita o quando niente di ciò che è stato chiesto si poteva pulire, `2` per argomenti sbagliati (una categoria
o un percorso che non esiste è `1`). Un elemento rifiutato o saltato mentre altri sono stati puliti viene
elencato, e il codice resta `0`. `clean --json` elenca in `errors` le categorie che non è stato possibile
controllare, come Docker quando non è in esecuzione. È un errore solo se le avevi chieste con
`--category` e non c'era altro da pulire.

## Cosa conosce la Pulizia intelligente

| Categoria | Esempi |
|---|---|
| Cache di sistema e app | browser (Chrome, Edge, Brave, Firefox, Opera, Vivaldi, Arc) in ogni profilo, Slack, Discord, Teams, Spotify, VS Code, Cursor, shader di Steam, `~/Library/Caches` (macOS), `%TEMP%`, miniature di Esplora file (Windows), `~/.cache` (Linux, rispetta XDG) |
| File di sviluppo | `node_modules`, `target/` di Rust, `__pycache__`, `.venv`, `.gradle`, `.next`, `.svelte-kit`, `.nuxt`, `.turbo`, `build/` di Gradle/Flutter, `.build` di Swift, DerivedData e cache di Xcode, simulatori iOS non disponibili, snapshot dell'emulatore Android, modelli AI (Hugging Face, Ollama, LM Studio, PyTorch) e altro |
| Cache dei pacchetti | npm, pnpm, Yarn, Bun, pip, uv, Poetry, Cargo, Homebrew, Go, Deno, Composer, NuGet, Gradle, Maven, CocoaPods, browser di Playwright e Puppeteer |
| Docker | immagini non usate, container fermi, cache di build, volumi non usati (tramite `docker system df`) |
| Log | vecchi log delle app e rapporti di arresto anomalo, log degli IDE JetBrains e di Android Studio |
| Vecchi download | programmi di installazione rimasti in Download da più di 14 giorni (`.dmg`, `.pkg`, `.msi`, `.exe` di installazione, `.deb`, `.rpm`) |
| Residui delle app | dati di app non più installate: `~/Library/Containers` e Application Support su macOS, cartelle AppData non usate su Windows, dati Flatpak e Snap su Linux |
| Cestino | dimensione del cestino, con l'opzione per svuotarlo |

In più **file grandi** (con qualsiasi soglia), **file vecchi** in Download e Scrivania, **vecchi screenshot**,
**duplicati** (dimensione, poi hash parziale, poi hash BLAKE3 completo) e **cartelle vuote** (escluse le
cartelle nascoste, i progetti, i repository, i database e ogni altro posto in cui un programma può aspettarsi di trovare la sua
cartella).

Le regole sono semplici file TOML in [`core/rules/`](core/rules), uno per sistema operativo. Per aggiungerne una basta una
piccola pull request: vedi [CONTRIBUTING.md](CONTRIBUTING.md).

## Confronto

Dati dal sito o dal repository di ciascun progetto, dicembre 2026. Le correzioni sono benvenute.

| | Licenza | macOS | Windows | Linux | Interfaccia | Scopo principale |
|---|---|:-:|:-:|:-:|---|---|
| **Spacerise** | MIT | ✓ | ✓ | ✓ | GUI + CLI | mappa del disco, pulizia con regole, duplicati |
| [WinDirStat](https://github.com/windirstat/windirstat) | GPL-3.0 | | ✓ | | GUI | mappa dell'uso del disco |
| [ncdu](https://dev.yorhel.nl/ncdu) | MIT | ✓ | | ✓ | interfaccia da terminale | esplorazione dell'uso del disco |
| [dua-cli](https://github.com/Byron/dua-cli) | MIT | ✓ | ✓ | ✓ | CLI + interfaccia da terminale | uso del disco, eliminazione interattiva |
| [dust](https://github.com/bootandy/dust) | Apache-2.0 | ✓ | ✓ | ✓ | CLI | uso del disco ad albero |
| [BleachBit](https://github.com/bleachbit/bleachbit) | GPL-3.0 | | ✓ | ✓ | GUI + CLI | pulizia di cache e dati personali |
| [Czkawka](https://github.com/qarmin/czkawka) | MIT (GTK, CLI) / GPL-3.0 (Krokiet) | ✓ | ✓ | ✓ | GUI + CLI | duplicati e file simili |
| [DaisyDisk](https://daisydiskapp.com) | proprietaria | ✓ | | | GUI | mappa dell'uso del disco |

## Sviluppo

Requisiti: Rust (stable), Node.js 20.19+ o 22.12+ e i
[prerequisiti di Tauri](https://v2.tauri.app/start/prerequisites/) per il tuo sistema operativo.

```bash
cargo test --workspace                  # tutti i test Rust (solo cartelle temporanee, mai i tuoi file)
cargo run -p spacerise -- scan .        # la CLI

cd app && npm install
npm run tauri dev                       # l'app desktop con ricaricamento automatico
npm run dev:mock                        # l'interfaccia in un browser con dati finti
```

La struttura del progetto:

```
core/   il motore: analisi, regole, controllo di sicurezza, pulizia, ricerche (nessun codice di interfaccia)
cli/    il comando `spacerise`
app/    l'app desktop: frontend Svelte, shell Tauri v2 in app/src-tauri
core/rules/   regole di pulizia, un file TOML per sistema operativo
```

Benchmark e come eseguirli: [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
Release: push su `main`, poi push di un tag `v*`; vedi [packaging/README.md](packaging/README.md).

## Licenza

[MIT](LICENSE) © Spacerise contributors
