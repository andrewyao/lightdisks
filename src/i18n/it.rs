use super::Text;

pub static TEXT: Text = Text {
    open: "Apri…",
    choose_folder_title: "Scegli una cartella da analizzare",
    help: "Aiuto",
    help_title: "Come usare lightdisks",
    menu_bar: "Barra dei menu",
    menu_bar_tip: "Mostra lo spazio disponibile del disco di avvio nella barra dei menu, anche quando LightDisks è chiuso. Fai clic per aprire LightDisks.",
    close: "Chiudi",
    language: "Lingua",
    rescan: "Rianalizza",
    rescan_tip: "Analizza di nuovo {}",
    scan_failed: "Analisi non riuscita: {}",
    rescan_failed: "Nuova analisi non riuscita: {}",
    scan_stopped: "l’analisi si è interrotta inaspettatamente",
    not_watching: "Eliminazioni non monitorate: {}",
    home_section: "La mia cartella Inizio",
    home: "Inizio",
    main_disk_section: "Disco rigido principale",
    volumes_section: "Tutti i volumi montabili",
    reading_disk: "Lettura del disco…",
    reading_disks: "Lettura dei dischi…",
    no_other_volumes: "Nessun altro volume montato",
    choose_folder: "Scegli una cartella da analizzare…",
    scan: "Analizza",
    free_of: "{} disponibili su {}",
    percent_used: "{}% utilizzato",
    scanning: "Analisi di {}",
    scan_progress: "{} elementi, {}",
    scan_progress_unreadable: "{} elementi, {}, {} illeggibili",
    cancel: "Annulla",
    missed_changes: "Alcune modifiche sul disco potrebbero non essere state rilevate; \
                     rianalizza per aggiornare",
    folders: "Cartelle",
    file_types: "Tipi di file",
    last_used: "Ultimo uso",
    last_used_ago: "ultimo uso {}",
    age_month: "Ultimo mese",
    age_half_year: "1–6 mesi",
    age_year: "6–12 mesi",
    age_two_years: "1–2 anni",
    age_older: "Oltre 2 anni",
    age_note: "Quando qualcosa al suo interno è stato letto o modificato l’ultima volta. macOS registra solo la prima lettura dopo ogni modifica, quindi un file letto spesso ma mai modificato può sembrare più vecchio di quanto sia.",
    depth: "profondità",
    reset_view: "Ripristina vista",
    files_item: "(file)",
    up: "Su",
    disk_free: "{}: {} disponibili",
    unreadable: "{} illeggibili",
    total: "{} in totale",
    no_extension: "(senza estensione)",
    other: "Altro",
    hidden: "Nascosti",
    restore: "Mostra",
    restore_all: "Mostra tutti",
    building: "{}\n{}\n{}  ·  {} file\nmodificato {}",
    open_in_lightphotos: "Apri in LightPhotos",
    reveal_in_finder: "Mostra nel Finder",
    finder_failed: "Impossibile aprire il Finder: {}",
    hide: "Nascondi",
    move_to_trash_menu: "Sposta nel Cestino…",
    lightphotos_failed: "Impossibile aprire LightPhotos: {}",
    trash_title: "Spostare nel Cestino?",
    trash_body: "{} verranno spostati nel Cestino.",
    move_to_trash: "Sposta nel Cestino",
    trash_failed: "Impossibile spostare nel Cestino: {}",
    district_office: "Uffici (programmi)",
    district_entertainment: "Intrattenimento (video, audio)",
    district_gallery: "Galleria e parco (immagini)",
    district_warehouse: "Magazzino (dati, archivi)",
    district_residential: "Residenziale (testo, codice)",
    district_mixed: "Uso misto",
    district_note: "Un edificio assume il tipo della maggior parte dei suoi file. Gli edifici più \
                    vecchi sono più scuri. I tetti hanno i colori delle cartelle qui sotto.",
    today: "oggi",
    day_ago: "{} giorno fa",
    days_ago: "{} giorni fa",
    month_ago: "{} mese fa",
    months_ago: "{} mesi fa",
    year_ago: "{} anno fa",
    years_ago: "{} anni fa",
    help_start_title: "Per iniziare",
    help_start: "Fai clic su una scheda nella schermata iniziale per analizzare la cartella \
                 Inizio, il disco rigido principale o un altro volume montato. «Scegli una \
                 cartella da analizzare…», o Apri… nella barra degli strumenti, analizza \
                 qualsiasi cartella. Annulla interrompe un’analisi in corso. All’avvio LightDisks analizza la cartella Inizio; Annulla riporta alla schermata iniziale.",
    help_views_title: "Cartelle e Tipi di file",
    help_views: "Cartelle mostra ogni cartella come un riquadro proporzionato allo spazio che \
                 occupa, con le sottocartelle annidate all’interno. Tipi di file colora ogni file \
                 in base all’estensione; l’elenco a destra indica i tipi più grandi.",
    help_dims_title: "2D e 3D",
    help_dims: "Il 2D disegna riquadri piatti. Il 3D trasforma le cartelle in una città: lo stile \
                di un edificio indica il tipo di file che contiene e gli edifici più vecchi sono \
                più scuri. Il cursore della profondità imposta quanti livelli di sottocartelle \
                mostrare. Passando al 3D viene impostato a 1, tornando al 2D a 2. LightDisks ricorda quale hai usato per ultimo.",
    help_age_title: "Ultimo uso",
    help_age: "Ultimo uso colora ogni cartella in base alla lettura o modifica più recente del suo contenuto, dal blu per questo mese al rosso per oltre due anni. Le cartelle rosse contengono file che nessuno tocca da molto tempo. macOS registra solo la prima lettura dopo ogni modifica, quindi considera il rosso un indizio da verificare, non una prova.",
    help_moving_title: "Spostarsi",
    help_moving: "Fai clic su un elemento per selezionarlo. Fai doppio clic su una cartella per \
                  aprirla. Su, o una cartella nel percorso in alto, riporta indietro. In Tipi di \
                  file, il doppio clic su un file apre la cartella della vista che lo contiene.",
    help_camera_title: "Fotocamera 3D",
    help_camera: "Trascina per ruotare la città. Trascina tenendo premuto Maiuscole, o con il \
                  tasto centrale, per spostarla. Scorri o pizzica per lo zoom. Ripristina vista \
                  riporta la fotocamera alla posizione iniziale. Passa sopra un edificio per \
                  vederne dimensione, numero di file e ultima modifica.",
    help_hide_title: "Nascondere",
    help_hide: "Fai clic destro su una cartella e scegli Nascondi per escluderla dalla mappa e dai \
                totali. Le cartelle nascoste sono elencate in basso a destra, dove Mostra le \
                ripristina.",
    help_trash_title: "Spostare nel Cestino",
    help_trash: "Fai clic destro su un elemento e scegli Sposta nel Cestino…. Dopo la conferma, \
                 finisce nel Cestino. I file eliminati dal disco in altri modi spariscono da soli \
                 dalla mappa.",
    help_rescan_title: "Rianalizza",
    help_rescan: "Rianalizza rilegge dal disco la cartella in vista, mantenendo nascoste le \
                  cartelle che hai nascosto.",
    help_lightphotos_title: "LightPhotos",
    help_lightphotos: "Se LightPhotos è installato, le cartelle che contengono soprattutto \
                       immagini offrono Apri in LightPhotos nel menu contestuale. In Cartelle, \
                       anche il doppio clic sul riquadro (file) di una di queste cartelle la apre.",
    help_status_title: "Barra di stato",
    help_status: "La barra in basso mostra dimensione, quota della vista e percorso dell’elemento \
                  sotto il puntatore o di quello selezionato, oppure il totale se non ce n’è \
                  nessuno. Vi compaiono anche gli avvisi e gli elementi illeggibili, con lo \
                  spazio disponibile del disco a destra.",
    help_menu_bar_title: "Barra dei menu",
    help_menu_bar: "«Barra dei menu» nella barra degli strumenti mostra l’icona di LightDisks e lo spazio disponibile del disco di avvio nella barra dei menu. Si aggiorna ogni minuto, si avvia al login e resta quando LightDisks è chiuso; fai clic per aprire LightDisks. Disattiva «Barra dei menu» per rimuoverla.",
};
