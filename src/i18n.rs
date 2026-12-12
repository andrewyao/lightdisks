//! The UI's strings in each language, and which language is showing.

use std::fmt::{Display, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

mod de;
mod en;
mod es;
mod fr;
mod it;
mod ja;
mod ko;
mod zh;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Zh,
    Ko,
    Ja,
    De,
    Fr,
    It,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 8] = [
        Lang::En,
        Lang::Zh,
        Lang::Ko,
        Lang::Ja,
        Lang::De,
        Lang::Fr,
        Lang::It,
        Lang::Es,
    ];

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Zh => "简体中文",
            Lang::Ko => "한국어",
            Lang::Ja => "日本語",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::It => "Italiano",
            Lang::Es => "Español",
        }
    }

    pub fn text(self) -> &'static Text {
        match self {
            Lang::En => &en::TEXT,
            Lang::Zh => &zh::TEXT,
            Lang::Ko => &ko::TEXT,
            Lang::Ja => &ja::TEXT,
            Lang::De => &de::TEXT,
            Lang::Fr => &fr::TEXT,
            Lang::It => &it::TEXT,
            Lang::Es => &es::TEXT,
        }
    }

    /// The language's ISO 639-1 code, as saved in the settings file.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Zh => "zh",
            Lang::Ko => "ko",
            Lang::Ja => "ja",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::It => "it",
            Lang::Es => "es",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// The language for a BCP 47 tag such as "zh-Hans-US", by its language
    /// subtag; English for languages the app does not have.
    pub fn from_tag(tag: &str) -> Lang {
        let primary = tag.split(['-', '_']).next().unwrap_or_default();
        Lang::from_code(&primary.to_ascii_lowercase()).unwrap_or(Lang::En)
    }
}

/// Defines `Text` with one string per field, and `Text::FIELDS` naming them
/// in the same order as `Text::strings`, so tests can walk every field.
macro_rules! text {
    ($($field:ident),* $(,)?) => {
        pub struct Text {
            $(pub $field: &'static str,)*
        }

        impl Text {
            pub const FIELDS: &[&str] = &[$(stringify!($field)),*];

            pub fn strings(&self) -> Vec<&'static str> {
                vec![$(self.$field),*]
            }
        }
    };
}

text! {
    open,
    choose_folder_title,
    help,
    help_title,
    menu_bar,
    menu_bar_tip,
    close,
    language,
    rescan,
    rescan_tip,
    scan_failed,
    rescan_failed,
    scan_stopped,
    not_watching,
    home_section,
    home,
    main_disk_section,
    volumes_section,
    reading_disk,
    reading_disks,
    no_other_volumes,
    choose_folder,
    scan,
    free_of,
    percent_used,
    scanning,
    scan_progress,
    scan_progress_unreadable,
    cancel,
    missed_changes,
    folders,
    file_types,
    last_used,
    last_used_ago,
    age_month,
    age_half_year,
    age_year,
    age_two_years,
    age_older,
    age_note,
    depth,
    reset_view,
    files_item,
    up,
    disk_free,
    unreadable,
    total,
    no_extension,
    other,
    hidden,
    restore,
    restore_all,
    building,
    open_in_lightphotos,
    reveal_in_finder,
    finder_failed,
    hide,
    move_to_trash_menu,
    lightphotos_failed,
    trash_title,
    trash_body,
    move_to_trash,
    trash_failed,
    district_office,
    district_entertainment,
    district_gallery,
    district_warehouse,
    district_residential,
    district_mixed,
    district_note,
    today,
    day_ago,
    days_ago,
    month_ago,
    months_ago,
    year_ago,
    years_ago,
    help_start_title,
    help_start,
    help_views_title,
    help_views,
    help_dims_title,
    help_dims,
    help_age_title,
    help_age,
    help_moving_title,
    help_moving,
    help_camera_title,
    help_camera,
    help_hide_title,
    help_hide,
    help_trash_title,
    help_trash,
    help_rescan_title,
    help_rescan,
    help_lightphotos_title,
    help_lightphotos,
    help_status_title,
    help_status,
    help_menu_bar_title,
    help_menu_bar,
}

/// `template` with each `{}` replaced by the next of `args`, in order.
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut parts = template.split("{}");
    let mut args = args.iter();
    let mut out = String::from(parts.next().unwrap_or_default());
    for part in parts {
        if let Some(arg) = args.next() {
            let _ = write!(out, "{arg}");
        }
        out.push_str(part);
    }
    out
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// The strings of the language showing.
pub fn t() -> &'static Text {
    current().text()
}

/// The saved choice if there is one, else the system's first preferred
/// language.
pub fn preferred() -> Lang {
    saved().unwrap_or_else(|| Lang::from_tag(&system_tag().unwrap_or_default()))
}

fn system_tag() -> Option<String> {
    let languages = objc2_foundation::NSLocale::preferredLanguages();
    Some(languages.firstObject()?.to_string())
}

fn settings_file() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Library/Application Support/lightdisks/language"))
}

fn saved() -> Option<Lang> {
    Lang::from_code(std::fs::read_to_string(settings_file()?).ok()?.trim())
}

/// Remembers `lang` for later launches.
pub fn save(lang: Lang) -> std::io::Result<()> {
    let path = settings_file().ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, lang.code())
}
