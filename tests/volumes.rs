use std::path::Path;

use lightdisks::volumes;

#[test]
fn lists_the_startup_disk_with_its_space() {
    let all = volumes::list();
    println!("{all:#?}");
    let startup = all.iter().find(|v| v.path == Path::new("/")).unwrap();
    assert!(
        startup.total > startup.free && startup.free > 0,
        "{startup:?}"
    );
    assert!(!startup.name.is_empty());
    assert!(!startup.removable);
}

#[test]
fn leaves_out_hidden_system_volumes() {
    for v in volumes::list() {
        assert!(!v.path.starts_with("/System/Volumes"), "{v:?}");
    }
}

#[test]
fn finds_the_disk_holding_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap();
    let v = volumes::containing(&real).unwrap();
    println!("{v:?}");
    assert!(real.starts_with(&v.path), "{v:?}");
    assert!(v.total > 0);
}
