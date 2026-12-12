use super::Text;

pub static TEXT: Text = Text {
    open: "Ouvrir…",
    choose_folder_title: "Choisissez un dossier à analyser",
    help: "Aide",
    help_title: "Utiliser lightdisks",
    menu_bar: "Barre des menus",
    menu_bar_tip: "Affiche l’espace disponible du disque de démarrage dans la barre des menus, même lorsque LightDisks est fermé. Cliquez dessus pour ouvrir LightDisks.",
    close: "Fermer",
    language: "Langue",
    rescan: "Réanalyser",
    rescan_tip: "Analyser à nouveau {}",
    scan_failed: "Échec de l’analyse : {}",
    rescan_failed: "Échec de la réanalyse : {}",
    scan_stopped: "l’analyse s’est arrêtée de manière inattendue",
    not_watching: "Suppressions non surveillées : {}",
    home_section: "Mon dossier de départ",
    home: "Départ",
    main_disk_section: "Disque dur principal",
    volumes_section: "Tous les volumes montables",
    reading_disk: "Lecture du disque…",
    reading_disks: "Lecture des disques…",
    no_other_volumes: "Aucun autre volume monté",
    choose_folder: "Choisir un dossier à analyser…",
    scan: "Analyser",
    free_of: "{} disponibles sur {}",
    percent_used: "{} % utilisés",
    scanning: "Analyse de {}",
    scan_progress: "{} éléments, {}",
    scan_progress_unreadable: "{} éléments, {}, {} illisibles",
    cancel: "Annuler",
    missed_changes: "Certaines modifications sur le disque ont pu être manquées ; \
                     réanalysez pour actualiser",
    folders: "Dossiers",
    file_types: "Types de fichiers",
    last_used: "Dernière utilisation",
    last_used_ago: "utilisé {}",
    age_month: "Dernier mois",
    age_half_year: "1 à 6 mois",
    age_year: "6 à 12 mois",
    age_two_years: "1 à 2 ans",
    age_older: "Plus de 2 ans",
    age_note: "Dernière lecture ou modification de son contenu. macOS n’enregistre que la première lecture après chaque modification : un fichier souvent lu mais jamais modifié peut sembler plus ancien qu’il ne l’est.",
    depth: "profondeur",
    reset_view: "Réinitialiser la vue",
    files_item: "(fichiers)",
    up: "Haut",
    disk_free: "{} : {} disponibles",
    unreadable: "{} illisibles",
    total: "{} au total",
    no_extension: "(sans extension)",
    other: "Autres",
    hidden: "Masqués",
    restore: "Afficher",
    restore_all: "Tout afficher",
    building: "{}\n{}\n{}  ·  {} fichiers\nmodifié {}",
    open_in_lightphotos: "Ouvrir dans LightPhotos",
    reveal_in_finder: "Afficher dans le Finder",
    finder_failed: "Impossible d’ouvrir le Finder : {}",
    hide: "Masquer",
    move_to_trash_menu: "Placer dans la corbeille…",
    lightphotos_failed: "Impossible d’ouvrir LightPhotos : {}",
    trash_title: "Placer dans la corbeille ?",
    trash_body: "{} seront placés dans la corbeille.",
    move_to_trash: "Placer dans la corbeille",
    trash_failed: "Impossible de placer dans la corbeille : {}",
    district_office: "Bureaux (programmes)",
    district_entertainment: "Divertissement (vidéo, audio)",
    district_gallery: "Galerie et parc (images)",
    district_warehouse: "Entrepôt (données, archives)",
    district_residential: "Résidentiel (texte, code)",
    district_mixed: "Usage mixte",
    district_note: "Un bâtiment prend le type de la plupart de ses fichiers. Les bâtiments plus \
                    anciens sont plus sombres. Les toits prennent les couleurs des dossiers \
                    ci-dessous.",
    today: "aujourd’hui",
    day_ago: "il y a {} jour",
    days_ago: "il y a {} jours",
    month_ago: "il y a {} mois",
    months_ago: "il y a {} mois",
    year_ago: "il y a {} an",
    years_ago: "il y a {} ans",
    help_start_title: "Premiers pas",
    help_start: "Cliquez sur une carte de l’écran d’accueil pour analyser votre dossier de \
                 départ, le disque dur principal ou un autre volume monté. « Choisir un dossier à \
                 analyser… », ou Ouvrir… dans la barre d’outils, analyse n’importe quel dossier. \
                 Annuler interrompt une analyse en cours. LightDisks commence par analyser votre dossier de départ ; Annuler ramène à l’écran d’accueil.",
    help_views_title: "Dossiers et Types de fichiers",
    help_views: "Dossiers affiche chaque dossier sous forme de case proportionnelle à l’espace \
                 qu’il occupe, avec ses sous-dossiers imbriqués. Types de fichiers colore chaque \
                 fichier selon son extension ; la liste de droite indique les types les plus \
                 volumineux.",
    help_dims_title: "2D et 3D",
    help_dims: "La 2D dessine des cases à plat. La 3D élève les dossiers en ville : le style d’un \
                bâtiment indique le type de fichiers qu’il contient, et les plus anciens sont plus \
                sombres. Le curseur de profondeur règle le nombre de niveaux de sous-dossiers \
                affichés. Passer en 3D le règle sur 1, revenir en 2D sur 2. LightDisks retient celle que vous avez utilisée en dernier.",
    help_age_title: "Dernière utilisation",
    help_age: "Dernière utilisation colore chaque dossier selon la lecture ou la modification la plus récente de son contenu, du bleu pour ce mois au rouge pour plus de deux ans. Les dossiers rouges contiennent des fichiers que personne n’a touchés depuis longtemps. macOS n’enregistre que la première lecture après chaque modification : voyez le rouge comme une piste à vérifier, pas une preuve.",
    help_moving_title: "Navigation",
    help_moving: "Cliquez sur un élément pour le sélectionner. Double-cliquez sur un dossier pour \
                  l’ouvrir. Haut, ou un dossier du chemin en haut, permet de revenir en arrière. \
                  Dans Types de fichiers, double-cliquer sur un fichier ouvre le dossier de la vue \
                  qui le contient.",
    help_camera_title: "Caméra 3D",
    help_camera: "Faites glisser pour faire pivoter la ville. Faites glisser en maintenant Maj, ou \
                  avec le bouton du milieu, pour la déplacer. Faites défiler ou pincez pour \
                  zoomer. Réinitialiser la vue replace la caméra. Survolez un bâtiment pour voir \
                  sa taille, son nombre de fichiers et sa dernière modification.",
    help_hide_title: "Masquer",
    help_hide: "Cliquez sur un dossier avec le bouton droit et choisissez Masquer pour l’exclure \
                de la carte et des totaux. Les dossiers masqués sont listés en bas à droite, où \
                Afficher les rétablit.",
    help_trash_title: "Placer dans la corbeille",
    help_trash: "Cliquez sur un élément avec le bouton droit et choisissez Placer dans la \
                 corbeille…. Après confirmation, il part dans la corbeille. Les fichiers supprimés \
                 du disque par d’autres moyens disparaissent d’eux-mêmes de la carte.",
    help_rescan_title: "Réanalyser",
    help_rescan: "Réanalyser relit le dossier affiché depuis le disque, en conservant les dossiers \
                  masqués.",
    help_lightphotos_title: "LightPhotos",
    help_lightphotos: "Si LightPhotos est installé, les dossiers contenant surtout des images \
                       proposent Ouvrir dans LightPhotos dans le menu contextuel. Dans Dossiers, \
                       un double-clic sur la case (fichiers) d’un tel dossier l’ouvre aussi.",
    help_status_title: "Barre d’état",
    help_status: "La barre du bas indique la taille, la part de la vue et le chemin de l’élément \
                  sous le pointeur ou sélectionné, ou le total s’il n’y en a pas. Les avis et les \
                  éléments illisibles y apparaissent aussi, avec l’espace disponible du disque à \
                  droite.",
    help_menu_bar_title: "Barre des menus",
    help_menu_bar: "« Barre des menus » dans la barre d’outils affiche l’icône de LightDisks et l’espace disponible du disque de démarrage dans la barre des menus. L’affichage se met à jour chaque minute, démarre à l’ouverture de session et reste lorsque LightDisks est fermé ; cliquez dessus pour ouvrir LightDisks. Désactivez « Barre des menus » pour le retirer.",
};
