// Italian translation of the interface. Keys are the English texts used in the code.
// `npm run check:i18n` lists texts that are missing here.

export const IT: Record<string, string> = {
  // ── Navigation and common ──
  Overview: "Panoramica",
  "Space map": "Mappa dello spazio",
  "Smart Clean": "Pulizia intelligente",
  "Large & old files": "File grandi e vecchi",
  Duplicates: "Duplicati",
  Memory: "Memoria",
  History: "Cronologia",
  Settings: "Impostazioni",
  Theme: "Tema",
  "System theme": "Tema di sistema",
  "Light theme": "Tema chiaro",
  "Dark theme": "Tema scuro",
  "100% offline · no telemetry": "100% offline · nessuna telemetria",
  Cancel: "Annulla",
  Close: "Chiudi",
  Dismiss: "Chiudi",
  Back: "Indietro",
  Clear: "Cancella",
  Remove: "Rimuovi",
  "Remove…": "Rimuovi…",
  "Remove {name}": "Rimuovi {name}",
  Stop: "Ferma",
  Find: "Cerca",
  "Loading…": "Caricamento…",
  "Searching…": "Ricerca in corso…",
  Starting: "Avvio",
  "Starting…": "Avvio…",
  Done: "Fatto",
  Hide: "Nascondi",
  "How?": "Come?",
  Version: "Versione",
  "Could not show this item: {error}": "Impossibile mostrare questo elemento: {error}",
  "Could not open the Trash: {error}": "Impossibile aprire il Cestino: {error}",
  "Show in Finder": "Mostra nel Finder",
  "Show in Explorer": "Mostra in Esplora file",
  "Show in folder": "Mostra nella cartella",
  "Checking items against the safety rules…": "Verifica degli elementi con le regole di sicurezza…",
  Home: "Inizio",
  Downloads: "Download",
  Desktop: "Scrivania",
  System: "Sistema",
  English: "English",
  Italiano: "Italiano",
  app: "app",
  cli: "riga di comando",

  // ── Sidebar groups and quick actions ──
  Pages: "Pagine",
  Clean: "Pulisci",
  Explore: "Esplora",
  Applications: "Applicazioni",
  "Quick actions": "Azioni rapide",
  "Search pages and actions": "Cerca pagine e azioni",
  "Nothing matches “{query}”.": "Nessun risultato per “{query}”.",
  "Find what can be cleaned": "Trova cosa si può pulire",
  "Scan a folder…": "Analizza una cartella…",
  "Scan your home folder": "Analizza la tua cartella Inizio",
  "Uninstall an app": "Disinstalla un'app",
  "Find large files": "Trova i file grandi",
  "Find old files": "Trova i file vecchi",
  "Find empty folders": "Trova le cartelle vuote",
  "Programs that start by themselves": "Programmi che si avviano da soli",
  "Undo a clean": "Annulla una pulizia",
  "Export the space map as CSV…": "Esporta la mappa dello spazio in CSV…",
  "Interface in English": "Interfaccia in inglese",
  "Interface in Italian": "Interfaccia in italiano",

  // ── Undo a clean ──
  "Undo clean": "Annulla pulizia",
  "Puts {count} item back where it was": "Rimette {count} elemento dov'era",
  "Puts {count} items back where they were": "Rimette {count} elementi dov'erano",
  "Putting the items back…": "Ripristino degli elementi…",
  "Could not undo: {error}": "Impossibile annullare la pulizia: {error}",
  "{count} item is back where it was ({size}).": "{count} elemento è tornato dov'era ({size}).",
  "{count} items are back where they were ({size}).": "{count} elementi sono tornati dov'erano ({size}).",
  "Everything is back": "Tutto ripristinato",
  "Partly undone": "Annullata in parte",
  "Nothing was put back.": "Non è stato ripristinato niente.",
  "{count} item is no longer in the Trash: it was emptied or moved.":
    "{count} elemento non è più nel Cestino: è stato svuotato o spostato.",
  "{count} items are no longer in the Trash: they were emptied or moved.":
    "{count} elementi non sono più nel Cestino: sono stati svuotati o spostati.",
  "{count} item stays in the Trash: something is already in its place, and Spacerise never overwrites.":
    "{count} elemento resta nel Cestino: al suo posto c'è già qualcosa e Spacerise non sovrascrive mai.",
  "{count} items stay in the Trash: something is already in their place, and Spacerise never overwrites.":
    "{count} elementi restano nel Cestino: al loro posto c'è già qualcosa e Spacerise non sovrascrive mai.",
  "{count} item could not be put back.": "Impossibile ripristinare {count} elemento.",
  "{count} items could not be put back.": "Impossibile ripristinare {count} elementi.",
  "Put back": "Ripristinato",
  "{count} item put back": "{count} ripristinato",
  "{count} items put back": "{count} ripristinati",
  "No longer in the Trash": "Non è più nel Cestino",
  "Something is already there": "C'è già qualcosa al suo posto",
  "Items you put back are not shown here until you scan again":
    "Gli elementi ripristinati compariranno qui dopo una nuova analisi",

  // ── Applications ──
  "See how much space each app takes, with the data it keeps, and remove the ones you don't need.":
    "Scopri quanto spazio occupa ogni app con i suoi dati, e rimuovi quelle che non ti servono.",
  Refresh: "Aggiorna",
  "Could not list the applications: {error}": "Impossibile elencare le applicazioni: {error}",
  "Measuring your applications…": "Misurazione delle applicazioni…",
  "The first time can take a minute.": "La prima volta può richiedere un minuto.",
  "Something else is running. The list appears when it ends.": "C'è altro in corso. L'elenco compare quando finisce.",
  "app {app} · data of unknown size": "app {app} · dati di dimensione sconosciuta",
  "size unknown": "dimensione sconosciuta",
  "{size} and data of unknown size": "{size} più dati di dimensione sconosciuta",
  "Could not prepare to uninstall {name}: {error}. Refresh the list.":
    "Impossibile preparare la disinstallazione di {name}: {error}. Aggiorna l'elenco.",
  "Review before uninstalling": "Controlla prima di disinstallare",
  "{name} uninstalled": "{name} disinstallata",

  // ── One long task at a time ──
  "Start this search?": "Iniziare questa ricerca?",
  "Wait a moment": "Aspetta un momento",
  "A scan is running. Starting this search stops it.":
    "È in corso un'analisi. Se inizi questa ricerca, l'analisi si ferma.",
  "The Smart Clean analysis is running. Starting this search stops it.":
    "È in corso l'analisi della Pulizia intelligente. Se inizi questa ricerca, l'analisi si ferma.",
  "Spacerise is measuring your applications. Starting this search stops it.":
    "Spacerise sta misurando le applicazioni. Se inizi questa ricerca, la misurazione si ferma.",
  "Another search is running. Starting this one stops it.":
    "È in corso un'altra ricerca. Se inizi questa, l'altra si ferma.",
  "A clean is running. Start this search when it ends.":
    "È in corso una pulizia. Inizia questa ricerca quando finisce.",
  "Items are being put back. Start this search when it ends.":
    "Spacerise sta ripristinando degli elementi. Inizia questa ricerca quando finisce.",
  "Nothing else is running any more: you can start.": "Non c'è più altro in corso: puoi iniziare.",
  "Let it finish": "Lasciala finire",
  "Stop it and start": "Ferma e inizia",
  Start: "Inizia",
  "A scan is running. Going on here stops it.": "È in corso un'analisi. Se continui qui, l'analisi si ferma.",
  "A search is running. Going on here stops it.": "È in corso una ricerca. Se continui qui, la ricerca si ferma.",
  "Home folder": "Cartella Inizio",
  "Choose a DLL file": "Scegli un file DLL",
  "Find duplicate files": "Trova i file doppi",
  "Who uses a DLL file?": "Chi usa un file DLL?",
  "The list was not loaded.": "L'elenco non è stato caricato.",
  "Show applications": "Mostra le applicazioni",
  "No applications found": "Nessuna applicazione trovata",
  "Spacerise found no installed apps that it can show.": "Spacerise non ha trovato app installate da mostrare.",
  "Find an app": "Cerca un'app",
  "Sort by": "Ordina per",
  Name: "Nome",
  "Least recently used": "Meno usate di recente",
  "Updating…": "Aggiornamento…",
  "To remove {name}, finish in the window that opened. The list updates when you come back.":
    "Per rimuovere {name}, completa nella finestra che si è aperta. L'elenco si aggiorna quando torni.",
  "{count} app": "{count} app",
  "{count} apps": "{count} app",
  "{total} in total: {apps} apps, {data} their data": "{total} in totale: {apps} di app, {data} di dati",
  "No app is named like “{query}”.": "Nessuna app si chiama come “{query}”.",
  "Open now": "Aperta",
  "app {app} · data {data}": "app {app} · dati {data}",
  "app only": "solo app",
  unknown: "sconosciuto",
  "Uninstall {name}…": "Disinstalla {name}…",
  "Uninstall…": "Disinstalla…",
  "Open the uninstaller of {name}": "Apri il programma di disinstallazione di {name}",
  "Opening…": "Apertura…",
  "Open uninstaller": "Apri disinstallazione",
  "Cannot be removed from here": "Non si può rimuovere da qui",
  App: "App",
  Data: "Dati",
  "No data folders found for this app.": "Nessuna cartella di dati trovata per questa app.",
  "Could not open the uninstaller of {name}: {error}":
    "Impossibile aprire il programma di disinstallazione di {name}: {error}",
  "It also starts by itself: {names}. These background services stay if you remove the app.":
    "Si avvia anche da sola: {names}. Questi servizi in background restano se rimuovi l'app.",
  "It also starts by itself: {names}. These background services stay: turn them off in Memory, under Startup.":
    "Si avvia anche da sola: {names}. Questi servizi in background restano: disattivali in Memoria, sotto Avvio automatico.",
  "{name} is open. Save your work and quit it, then check again.":
    "{name} è aperta. Salva il lavoro e chiudila, poi controlla di nuovo.",
  "Checking…": "Controllo in corso…",
  "Uninstall {name}?": "Disinstallare {name}?",
  "What should go to the Trash?": "Cosa vuoi spostare nel Cestino?",
  "Only the app": "Solo l'app",
  "Keeps its settings and documents, in case you install it again.":
    "Conserva impostazioni e documenti, se un giorno vorrai reinstallarla.",
  "The app and its data": "L'app e i suoi dati",
  "Also its settings, caches and anything you saved only inside the app.":
    "Anche impostazioni, cache e ciò che hai salvato solo dentro l'app.",
  "Next you see the exact list. Nothing moves until you confirm it, and you can put everything back from the Trash.":
    "Ora vedrai l'elenco esatto. Niente si sposta finché non confermi, e puoi ripristinare tutto dal Cestino.",
  "Review…": "Controlla…",
  "Everything goes to the Trash, so you can put it back.": "Tutto va nel Cestino, così puoi ripristinarlo.",

  // ── Risk and categories ──
  Safe: "Sicuro",
  Review: "Da controllare",
  Caution: "Attenzione",
  "System & app caches": "Cache di sistema e delle app",
  "Developer artifacts": "File di sviluppo",
  "Package manager caches": "Cache dei gestori di pacchetti",
  Docker: "Docker",
  "Logs & crash reports": "Log e rapporti di errore",
  "Old downloads": "Vecchi download",
  "App leftovers": "Resti di app",
  Trash: "Cestino",

  // ── File types ──
  Videos: "Video",
  Images: "Immagini",
  Audio: "Audio",
  Archives: "Archivi",
  "Disk images": "Immagini disco",
  Installers: "Programmi di installazione",
  Documents: "Documenti",
  Other: "Altro",
  "File types in this folder": "Tipi di file in questa cartella",
  "Space used": "Spazio usato",

  // ── Onboarding and Full Disk Access ──
  "Welcome to Spacerise": "Benvenuto in Spacerise",
  "See what fills your disk. Free space without breaking anything.":
    "Scopri cosa riempie il disco. Libera spazio senza rompere niente.",
  "100% offline": "100% offline",
  "No telemetry, no accounts, no network. Nothing about your files leaves this computer.":
    "Nessuna telemetria, nessun account, nessuna rete. Niente dei tuoi file lascia questo computer.",
  "Trash first, always previewed": "Prima il Cestino, sempre con anteprima",
  "You see the exact list before anything happens, and files go to the trash so you can restore them.":
    "Vedi l'elenco esatto prima che succeda qualcosa, e i file vanno nel Cestino così puoi ripristinarli.",
  "Hands off what matters": "Ciò che conta non si tocca",
  "System folders, other users, passwords and keychains, and your git work are never touched.":
    "Cartelle di sistema, altri utenti, password e portachiavi e il tuo lavoro in git non vengono mai toccati.",
  "Optional: Full Disk Access": "Facoltativo: Accesso completo al disco",
  on: "attivo",
  off: "disattivo",
  "Spacerise can see every folder. Sizes will be complete.":
    "Spacerise può vedere ogni cartella. Le dimensioni saranno complete.",
  "macOS hides some folders (Mail, Safari, the Trash, other apps' data) unless you allow it. Without it, Spacerise still works: those folders are not counted, and macOS may ask before Spacerise reads your Desktop, Documents or Downloads (click <strong>Allow</strong>).":
    "macOS nasconde alcune cartelle (Mail, Safari, il Cestino, i dati delle altre app) se non lo consenti. Anche senza, Spacerise funziona: quelle cartelle non vengono contate e macOS potrebbe chiedere il permesso prima che Spacerise legga Scrivania, Documenti o Download (fai clic su <strong>Consenti</strong>).",
  "Open System Settings › Privacy & Security › Full Disk Access.":
    "Apri Impostazioni di Sistema › Privacy e sicurezza › Accesso completo al disco.",
  "Turn on <strong>Spacerise</strong> (or add it with <strong>+</strong> from Applications).":
    "Attiva <strong>Spacerise</strong> (o aggiungilo con <strong>+</strong> da Applicazioni).",
  "Come back here: the status updates by itself.": "Torna qui: lo stato si aggiorna da solo.",
  "Open System Settings": "Apri Impostazioni di Sistema",
  "Check again": "Controlla di nuovo",
  "Get started": "Inizia",
  "Full Disk Access is off.": "L'Accesso completo al disco è disattivato.",
  "Some folders (Mail, Safari, the Trash) are not counted.":
    "Alcune cartelle (Mail, Safari, il Cestino) non vengono contate.",
  "Turn on…": "Attiva…",
  "Click <em>Turn on…</em> to open System Settings › Privacy & Security › Full Disk Access.":
    "Fai clic su <em>Attiva…</em> per aprire Impostazioni di Sistema › Privacy e sicurezza › Accesso completo al disco.",
  "Turn on <strong>Spacerise</strong>. If it is not listed, click <strong>+</strong> and choose it in Applications.":
    "Attiva <strong>Spacerise</strong>. Se non è nell'elenco, fai clic su <strong>+</strong> e sceglilo in Applicazioni.",
  "Come back here: this notice updates by itself. Spacerise only reads sizes and never changes anything without asking.":
    "Torna qui: questo avviso si aggiorna da solo. Spacerise legge solo le dimensioni e non cambia mai niente senza chiedere.",

  // ── Overview ──
  "Free up space": "Libera spazio",
  "Find files you can remove. Nothing is deleted until you confirm.":
    "Trova i file che puoi rimuovere. Niente viene eliminato finché non confermi.",
  "Show results": "Mostra i risultati",
  "Pick a disk or folder to see what takes up space.": "Scegli un disco o una cartella per vedere cosa occupa spazio.",
  "Choose a folder to scan": "Scegli una cartella da analizzare",
  "Could not read disks: {error}": "Impossibile leggere i dischi: {error}",
  Disks: "Dischi",
  "Reading disks…": "Lettura dei dischi…",
  removable: "rimovibile",
  "<strong>{used}</strong> used ({percent})": "<strong>{used}</strong> usati ({percent})",
  "<strong>{free}</strong> free of {total}": "<strong>{free}</strong> liberi su {total}",
  "Scan disk": "Analizza disco",
  "No disks found.": "Nessun disco trovato.",
  Folders: "Cartelle",
  "Choose folder…": "Scegli cartella…",
  "Also scan other disks mounted inside the chosen folder":
    "Analizza anche gli altri dischi montati dentro la cartella scelta",

  "{disk} is almost full: {size} free ({percent}).": "{disk} è quasi pieno: {size} liberi ({percent}).",
  "Almost full": "Quasi pieno",
  "Free space over time: {summary}": "Spazio libero nel tempo: {summary}",
  "{date}: {size} free": "{date}: {size} liberi",
  "a few hours ago": "qualche ora fa",
  "{count} day ago": "{count} giorno fa",
  "About the same as {when}": "Più o meno come {when}",
  "{size} less than {when}": "{size} in meno rispetto a {when}",
  "{size} more than {when}": "{size} in più rispetto a {when}",

  // ── Space map ──
  "in {count} file": "in {count} file",
  "in {count} files": "in {count} file",
  "{count} folder": "{count} cartella",
  "{count} folders": "{count} cartelle",
  "scanned in {time}": "analisi in {time}",
  "Items that could not be read: {before} in the earlier scan, {after} in this one. Part of the difference is only what each scan could see.":
    "Elementi non leggibili: {before} nell'analisi precedente, {after} in questa. Parte della differenza dipende solo da ciò che ognuna poteva vedere.",
  "{count} item could not be read and is not counted": "{count} elemento non è leggibile e non viene contato",
  "{count} cloud-only item (not downloaded)": "{count} elemento solo nel cloud (non scaricato)",
  "and {count} smaller item ({size})": "e un altro elemento più piccolo ({size})",
  Scanning: "Analisi in corso",
  Files: "File",
  Size: "Dimensione",
  Time: "Tempo",
  "Reading {path}": "Lettura di {path}",
  "macOS may be asking for permission to read a folder. Click <strong>Allow</strong> in the dialog; if you don't, Spacerise skips that folder.":
    "macOS potrebbe chiedere il permesso di leggere una cartella. Fai clic su <strong>Consenti</strong> nella finestra; altrimenti Spacerise salta quella cartella.",
  "The scan failed": "L'analisi non è riuscita",
  "Try again": "Riprova",
  "No real change since {when}": "Nessun vero cambiamento rispetto a {when}",
  "{delta} since {when}": "{delta} rispetto a {when}",
  Rescan: "Analizza di nuovo",
  "What changed since the previous scan": "Cosa è cambiato dall'analisi precedente",
  "What changed since {date}": "Cosa è cambiato dal {date}",
  "No folder grew or shrank by much.": "Nessuna cartella è cresciuta o diminuita di molto.",
  Grew: "Cresciute",
  Shrank: "Diminuite",
  "under {size}": "meno di {size}",
  "That folder is no longer in this scan.": "Quella cartella non è più in questa analisi.",
  "{count} items could not be read and are not counted": "{count} elementi non sono leggibili e non vengono contati",
  "{count} cloud-only items (not downloaded)": "{count} elementi solo nel cloud (non scaricati)",
  "Folder path": "Percorso della cartella",
  "Up one folder": "Cartella superiore",
  "Up one folder (Backspace)": "Cartella superiore (Backspace)",
  "Find by name, e.g. invoice or *.mp4": "Cerca per nome, es. fattura o *.mp4",
  "Find files and folders by name": "Cerca file e cartelle per nome",
  "{count} match": "{count} risultato",
  "{count} matches": "{count} risultati",
  ", {count} largest shown": ", mostrati i {count} più grandi",
  "{count} items": "{count} elementi",
  "Search results": "Risultati della ricerca",
  "Nothing in this scan is named like “{query}”.": "In questa analisi niente si chiama come “{query}”.",
  "(top level)": "(livello principale)",
  "{count} files": "{count} file",
  "Open folder": "Apri cartella",
  "Stored in the cloud, not on this disk": "Nel cloud, non su questo disco",
  cloud: "cloud",
  "Another disk mounted here; not scanned": "Qui è montato un altro disco; non analizzato",
  "other disk": "altro disco",
  "Some items could not be read": "Alcuni elementi non sono leggibili",
  partial: "parziale",
  "Hard link to a file counted elsewhere": "Collegamento fisico a un file contato altrove",
  "hard link": "collegamento fisico",
  "and {count} smaller items ({size})": "e altri {count} elementi più piccoli ({size})",
  "No scan yet": "Nessuna analisi",
  "Scan a disk or a folder to see what takes up space, as a map and as a list.":
    "Analizza un disco o una cartella per vedere cosa occupa spazio, come mappa e come elenco.",
  "Choose what to scan": "Scegli cosa analizzare",
  "Treemap of the current folder. Arrow keys move between blocks, Enter opens a folder, Backspace goes up.":
    "Mappa della cartella attuale. Le frecce spostano tra i blocchi, Invio apre una cartella, Backspace sale di livello.",
  folder: "cartella",
  "Nothing to show here.": "Niente da mostrare qui.",

  "Export CSV…": "Esporta CSV…",
  "Exporting…": "Esportazione…",
  "Save as CSV": "Salva come CSV",
  "Save the content of {name} as a table": "Salva il contenuto di {name} come tabella",
  "{count} row saved in {name}": "{count} riga salvata in {name}",
  "{count} rows saved in {name}": "{count} righe salvate in {name}",
  "Could not export: {error}": "Impossibile esportare: {error}",

  // ── Smart Clean ──
  "Only items marked Safe are selected for you.": "Solo gli elementi indicati come Sicuro sono già selezionati.",
  "{count} folder searched": "{count} cartella esaminata",
  "{count} protected item is not offered.": "{count} elemento protetto non è proposto.",
  "{count} protected items are not offered.": "{count} elementi protetti non sono proposti.",
  "<strong>{count}</strong> item selected · <strong>{size}</strong>":
    "<strong>{count}</strong> elemento selezionato · <strong>{size}</strong>",
  "Nothing to clean right now": "Per ora non c'è niente da pulire",
  "Spacerise found no caches, temporary files or leftovers of removed apps.":
    "Spacerise non ha trovato cache, file temporanei o resti di app rimosse.",
  "Analyze again": "Analizza di nuovo",
  "macOS may be asking for permission to read a folder. Click <strong>Allow</strong>; otherwise that folder is skipped.":
    "macOS potrebbe chiedere il permesso di leggere una cartella. Fai clic su <strong>Consenti</strong>; altrimenti quella cartella viene saltata.",
  "{count} folders searched": "{count} cartelle esaminate",
  "Step {done} of {total}": "Passo {done} di {total}",
  "Find what you can safely remove": "Trova cosa puoi rimuovere senza rischi",
  "Spacerise looks for caches, temporary files and leftovers of removed apps, and only reads sizes. Nothing is deleted until you review the list and confirm.":
    "Spacerise cerca cache, file temporanei e resti di app rimosse, e legge solo le dimensioni. Niente viene eliminato finché non controlli l'elenco e confermi.",
  "For developers": "Per chi programma",
  "Project files, package caches and Docker. The Safe ones are already selected.":
    "File dei progetti, cache dei pacchetti e Docker. Quelli indicati come Sicuro sono già selezionati.",
  "{count} selected · {size}": "{count} selezionato · {size}",
  "{count} items selected · {size}": "{count} selezionati · {size}",
  Analyze: "Analizza",
  "recreated automatically · selected for you": "ricreato automaticamente · già selezionato",
  "usually fine, but check first": "di solito va bene, ma controlla prima",
  "may lose data or is permanent · never selected for you":
    "può far perdere dati o è definitivo · mai selezionato in automatico",
  "Found <strong>{size}</strong> in {time}.": "Trovati <strong>{size}</strong> in {time}.",
  "Select all of {name}": "Seleziona tutto di {name}",
  "{count} recently used item is not offered.": "{count} elemento usato di recente non è proposto.",
  "{count} recently used items are not offered.": "{count} elementi usati di recente non sono proposti.",
  permanent: "definitivo",
  "<strong>{count}</strong> items selected · <strong>{size}</strong>":
    "<strong>{count}</strong> elementi selezionati · <strong>{size}</strong>",
  "Review & clean…": "Controlla e pulisci…",

  // ── DLL files to verify ──
  "To verify": "Da verificare",
  "Programs may need this file. Spacerise never removes it.":
    "Qualche programma potrebbe averne bisogno. Spacerise non lo rimuove mai.",
  "Programs may need these files. Spacerise never removes them. Check where they are and which program uses them.":
    "Qualche programma potrebbe averne bisogno. Spacerise non li rimuove mai. Controlla dove si trovano e quale programma li usa.",
  "DLL files are never cleaned and are not counted in the totals.":
    "I file DLL non vengono mai puliti e non sono conteggiati nei totali.",
  "{count} DLL file to verify: not cleaned": "{count} file DLL da verificare: non verrà pulito",
  "{count} DLL files to verify: not cleaned": "{count} file DLL da verificare: non verranno puliti",
  "Contains {count} DLL file: folder kept": "Contiene {count} file DLL: la cartella resta dov'è",
  "Contains {count} DLL files: folder kept": "Contiene {count} file DLL: la cartella resta dov'è",
  "and {count} more": "e un altro",
  "and {count} more files": "e altri {count}",

  "Who uses it?": "Chi lo usa?",
  "Reading the file…": "Lettura del file…",
  "Could not read this file: {error}": "Impossibile leggere questo file: {error}",
  Description: "Descrizione",
  "Used by": "Usato da",
  "No program next to it names it": "Nessun programma vicino lo richiama",
  "Belongs to": "Appartiene a",
  Company: "Azienda",
  Product: "Prodotto",
  "Original name": "Nome originale",
  "Built for": "Architettura",
  Signature: "Firma",
  Folder: "Cartella",
  "Has a signature (not checked)": "Ha una firma (non verificata)",
  "No signature inside the file": "Nessuna firma nel file",
  Unknown: "Sconosciuta",
  "It is part of the system: leave it where it is.": "Fa parte del sistema: lascialo dov'è.",
  "It belongs to {app}, which is installed and may not work without it: leave it where it is.":
    "Appartiene a {app}, che è installata e potrebbe non funzionare senza: lascialo dov'è.",
  "It belongs to an installed app, which may not work without it: leave it where it is.":
    "Appartiene a un'app installata, che potrebbe non funzionare senza: lascialo dov'è.",
  "It is part of a development project: open that project to see what it is for.":
    "Fa parte di un progetto di sviluppo: apri quel progetto per capire a cosa serve.",
  "Spacerise could not tell which program needs it: leave it where it is, and use the company and folder to find out more.":
    "Spacerise non è riuscito a capire quale programma lo usa: lascialo dov'è e parti da azienda e cartella per saperne di più.",

  // ── Empty folders ──
  "Empty folders": "Cartelle vuote",
  "Folder to search for empty folders": "Cartella in cui cercare le cartelle vuote",
  "{count} empty folder in {folder}": "{count} cartella vuota in {folder}",
  "{count} empty folders in {folder}": "{count} cartelle vuote in {folder}",
  "There are more: clean these, then search again.": "Ce ne sono altre: pulisci queste, poi cerca di nuovo.",
  "Select all folders": "Seleziona tutte le cartelle",
  "with {count} empty folder inside": "con {count} cartella vuota all'interno",
  "with {count} empty folders inside": "con {count} cartelle vuote all'interno",
  "<strong>{count}</strong> folder selected": "<strong>{count}</strong> cartella selezionata",
  "<strong>{count}</strong> folders selected": "<strong>{count}</strong> cartelle selezionate",
  "No empty folders": "Nessuna cartella vuota",
  "Every folder here holds at least one file.": "Qui ogni cartella contiene almeno un file.",
  "Find folders with nothing inside": "Trova le cartelle senza niente dentro",
  "They take no real space, but removing them keeps things tidy. Some apps expect theirs to be there, so check the names.":
    "Non occupano spazio, ma rimuoverle aiuta a tenere in ordine. Alcune app si aspettano di trovare le proprie: controlla i nomi.",

  // ── Large & old files, duplicates ──
  "<strong>{count}</strong> file selected · <strong>{size}</strong>":
    "<strong>{count}</strong> file selezionato · <strong>{size}</strong>",
  "<strong>{count}</strong> files selected · <strong>{size}</strong>":
    "<strong>{count}</strong> file selezionati · <strong>{size}</strong>",
  "{count} file scanned": "{count} file analizzato",
  "{count} file in {folders}": "{count} file in {folders}",
  "Find the files that take the most space": "Trova i file che occupano più spazio",
  "Choose a size and a type, then press Find. You decide what to remove from the list.":
    "Scegli dimensione e tipo, poi premi Cerca. Decidi tu cosa rimuovere dall'elenco.",
  "Find files you no longer use": "Trova i file che non usi più",
  "Choose how long a file must have been unused, then press Find. You decide what to remove from the list.":
    "Scegli da quanto tempo un file non viene usato, poi premi Cerca. Decidi tu cosa rimuovere dall'elenco.",
  "No files this large": "Nessun file così grande",
  "Try a smaller size or another type.": "Prova con una dimensione minore o un altro tipo.",
  "No old files": "Nessun file vecchio",
  "Everything in Downloads and Desktop was used more recently than that. Try a shorter time.":
    "Tutto ciò che è in Download e Scrivania è stato usato più di recente. Prova con un periodo più breve.",
  "Scanning… {count} file": "Analisi… {count} file",
  "Comparing content… {done} of {total}": "Confronto del contenuto… {done} di {total}",
  "Files with exactly the same content, even if their names differ. Cloud-only files are never downloaded.":
    "File con esattamente lo stesso contenuto, anche se hanno nomi diversi. I file solo nel cloud non vengono mai scaricati.",
  "{count} group": "{count} gruppo",
  "{count} groups": "{count} gruppi",
  "{size} could be freed": "{size} liberabili",
  "{count} file checked in {time}": "{count} file controllato in {time}",
  "{count} files checked in {time}": "{count} file controllati in {time}",
  "Find files you have more than once": "Trova i file che hai più di una volta",
  "Choose a folder, then press Find duplicates. You decide which copies to remove, and one copy always stays.":
    "Scegli una cartella, poi premi Trova duplicati. Decidi tu quali copie rimuovere, e una copia resta sempre.",
  "No duplicates found": "Nessun duplicato trovato",
  "Try a smaller size or another folder.": "Prova con una dimensione minore o un'altra cartella.",
  "Nothing here is selected for you: these may be files you still want. Review each one.":
    "Qui niente è selezionato in automatico: potrebbero essere file che ti servono ancora. Controllali uno per uno.",
  "Large files": "File grandi",
  "Old files": "File vecchi",
  "At least": "Almeno",
  Type: "Tipo",
  "All files": "Tutti i file",
  "Uses the last scan, or scans your home folder.": "Usa l'ultima analisi, oppure analizza la tua cartella Inizio.",
  "Not used for": "Non usati da",
  "3 months": "3 mesi",
  "6 months": "6 mesi",
  "1 year": "1 anno",
  "2 years": "2 anni",
  "In Downloads and Desktop. “Last used” is approximate on some systems.":
    "In Download e Scrivania. “Ultimo uso” è approssimativo su alcuni sistemi.",
  "{count} files scanned": "{count} file analizzati",
  "{count} files in {folders}": "{count} file in {folders}",
  "Last used": "Ultimo uso",
  Modified: "Modificato",
  "Review & remove…": "Controlla e rimuovi…",
  "Select all files": "Seleziona tutti i file",
  File: "File",
  "Select {path}": "Seleziona {path}",
  "Folder to search for duplicates": "Cartella in cui cercare i duplicati",
  "Scanning… {count} files": "Analisi… {count} file",
  "Comparing… {done} of {total} files": "Confronto… {done} di {total} file",
  "Change…": "Cambia…",
  "Larger than": "Più grandi di",
  "Find duplicates": "Trova duplicati",
  "Select all but the oldest copy": "Seleziona tutto tranne la copia più vecchia",
  "Clear selection": "Deseleziona tutto",
  oldest: "più vecchia",
  "keep at least one copy of each file": "tieni almeno una copia di ogni file",

  // ── Memory and startup ──
  "{count} is not needed by most people.": "{count} non serve ai più.",
  "{count} are not needed by most people.": "{count} non servono ai più.",
  "{count} is for you to review.": "{count} è da controllare.",
  "{count} are for you to review.": "{count} sono da controllare.",
  "Turn off {count} suggested program": "Disattiva il programma suggerito",
  "Turn off {count} suggested programs": "Disattiva i {count} programmi suggeriti",
  "Show {count} more program": "Mostra un altro programma",
  "Show {count} more programs": "Mostra altri {count} programmi",
  "Activity Monitor": "Monitoraggio Attività",
  "Task Manager": "Gestione attività",
  "your system monitor": "il monitor di sistema",
  "{name} was stopped. If it starts again by itself, turn it off in Startup.":
    "{name} è stato fermato. Se ripartisse da solo, disattivalo in Avvio automatico.",
  "{name} was asked to quit. If it has unsaved work, check its window.":
    "A {name} è stato chiesto di chiudersi. Se ha lavoro non salvato, controlla la sua finestra.",
  "Which apps use your RAM. Quitting the ones you are not using is what really frees memory.":
    "Quali app usano la RAM. Chiudere quelle che non usi è ciò che libera davvero memoria.",
  "used of {total} ({percent})": "usati su {total} ({percent})",
  "Memory is tight": "Memoria quasi esaurita",
  "Getting full": "Si sta riempiendo",
  "Plenty available": "Ampia disponibilità",
  "<strong>{size}</strong> available": "<strong>{size}</strong> disponibili",
  "Swap: {used} of {total}": "Swap: {used} su {total}",
  "Running apps": "App in esecuzione",
  Startup: "Avvio automatico",
  "Apps using the most memory": "App che usano più memoria",
  "Show background processes": "Mostra i processi in background",
  "{count} processes": "{count} processi",
  Quit: "Chiudi",
  "Quitting…": "Chiusura…",
  "Stopping…": "Arresto…",
  "Spacerise never touches system processes. Apps are asked to quit, exactly like choosing Quit in their menu, so they can ask you to save; background processes are asked to stop. “RAM cleaner” tricks are left out on purpose: your system uses free memory as a cache and manages it better than any purge.":
    "Spacerise non tocca mai i processi di sistema. Alle app viene chiesto di chiudersi, esattamente come scegliendo Esci dal loro menu, così possono chiederti di salvare; ai processi in background viene chiesto di fermarsi. I trucchi da “pulitore di RAM” sono esclusi di proposito: il sistema usa la memoria libera come cache e la gestisce meglio di qualsiasi svuotamento.",
  "Here apps are stopped with a normal end signal: save your work first, or quit them from the app or {monitor}.":
    "Qui le app vengono fermate con un normale segnale di chiusura: salva prima il tuo lavoro, oppure chiudile dall'app o da {monitor}.",
  "Reading memory…": "Lettura della memoria…",
  "Stop {name}?": "Fermare {name}?",
  "Quit {name}?": "Chiudere {name}?",
  "Stop {name}": "Ferma {name}",
  "Quit {name}": "Chiudi {name}",
  "{name} will be asked to stop now. If it is set to start by itself, it may come back later: turn it off in Startup to stop it for good.":
    "A {name} verrà chiesto di fermarsi subito. Se è impostato per avviarsi da solo, potrebbe ripartire: disattivalo in Avvio automatico per fermarlo definitivamente.",
  "{name} will be asked to quit, like choosing Quit in its menu. If you have unsaved work, it will ask you first.":
    "A {name} verrà chiesto di chiudersi, come scegliendo Esci dal suo menu. Se hai lavoro non salvato, te lo chiederà prima.",
  "This frees about <strong>{size}</strong>.": "Così si liberano circa <strong>{size}</strong>.",
  "{name} will no longer start by itself and was stopped.": "{name} non si avvierà più da solo ed è stato fermato.",
  "{name} will no longer start by itself.": "{name} non si avvierà più da solo.",
  "{name} will start by itself again.": "{name} si avvierà di nuovo da solo.",
  "{name} was stopped. It may start again next time unless you turn it off.":
    "{name} è stato fermato. Potrebbe ripartire la prossima volta, a meno che tu non lo disattivi.",
  "{count} program will no longer start by itself.": "{count} programma non si avvierà più da solo.",
  "{count} programs will no longer start by themselves.": "{count} programmi non si avvieranno più da soli.",
  "Looking for programs that start by themselves…": "Ricerca dei programmi che si avviano da soli…",
  "<strong>Nothing starts by itself</strong> for your user, apart from the system.":
    "<strong>Niente si avvia da solo</strong> per il tuo utente, a parte il sistema.",
  "<strong>{count} program</strong> starts by itself.": "<strong>{count} programma</strong> si avvia da solo.",
  "<strong>{count} programs</strong> start by themselves.": "<strong>{count} programmi</strong> si avviano da soli.",
  "Launch agent": "Agente di avvio",
  "Starts at sign-in": "Si avvia all'accesso",
  "Startup folder": "Cartella Esecuzione automatica",
  "Background app": "App in background",
  Autostart: "Avvio automatico",
  "User service": "Servizio utente",
  "Not needed by most": "Non serve ai più",
  "not running": "non in esecuzione",
  "May be running": "Forse in esecuzione",
  "A program with the same name is running, but it may be another one.":
    "È in esecuzione un programma con lo stesso nome, ma potrebbe essere un altro.",
  "{name} will no longer start by itself. It was not stopped: if it is running, it may go on until you restart the computer.":
    "{name} non si avvierà più da solo. Non è stato fermato: se è in esecuzione, potrebbe restare attivo fino al riavvio del computer.",
  "{count} of them was not stopped and may run until you restart the computer.":
    "{count} di questi non è stato fermato e potrebbe restare attivo fino al riavvio del computer.",
  "{count} of them were not stopped and may run until you restart the computer.":
    "{count} di questi non sono stati fermati e potrebbero restare attivi fino al riavvio del computer.",
  "Those that may be running are not stopped: they may run until you restart the computer.":
    "Quelli forse in esecuzione non vengono fermati: potrebbero restare attivi fino al riavvio del computer.",
  "Stop now": "Ferma ora",
  "Stop {name} now": "Ferma ora {name}",
  "Could not quit {name}: {error}": "Impossibile chiudere {name}: {error}",
  "Could not stop {name}: {error}": "Impossibile fermare {name}: {error}",
  "Starts automatically": "Si avvia automaticamente",
  "{name} starts automatically": "{name} si avvia automaticamente",
  "Show suggested and running only": "Mostra solo suggeriti e in esecuzione",
  "Turning a program off only stops it from starting by itself: nothing is uninstalled, and you can turn it back on here at any time. System components are never changed.":
    "Disattivare un programma gli impedisce solo di avviarsi da solo: non viene disinstallato niente e puoi riattivarlo qui in qualsiasi momento. I componenti di sistema non vengono mai modificati.",
  "Turn off {count} program?": "Disattivare {count} programma?",
  "Turn off {count} programs?": "Disattivare {count} programmi?",
  "They will stop now and no longer start by themselves. You can turn each one back on here.":
    "Verranno fermati subito e non si avvieranno più da soli. Puoi riattivarli qui uno per uno.",
  "Turn off": "Disattiva",

  // ── History ──
  "Cleaned so far": "Puliti finora",
  "Items moved to the Trash free up space only when you empty it.":
    "Gli elementi spostati nel Cestino liberano spazio solo quando lo svuoti.",
  "Open Trash": "Apri il Cestino",
  "After your first clean, you will find here what was removed and when.":
    "Dopo la prima pulizia troverai qui cosa è stato rimosso e quando.",
  "Every clean is logged on this computer only: what, when and how much.":
    "Ogni pulizia è registrata solo su questo computer: cosa, quando e quanto.",
  "No cleans yet.": "Ancora nessuna pulizia.",
  "Moved to trash": "Spostato nel Cestino",
  "Deleted permanently": "Eliminato definitivamente",
  "Dry run": "Simulazione",
  Deleted: "Eliminato",
  Skipped: "Saltato",
  Failed: "Non riuscito",
  "{count} item": "{count} elemento",
  "{count} failed": "{count} non riuscito",
  "{count} items failed": "{count} non riusciti",

  // ── Review before cleaning ──
  "{count} item · <strong>{size}</strong>. Check the list: only this exact path will be touched.":
    "{count} elemento · <strong>{size}</strong>. Controlla l'elenco: verrà toccato solo questo percorso esatto.",
  "Nothing was changed.": "Non è stato cambiato niente.",
  "Cleaning would move <strong>{size}</strong> to the Trash.":
    "La pulizia sposterebbe <strong>{size}</strong> nel Cestino.",
  "Cleaning would delete <strong>{size}</strong> permanently and free that space.":
    "La pulizia eliminerebbe definitivamente <strong>{size}</strong> e libererebbe quello spazio.",
  "<strong>{size}</strong> would be deleted permanently.":
    "<strong>{size}</strong> verrebbero eliminati definitivamente.",
  "<strong>{size}</strong> of permanent actions would be skipped.":
    "<strong>{size}</strong> di azioni definitive verrebbero saltati.",
  "Nothing was cleaned": "Non è stato pulito niente",
  "Partly removed": "Rimosso in parte",
  Interrupted: "Interrotta",
  "Spacerise stopped before this clean ended. This is what it had done until then.":
    "Spacerise si è fermato prima della fine di questa pulizia. Questo è ciò che aveva fatto fino a quel momento.",
  "{size} moved to the Trash": "{size} spostati nel Cestino",
  "The space is freed when you empty the Trash. Until then you can restore the items.":
    "Lo spazio si libera quando svuoti il Cestino. Fino ad allora puoi ripristinare gli elementi.",
  "Another {size} was deleted permanently, so that space is already free.":
    "Altri {size} sono stati eliminati definitivamente: quello spazio è già libero.",
  "{count} item cleaned": "{count} elemento pulito",
  "{count} items cleaned": "{count} elementi puliti",
  "{count} skipped": "{count} saltato",
  "{count} items skipped": "{count} saltati",
  "System folders, other users' files, key folders, passwords and keys, DLL files, and folders you protected in Settings are never cleaned, not even with Clean anyway.":
    "Cartelle di sistema, file di altri utenti, cartelle principali, password e chiavi, file DLL e le cartelle che hai protetto nelle Impostazioni non vengono mai puliti, nemmeno con Pulisci comunque.",
  DELETE: "ELIMINA",
  "Dry run finished": "Simulazione completata",
  "{size} freed": "{size} liberati",
  "Back to review": "Torna al controllo",
  "Review before cleaning": "Controlla prima di pulire",
  "{count} items · <strong>{size}</strong>. Check the list: only these exact paths will be touched.":
    "{count} elementi · <strong>{size}</strong>. Controlla l'elenco: verranno toccati solo questi percorsi esatti.",
  "cleaned anyway": "pulito comunque",
  "Try it without changing anything": "Prova senza cambiare niente",
  "Hide files": "Nascondi i file",
  "Show files": "Mostra i file",
  "Listing files…": "Elenco dei file…",
  "more files not shown": "altri file non mostrati",
  "Nothing can be cleaned.": "Non c'è niente da pulire.",
  "{count} item will be skipped for safety": "{count} elemento verrà saltato per sicurezza",
  "{count} items will be skipped for safety": "{count} elementi verranno saltati per sicurezza",
  "Always protected": "Sempre protetto",
  "<strong>{count} skipped item</strong> can be cleaned anyway":
    "<strong>{count} elemento saltato</strong> si può pulire comunque",
  "<strong>{count} skipped items</strong> can be cleaned anyway":
    "<strong>{count} elementi saltati</strong> si possono pulire comunque",
  "(git work, app data, changed or cloud-only files)": "(lavoro in git, dati delle app, file cambiati o solo nel cloud)",
  "Clean anyway": "Pulisci comunque",
  "How to clean": "Come pulire",
  "Move to Trash": "Sposta nel Cestino",
  "recommended, you can restore items": "consigliato, puoi ripristinare gli elementi",
  "Delete permanently": "Elimina definitivamente",
  "frees space now, cannot be undone": "libera spazio subito, non si può annullare",
  "{size} are permanent actions (Docker, emptying the trash) and never go to the trash.":
    "{size} sono azioni definitive (Docker, svuotare il Cestino) e non passano mai dal Cestino.",
  "They are skipped unless you type {word} below.": "Vengono saltate se non scrivi {word} qui sotto.",
  "Type <strong>{word}</strong> to allow permanent deletion":
    "Scrivi <strong>{word}</strong> per consentire l'eliminazione definitiva",
  "Clean {count} skipped item anyway?": "Pulire comunque {count} elemento saltato?",
  "Clean {count} skipped items anyway?": "Pulire comunque {count} elementi saltati?",
  "Spacerise skipped it on purpose: it may be work in a git repository, app data, a file that changed after the review, or a file stored in the cloud.":
    "Spacerise lo ha saltato di proposito: potrebbe essere lavoro in un repository git, dati di un'app, un file cambiato dopo il controllo o un file salvato nel cloud.",
  "Spacerise skipped them on purpose: they may be work in a git repository, app data, files that changed after the review, or files stored in the cloud.":
    "Spacerise li ha saltati di proposito: potrebbero essere lavoro in un repository git, dati delle app, file cambiati dopo il controllo o file salvati nel cloud.",
  "Everything in this review will be deleted permanently, with no way to restore it.":
    "Tutto ciò che è in questo controllo verrà eliminato definitivamente, senza modo di ripristinarlo.",
  "Everything in this review will be moved to the Trash, so you can still restore it.":
    "Tutto ciò che è in questo controllo verrà spostato nel Cestino, così potrai ancora ripristinarlo.",
  "Don't ask me again": "Non chiedermelo più",
  "Delete permanently anyway": "Elimina comunque definitivamente",
  "Move to Trash anyway": "Sposta comunque nel Cestino",

  // ── Settings ──
  Language: "Lingua",
  "Same as the system": "Come il sistema",
  "Folder Spacerise must never clean": "Cartella che Spacerise non deve mai pulire",
  "Protected folders": "Cartelle protette",
  "Spacerise never cleans these folders, anything inside them, or any folder that contains them: not with Smart Clean, not from the space map, not with the finders. They still appear in scans.":
    "Spacerise non pulisce mai queste cartelle, niente al loro interno né le cartelle che le contengono: né con la Pulizia intelligente, né dalla mappa dello spazio, né con le ricerche. Compaiono comunque nelle analisi.",
  "Add folder…": "Aggiungi cartella…",
  "No protected folders yet. Add the ones you care about most, for example a photo archive.":
    "Ancora nessuna cartella protetta. Aggiungi quelle a cui tieni di più, per esempio un archivio di foto.",
  "Ask before cleaning skipped items anyway": "Chiedi prima di pulire comunque gli elementi saltati",
  "when off, Clean anyway starts right away if items go to the Trash. Permanent deletion always asks.":
    "se disattivato, Pulisci comunque parte subito quando gli elementi vanno nel Cestino. L'eliminazione definitiva chiede sempre.",
  "Scan history": "Cronologia delle analisi",
  "Show what changed over time": "Mostra cosa è cambiato nel tempo",
  "after each scan, keeps the paths and sizes of the larger folders (nothing about files), and the free space of your disks over time, on this computer only.":
    "dopo ogni analisi conserva percorsi e dimensioni delle cartelle più grandi (niente sui file) e, nel tempo, lo spazio libero dei dischi, solo su questo computer.",
  "Forget scan history": "Dimentica la cronologia delle analisi",
  "Done. The next scan starts a new history.": "Fatto. La prossima analisi inizia una nuova cronologia.",
  Privacy: "Privacy",
  "Spacerise works 100% offline. It has no telemetry, no analytics and no update checks, and it sends nothing to any server.":
    "Spacerise funziona al 100% offline. Non ha telemetria, statistiche né controlli degli aggiornamenti, e non invia niente a nessun server.",
  "Files Spacerise keeps": "File che Spacerise conserva",
  "Clean log": "Registro delle pulizie",

  // ── Dates ──
  "less than an hour ago": "meno di un'ora fa",
  "{count} hour ago": "{count} ora fa",
  "{count} hours ago": "{count} ore fa",
  yesterday: "ieri",
  "{count} days ago": "{count} giorni fa",
  "on {date}": "al {date}",
  "{count} file": "{count} file",

  // ── Texts from the engine (shown through tb) ──
  "not an absolute path": "non è un percorso assoluto",
  "no longer exists": "non esiste più",
  "DLL or driver file to verify by hand": "file DLL o driver da verificare a mano",
  "key folder (only its contents can be cleaned)": "cartella principale (si può pulire solo il suo contenuto)",
  "belongs to another user": "appartiene a un altro utente",
  "app data folder (only cleaned by rules)": "cartella di dati delle app (pulita solo dalle regole)",
  "outside your home and temporary folders": "fuori dalla cartella Inizio e dalle cartelle temporanee",
  "root of another disk": "radice di un altro disco",
  "special system path": "percorso speciale di sistema",
  "cloud-only file (delete it in the cloud app)": "file solo nel cloud (eliminalo dall'app del cloud)",
  "changed since the analysis": "cambiato dopo l'analisi",
  "repository metadata (.git)": "metadati del repository (.git)",
  "this is a git repository": "questo è un repository git",
  "contains a git repository": "contiene un repository git",
  keychains: "portachiavi",
  "Recycle Bin": "Cestino",
  cancelled: "annullato",
  "dry run": "simulazione",
  "permanent action not confirmed": "azione definitiva non confermata",
  "permanent deletion not confirmed": "eliminazione definitiva non confermata",
  "Part of the system": "Parte del sistema",
  "System process or another user's": "Processo di sistema o di un altro utente",
  "Running Spacerise": "È Spacerise",
  "Quit it from the app or your system monitor": "Chiudilo dall'app o dal monitor di sistema",
  "Installed for all users: turn it off in Task Manager › Startup apps":
    "Installato per tutti gli utenti: disattivalo in Gestione attività › App di avvio",
  "No scan yet. Start a scan first.": "Nessuna analisi. Avvia prima un'analisi.",
  "This preview is out of date. Review again.": "Questa anteprima non è più aggiornata. Controlla di nuovo.",
  "Analyze first.": "Prima esegui l'analisi.",
  "Searching your projects": "Ricerca nei tuoi progetti",
  "the Trash cannot be read without Full Disk Access":
    "il Cestino non si può leggere senza l'Accesso completo al disco",
  // Applications
  "this is Spacerise itself": "è Spacerise stesso",
  "made by Apple: remove it in Finder, if macOS allows it": "è di Apple: rimuovila dal Finder, se macOS lo consente",
  "its information file (Info.plist) is missing or damaged":
    "il suo file di informazioni (Info.plist) manca o è danneggiato",
  "installed for all users or from the App Store: remove it in Finder":
    "installata per tutti gli utenti o dall'App Store: rimuovila dal Finder",
  "Spotlight is off, incomplete or did not answer, so another app could be using this data: it stays":
    "Spotlight è spento, incompleto o non ha risposto, quindi un'altra app potrebbe usare questi dati: restano dove sono",
  "it is running: quit it first": "è aperta: prima chiudila",
  "not part of the app being uninstalled": "non fa parte dell'app da disinstallare",
  "the app was not removed, so its data stays": "l'app non è stata rimossa, quindi i suoi dati restano",
  "apps are only moved to the trash, never deleted permanently":
    "le app vengono solo spostate nel Cestino, mai eliminate definitivamente",
  "no software centre found: remove it with your package manager":
    "nessun gestore di software trovato: rimuovila con il gestore di pacchetti",
  "not installed from a package: remove it the way it was installed":
    "non installata da un pacchetto: rimuovila nello stesso modo in cui è stata installata",
  "this app has no uninstaller of the system": "il sistema non offre una disinstallazione per questa app",
  "Spacerise only moves apps to the trash on macOS: use the system's own uninstaller":
    "Spacerise sposta le app nel Cestino solo su macOS: usa la disinstallazione del sistema",
  // A clean that is running, or was cut short
  "Spacerise is cleaning or putting items back. Wait until it is done, then try again.":
    "Spacerise sta pulendo o ripristinando degli elementi. Aspetta che finisca, poi riprova.",
  "the clean was interrupted during this item": "la pulizia si è interrotta su questo elemento",
  // Undo
  "no longer in the trash": "non è più nel Cestino",
  "something else is there now": "ora lì c'è altro",
  "this clean is not in the log": "questa pulizia non è nel registro",
  "this clean deleted permanently, so it cannot be undone":
    "questa pulizia ha eliminato definitivamente, quindi non si può annullare",
  "everything in this clean was already put back": "tutto ciò che era in questa pulizia è già stato ripristinato",
  "nothing from this clean is in the trash any more": "niente di questa pulizia è ancora nel Cestino",
  "it is not known where this clean's items are in the trash: put them back by hand":
    "non si sa dove siano nel Cestino gli elementi di questa pulizia: ripristinali a mano",
  "this clean moved nothing to the trash": "questa pulizia non ha spostato niente nel Cestino",
  "it is not known where it is in the trash: put it back by hand":
    "non si sa dove sia nel Cestino: ripristinalo a mano",
  "the clean log does not match the trash": "nel Cestino non c'è più lo stesso elemento: controllalo a mano",
  "the folder it was in now leads somewhere else": "la cartella in cui era ora porta altrove",
  "it is on another disk than the trash: put it back by hand":
    "è su un disco diverso da quello del Cestino: ripristinalo a mano",
  "this disk cannot do it safely: put it back by hand": "questo disco non può farlo in sicurezza: ripristinalo a mano",
  "the system did not put it back": "il sistema non lo ha ripristinato",
  "programs there start by themselves": "lì i programmi si avviano da soli",
  "not a file or folder": "non è un file né una cartella",
  // Export
  "unknown folder": "cartella sconosciuta",
  "choose a file name that ends in .csv": "scegli un nome di file che finisca con .csv",
  "Unused images": "Immagini inutilizzate",
  "Stopped containers": "Container fermi",
  "Build cache": "Cache di build",
  "Unused volumes": "Volumi inutilizzati",
};

/** Engine texts with variable parts. `$1`, `$2`… are the captured parts, translated too. */
export const IT_PATTERNS: [RegExp, string][] = [
  [/^protected: (.+)$/, "protetto: $1"],
  [/^system folder \((.+)\)$/, "cartella di sistema ($1)"],
  [/^credentials or personal data \((.+)\)$/, "credenziali o dati personali ($1)"],
  [/^contains (.+?) \((.+)\)$/, "contiene: $1 ($2)"],
  [/^(\.[\w-]+) library$/, "libreria $1"],
  [/^(\d+) DLL or driver files to verify by hand$/, "$1 file DLL o driver da verificare a mano"],
  [/^cannot be read, so it cannot be checked: (.+)$/, "non è leggibile, quindi non si può controllare: $1"],
  [/^another disk is mounted inside: (.+)$/, "contiene un altro disco: $1"],
  [/^partly removed \((.+?)\), then stopped: (.+)$/, "rimosso in parte ($1), poi interrotto: $2"],
  [/^DLL or driver file to verify by hand: (.+)$/, "file DLL o driver da verificare a mano: $1"],
  [/^(.+) keeps changing$/, "$1 continua a cambiare"],
  [/^(.+) was moved$/, "$1 è stato spostato"],
  [/^git: (not ignored by \.gitignore in .+)$/, "$1"],
  [/^git: (.+)$/, "git: $1"],
  [/^not ignored by \.gitignore in (.+)$/, "fa parte di un tuo progetto (git): $1"],
  [/^you protected (.+) in Settings$/, "hai protetto $1 nelle Impostazioni"],
  [/^Empty the trash \(1 items?\)$/, "Svuota il Cestino (1 elemento)"],
  [/^1 unavailable simulators?$/, "1 simulatore non disponibile"],
  [/^1 smaller items?$/, "1 elemento più piccolo"],
  [/^Empty the trash \((\d+) items\)$/, "Svuota il Cestino ($1 elementi)"],
  [/^(\d+) unavailable simulators$/, "$1 simulatori non disponibili"],
  [/^(\d+) smaller items$/, "$1 elementi più piccoli"],
  [/^(Unused images|Stopped containers|Build cache|Unused volumes) \((\d+) total\)$/, "$1 ($2 in totale)"],
  [/^([\w-]+): (the Trash cannot be read without Full Disk Access)$/, "$1: $2"],
  [/^Docker is installed but not responding \(is it running\?\): (.+)$/, "Docker è installato ma non risponde (è in esecuzione?): $1"],
  [/^(.+) is not running$/, "$1 non è in esecuzione"],
  [/^nothing was stopped: a program like (.+) is running, but Spacerise cannot tell for sure that it is this one$/, "non è stato fermato niente: un programma simile a $1 è in esecuzione, ma Spacerise non può essere certo che sia questo"],
  [/^(.+) cannot be stopped from Spacerise(.*)$/, "$1 non può essere fermato da Spacerise$2"],
  // Errors of the operating system: macOS and Linux, then Windows. Before the patterns that
  // contain them, which translate their parts through here.
  [/^(?:permission denied|access is denied\.?|operation not permitted)(?: \(os error \d+\))?$/i, "permesso negato"],
  [/^(?:no space left on device|there is not enough space on the disk\.?|the disk is full\.?)(?: \(os error \d+\))?$/i, "spazio sul disco esaurito"],
  [/^disk quota exceeded(?: \(os error \d+\))?$/i, "superato lo spazio che ti è assegnato sul disco"],
  [/^(?:no such file or directory|the system cannot find the (?:file|path) specified\.?)(?: \(os error \d+\))?$/i, "file o cartella non trovati"],
  [/^(?:(?:device or )?resource busy|text file busy|the process cannot access the file because .+?|the requested operation cannot be performed on a file with a user-mapped section open\.?)(?: \(os error \d+\))?$/i, "in uso da un altro programma"],
  [/^(?:read-only file system|the media is write protected\.?)(?: \(os error \d+\))?$/i, "il disco è di sola lettura"],
  [/^(?:directory not empty|the directory is not empty\.?)(?: \(os error \d+\))?$/i, "la cartella non è vuota"],
  [/^(?:input\/output error|the device is not ready\.?)(?: \(os error \d+\))?$/i, "il disco non risponde"],
  [/^(?:file name too long|the filename or extension is too long\.?)(?: \(os error \d+\))?$/i, "il nome è troppo lungo"],
  [/^“?.+?”? couldn[’']t be .+ because you don[’']t have permission to access (?:it|“.+”)\.?$/, "permesso negato"],
  [/^“?.+?”? couldn[’']t be .+ because the volume “.+” is read[ -]only\.?$/, "il disco è di sola lettura"],
  [/^Error during a `trash` operation: .*description: "(.+)" \}$/, "$1"],
  [/^I\/O error at (.+?): (.+)$/, "errore di accesso a $1: $2"],
  [/^cannot read the trash: (.+)$/, "il Cestino non è leggibile: $1"],
  [/^cannot open (.+?): (.+)$/, "impossibile aprire $1: $2"],
  [/^no installed app has the id .+$/, "questa app non è più installata"],
  [/^(.+) is not a file$/, "$1 non è un file"],
  [/^invalid input: (.+)$/, "input non valido: $1"],
];
