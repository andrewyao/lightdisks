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
