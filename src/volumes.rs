use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use objc2::rc::Retained;
use objc2_foundation::{
    NSArray, NSFileManager, NSNumber, NSString, NSURL, NSURLResourceKey,
    NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeIsEjectableKey,
    NSURLVolumeIsRemovableKey, NSURLVolumeLocalizedNameKey, NSURLVolumeTotalCapacityKey,
    NSURLVolumeURLKey, NSVolumeEnumerationOptions,
};

/// How often `spawn` re-reads the disks, which also notices plugging and ejecting.
const POLL: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// As Finder shows it, e.g. "Macintosh HD".
    pub name: String,
    /// Where it is mounted, e.g. "/" or "/Volumes/BACKUP".
    pub path: PathBuf,
    pub total: u64,
    /// Free space as Finder counts it, purgeable space included.
    pub free: u64,
    /// A USB disk, SD card or disk image, which can be ejected.
    pub removable: bool,
}

/// The disks Finder shows, without the hidden system volumes.
pub fn list() -> Vec<Volume> {
    let keys = keys();
    let urls = NSFileManager::defaultManager()
        .mountedVolumeURLsIncludingResourceValuesForKeys_options(
            Some(&keys),
            NSVolumeEnumerationOptions::SkipHiddenVolumes,
        );
    urls.into_iter()
        .flatten()
        .filter_map(|url| read(&url, &keys))
        .collect()
}

/// The disk that holds `path`.
pub fn containing(path: &Path) -> Option<Volume> {
    let url = NSURL::from_file_path(path)?;
    let key = unsafe { NSURLVolumeURLKey };
    let volume = url
        .resourceValuesForKeys_error(&NSArray::from_slice(&[key]))
        .ok()?
        .objectForKey(key)?
        .downcast::<NSURL>()
        .ok()?;
    read(&volume, &keys())
}

/// Re-lists the disks every few seconds on a thread of its own, sending the
/// list whenever it changes and calling `notify` after. The thread ends when
/// the receiver is dropped.
pub fn spawn(notify: impl Fn() + Send + 'static) -> Receiver<Vec<Volume>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut last = None;
        loop {
            let now = list();
            if last.as_ref() != Some(&now) {
                if tx.send(now.clone()).is_err() {
                    return;
                }
                notify();
                last = Some(now);
            }
            thread::sleep(POLL);
        }
    });
    rx
}

fn keys() -> Retained<NSArray<NSURLResourceKey>> {
    let keys: [&NSURLResourceKey; 5] = unsafe {
        [
            NSURLVolumeLocalizedNameKey,
            NSURLVolumeTotalCapacityKey,
            NSURLVolumeAvailableCapacityForImportantUsageKey,
            NSURLVolumeIsRemovableKey,
            NSURLVolumeIsEjectableKey,
        ]
    };
    NSArray::from_slice(&keys)
}

fn read(url: &NSURL, keys: &NSArray<NSURLResourceKey>) -> Option<Volume> {
    let values = url.resourceValuesForKeys_error(keys).ok()?;
    let number = |key: &NSURLResourceKey| {
        values
            .objectForKey(key)
            .and_then(|v| v.downcast::<NSNumber>().ok())
    };
    let (name, total, free, removable, ejectable) = unsafe {
        (
            NSURLVolumeLocalizedNameKey,
            NSURLVolumeTotalCapacityKey,
            NSURLVolumeAvailableCapacityForImportantUsageKey,
            NSURLVolumeIsRemovableKey,
            NSURLVolumeIsEjectableKey,
        )
    };
    let flag = |key| number(key).is_some_and(|n| n.boolValue());
    Some(Volume {
        name: values
            .objectForKey(name)
            .and_then(|v| v.downcast::<NSString>().ok())?
            .to_string(),
        path: url.to_file_path()?,
        total: number(total)?.unsignedLongLongValue(),
        free: number(free).map_or(0, |n| n.longLongValue().max(0) as u64),
        removable: flag(removable) || flag(ejectable),
    })
}
