mod common;

use common::{Spec, build, id};
use lightdisks::age::{self, Age};
use lightdisks::hidden::Hidden;
use lightdisks::layout::Item;
use lightdisks::tree::Tree;

const DAY: i64 = 86_400;
const NOW: i64 = 10_000 * DAY;

fn sample() -> Tree {
    use Spec::*;
    let mut tree = build(Dir(
        "root",
        vec![
            Dir("old", vec![File("a.txt", 10), File("b.txt", 10)]),
            Dir("hid", vec![File("new.txt", 10)]),
            File("loose.txt", 10),
        ],
    ));
    let mut date = |path: &str, modified: i64, accessed: i64| {
        let i = id(&tree, path).0 as usize;
        tree.nodes[i].modified = modified;
        tree.nodes[i].accessed = accessed;
    };
    date("old", NOW - 4000 * DAY, 0);
    date("old/a.txt", NOW - 3000 * DAY, NOW - 500 * DAY);
    date("old/b.txt", NOW - 2000 * DAY, 0);
    date("hid", NOW - 3000 * DAY, 0);
    date("hid/new.txt", NOW - DAY, NOW - DAY);
    date("loose.txt", NOW - 50 * DAY, NOW - 40 * DAY);
    tree
}

#[test]
fn a_folder_was_last_used_when_anything_inside_was_last_read_or_changed() {
    let tree = sample();
    let used = age::last_used(&tree, &Hidden::default());
    assert_eq!(used[id(&tree, "old").0 as usize], NOW - 500 * DAY);
    assert_eq!(used[id(&tree, "hid").0 as usize], NOW - DAY);
    assert_eq!(used[Tree::ROOT.0 as usize], NOW - DAY);
    assert_eq!(
        Age::of(used[id(&tree, "old").0 as usize], NOW),
        Age::TwoYears
    );
}

#[test]
fn hidden_folders_do_not_freshen_their_parent() {
    let tree = sample();
    let mut hidden = Hidden::default();
    hidden.hide(&tree, id(&tree, "hid"));
    let used = age::last_used(&tree, &hidden);
    assert_eq!(used[Tree::ROOT.0 as usize], NOW - 40 * DAY);
}

#[test]
fn loose_files_take_the_newest_among_them() {
    let tree = sample();
    let used = age::last_used(&tree, &Hidden::default());
    let files = Item::Files {
        dir: Tree::ROOT,
        bytes: 10,
    };
    assert_eq!(age::of_item(&tree, &used, files), NOW - 40 * DAY);
}

#[test]
fn ages_run_from_this_month_to_over_two_years() {
    let ages: Vec<Age> = [0, 30, 31, 182, 183, 364, 365, 729, 730]
        .map(|days| Age::of(NOW - days * DAY, NOW))
        .to_vec();
    use Age::*;
    assert_eq!(
        ages,
        [
            Month, Month, HalfYear, HalfYear, Year, Year, TwoYears, TwoYears, Older
        ]
    );
}
