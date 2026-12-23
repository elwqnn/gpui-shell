//! The elements of a host, from its batches. The host is untrusted: an
//! operation that does not fit is skipped.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use super::Style;
use crate::extensions::shown;
use crate::memory::HeapSize;

const MAX_NODES: usize = 2000;
const MAX_DEPTH: usize = 32;
const MAX_TEXT: usize = 500;
const MAX_SRC: usize = 4096;
/// Bounds the work of one operation. A view shows less.
const MAX_PARENTS: usize = 2 * MAX_DEPTH;

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// The host and the node in it, so a click never reaches another host.
    pub id: u64,
    pub kind: Kind,
    pub style: Style,
    pub click: bool,
    pub label: Option<String>,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Group,
    Text(String),
    /// The `src` as the widget gives it: not checked.
    Image(String),
    /// The name of an icon: not checked.
    Icon(String),
}

crate::memory::heap_size!(Element {
    kind,
    style,
    label,
    children
});

impl HeapSize for Kind {
    fn heap_size(&self) -> usize {
        match self {
            Self::Group => 0,
            Self::Text(text) | Self::Image(text) | Self::Icon(text) => text.heap_size(),
        }
    }
}

#[derive(Default)]
struct Node {
    tag: String,
    text: String,
    src: String,
    label: Option<String>,
    style: Style,
    click: bool,
    parent: Option<u32>,
    children: Vec<u32>,
}

pub struct Tree {
    host: u32,
    nodes: HashMap<u32, Node>,
}

impl Tree {
    pub fn new(host: u32) -> Self {
        Self {
            host,
            nodes: HashMap::new(),
        }
    }

    /// Run the operations. False past the node limit.
    pub fn apply(&mut self, batch: &[Value]) -> bool {
        for operation in batch {
            self.operation(operation);
            if self.nodes.len() > MAX_NODES {
                return false;
            }
        }
        true
    }

    /// `None` for an operation that does not fit.
    fn operation(&mut self, operation: &Value) -> Option<()> {
        let [name, id, args @ ..] = operation.as_array()?.as_slice() else {
            return None;
        };
        let id = node_id(id)?;
        match (name.as_str()?, args) {
            ("createElement", [tag, ..]) => {
                let tag = tag.as_str()?;
                self.nodes.entry(id).or_insert_with(|| Node {
                    tag: shown(tag, 16),
                    ..Node::default()
                });
            }
            ("destroyElement", _) => self.destroy(id),
            ("appendChild", [child, ..]) => self.attach(id, node_id(child)?, None)?,
            ("insertBefore", [child, before, ..]) => {
                self.attach(id, node_id(child)?, node_id(before))?
            }
            ("setStyle", [style, ..]) => {
                self.nodes.get_mut(&id)?.style = Style::deserialize(style).ok()?;
            }
            ("setText", [text, ..]) => {
                self.nodes.get_mut(&id)?.text = shown(text.as_str()?, MAX_TEXT);
            }
            ("setEventListener", [event, on, ..]) if event == "click" => {
                self.nodes.get_mut(&id)?.click = on.as_bool()?;
            }
            ("setCustomProp", [name, value, ..]) => {
                let node = self.nodes.get_mut(&id)?;
                let value = value.as_str();
                match name.as_str()? {
                    "src" => {
                        let src = value.filter(|src| src.len() <= MAX_SRC);
                        node.src = src.unwrap_or_default().into();
                    }
                    "aria-label" => node.label = value.map(|label| shown(label, MAX_TEXT)),
                    _ => {}
                }
            }
            _ => {}
        }
        Some(())
    }

    fn attach(&mut self, parent: u32, child: u32, before: Option<u32>) -> Option<()> {
        if !self.nodes.contains_key(&child) || before == Some(child) {
            return None;
        }
        let mut above = Some(parent);
        for _ in 0..MAX_PARENTS {
            let Some(id) = above else { break };
            if id == child {
                return None;
            }
            above = self.nodes.get(&id)?.parent;
        }
        if above.is_some() {
            return None;
        }
        self.detach(child);
        self.nodes.get_mut(&child)?.parent = Some(parent);
        let children = &mut self.nodes.get_mut(&parent)?.children;
        let at = children.iter().position(|id| Some(*id) == before);
        children.insert(at.unwrap_or(children.len()), child);
        Some(())
    }

    fn detach(&mut self, id: u32) {
        let parent = self.nodes.get_mut(&id).and_then(|node| node.parent.take());
        if let Some(parent) = parent.and_then(|parent| self.nodes.get_mut(&parent)) {
            parent.children.retain(|child| *child != id);
        }
    }

    fn destroy(&mut self, id: u32) {
        self.detach(id);
        let mut gone = vec![id];
        while let Some(id) = gone.pop() {
            if let Some(node) = self.nodes.remove(&id) {
                gone.extend(node.children);
            }
        }
    }

    /// The node of an element of this host that takes a click.
    pub fn clicked(&self, element: u64) -> Option<u32> {
        let node = element as u32;
        let ours = element == self.element_id(node) && self.nodes.get(&node)?.click;
        ours.then_some(node)
    }

    fn element_id(&self, node: u32) -> u64 {
        u64::from(self.host) << 32 | u64::from(node)
    }

    pub fn view(&self, node: u32) -> Option<Element> {
        self.element(node, MAX_DEPTH)
    }

    fn element(&self, id: u32, depth: usize) -> Option<Element> {
        let depth = depth.checked_sub(1)?;
        let node = self.nodes.get(&id)?;
        let kind = match node.tag.as_str() {
            "text" if !node.text.is_empty() => Kind::Text(node.text.clone()),
            "img" if !node.src.is_empty() => Kind::Image(node.src.clone()),
            "svg" => match node.src.strip_prefix("icon:") {
                Some(name) => Kind::Icon(name.into()),
                None => Kind::Group,
            },
            _ => Kind::Group,
        };
        let children = node.children.iter();
        Some(Element {
            id: self.element_id(id),
            kind,
            style: node.style.clone(),
            click: node.click,
            label: node.label.clone(),
            children: children.filter_map(|id| self.element(*id, depth)).collect(),
        })
    }
}

fn node_id(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const HOST: u32 = 7;

    /// A tree with the nodes 1 to `count`, each a `div`.
    fn tree(count: u32) -> Tree {
        let mut tree = Tree::new(HOST);
        for id in 1..=count {
            run(&mut tree, json!([["createElement", id, "div"]]));
        }
        tree
    }

    fn run(tree: &mut Tree, batch: Value) {
        assert!(tree.apply(batch.as_array().unwrap()));
    }

    /// `1(2 3(4))`
    fn text(tree: &Tree, node: u32) -> String {
        fn write(element: &Element) -> String {
            let children: Vec<_> = element.children.iter().map(write).collect();
            match children[..] {
                [] => format!("{}", element.id as u32),
                _ => format!("{}({})", element.id as u32, children.join(" ")),
            }
        }
        tree.view(node).as_ref().map(write).unwrap_or_default()
    }

    #[test]
    fn a_child_moves_and_a_subtree_goes() {
        let mut tree = tree(6);
        run(
            &mut tree,
            json!([
                ["appendChild", 1, 2],
                ["appendChild", 1, 3],
                ["insertBefore", 1, 4, 3],
                ["appendChild", 4, 5],
                ["insertBefore", 1, 6, 99]
            ]),
        );
        assert_eq!(text(&tree, 1), "1(2 4(5) 3 6)");
        run(&mut tree, json!([["appendChild", 1, 2]]));
        assert_eq!(text(&tree, 1), "1(4(5) 3 6 2)");
        run(&mut tree, json!([["insertBefore", 3, 5, null]]));
        assert_eq!(text(&tree, 1), "1(4 3(5) 6 2)");
        run(&mut tree, json!([["destroyElement", 3]]));
        assert_eq!(text(&tree, 1), "1(4 6 2)");
        assert_eq!(tree.nodes.len(), 4, "5 went with 3");
    }

    #[test]
    fn a_bad_operation_changes_nothing() {
        let mut tree = tree(3);
        run(
            &mut tree,
            json!([
                ["appendChild", 1, 2],
                ["appendChild", 2, 3],
                ["appendChild", 3, 1],
                ["appendChild", 1, 1],
                ["insertBefore", 1, 2, 2],
                ["appendChild", 1, 99],
                ["appendChild", 99, 2],
                ["appendChild", 1],
                ["createElement", 2, "img"],
                ["createElement", -1, "div"],
                ["createElement", 4294967296u64, "div"],
                ["destroyElement", 99],
                ["setStyle", 99, {}],
                ["setStyle", 1, 5],
                ["setText", 1, 5],
                ["setEventListener", 1, "click", "yes"],
                ["unknown", 1, 2],
                [], [1], 5, null, {"a": 1}
            ]),
        );
        assert_eq!(text(&tree, 1), "1(2(3))");
        assert_eq!(tree.nodes.len(), 3);
        assert_eq!(tree.view(99), None);
    }

    #[test]
    fn a_deep_tree_is_cut() {
        let count = 200;
        let mut tree = tree(count);
        for id in 1..count {
            run(&mut tree, json!([["appendChild", id, id + 1]]));
        }
        // From the bottom also, where each subtree is deep already.
        let mut other = self::tree(count);
        for id in (1..count).rev() {
            run(&mut other, json!([["appendChild", id, id + 1]]));
        }
        for tree in [&tree, &other] {
            let mut depth = 0;
            let mut element = tree.view(1);
            while let Some(mut this) = element {
                depth += 1;
                element = this.children.pop();
            }
            assert_eq!(depth, MAX_DEPTH);
        }
        run(&mut other, json!([["appendChild", count, 1]]));
        assert_eq!(other.nodes[&1].parent, None, "a cycle");
        run(&mut other, json!([["destroyElement", 1]]));
        assert!(other.nodes.is_empty());
    }

    #[test]
    fn the_nodes_have_a_limit() {
        let mut tree = tree(MAX_NODES as u32);
        let one_more = json!([["createElement", 9999, "div"]]);
        assert!(!tree.apply(one_more.as_array().unwrap()));
    }

    #[test]
    fn an_element_has_its_kind_style_and_clean_text() {
        let mut tree = Tree::new(HOST);
        run(
            &mut tree,
            json!([
                ["createElement", 1, "button"],
                ["setStyle", 1, {"gap": 8, "color": 5}],
                ["setEventListener", 1, "click", true],
                ["setEventListener", 1, "keydown", true],
                ["setCustomProp", 1, "aria-label", "Go\n\u{202e}on"],
                ["createElement", 2, "text"],
                ["createElement", 3, "text"],
                ["setText", 3, format!("a\u{7}b\u{200b}{}", "é".repeat(600))],
                ["createElement", 4, "img"],
                ["setCustomProp", 4, "src", "/a.png"],
                ["createElement", 5, "svg"],
                ["setCustomProp", 5, "src", "icon:play"],
                ["createElement", 6, "svg"],
                ["setCustomProp", 6, "src", "/a.svg"],
                ["createElement", 7, "img"],
                ["setCustomProp", 7, "src", "/a.png"],
                ["setCustomProp", 7, "src", null],
                ["appendChild", 1, 2],
                ["appendChild", 2, 3],
                ["appendChild", 1, 4],
                ["appendChild", 1, 5],
                ["appendChild", 1, 6],
                ["appendChild", 1, 7]
            ]),
        );
        let view = tree.view(1).unwrap();
        assert_eq!((view.kind, view.click), (Kind::Group, true));
        assert_eq!(view.style.gap, Some(8.0));
        assert_eq!(view.label.as_deref(), Some("Go  on"));
        let [text, image, icon, no_icon, no_image] = &view.children[..] else {
            panic!("{:?}", view.children);
        };
        assert_eq!(text.kind, Kind::Group);
        let clean = format!("a b{}", "é".repeat(MAX_TEXT - 4));
        assert_eq!(text.children[0].kind, Kind::Text(clean));
        assert_eq!(image.kind, Kind::Image("/a.png".into()));
        assert_eq!(icon.kind, Kind::Icon("play".into()));
        assert_eq!(
            (&no_icon.kind, &no_image.kind),
            (&Kind::Group, &Kind::Group)
        );

        assert_eq!(tree.clicked(view.id), Some(1));
        assert_eq!(tree.clicked(image.id), None, "no listener");
        assert_eq!(tree.clicked(1), None, "another host");
    }
}
