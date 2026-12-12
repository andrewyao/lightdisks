use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NodeId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ExtId(pub u32);

#[derive(Debug)]
pub enum Kind {
    Dir { children: Range<u32> },
    File { ext: ExtId },
    Other,
}

#[derive(Debug)]
pub struct Node {
    pub name: Box<str>,
    pub parent: Option<NodeId>,
    pub size: u64,
    /// Last modification time of the entry itself, in Unix seconds.
    pub modified: i64,
    /// Last read of the entry itself, in Unix seconds. APFS updates it only
    /// on the first read after each modification, so later reads go unseen.
    pub accessed: i64,
    pub kind: Kind,
}

/// Arena of scanned entries. Node 0 is the root. A directory's children occupy
/// one contiguous id range, sorted by size descending as of the scan.
#[derive(Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub exts: ExtTable,
    pub root_path: PathBuf,
    pub errors: u64,
}

/// Interned lowercase file extensions with their total bytes. The empty name
/// stands for "no extension".
#[derive(Debug, Default)]
pub struct ExtTable {
    pub names: Vec<Box<str>>,
    pub index: HashMap<Box<str>, ExtId>,
    pub bytes: Vec<u64>,
}

impl ExtTable {
    pub fn intern(&mut self, name: &str) -> ExtId {
        if let Some(&id) = self.index.get(name) {
            return id;
        }
        let id = ExtId(self.names.len() as u32);
        self.names.push(name.into());
        self.index.insert(name.into(), id);
        self.bytes.push(0);
        id
    }

    pub fn name(&self, id: ExtId) -> &str {
        &self.names[id.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Lowercased extension of a file name; dotfiles like `.zshrc` have none.
pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

impl Tree {
    pub const ROOT: NodeId = NodeId(0);

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub fn children(&self, id: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        let range = match &self.node(id).kind {
            Kind::Dir { children } => children.clone(),
            _ => 0..0,
        };
        range.map(NodeId)
    }

    pub fn is_dir(&self, id: NodeId) -> bool {
        matches!(self.node(id).kind, Kind::Dir { .. })
    }

    /// `id` followed by its parent, grandparent, and so on up to the root.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(id), |&n| self.node(n).parent)
    }

    pub fn is_within(&self, id: NodeId, ancestor: NodeId) -> bool {
        self.ancestors(id).any(|a| a == ancestor)
    }

    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut names: Vec<&str> = self
            .ancestors(id)
            .take_while(|&n| n != Self::ROOT)
            .map(|n| &*self.node(n).name)
            .collect();
        names.reverse();
        let mut path = self.root_path.clone();
        path.extend(names.iter().map(Path::new));
        path
    }

    /// The child of `ancestor` on the path down to `id`, if `id` is below it.
    pub fn child_toward(&self, ancestor: NodeId, id: NodeId) -> Option<NodeId> {
        self.ancestors(id)
            .find(|&a| self.node(a).parent == Some(ancestor))
    }

    pub fn find_child(&self, id: NodeId, name: &str) -> Option<NodeId> {
        self.children(id).find(|&c| &*self.node(c).name == name)
    }

    /// The node at `path`, if it lies under `root_path` and was scanned.
    pub fn lookup(&self, path: &Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.root_path).ok()?;
        rel.iter()
            .try_fold(Self::ROOT, |dir, name| self.find_child(dir, name.to_str()?))
    }

    /// Forget a subtree that no longer exists on disk: its bytes leave every
    /// ancestor and the extension totals, and a zero size keeps it out of layout.
    /// Removed subtrees are zero at their top, so removing anything inside one
    /// again, or an ancestor of one, counts each byte once.
    pub fn remove(&mut self, id: NodeId) {
        let size = self.node(id).size;
        if size == 0 || self.ancestors(id).any(|a| self.node(a).size == 0) {
            return;
        }
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n.0 as usize];
            if node.size == 0 {
                continue;
            }
            match &node.kind {
                Kind::File { ext } => self.exts.bytes[ext.0 as usize] -= node.size,
                Kind::Dir { children } => stack.extend(children.clone().map(NodeId)),
                Kind::Other => {}
            }
        }
        let ancestors: Vec<NodeId> = self.ancestors(id).collect();
        for a in ancestors {
            self.nodes[a.0 as usize].size -= size;
        }
    }

    /// Puts `sub`, a fresh scan of the folder `dir`, in place of what `dir`
    /// held. The new entries go after every existing one, so parents still
    /// precede children; the old ones stay in the arena, cut off from the root.
    pub fn graft(&mut self, dir: NodeId, sub: Tree) {
        if dir == Self::ROOT {
            let root_path = std::mem::take(&mut self.root_path);
            *self = Tree { root_path, ..sub };
            return;
        }
        self.remove(dir);
        if let Kind::Dir { children } = &self.node(dir).kind {
            for c in children.clone() {
                self.nodes[c as usize].parent = None;
            }
        }
        let exts: Vec<ExtId> = sub.exts.names.iter().map(|n| self.exts.intern(n)).collect();
        for (ext, bytes) in exts.iter().zip(&sub.exts.bytes) {
            self.exts.bytes[ext.0 as usize] += bytes;
        }
        // Sub-tree id k > 0 becomes k + offset; its root becomes `dir`.
        let offset = self.nodes.len() as u32 - 1;
        let kind = |kind: Kind| match kind {
            Kind::Dir { children } => Kind::Dir {
                children: children.start + offset..children.end + offset,
            },
            Kind::File { ext } => Kind::File {
                ext: exts[ext.0 as usize],
            },
            Kind::Other => Kind::Other,
        };
        let mut nodes = sub.nodes.into_iter();
        let root = nodes.next().expect("a scan has a root");
        for node in nodes {
            let parent = node.parent.map(|p| match p {
                Self::ROOT => dir,
                p => NodeId(p.0 + offset),
            });
            self.nodes.push(Node {
                parent,
                kind: kind(node.kind),
                ..node
            });
        }
        let d = &mut self.nodes[dir.0 as usize];
        d.modified = root.modified;
        d.accessed = root.accessed;
        d.kind = kind(root.kind);
        let ancestors: Vec<NodeId> = self.ancestors(dir).collect();
        for a in ancestors {
            self.nodes[a.0 as usize].size += root.size;
        }
    }
}
