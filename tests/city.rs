mod common;

use common::{Spec, build, id};
use lightdisks::city::{self, Camera, Projection, Shape};
use lightdisks::hidden::Hidden;
use lightdisks::layout::{Item, Rect, folders};
use lightdisks::tree::Tree;

fn sample() -> Tree {
    use Spec::*;
    build(Dir(
        "root",
        vec![
            Dir(
                "big",
                vec![
                    Dir("deep", (0..50).map(|_| File("x.bin", 10)).collect()),
                    File("a.bin", 300),
                    Link("l", 5),
                ],
            ),
            Dir("small", vec![File("s.bin", 200)]),
            File("top.bin", 100),
        ],
    ))
}

const WORLD: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 800.0,
    h: 600.0,
};

fn city_of(tree: &Tree, hidden: &Hidden, depth: u8) -> Vec<city::Block> {
    let tiles = folders(tree, hidden, Tree::ROOT, WORLD, depth, 1.0);
    let fills = vec![[100, 100, 100]; tiles.len()];
    let stats = city::stats(tree, hidden);
    city::build(tree, &stats, &tiles, &fills, 800.0, 0)
}

#[test]
fn file_counts_are_recursive_and_skip_hidden_folders_and_links() {
    let tree = sample();
    let files = |s: &[city::Stat], path: &str| s[id(&tree, path).0 as usize].files();
    let stats = city::stats(&tree, &Hidden::default());
    assert_eq!(stats[Tree::ROOT.0 as usize].files(), 53);
    assert_eq!(files(&stats, "big"), 51);

    let mut hidden = Hidden::default();
    hidden.hide(&tree, id(&tree, "big/deep"));
    let stats = city::stats(&tree, &hidden);
    assert_eq!(stats[Tree::ROOT.0 as usize].files(), 3);
    assert_eq!(files(&stats, "big"), 1);
}

const DAY: i64 = 86_400;

fn dated(tree: &mut Tree, path: &str, modified: i64) {
    let i = id(tree, path).0 as usize;
    tree.nodes[i].modified = modified;
}

#[test]
fn a_folder_is_as_new_as_the_newest_thing_inside_it() {
    let mut tree = sample();
    let now = 10_000 * DAY;
    dated(&mut tree, "big", now - 5000 * DAY);
    dated(&mut tree, "big/a.bin", now - 4000 * DAY);
    let fresh = tree.find_child(id(&tree, "big/deep"), "x.bin").unwrap();
    tree.nodes[fresh.0 as usize].modified = now - 10 * DAY;
    dated(&mut tree, "small", now - 3000 * DAY);
    dated(&mut tree, "small/s.bin", now - 3000 * DAY);

    let stats = city::stats(&tree, &Hidden::default());
    assert_eq!(stats[id(&tree, "big").0 as usize].latest, now - 10 * DAY);

    let tiles = folders(&tree, &Hidden::default(), Tree::ROOT, WORLD, 1, 1.0);
    let fills = vec![[0, 0, 0]; tiles.len()];
    let blocks = city::build(&tree, &stats, &tiles, &fills, 800.0, now);
    let block = |path| {
        blocks
            .iter()
            .find(|b| b.item == Item::Node(id(&tree, path)))
            .unwrap()
    };
    assert!(block("big").age_days < 11.0);
    assert!(block("small").age_days >= 3000.0);

    let mut hidden = Hidden::default();
    hidden.hide(&tree, id(&tree, "big/deep"));
    let stats = city::stats(&tree, &hidden);
    assert_eq!(stats[id(&tree, "big").0 as usize].latest, now - 4000 * DAY);
}

#[test]
fn a_folder_becomes_the_district_most_of_its_files_belong_to() {
    use Spec::*;
    use city::District;
    fn files(names: &[&'static str]) -> Vec<Spec> {
        names.iter().map(|&n| Spec::File(n, 10)).collect()
    }
    let tree = build(Dir(
        "root",
        vec![
            Dir("films", files(&["a.mp4", "b.MOV", "c.mkv", "notes.txt"])),
            Dir("music", files(&["a.mp3", "b.flac", "c.m4a", "cover.jpg"])),
            Dir("photos", files(&["a.jpg", "b.png", "c.heic"])),
            Dir("dumps", files(&["a.csv", "b.parquet", "c.json", "d.zip"])),
            Dir("essays", files(&["a.md", "b.txt", "c.rs"])),
            Dir("bin", files(&["a.dylib", "b.o", "c.exe"])),
            Dir("split", files(&["a.mp4", "b.jpg", "c.txt", "d.o"])),
            Dir("unknown", files(&["a.zzz", "b.qqq"])),
            Dir("empty", vec![]),
        ],
    ));
    let stats = city::stats(&tree, &Hidden::default());
    let district = |path| District::of(&stats[id(&tree, path).0 as usize].mix);
    assert_eq!(district("films"), District::Entertainment);
    assert_eq!(district("music"), District::Entertainment);
    assert_eq!(district("photos"), District::Gallery);
    assert_eq!(district("dumps"), District::Warehouse);
    assert_eq!(district("essays"), District::Residential);
    assert_eq!(district("bin"), District::Office);
    assert_eq!(district("split"), District::Mixed);
    assert_eq!(district("unknown"), District::Mixed);
    assert_eq!(district("empty"), District::Mixed);
}

#[test]
fn a_tower_is_built_in_its_folders_district() {
    use Spec::*;
    let tree = build(Dir(
        "root",
        vec![
            Dir("bin", vec![File("a.dylib", 100), File("b.so", 100)]),
            Dir("photos", vec![File("a.jpg", 100), File("b.jpg", 100)]),
        ],
    ));
    let blocks = city_of(&tree, &Hidden::default(), 1);
    let block = |path| {
        blocks
            .iter()
            .find(|b| b.item == Item::Node(id(&tree, path)))
            .unwrap()
    };
    assert_eq!(block("bin").district, city::District::Office);
    assert_eq!(block("photos").district, city::District::Gallery);
    assert!(block("photos").height < block("bin").height);
}

#[test]
fn streets_separate_neighbouring_blocks() {
    let tree = sample();
    for depth in [1, 2] {
        let blocks = city_of(&tree, &Hidden::default(), depth);
        let tiles = folders(&tree, &Hidden::default(), Tree::ROOT, WORLD, depth, 1.0);
        for (b, t) in blocks.iter().zip(&tiles) {
            assert!(b.rect.x > t.rect.x && b.rect.y > t.rect.y);
            assert!(b.rect.x + b.rect.w < t.rect.x + t.rect.w);
            assert!(b.rect.y + b.rect.h < t.rect.y + t.rect.h);
            assert!(b.rect.w > 0.0 && b.rect.h > 0.0);
        }
        for (i, a) in blocks.iter().enumerate() {
            for b in &blocks[a.end..] {
                if b.z != a.z {
                    continue;
                }
                let apart = a.rect.x + a.rect.w < b.rect.x
                    || b.rect.x + b.rect.w < a.rect.x
                    || a.rect.y + a.rect.h < b.rect.y
                    || b.rect.y + b.rect.h < a.rect.y;
                assert!(apart, "block {i} touches a neighbour");
            }
        }
    }
}

#[test]
fn tower_height_grows_with_the_log_of_file_count() {
    let h = |n| city::tower_height(n, 1000.0);
    assert!(h(10) < h(100) && h(100) < h(1000));
    let step1 = h(1000) - h(100);
    let step2 = h(10_000) - h(1000);
    assert!((step1 - step2).abs() < 0.05 * step1, "{step1} vs {step2}");
    assert!(h(0) > 0.0);
}

#[test]
fn unopened_folders_are_towers_standing_on_the_ground() {
    let tree = sample();
    let blocks = city_of(&tree, &Hidden::default(), 1);
    assert!(blocks.iter().all(|b| b.shape == Shape::Tower && b.z == 0.0));
    let big = blocks
        .iter()
        .find(|b| b.item == Item::Node(id(&tree, "big")))
        .unwrap();
    let small = blocks
        .iter()
        .find(|b| b.item == Item::Node(id(&tree, "small")))
        .unwrap();
    assert_eq!((big.files, small.files), (51, 1));
    assert!(big.height > small.height);
    let files = blocks
        .iter()
        .find(|b| matches!(b.item, Item::Files { .. }))
        .unwrap();
    assert_eq!(files.files, 1);
}

#[test]
fn opened_folders_are_platforms_under_their_children() {
    let tree = sample();
    let blocks = city_of(&tree, &Hidden::default(), 2);
    let (pi, platform) = blocks
        .iter()
        .enumerate()
        .find(|(_, b)| b.item == Item::Node(id(&tree, "big")))
        .unwrap();
    assert_eq!(platform.shape, Shape::Platform);
    let kids: Vec<_> = blocks[pi + 1..platform.end].iter().collect();
    assert!(!kids.is_empty());
    for k in &kids {
        assert_eq!(k.z, platform.top());
        assert!(k.rect.x >= platform.rect.x && k.rect.y >= platform.rect.y);
        assert!(k.rect.x + k.rect.w <= platform.rect.x + platform.rect.w);
        assert!(k.rect.y + k.rect.h <= platform.rect.y + platform.rect.h);
    }
    let deep = kids
        .iter()
        .find(|b| b.item == Item::Node(id(&tree, "big/deep")))
        .unwrap();
    assert_eq!(deep.files, 50);
    for (i, b) in blocks.iter().enumerate() {
        assert!(b.end > i && b.end <= blocks.len());
    }
}

#[test]
fn the_default_camera_keeps_the_flat_views_orientation() {
    let p = Projection::new(&Camera::default(), WORLD, [0.0, 0.0, 1000.0, 800.0]);
    let at = |x, y| p.project([x, y, 0.0]).unwrap();
    // Far (top of the 2D map) is higher on screen; left stays left.
    let near = at(400.0, 600.0);
    let far = at(400.0, 0.0);
    assert!(far[1] < near[1]);
    let mid_y = 300.0;
    let (left, right) = (at(0.0, mid_y), at(800.0, mid_y));
    assert!(left[0] < right[0]);
    // Up is up.
    assert!(p.project([400.0, 300.0, 100.0]).unwrap()[1] < at(400.0, 300.0)[1]);
}

#[test]
fn paint_order_puts_parents_before_children_and_far_before_near() {
    let tree = sample();
    let blocks = city_of(&tree, &Hidden::default(), 2);
    let p = Projection::new(&Camera::default(), WORLD, [0.0, 0.0, 1000.0, 800.0]);
    let order = city::paint_order(&blocks, &p);
    let mut seen = order.clone();
    seen.sort();
    assert_eq!(seen, (0..blocks.len()).collect::<Vec<_>>());
    let pos = |i| order.iter().position(|&o| o == i).unwrap();
    for (i, b) in blocks.iter().enumerate() {
        for c in i + 1..b.end {
            assert!(pos(i) < pos(c));
        }
    }
    let ground: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&i| blocks[i].z == 0.0)
        .collect();
    for w in ground.windows(2) {
        assert!(p.ground_distance(&blocks[w[0]].rect) >= p.ground_distance(&blocks[w[1]].rect));
    }
}
