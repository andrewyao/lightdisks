//! The menu bar item: a helper app inside LightDisks.app that shows the
//! startup disk's free space and opens LightDisks when clicked. It runs as a
//! login item, so it stays in the menu bar while LightDisks is closed.

use std::path::{Path, PathBuf};

use objc2::runtime::AnyClass;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

/// LightDisks.app's CFBundleIdentifier, from Info.plist.
pub const APP_BUNDLE_ID: &str = "app.lightdisks";

/// The helper's CFBundleIdentifier, from Menu-Info.plist.
pub const BUNDLE_ID: &str = "app.lightdisks.menu";

/// Where the helper sits relative to LightDisks.app, which is where
/// SMAppService looks for login items.
const HELPER: &str = "Contents/Library/LoginItems/LightDisks Menu.app";

/// LightDisks.app around the running LightDisks binary, if it runs from one.
fn main_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app").then(|| app.to_path_buf())
}

/// LightDisks.app around the helper bundle at `helper`.
pub fn main_bundle_of(helper: &Path) -> Option<PathBuf> {
    let app = helper.ancestors().nth(4)?;
    (app.extension()? == "app").then(|| app.to_path_buf())
}

/// Whether the menu bar item can be turned on: LightDisks runs from a bundle
/// that holds the helper, on macOS 13 or later where SMAppService exists.
pub fn available() -> bool {
    AnyClass::get(c"SMAppService").is_some()
        && main_bundle().is_some_and(|app| app.join(HELPER).is_dir())
}

fn service() -> objc2::rc::Retained<SMAppService> {
    unsafe { SMAppService::loginItemServiceWithIdentifier(&NSString::from_str(BUNDLE_ID)) }
}

/// Whether the helper is registered to run at login. Only call when
/// `available`.
pub fn enabled() -> bool {
    let status = unsafe { service().status() };
    status == SMAppServiceStatus::Enabled || status == SMAppServiceStatus::RequiresApproval
}

/// Registers the helper as a login item, which also starts it, or
/// unregisters and quits it. Only call when `available`.
pub fn set_enabled(on: bool) -> Result<(), String> {
    let service = service();
    if on {
        unsafe { service.registerAndReturnError() }
            .map_err(|e| e.localizedDescription().to_string())?;
        if unsafe { service.status() } == SMAppServiceStatus::RequiresApproval {
            unsafe { SMAppService::openSystemSettingsLoginItems() };
        }
    } else {
        unsafe { service.unregisterAndReturnError() }
            .map_err(|e| e.localizedDescription().to_string())?;
        for app in NSRunningApplication::runningApplicationsWithBundleIdentifier(
            &NSString::from_str(BUNDLE_ID),
        ) {
            app.terminate();
        }
    }
    Ok(())
}
