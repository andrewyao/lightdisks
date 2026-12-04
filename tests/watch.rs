use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lightdisks::watch::{self, WatchMsg};

#[test]
fn reports_deleted_files_and_folders_under_the_root_as_given() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("sub/nested")).unwrap();
    fs::write(root.join("keep.txt"), "k").unwrap();
    fs::write(root.join("gone.txt"), "g").unwrap();
    fs::write(root.join("sub/nested/a.bin"), "a").unwrap();

    let w = watch::spawn(root, || {}).unwrap();
    // FSEvents can report events from just before the stream started.
    std::thread::sleep(Duration::from_millis(500));
    fs::remove_file(root.join("gone.txt")).unwrap();
    fs::remove_dir_all(root.join("sub")).unwrap();

    let want: BTreeSet<PathBuf> = [root.join("gone.txt"), root.join("sub")].into();
    let mut seen = BTreeSet::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !want.is_subset(&seen) && Instant::now() < deadline {
        if let Ok(WatchMsg::Gone(paths)) = w.rx.recv_timeout(Duration::from_millis(100)) {
            seen.extend(paths);
        }
    }
    assert!(want.is_subset(&seen), "saw {seen:?}");
    assert!(!seen.contains(&root.join("keep.txt")));
}
