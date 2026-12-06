mod common;

use std::path::Path;

use common::{Spec, build, id};
use lightdisks::tree::Tree;

/// root/{a/{b/{x.bin, y.txt}, c.bin}, d.txt}
fn tree() -> Tree {
    use Spec::*;
    build(Dir(
        "root",
        vec![
            Dir(
                "a",
                vec![
                    Dir("b", vec![File("x.bin", 300), File("y.txt", 100)]),
                    File("c.bin", 50),
                ],
            ),
            File("d.txt", 7),
        ],
    ))
}

fn ext_bytes(tree: &Tree, ext: &str) -> u64 {
    tree.exts.bytes[tree.exts.index[ext].0 as usize]
}

#[test]
fn removing_nested_subtrees_in_any_order_counts_each_byte_once() {
    let mut tree = tree();
    let (a, b, x) = (id(&tree, "a"), id(&tree, "a/b"), id(&tree, "a/b/x.bin"));

    tree.remove(b);
    tree.remove(a);
    tree.remove(x);
    tree.remove(b);

    assert_eq!(tree.node(Tree::ROOT).size, 7);
    assert_eq!(tree.node(a).size, 0);
    assert_eq!(ext_bytes(&tree, "bin"), 0);
    assert_eq!(ext_bytes(&tree, "txt"), 7);
}

#[test]
fn removing_a_file_inside_a_removed_folder_changes_nothing() {
    let mut tree = tree();
    let (b, y) = (id(&tree, "a/b"), id(&tree, "a/b/y.txt"));

    tree.remove(b);
    tree.remove(y);

    assert_eq!(tree.node(Tree::ROOT).size, 57);
    assert_eq!(tree.node(id(&tree, "a")).size, 50);
    assert_eq!(ext_bytes(&tree, "txt"), 7);
}

#[test]
fn lookup_follows_paths_under_the_root() {
    let tree = tree();
    assert_eq!(
        tree.lookup(Path::new("/root/a/b/x.bin")),
        Some(id(&tree, "a/b/x.bin"))
    );
    assert_eq!(tree.lookup(Path::new("/root")), Some(Tree::ROOT));
    assert_eq!(tree.lookup(Path::new("/root/a/nope")), None);
    assert_eq!(tree.lookup(Path::new("/elsewhere/a")), None);
}

#[test]
fn grafting_a_rescan_replaces_the_folder_and_moves_every_total() {
    use Spec::*;
    let mut tree = tree();
    let a = id(&tree, "a");
    // a/b is gone; a/new.png and a/c.bin (grown) are what a holds now.
    let rescan = build(Dir("a", vec![File("new.png", 40), File("c.bin", 70)]));

    tree.graft(a, rescan);

    assert_eq!(tree.node(Tree::ROOT).size, 117);
    assert_eq!(tree.node(a).size, 110);
    assert_eq!(tree.find_child(a, "b"), None);
    assert_eq!(tree.node(id(&tree, "a/c.bin")).size, 70);
    assert_eq!(tree.node(id(&tree, "a/new.png")).parent, Some(a));
    assert_eq!(ext_bytes(&tree, "bin"), 70);
    assert_eq!(ext_bytes(&tree, "txt"), 7);
    assert_eq!(ext_bytes(&tree, "png"), 40);
    assert_eq!(
        tree.lookup(Path::new("/root/a/new.png")),
        Some(id(&tree, "a/new.png"))
    );
    let reachable: u64 = tree.children(Tree::ROOT).map(|c| tree.node(c).size).sum();
    assert_eq!(reachable, 117);
}

#[test]
fn grafting_keeps_parents_before_children_and_cuts_off_the_old_subtree() {
    use Spec::*;
    let mut tree = tree();
    let a = id(&tree, "a");
    let old_b = id(&tree, "a/b");

    tree.graft(a, build(Dir("a", vec![Dir("b", vec![File("z.bin", 5)])])));

    for (i, n) in tree.nodes.iter().enumerate() {
        assert!(
            n.parent.is_none_or(|p| (p.0 as usize) < i),
            "node {i} precedes its parent"
        );
    }
    assert_eq!(tree.node(old_b).parent, None);
    assert_eq!(tree.node(id(&tree, "a/b/z.bin")).size, 5);
    assert_eq!(tree.node(Tree::ROOT).size, 12);
}

#[test]
fn grafting_the_root_replaces_the_whole_tree() {
    use Spec::*;
    let mut tree = tree();

    tree.graft(Tree::ROOT, build(Dir("root", vec![File("only.txt", 3)])));

    assert_eq!(tree.node(Tree::ROOT).size, 3);
    assert_eq!(tree.nodes.len(), 2);
    assert_eq!(ext_bytes(&tree, "txt"), 3);
    assert_eq!(tree.root_path, Path::new("/root"));
}
