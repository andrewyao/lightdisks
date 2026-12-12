use super::Text;

pub static TEXT: Text = Text {
    open: "Abrir…",
    choose_folder_title: "Selecciona una carpeta para analizar",
    help: "Ayuda",
    help_title: "Cómo usar lightdisks",
    menu_bar: "Barra de menús",
    menu_bar_tip: "Muestra el espacio disponible del disco de arranque en la barra de menús, incluso con LightDisks cerrado. Haz clic para abrir LightDisks.",
    close: "Cerrar",
    language: "Idioma",
    rescan: "Volver a analizar",
    rescan_tip: "Analizar {} de nuevo",
    scan_failed: "Error al analizar: {}",
    rescan_failed: "Error al volver a analizar: {}",
    scan_stopped: "el análisis se detuvo de forma inesperada",
    not_watching: "No se vigilan las eliminaciones: {}",
    home_section: "Mi carpeta de inicio",
    home: "Inicio",
    main_disk_section: "Disco duro principal",
    volumes_section: "Todos los volúmenes montables",
    reading_disk: "Leyendo el disco…",
    reading_disks: "Leyendo los discos…",
    no_other_volumes: "No hay otros volúmenes montados",
    choose_folder: "Seleccionar una carpeta para analizar…",
    scan: "Analizar",
    free_of: "{} disponibles de {}",
    percent_used: "{} % usado",
    scanning: "Analizando {}",
    scan_progress: "{} ítems, {}",
    scan_progress_unreadable: "{} ítems, {}, {} ilegibles",
    cancel: "Cancelar",
    missed_changes: "Puede que se hayan perdido algunos cambios en el disco; vuelve a analizar \
                     para actualizar",
    folders: "Carpetas",
    file_types: "Tipos de archivo",
    last_used: "Último uso",
    last_used_ago: "último uso {}",
    age_month: "Último mes",
    age_half_year: "1–6 meses",
    age_year: "6–12 meses",
    age_two_years: "1–2 años",
    age_older: "Más de 2 años",
    age_note: "Cuándo se leyó o modificó por última vez algo de su interior. macOS solo registra la primera lectura tras cada cambio, así que un archivo que se lee a menudo pero nunca cambia puede parecer más antiguo de lo que es.",
    depth: "profundidad",
    reset_view: "Restablecer vista",
    files_item: "(archivos)",
    up: "Subir",
    disk_free: "{}: {} disponibles",
    unreadable: "{} ilegibles",
    total: "{} en total",
    no_extension: "(sin extensión)",
    other: "Otros",
    hidden: "Ocultos",
    restore: "Mostrar",
    restore_all: "Mostrar todos",
    building: "{}\n{}\n{}  ·  {} archivos\nmodificado {}",
    open_in_lightphotos: "Abrir en LightPhotos",
    reveal_in_finder: "Mostrar en el Finder",
    finder_failed: "No se ha podido abrir el Finder: {}",
    hide: "Ocultar",
    move_to_trash_menu: "Trasladar a la papelera…",
    lightphotos_failed: "No se ha podido abrir LightPhotos: {}",
    trash_title: "¿Trasladar a la papelera?",
    trash_body: "Se trasladarán {} a la papelera.",
    move_to_trash: "Trasladar a la papelera",
    trash_failed: "No se ha podido trasladar a la papelera: {}",
    district_office: "Oficinas (programas)",
    district_entertainment: "Ocio (vídeo, audio)",
    district_gallery: "Galería y parque (imágenes)",
    district_warehouse: "Almacén (datos, archivos comprimidos)",
    district_residential: "Residencial (texto, código)",
    district_mixed: "Uso mixto",
    district_note: "Un edificio toma el tipo de la mayoría de sus archivos. Los edificios más \
                    antiguos son más oscuros. Los tejados llevan los colores de las carpetas de \
                    abajo.",
    today: "hoy",
    day_ago: "hace {} día",
    days_ago: "hace {} días",
    month_ago: "hace {} mes",
    months_ago: "hace {} meses",
    year_ago: "hace {} año",
    years_ago: "hace {} años",
    help_start_title: "Primeros pasos",
    help_start: "Haz clic en una tarjeta de la pantalla de inicio para analizar tu carpeta de \
                 inicio, el disco duro principal u otro volumen montado. «Seleccionar una \
                 carpeta para analizar…», o Abrir… en la barra de herramientas, analiza cualquier \
                 carpeta. Cancelar detiene un análisis en curso. LightDisks empieza analizando tu carpeta de inicio; Cancelar vuelve a la pantalla de inicio.",
    help_views_title: "Carpetas y Tipos de archivo",
    help_views: "Carpetas muestra cada carpeta como un recuadro proporcional al espacio que \
                 ocupa, con sus subcarpetas anidadas dentro. Tipos de archivo colorea cada archivo \
                 según su extensión; la lista de la derecha indica los tipos más grandes.",
    help_dims_title: "2D y 3D",
    help_dims: "2D dibuja recuadros planos. 3D levanta las carpetas como una ciudad: el estilo de \
                un edificio indica qué tipo de archivos contiene, y los más antiguos son más \
                oscuros. El regulador de profundidad fija cuántos niveles de subcarpetas se \
                muestran. Al pasar a 3D se pone en 1, y al volver a 2D, en 2. LightDisks recuerda cuál usaste la última vez.",
    help_age_title: "Último uso",
    help_age: "Último uso colorea cada carpeta según la lectura o el cambio más reciente de su contenido, del azul para este mes al rojo para más de dos años. Las carpetas rojas guardan archivos que nadie ha tocado en mucho tiempo. macOS solo registra la primera lectura tras cada cambio, así que toma el rojo como una pista que comprobar, no como una prueba.",
    help_moving_title: "Desplazarse",
    help_moving: "Haz clic en un ítem para seleccionarlo. Haz doble clic en una carpeta para \
                  abrirla. Subir, o cualquier carpeta de la ruta de arriba, te lleva de vuelta. En \
                  Tipos de archivo, al hacer doble clic en un archivo se abre la carpeta de la \
                  vista que lo contiene.",
    help_camera_title: "Cámara 3D",
    help_camera: "Arrastra para girar la ciudad. Arrastra con Mayúsculas pulsada, o con el botón \
                  central, para desplazarla. Desplázate o pellizca para hacer zoom. Restablecer \
                  vista devuelve la cámara a su sitio. Pasa el puntero sobre un edificio para ver \
                  su tamaño, número de archivos y última modificación.",
    help_hide_title: "Ocultar",
    help_hide: "Haz clic derecho en una carpeta y elige Ocultar para dejarla fuera del mapa y de \
                los totales. Las carpetas ocultas aparecen abajo a la derecha, donde Mostrar las \
                recupera.",
    help_trash_title: "Trasladar a la papelera",
    help_trash: "Haz clic derecho en un ítem y elige Trasladar a la papelera…. Tras confirmarlo, \
                 va a la papelera. Los archivos eliminados del disco de otras formas desaparecen \
                 del mapa por sí solos.",
    help_rescan_title: "Volver a analizar",
    help_rescan: "Volver a analizar lee de nuevo del disco la carpeta en pantalla y mantiene \
                  ocultas las carpetas que ocultaste.",
    help_lightphotos_title: "LightPhotos",
    help_lightphotos: "Si LightPhotos está instalado, las carpetas que contienen sobre todo \
                       imágenes ofrecen Abrir en LightPhotos en el menú contextual. En Carpetas, \
                       hacer doble clic en el recuadro (archivos) de una de ellas también la abre.",
    help_status_title: "Barra de estado",
    help_status: "La barra inferior muestra el tamaño, la proporción de la vista y la ruta del \
                  ítem bajo el puntero o del seleccionado, o el total si no hay ninguno. Los \
                  avisos y los ítems ilegibles también aparecen ahí, con el espacio disponible del \
                  disco a la derecha.",
    help_menu_bar_title: "Barra de menús",
    help_menu_bar: "«Barra de menús» en la barra de herramientas muestra el icono de LightDisks y el espacio disponible del disco de arranque en la barra de menús. Se actualiza cada minuto, se inicia al iniciar sesión y permanece con LightDisks cerrado; haz clic para abrir LightDisks. Desactiva «Barra de menús» para quitarlo.",
};
