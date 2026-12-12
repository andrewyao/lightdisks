use super::Text;

pub static TEXT: Text = Text {
    open: "Öffnen …",
    choose_folder_title: "Ordner zum Scannen auswählen",
    help: "Hilfe",
    help_title: "So verwendest du lightdisks",
    menu_bar: "Menüleiste",
    menu_bar_tip: "Zeigt den freien Speicher des Startvolumes in der Menüleiste, auch wenn LightDisks geschlossen ist. Ein Klick darauf öffnet LightDisks.",
    close: "Schließen",
    language: "Sprache",
    rescan: "Erneut scannen",
    rescan_tip: "{} erneut scannen",
    scan_failed: "Scan fehlgeschlagen: {}",
    rescan_failed: "Erneuter Scan fehlgeschlagen: {}",
    scan_stopped: "Der Scan wurde unerwartet beendet",
    not_watching: "Löschungen werden nicht überwacht: {}",
    home_section: "Mein Benutzerordner",
    home: "Benutzerordner",
    main_disk_section: "Hauptfestplatte",
    volumes_section: "Alle aktivierbaren Volumes",
    reading_disk: "Festplatte wird gelesen …",
    reading_disks: "Festplatten werden gelesen …",
    no_other_volumes: "Keine weiteren Volumes aktiviert",
    choose_folder: "Ordner zum Scannen auswählen …",
    scan: "Scannen",
    free_of: "{} von {} frei",
    percent_used: "{} % belegt",
    scanning: "{} wird gescannt",
    scan_progress: "{} Objekte, {}",
    scan_progress_unreadable: "{} Objekte, {}, {} nicht lesbar",
    cancel: "Abbrechen",
    missed_changes: "Einige Änderungen auf dem Volume wurden möglicherweise übersehen; \
                     zum Aktualisieren erneut scannen",
    folders: "Ordner",
    file_types: "Dateitypen",
    last_used: "Zuletzt benutzt",
    last_used_ago: "zuletzt benutzt {}",
    age_month: "Letzter Monat",
    age_half_year: "1–6 Monate",
    age_year: "6–12 Monate",
    age_two_years: "1–2 Jahre",
    age_older: "Über 2 Jahre",
    age_note: "Wann zuletzt etwas darin gelesen oder geändert wurde. macOS erfasst nur das erste Lesen nach jeder Änderung, daher kann eine oft gelesene, nie geänderte Datei älter wirken, als sie ist.",
    depth: "Tiefe",
    reset_view: "Ansicht zurücksetzen",
    files_item: "(Dateien)",
    up: "Nach oben",
    disk_free: "{}: {} frei",
    unreadable: "{} nicht lesbar",
    total: "{} gesamt",
    no_extension: "(ohne Suffix)",
    other: "Andere",
    hidden: "Ausgeblendet",
    restore: "Einblenden",
    restore_all: "Alle einblenden",
    building: "{}\n{}\n{}  ·  {} Dateien\ngeändert {}",
    open_in_lightphotos: "In LightPhotos öffnen",
    reveal_in_finder: "Im Finder zeigen",
    finder_failed: "Finder konnte nicht geöffnet werden: {}",
    hide: "Ausblenden",
    move_to_trash_menu: "In den Papierkorb legen …",
    lightphotos_failed: "LightPhotos konnte nicht geöffnet werden: {}",
    trash_title: "In den Papierkorb legen?",
    trash_body: "{} werden in den Papierkorb gelegt.",
    move_to_trash: "In den Papierkorb legen",
    trash_failed: "Konnte nicht in den Papierkorb gelegt werden: {}",
    district_office: "Büro (Programme)",
    district_entertainment: "Unterhaltung (Video, Audio)",
    district_gallery: "Galerie & Park (Bilder)",
    district_warehouse: "Lager (Daten, Archive)",
    district_residential: "Wohnen (Text, Code)",
    district_mixed: "Mischnutzung",
    district_note: "Ein Gebäude zeigt die Art, die die meisten seiner Dateien haben. Ältere Gebäude \
                    sind dunkler. Dächer tragen die Ordnerfarben unten.",
    today: "heute",
    day_ago: "vor {} Tag",
    days_ago: "vor {} Tagen",
    month_ago: "vor {} Monat",
    months_ago: "vor {} Monaten",
    year_ago: "vor {} Jahr",
    years_ago: "vor {} Jahren",
    help_start_title: "Erste Schritte",
    help_start: "Klicke auf dem Startbildschirm auf eine Karte, um deinen Benutzerordner, die \
                 Hauptfestplatte oder ein anderes aktiviertes Volume zu scannen. Mit „Ordner zum \
                 Scannen auswählen …“ oder „Öffnen …“ in der Symbolleiste scannst du einen \
                 beliebigen Ordner. „Abbrechen“ beendet einen laufenden Scan. LightDisks scannt beim Start deinen Benutzerordner; „Abbrechen“ führt zum Startbildschirm.",
    help_views_title: "Ordner und Dateitypen",
    help_views: "„Ordner“ zeigt jeden Ordner als Feld, dessen Größe seinem Speicherbedarf \
                 entspricht, mit seinen Unterordnern darin. „Dateitypen“ färbt jede Datei nach \
                 ihrem Suffix; die Liste rechts nennt die größten Typen.",
    help_dims_title: "2D und 3D",
    help_dims: "2D zeigt flache Felder. 3D lässt die Ordner zu einer Stadt emporwachsen: Der Stil \
                eines Gebäudes zeigt, welche Art von Dateien es enthält, und ältere Gebäude sind \
                dunkler. Der Regler „Tiefe“ legt fest, wie viele Ebenen von Unterordnern zu sehen \
                sind. Beim Wechsel zu 3D wird er auf 1 gesetzt, zurück zu 2D auf 2. LightDisks merkt sich, welche Ansicht du zuletzt benutzt hast.",
    help_age_title: "Zuletzt benutzt",
    help_age: "„Zuletzt benutzt“ färbt jeden Ordner danach, wann zuletzt etwas darin gelesen oder geändert wurde: Blau für diesen Monat bis Rot für über zwei Jahre. Rote Ordner enthalten Dateien, die lange niemand angerührt hat. macOS erfasst nur das erste Lesen nach jeder Änderung, daher ist Rot ein Hinweis zum Prüfen, kein Beweis.",
    help_moving_title: "Navigieren",
    help_moving: "Klicke auf ein Objekt, um es auszuwählen. Doppelklicke auf einen Ordner, um ihn \
                  zu öffnen. „Nach oben“ oder ein Ordner im Pfad oben führt zurück. In \
                  „Dateitypen“ öffnet ein Doppelklick auf eine Datei den Ordner der aktuellen \
                  Ansicht, der sie enthält.",
    help_camera_title: "3D-Kamera",
    help_camera: "Ziehe, um die Stadt zu drehen. Ziehe mit gedrückter Umschalttaste oder mit der \
                  mittleren Maustaste, um sie zu verschieben. Scrollen oder Zusammenziehen zoomt. \
                  „Ansicht zurücksetzen“ stellt die Kamera zurück. Bewege den Zeiger über ein \
                  Gebäude, um Größe, Anzahl der Dateien und letzte Änderung zu sehen.",
    help_hide_title: "Ausblenden",
    help_hide: "Klicke mit der rechten Maustaste auf einen Ordner und wähle „Ausblenden“, um ihn \
                aus der Karte und den Summen zu nehmen. Ausgeblendete Ordner stehen unten rechts, \
                wo „Einblenden“ sie zurückholt.",
    help_trash_title: "In den Papierkorb legen",
    help_trash: "Klicke mit der rechten Maustaste auf ein Objekt und wähle „In den Papierkorb \
                 legen …“. Nach deiner Bestätigung landet es im Papierkorb. Auf andere Weise \
                 gelöschte Dateien verschwinden von selbst aus der Karte.",
    help_rescan_title: "Erneut scannen",
    help_rescan: "„Erneut scannen“ liest den Ordner der aktuellen Ansicht neu von der Festplatte; \
                  ausgeblendete Ordner bleiben ausgeblendet.",
    help_lightphotos_title: "LightPhotos",
    help_lightphotos: "Ist LightPhotos installiert, bieten Ordner, die überwiegend Bilder \
                       enthalten, im Kontextmenü „In LightPhotos öffnen“ an. In „Ordner“ öffnet \
                       auch ein Doppelklick auf das Feld (Dateien) eines solchen Ordners ihn dort.",
    help_status_title: "Statusleiste",
    help_status: "Die untere Leiste zeigt Größe, Anteil an der Ansicht und Pfad des Objekts unter \
                  dem Zeiger oder des ausgewählten Objekts, sonst die Gesamtgröße. Hinweise und \
                  nicht lesbare Objekte erscheinen ebenfalls dort, rechts der freie Speicher des \
                  Volumes.",
    help_menu_bar_title: "Menüleiste",
    help_menu_bar: "„Menüleiste“ in der Symbolleiste zeigt das LightDisks-Symbol und den freien Speicher des Startvolumes in der Menüleiste. Die Anzeige wird jede Minute aktualisiert, startet bei der Anmeldung und bleibt, wenn LightDisks geschlossen ist; ein Klick darauf öffnet LightDisks. Schalte „Menüleiste“ aus, um sie zu entfernen.",
};
