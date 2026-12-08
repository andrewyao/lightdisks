//! LightDisks Menu.app: the startup disk's free space in the menu bar, with
//! the LightDisks icon. Clicking it opens LightDisks. See `lightdisks::menubar`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSCellImagePosition, NSImage, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSBundle, NSObject, NSSize, NSString, NSTimer};

use lightdisks::i18n::{self, fill, t};
use lightdisks::{human_size, menubar, volumes};

/// How often the free space is re-read. Reading it is one cheap system call.
const REFRESH_SECS: f64 = 60.0;

/// Points; the menu bar is 22–24 pt tall.
const ICON_SIZE: f64 = 18.0;

define_class!(
    /// The status item button's target.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LightDisksMenuTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(openLightDisks:))]
        fn open_lightdisks(&self, _sender: Option<&AnyObject>) {
            open_lightdisks();
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("runs on the main thread");
    i18n::set(i18n::preferred());
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon or menus, only the status item. Menu-Info.plist's
    // LSUIElement does the same for the bundle; this covers `cargo run`.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let target = Target::new(mtm);
    if let Some(button) = item.button(mtm) {
        if let Some(icon) = icon() {
            button.setImage(Some(&icon));
            button.setImagePosition(NSCellImagePosition::ImageLeading);
        }
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(openLightDisks:)));
        }
    }

    refresh(&item, mtm);
    let timer_item = item.clone();
    let _timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            REFRESH_SECS,
            true,
            &RcBlock::new(move |_: NonNull<NSTimer>| refresh(&timer_item, mtm)),
        )
    };

    app.run();
}

/// Shows the startup disk's free space as the title, and its total in the tooltip.
fn refresh(item: &NSStatusItem, mtm: MainThreadMarker) {
    let Some(button) = item.button(mtm) else {
        return;
    };
    let (title, tip) = match volumes::containing(Path::new("/")) {
        Some(disk) => (
            human_size(disk.free),
            format!(
                "{} — {}",
                disk.name,
                fill(
                    t().free_of,
                    &[&human_size(disk.free), &human_size(disk.total)]
                )
            ),
        ),
        None => ("—".to_owned(), "LightDisks".to_owned()),
    };
    button.setTitle(&NSString::from_str(&format!(" {title}")));
    button.setToolTip(Some(&NSString::from_str(&tip)));
}

/// The app icon in color, from the helper's Resources.
fn icon() -> Option<Retained<NSImage>> {
    let path = NSBundle::mainBundle().pathForResource_ofType(
        Some(&NSString::from_str("AppIcon")),
        Some(&NSString::from_str("icns")),
    )?;
    let image = NSImage::initWithContentsOfFile(NSImage::alloc(), &path)?;
    image.setSize(NSSize::new(ICON_SIZE, ICON_SIZE));
    Some(image)
}

/// Opens the LightDisks.app this helper is bundled in, or any installed
/// LightDisks when it runs loose (from `cargo run`).
fn open_lightdisks() {
    let bundle = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
    let mut open = Command::new("open");
    match menubar::main_bundle_of(&bundle) {
        Some(app) => open.arg(app),
        None => open.args(["-b", "app.lightdisks"]),
    };
    // Waited for off the main thread, so each click leaves no zombie behind.
    std::thread::spawn(move || {
        if let Err(e) = open.status() {
            eprintln!("lightdisks-menu: opening LightDisks: {e}");
        }
    });
}
