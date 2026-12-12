//! LightDisks Menu.app: the startup disk's free space in the menu bar, with
//! the LightDisks icon. Clicking it opens LightDisks. See `lightdisks::menubar`.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSCellImagePosition, NSColor, NSForegroundColorAttributeName, NSImage, NSRunningApplication,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
    NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{
    NSAttributedString, NSBundle, NSCopying, NSDictionary, NSDistributedNotificationCenter,
    NSNotification, NSNotificationCenter, NSObject, NSOperationQueue, NSSize, NSString, NSTimer,
};

use lightdisks::i18n::{self, fill, t};
use lightdisks::{human_size, menubar, volumes};

/// How often the free space is re-read. Reading it is one cheap system call.
const REFRESH_SECS: f64 = 120.0;

/// Below these, the free space shows in red, then in yellow. Decimal
/// gigabytes, as Finder counts them.
const ALERT_BELOW: u64 = 5_000_000_000;
const WARN_BELOW: u64 = 10_000_000_000;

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
    // Nobody sees the menu bar while the screen is locked, asleep or showing
    // the screensaver, so the timer skips those times and coming back
    // refreshes at once.
    let away = Rc::new(Cell::new(false));
    let timer = {
        let (item, away) = (item.clone(), away.clone());
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                REFRESH_SECS,
                true,
                &RcBlock::new(move |_: NonNull<NSTimer>| {
                    if !away.get() {
                        refresh(&item, mtm);
                    }
                }),
            )
        }
    };
    // Lets macOS fire it alongside other wakeups.
    timer.setTolerance(REFRESH_SECS / 4.0);
    let presence = |here: bool| {
        let (item, away) = (item.clone(), away.clone());
        RcBlock::new(move |_: NonNull<NSNotification>| {
            away.set(!here);
            if here {
                refresh(&item, mtm);
            }
        })
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    let main_queue = NSOperationQueue::mainQueue();
    let mut observers = Vec::new();
    let centers: [(&NSNotificationCenter, Retained<NSString>, bool); 6] = [
        (
            &*workspace,
            unsafe { NSWorkspaceScreensDidSleepNotification }.copy(),
            false,
        ),
        (
            &*workspace,
            unsafe { NSWorkspaceScreensDidWakeNotification }.copy(),
            true,
        ),
        (
            &distributed,
            NSString::from_str("com.apple.screenIsLocked"),
            false,
        ),
        (
            &distributed,
            NSString::from_str("com.apple.screenIsUnlocked"),
            true,
        ),
        (
            &distributed,
            NSString::from_str("com.apple.screensaver.didstart"),
            false,
        ),
        (
            &distributed,
            NSString::from_str("com.apple.screensaver.didstop"),
            true,
        ),
    ];
    for (center, name, here) in centers {
        observers.push(unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(&name),
                None,
                Some(&main_queue),
                &presence(here),
            )
        });
    }

    app.run();
}

/// Shows the startup disk's free space as the title, in red or yellow when it
/// runs low, and its total in the tooltip.
fn refresh(item: &NSStatusItem, mtm: MainThreadMarker) {
    let Some(button) = item.button(mtm) else {
        return;
    };
    let disk = volumes::containing(Path::new("/"));
    let color = match disk.as_ref().map(|d| d.free) {
        Some(free) if free < ALERT_BELOW => Some(NSColor::systemRedColor()),
        Some(free) if free < WARN_BELOW => Some(NSColor::systemYellowColor()),
        _ => None,
    };
    let (title, tip) = match disk {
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
    let title = NSString::from_str(&format!(" {title}"));
    match color {
        Some(color) => {
            let attributes = NSDictionary::from_slices(
                &[unsafe { NSForegroundColorAttributeName }],
                &[color.as_ref() as &AnyObject],
            );
            let title = unsafe { NSAttributedString::new_with_attributes(&title, &attributes) };
            button.setAttributedTitle(&title);
        }
        None => button.setTitle(&title),
    }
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

/// Brings LightDisks to the front if it is already running, or else opens the
/// LightDisks.app this helper is bundled in. Run loose (from `cargo run`), it
/// uses the `lightdisks` binary built beside it, so the two stay in step
/// without installing anything.
fn open_lightdisks() {
    let bundle = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
    let app = menubar::main_bundle_of(&bundle);
    let bin = match &app {
        Some(_) => None,
        None => {
            let bin = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent()?.join("lightdisks").canonicalize().ok());
            if bin.is_none() {
                eprintln!("lightdisks-menu: no lightdisks binary beside this one");
                return;
            }
            bin
        }
    };
    if let Some(running) = running_lightdisks(bin.as_deref()) {
        running.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
        return;
    }
    let mut open = match (app, bin) {
        (Some(app), _) => {
            let mut open = Command::new("open");
            open.arg(app);
            open
        }
        (None, Some(bin)) => Command::new(bin),
        (None, None) => return,
    };
    // Waited for off the main thread, so each click leaves no zombie behind.
    std::thread::spawn(move || {
        if let Err(e) = open.status() {
            eprintln!("lightdisks-menu: opening LightDisks: {e}");
        }
    });
}

/// A running LightDisks: any copy of the app, by its bundle identifier, or a
/// bare binary, which has none, by its path.
fn running_lightdisks(bin: Option<&Path>) -> Option<Retained<NSRunningApplication>> {
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .into_iter()
        .find(|app| {
            app.bundleIdentifier()
                .is_some_and(|id| id.to_string() == menubar::APP_BUNDLE_ID)
                || bin.is_some_and(|bin| {
                    app.executableURL()
                        .and_then(|url| url.path())
                        .and_then(|path| PathBuf::from(path.to_string()).canonicalize().ok())
                        .is_some_and(|path| path == bin)
                })
        })
}
