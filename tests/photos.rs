mod common;

use common::{Spec, build, id};
use lightdisks::photos::mostly_images;

#[test]
fn folders_whose_own_files_are_mostly_images_count() {
    use Spec::*;
    let mut tree = build(Dir(
        "root",
        vec![
            Dir(
                "trip",
                vec![
                    File("IMG_0001.HEIC", 300),
                    File("IMG_0002.jpg", 300),
                    File("notes.txt", 5),
                    Dir("edits", vec![File("a.psd", 10)]),
                ],
            ),
            Dir("half", vec![File("a.png", 10), File("b.txt", 10)]),
            Dir("raws", vec![File("a.cr3", 900)]),
            Dir("album", vec![Dir("inner", vec![File("x.jpg", 10)])]),
            Dir("docs", vec![File("a.pdf", 10)]),
        ],
    ));
    assert!(mostly_images(&tree, id(&tree, "trip")));
    assert!(mostly_images(&tree, id(&tree, "raws")));
    assert!(
        !mostly_images(&tree, id(&tree, "half")),
        "half is not a majority"
    );
    assert!(
        !mostly_images(&tree, id(&tree, "album")),
        "only direct files count"
    );
    assert!(!mostly_images(&tree, id(&tree, "docs")));

    let raw = id(&tree, "raws/a.cr3");
    tree.remove(raw);
    assert!(!mostly_images(&tree, id(&tree, "raws")));
}
