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

const SCREEN: [f32; 4] = [20.0, 10.0, 1000.0, 800.0];

#[test]
fn the_gpu_matrix_puts_points_where_projection_does() {
    let camera = Camera {
        yaw: 0.7,
        pitch: 0.4,
        zoom: 1.6,
        pan: [30.0, -12.0],
    };
    let p = Projection::new(&camera, WORLD, SCREEN);
    let m = p.view_proj();
    for point in [[0.0, 0.0, 0.0], [400.0, 300.0, 120.0], [800.0, 600.0, 5.0]] {
        let clip: [f32; 4] = std::array::from_fn(|r| {
            (0..4)
                .map(|c| m[c][r] * [point[0], point[1], point[2], 1.0][c])
                .sum()
        });
        let ndc = [clip[0] / clip[3], clip[1] / clip[3], clip[2] / clip[3]];
        let screen = [
            SCREEN[0] + SCREEN[2] / 2.0 * (1.0 + ndc[0]),
            SCREEN[1] + SCREEN[3] / 2.0 * (1.0 - ndc[1]),
        ];
        let want = p.project(point).unwrap();
        assert!((screen[0] - want[0]).abs() < 0.01 && (screen[1] - want[1]).abs() < 0.01);
        // Reversed depth: in range, nearer points greater.
        assert!(ndc[2] > 0.0 && ndc[2] <= 1.0);
    }
}

#[test]
fn a_ray_through_a_points_projection_passes_through_the_point() {
    let p = Projection::new(&Camera::default(), WORLD, SCREEN);
    let point = [250.0, 410.0, 33.0];
    let (origin, dir) = p.ray(p.project(point).unwrap());
    let to = city::normalize(city::sub(point, origin));
    assert!(city::dot(to, dir) > 0.99999);
}

fn part(block: usize, min: [f32; 3], size: [f32; 3]) -> city::Part {
    city::Part {
        min,
        size,
        material: city::Material::Plaza,
        block,
    }
}

#[test]
fn picking_finds_the_nearest_box_along_the_ray() {
    let parts = [
        part(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
        part(1, [20.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
    ];
    let along_x = city::pick(&parts, [-5.0, 5.0, 5.0], [1.0, 0.0, 0.0]);
    assert_eq!(along_x, Some((0, 5.0)));
    let back = city::pick(&parts, [40.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    assert_eq!(back, Some((1, 10.0)));
    assert_eq!(city::pick(&parts, [5.0, 5.0, 20.0], [0.0, 0.0, 1.0]), None);
    assert_eq!(
        city::pick(&parts, [15.0, 5.0, 20.0], [0.0, 0.0, -1.0]),
        None
    );
}

fn tower(rect: Rect, height: f32, district: city::District) -> city::Block {
    city::Block {
        item: Item::Node(Tree::ROOT),
        rect,
        z: 0.0,
        height,
        shape: Shape::Tower,
        files: 1,
        district,
        age_days: 0.0,
        fill: [0, 0, 0],
        end: 1,
    }
}

#[test]
fn every_part_stands_over_its_block_and_the_city_repeats() {
    let tree = sample();
    let blocks = city_of(&tree, &Hidden::default(), 2);
    let parts = city::massing(&blocks, 800.0);
    assert_eq!(parts, city::massing(&blocks, 800.0));
    for p in &parts {
        let r = blocks[p.block].rect;
        assert!(p.min[0] >= r.x - 1e-3 && p.min[0] + p.size[0] <= r.x + r.w + 1e-3);
        assert!(p.min[1] >= r.y - 1e-3 && p.min[1] + p.size[1] <= r.y + r.h + 1e-3);
        assert!(p.min[2] >= blocks[p.block].z);
    }
    for (i, b) in blocks.iter().enumerate() {
        let own: Vec<_> = parts.iter().filter(|p| p.block == i).collect();
        if b.shape == Shape::Platform {
            assert_eq!(own.len(), 1);
            assert_eq!(own[0].top(), b.top());
        }
    }
}

#[test]
fn slender_towers_step_back_and_squat_ones_do_not() {
    let scale = 1000.0;
    let floor = scale * city::FLOOR;
    let body = |b: &city::Block, i| -> Vec<city::Part> {
        city::massing(std::slice::from_ref(b), scale)
            .into_iter()
            .filter(|p| p.material == city::Material::Facade(b.district))
            .map(|p| city::Part { block: i, ..p })
            .collect()
    };
    let narrow = Rect {
        x: 0.0,
        y: 0.0,
        w: 20.0,
        h: 20.0,
    };
    let wide = Rect {
        x: 0.0,
        y: 0.0,
        w: 300.0,
        h: 300.0,
    };
    let mut stepped = 0;
    for seed in 0..8 {
        let slim = tower(
            Rect {
                x: seed as f32,
                ..narrow
            },
            40.0 * floor,
            city::District::Office,
        );
        let tiers = body(&slim, seed);
        // The body keeps the block's full height, tier on tier.
        let top = tiers.iter().map(|p| p.top()).fold(0.0, f32::max);
        assert!((top - slim.height).abs() < 1e-3);
        if tiers.len() > 1 {
            stepped += 1;
            for w in tiers.windows(2) {
                assert!(w[1].size[0] * w[1].size[1] < w[0].size[0] * w[0].size[1]);
                assert_eq!(w[1].min[2], w[0].top());
            }
        }
    }
    assert!(stepped >= 4, "most slender towers step back");
    let squat = tower(wide, 8.0 * floor, city::District::Office);
    assert_eq!(body(&squat, 0).len(), 1);
    let shed = tower(narrow, 40.0 * floor, city::District::Warehouse);
    assert_eq!(body(&shed, 0).len(), 1);
}

#[test]
fn towers_of_every_height_build_without_gaps() {
    let scale = 1000.0;
    let floor = scale * city::FLOOR;
    for tenth in 0..400 {
        let height = floor * (1.0 + tenth as f32 / 10.0);
        for (seed, side) in [(0, 2.0), (1, 5.0), (2, 9.0), (3, 30.0)] {
            let mut b = tower(
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: side,
                    h: side,
                },
                height,
                city::District::Residential,
            );
            b.end = seed;
            let blocks: Vec<_> = (0..=seed).map(|_| b.clone()).collect();
            let parts = city::massing(&blocks, scale);
            let body: Vec<_> = parts
                .iter()
                .filter(|p| p.block == seed && p.material == city::Material::Facade(b.district))
                .collect();
            let top = body.iter().map(|p| p.top()).fold(0.0, f32::max);
            assert!((top - height).abs() < 1e-3, "height {height}, side {side}");
            assert!(
                body.iter().all(|p| p.size[2] > 0.0),
                "height {height}, side {side}"
            );
        }
    }
}

fn city_at(tree: &Tree, root: lightdisks::tree::NodeId) -> (Vec<city::Block>, Vec<city::Part>) {
    let hidden = Hidden::default();
    let tiles = folders(tree, &hidden, root, WORLD, 2, 1.0);
    let fills = vec![[100, 100, 100]; tiles.len()];
    let stats = city::stats(tree, &hidden);
    let blocks = city::build(tree, &stats, &tiles, &fills, 800.0, 0);
    let parts = city::massing(&blocks, 800.0);
    (blocks, parts)
}

fn aspect(r: Rect) -> f32 {
    r.w / r.h
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn same_volume(a: &city::Block, b: &city::Block) -> bool {
    close(a.rect.x, b.rect.x)
        && close(a.rect.y, b.rect.y)
        && close(a.rect.w, b.rect.w)
        && close(a.rect.h, b.rect.h)
        && close(a.z, b.z)
        && close(a.height, b.height)
}

#[test]
fn zooming_in_ends_on_the_new_city_with_the_rest_flat() {
    let tree = sample();
    let big = id(&tree, "big");
    let (old, old_parts) = city_at(&tree, Tree::ROOT);
    let (new, new_parts) = city_at(&tree, big);
    let morph = city::Morph::new(
        &tree,
        WORLD,
        (Tree::ROOT, &old, &old_parts),
        (big, &new, &new_parts),
    );

    let (blocks, parts) = morph.at(1.0);
    for (b, n) in blocks.iter().zip(&new) {
        assert!(
            same_volume(b, n),
            "{:?} ends where the new city has it",
            b.item
        );
    }
    for b in &blocks[new.len()..] {
        assert_eq!(b.height, 0.0, "{:?} left the view, so it is flat", b.item);
    }
    assert!(
        blocks[new.len()..]
            .iter()
            .any(|b| b.item == Item::Node(big)),
        "the zoomed folder's own slab sinks"
    );
    for (p, n) in parts.iter().zip(&new_parts) {
        for a in 0..3 {
            assert!(close(p.min[a], n.min[a]) && close(p.size[a], n.size[a]));
        }
    }
    assert!(parts[new_parts.len()..].iter().all(|p| p.size[2] == 0.0));
}

#[test]
fn zooming_in_starts_from_the_old_city_and_grows_new_detail() {
    let tree = sample();
    let big = id(&tree, "big");
    let (old, old_parts) = city_at(&tree, Tree::ROOT);
    let (new, new_parts) = city_at(&tree, big);
    let morph = city::Morph::new(
        &tree,
        WORLD,
        (Tree::ROOT, &old, &old_parts),
        (big, &new, &new_parts),
    );
    let (blocks, _) = morph.at(0.0);
    for b in &blocks {
        match old.iter().find(|o| o.item == b.item) {
            Some(o) => assert!(same_volume(b, o), "{:?} starts where it was", b.item),
            None => assert_eq!(b.height, 0.0, "{:?} is new, so it starts flat", b.item),
        }
    }
    assert!(
        blocks.iter().any(|b| !old.iter().any(|o| o.item == b.item)),
        "zooming in reveals a level the old view did not show"
    );
}

#[test]
fn the_focused_folder_stretches_to_the_view_as_it_moves() {
    let tree = sample();
    let big = id(&tree, "big");
    let (old, old_parts) = city_at(&tree, Tree::ROOT);
    let (new, new_parts) = city_at(&tree, big);
    let morph = city::Morph::new(
        &tree,
        WORLD,
        (Tree::ROOT, &old, &old_parts),
        (big, &new, &new_parts),
    );
    let deep = Item::Node(id(&tree, "big/deep"));
    let footprint = |t: f32| {
        let (blocks, _) = morph.at(t);
        blocks.iter().find(|b| b.item == deep).unwrap().rect
    };
    let (start, mid, end) = (
        aspect(footprint(0.0)),
        aspect(footprint(0.5)),
        aspect(footprint(1.0)),
    );
    assert!(
        !close(start, end),
        "the layout changes shape: {start} vs {end}"
    );
    assert!(
        mid > start.min(end) && mid < start.max(end),
        "halfway its aspect {mid} lies between {start} and {end}"
    );

    let big_rect = old.iter().find(|b| b.item == Item::Node(big)).unwrap().rect;
    let (blocks, _) = morph.at(1.0);
    let sunk = blocks[new.len()..]
        .iter()
        .find(|b| b.item == Item::Node(big))
        .unwrap()
        .rect;
    assert!(
        close(aspect(sunk), aspect(WORLD)) && !close(aspect(big_rect), aspect(WORLD)),
        "the folder's footprint grew from {} to the view's {}",
        aspect(big_rect),
        aspect(WORLD)
    );
}

#[test]
fn zooming_out_raises_the_parent_around_the_old_view() {
    let tree = sample();
    let big = id(&tree, "big");
    let (old, old_parts) = city_at(&tree, big);
    let (new, new_parts) = city_at(&tree, Tree::ROOT);
    let morph = city::Morph::new(
        &tree,
        WORLD,
        (big, &old, &old_parts),
        (Tree::ROOT, &new, &new_parts),
    );
    let (start, _) = morph.at(0.0);
    let (end, _) = morph.at(1.0);
    let at = |blocks: &[city::Block], item: Item| {
        blocks.iter().find(|b| b.item == item).unwrap().clone()
    };
    let slab = Item::Node(big);
    assert_eq!(
        at(&start, slab).height,
        0.0,
        "the old root rises from the ground"
    );
    assert!(
        close(aspect(at(&start, slab).rect), aspect(WORLD)),
        "and starts filling the view"
    );
    assert!(same_volume(&at(&end, slab), &at(&new, slab)));
    let small = Item::Node(id(&tree, "small"));
    assert_eq!(
        at(&start, small).height,
        0.0,
        "a sibling grows in from outside the view"
    );
    let r = at(&start, small).rect;
    assert!(
        r.x >= WORLD.w - 1e-2 || r.y >= WORLD.h - 1e-2 || r.x + r.w <= 1e-2 || r.y + r.h <= 1e-2,
        "it starts outside the old view: {r:?}"
    );
}

#[test]
fn a_folder_keeps_its_setbacks_under_any_view_root() {
    let tree = sample();
    let (blocks, _) = city_at(&tree, Tree::ROOT);
    let mut b = blocks
        .iter()
        .find(|b| b.shape == Shape::Tower && matches!(b.item, Item::Node(_)))
        .unwrap()
        .clone();
    b.height = 800.0 * 0.2;
    b.rect.w = 40.0;
    b.rect.h = 40.0;
    let filler = city::Block {
        item: Item::Node(Tree::ROOT),
        ..b.clone()
    };
    let alone = city::massing(std::slice::from_ref(&b), 800.0);
    let second: Vec<_> = city::massing(&[filler, b.clone()], 800.0)
        .into_iter()
        .filter(|p| p.block == 1)
        .map(|p| city::Part { block: 0, ..p })
        .collect();
    assert!(alone.len() > 1, "a slender tower steps back");
    assert_eq!(alone, second);
}

#[test]
fn roof_machinery_stands_apart_on_the_top_tier() {
    let scale = 1000.0;
    let floor = scale * city::FLOOR;
    let mut with_equipment = 0;
    for seed in 0..40u32 {
        for district in [
            city::District::Office,
            city::District::Residential,
            city::District::Mixed,
        ] {
            let mut b = tower(
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 120.0,
                    h: 90.0,
                },
                (8 + seed) as f32 * floor,
                district,
            );
            b.item = Item::Node(lightdisks::tree::NodeId(seed));
            let parts = city::massing(std::slice::from_ref(&b), scale);
            let body: Vec<_> = parts
                .iter()
                .filter(|p| p.material == city::Material::Facade(district))
                .collect();
            let roof = body
                .iter()
                .max_by(|a, b| a.top().total_cmp(&b.top()))
                .unwrap();
            let extras: Vec<_> = parts
                .iter()
                .filter(|p| matches!(p.material, city::Material::Equipment | city::Material::Mast))
                .collect();
            with_equipment += usize::from(
                extras
                    .iter()
                    .any(|p| p.material == city::Material::Equipment),
            );
            for p in &extras {
                assert!((p.min[2] - roof.top()).abs() < 1e-3, "sits on the roof");
                assert!(
                    p.min[0] >= roof.min[0]
                        && p.min[0] + p.size[0] <= roof.min[0] + roof.size[0] + 1e-3
                );
                assert!(
                    p.min[1] >= roof.min[1]
                        && p.min[1] + p.size[1] <= roof.min[1] + roof.size[1] + 1e-3
                );
            }
            for (k, a) in extras.iter().enumerate() {
                for c in &extras[k + 1..] {
                    let apart = a.min[0] + a.size[0] <= c.min[0]
                        || c.min[0] + c.size[0] <= a.min[0]
                        || a.min[1] + a.size[1] <= c.min[1]
                        || c.min[1] + c.size[1] <= a.min[1];
                    assert!(apart, "roof pieces overlap");
                }
            }
        }
    }
    assert!(with_equipment > 60, "most roofs carry machinery");
}

#[test]
fn tall_offices_carry_a_mast_and_low_districts_bare_roofs() {
    let scale = 1000.0;
    let floor = scale * city::FLOOR;
    let footprint = Rect {
        x: 0.0,
        y: 0.0,
        w: 80.0,
        h: 80.0,
    };
    let has = |b: &city::Block, m: city::Material| {
        city::massing(std::slice::from_ref(b), scale)
            .iter()
            .any(|p| p.material == m)
    };
    assert!(has(
        &tower(footprint, 40.0 * floor, city::District::Office),
        city::Material::Mast
    ));
    assert!(!has(
        &tower(footprint, 12.0 * floor, city::District::Office),
        city::Material::Mast
    ));
    for district in [city::District::Warehouse, city::District::Gallery] {
        let b = tower(footprint, 40.0 * floor, district);
        assert!(!has(&b, city::Material::Mast));
        assert!(!has(&b, city::Material::Equipment));
    }
}

#[test]
fn the_street_map_finds_kerbs_lane_middles_and_crossings() {
    let world = Rect {
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 100.0,
    };
    let street = city::street_width(1, 100.0);
    let side = 50.0 - street / 2.0;
    let blocks: Vec<_> = [
        (0.0, 0.0),
        (50.0 + street / 2.0, 0.0),
        (0.0, 50.0 + street / 2.0),
        (50.0 + street / 2.0, 50.0 + street / 2.0),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(x, y))| city::Block {
        end: i + 1,
        ..tower(
            Rect {
                x,
                y,
                w: side,
                h: side,
            },
            10.0,
            city::District::Office,
        )
    })
    .collect();
    let map = city::StreetMap::new(&blocks, world, city::STREET_TEXELS);
    let at = |x: f32, y: f32| {
        let t = 100.0 / map.size[0] as f32;
        map.texels[(y / t) as usize * map.size[0] as usize + (x / t) as usize]
    };
    let [kerb, width, junction, zebra] = at(20.0, 25.0);
    assert_eq!(
        (kerb, width, junction, zebra),
        (0, 0, 0, 0),
        "under a tower"
    );

    let road = |x| at(x, 50.0);
    assert_eq!(road(20.0)[1], 255, "the widest street");
    assert!(
        road(20.0)[0] > 110,
        "the middle of the road is half a width from either kerb"
    );
    let edge = at(20.0, 50.0 - street / 2.0 + 0.1);
    assert!(edge[0] < 40, "beside a tower is near the kerb");
    assert_eq!(road(20.0)[2], 0, "a straight road is no junction");
    assert_eq!(road(20.0)[3], 0);

    assert_eq!(at(50.0, 50.0)[2], 255, "the crossroads is a junction");
    assert_eq!(
        road(side - 0.3)[3],
        128,
        "a crossing across the road along x"
    );
    assert_eq!(
        at(50.0, side - 0.3)[3],
        255,
        "a crossing across the road along y"
    );
}
