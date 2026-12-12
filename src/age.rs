//! The Last used coloring: how long since anything in a folder was read or
//! written.

use crate::color::Rgb;
use crate::hidden::Hidden;
use crate::layout::Item;
use crate::tree::{Kind, NodeId, Tree};

const DAY: i64 = 86_400;

/// How long ago something was last used, from fresh to stale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Age {
    Month,
    HalfYear,
    Year,
    TwoYears,
    Older,
}

impl Age {
    pub const ALL: [Age; 5] = [
        Age::Month,
        Age::HalfYear,
        Age::Year,
        Age::TwoYears,
        Age::Older,
    ];

    /// The age of something last used at `when`, both in Unix seconds.
    pub fn of(when: i64, now: i64) -> Age {
        match (now - when) / DAY {
            ..31 => Age::Month,
            31..183 => Age::HalfYear,
            183..365 => Age::Year,
            365..730 => Age::TwoYears,
            _ => Age::Older,
        }
    }

    /// Cool for fresh, hot for stale, so what has gone untouched stands out.
    pub fn color(self) -> Rgb {
        match self {
            Age::Month => [74, 144, 226],
            Age::HalfYear => [62, 168, 140],
            Age::Year => [222, 186, 52],
            Age::TwoYears => [236, 128, 44],
            Age::Older => [214, 58, 48],
        }
    }
}

/// When each node was last read or written: a file's later of the two, and a
/// folder's latest of its own modification and everything shown inside it.
/// Relies on the scanner's breadth-first ids, where every child id is greater
/// than its parent's.
pub fn last_used(tree: &Tree, hidden: &Hidden) -> Vec<i64> {
    let mut used: Vec<i64> = tree
        .nodes
        .iter()
        .map(|n| match n.kind {
            Kind::Dir { .. } => n.modified,
            _ => n.modified.max(n.accessed),
        })
        .collect();
    for i in (1..tree.nodes.len()).rev() {
        let id = NodeId(i as u32);
        if hidden.contains(id) {
            continue;
        }
        if let Some(parent) = tree.node(id).parent {
            used[parent.0 as usize] = used[parent.0 as usize].max(used[i]);
        }
    }
    used
}

/// When `item` was last used: a folder's own time, or for a folder's loose
/// files the latest among them.
pub fn of_item(tree: &Tree, used: &[i64], item: Item) -> i64 {
    match item {
        Item::Node(id) => used[id.0 as usize],
        Item::Files { dir, .. } => tree
            .children(dir)
            .filter(|&c| !tree.is_dir(c))
            .map(|c| used[c.0 as usize])
            .max()
            .unwrap_or(0),
    }
}
