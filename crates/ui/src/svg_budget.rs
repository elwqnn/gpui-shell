//! A limit for the work that an SVG causes.
//!
//! usvg and resvg go through a pattern, mask, clip path, marker or `use` target
//! again at each use, so a few kilobytes can nest into hours of work. The parse
//! is as slow as the render, so the count is taken on the XML before it.

use std::cell::Cell;
use std::collections::HashMap;

use anyhow::{Context as _, ensure};
use simplecss::{AttributeOperator, DeclarationTokenizer, PseudoClass, StyleSheet};
use usvg::roxmltree::{Document, Node, NodeId};

/// Twice the largest of 22,000 installed files.
const MAX_NODES: usize = 20_000;
/// Nested elements and references, which also ends a cycle.
const MAX_DEPTH: usize = 256;

/// Refuses an SVG over the limit. Returns how many images it draws.
pub(crate) fn check(xml: &Document) -> anyhow::Result<u64> {
    let elements = || xml.descendants().filter(Node::is_element);
    let styles: Vec<String> = elements()
        .filter(|node| node.has_tag_name("style"))
        .map(|style| style.children().filter_map(|child| child.text()).collect())
        .collect();
    let mut sheet = StyleSheet::new();
    for style in &styles {
        sheet.parse_more(style);
    }
    // usvg matches each rule with each element.
    let cost = 1 + styles.iter().map(String::len).sum::<usize>() / 4096;
    ensure!(
        elements().count().saturating_mul(cost) <= MAX_NODES,
        "SVG with too many elements"
    );

    let mut ids: HashMap<&str, Vec<Node>> = HashMap::new();
    for node in elements() {
        for id in node.attributes().filter(|a| a.name() == "id") {
            // usvg takes the first or the last of a repeated id.
            let nodes = ids.entry(id.value()).or_default();
            nodes.truncate(1);
            nodes.push(node);
        }
    }
    let targets = |link: &str| ids.get(link).cloned().unwrap_or_default();

    let mut links = HashMap::new();
    for node in elements() {
        let mut found = Links::default();
        for attribute in node.attributes() {
            let value = attribute.value();
            match attribute.name() {
                // It is a link to follow by hand.
                "href" if node.has_tag_name("a") => {}
                "href" => {
                    if let Some(link) = value.trim_start().strip_prefix('#') {
                        let link = link.split(' ').next().unwrap_or_default();
                        found.content.extend(targets(link));
                    }
                }
                "style" => DeclarationTokenizer::from(value)
                    .flat_map(|declaration| url_links(declaration.value))
                    .for_each(|link| found.add(targets(link))),
                _ => url_links(value).for_each(|link| found.add(targets(link))),
            }
        }
        for rule in &sheet.rules {
            let mut urls = rule
                .declarations
                .iter()
                .flat_map(|declaration| url_links(declaration.value))
                .peekable();
            if urls.peek().is_some() && rule.selector.matches(&Element(node)) {
                urls.for_each(|link| found.add(targets(link)));
            }
        }
        links.insert(node.id(), found);
    }

    let budget = Budget {
        links,
        cost,
        left: Cell::new(MAX_NODES),
        images: Cell::new(0),
    };
    budget.visit(xml.root_element(), &mut Vec::new(), 0)?;
    Ok(budget.images.get())
}

/// The ids in the `url(#id)` references of a property.
fn url_links(mut value: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        loop {
            let start = value.find("url(")? + "url(".len();
            value = value[start..].trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'));
            let link = value.trim_start_matches(['\'', '"']).trim_start();
            let Some(link) = link.strip_prefix('#') else {
                continue;
            };
            let end = link.find(|c| quote.map_or(matches!(c, ' ' | ')'), |quote| c == quote))?;
            value = &link[end..];
            return Some(link[..end].trim_end());
        }
    })
}

#[derive(Default)]
struct Links<'a, 'i> {
    /// Drawn in the place of the element: the target of a `use`.
    content: Vec<Node<'a, 'i>>,
    /// Drawn once for the element: a mask, a clip path or a filter.
    once: Vec<Node<'a, 'i>>,
    /// Drawn for each shape in the element: a pattern or a marker.
    paint: Vec<Node<'a, 'i>>,
}

impl<'a, 'i> Links<'a, 'i> {
    fn add(&mut self, targets: Vec<Node<'a, 'i>>) {
        for target in targets {
            match target.tag_name().name() {
                "pattern" | "marker" => self.paint.push(target),
                "mask" | "clipPath" | "filter" => self.once.push(target),
                _ => {}
            }
        }
    }
}

struct Budget<'a, 'i> {
    links: HashMap<NodeId, Links<'a, 'i>>,
    cost: usize,
    left: Cell<usize>,
    images: Cell<u64>,
}

impl<'a, 'i> Budget<'a, 'i> {
    /// `paint` holds the patterns and markers that `node` inherits.
    fn visit(
        &self,
        node: Node<'a, 'i>,
        paint: &mut Vec<Node<'a, 'i>>,
        depth: usize,
    ) -> anyhow::Result<()> {
        let tag = node.tag_name().name();
        let text = match tag {
            "text" | "tspan" | "textPath" | "a" => node
                .children()
                .filter(Node::is_text)
                .filter_map(|text| text.text())
                .map(|text| text.trim().chars().count())
                .sum(),
            _ => 0,
        };
        let points = node.attribute("d").or(node.attribute("points"));
        let points = points.map_or(0, str::len);
        let cost = match tag {
            // Work with no relation to the count, in no installed file.
            "tref" | "feTurbulence" | "feConvolveMatrix" => MAX_NODES,
            // It goes over each pixel of its region.
            _ if tag.starts_with("fe") => 25,
            _ => self.cost + text + points / 1024,
        };
        let left = self.left.get().checked_sub(cost);
        self.left.set(
            left.filter(|left| *left > 0 && depth < MAX_DEPTH)
                .context("SVG with too many nodes")?,
        );

        if matches!(tag, "image" | "feImage") {
            self.images.set(self.images.get() + 1);
        }

        let links = &self.links[&node.id()];
        let inherited = paint.len();
        paint.extend(&links.paint);
        let children = || node.children().filter(Node::is_element);
        for child in children().chain(links.content.iter().copied()) {
            self.visit(child, paint, depth + 1)?;
        }
        for target in &links.once {
            self.visit_target(*target, &[], depth + 1)?;
        }

        // A character can be a shape of its own.
        let shapes = text.max(children().next().is_none().into());
        // The shortest vertex takes two characters.
        let vertices = 12 + points / 2;
        for index in 0..paint.len() {
            let uses = match paint[index].has_tag_name("marker") {
                true => shapes * vertices,
                false => shapes,
            };
            for _ in 0..uses {
                self.visit_target(paint[index], paint, depth + 1)?;
            }
        }
        paint.truncate(inherited);
        Ok(())
    }

    /// The content of a target inherits from the place of the target. A marker
    /// can also take the paint of its user, with `context-fill`.
    fn visit_target(
        &self,
        target: Node<'a, 'i>,
        user: &[Node<'a, 'i>],
        depth: usize,
    ) -> anyhow::Result<()> {
        let outside = target.ancestors().skip(1).filter(Node::is_element);
        let mut paint: Vec<_> = outside
            .flat_map(|node| self.links[&node.id()].paint.iter().copied())
            .collect();
        if target.has_tag_name("marker") {
            paint.extend(user.iter().filter(|node| node.has_tag_name("pattern")));
        }
        self.visit(target, &mut paint, depth)
    }
}

/// Matches a selector in the same way as usvg.
struct Element<'a, 'i>(Node<'a, 'i>);

impl simplecss::Element for Element<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Element)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Element)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, name: &str, operator: AttributeOperator) -> bool {
        self.0
            .attribute(name)
            .is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: PseudoClass) -> bool {
        matches!(class, PseudoClass::FirstChild) && self.prev_sibling_element().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATTERN: &str = r#"width="9" height="9" patternUnits="userSpaceOnUse""#;

    fn is_allowed(content: &str) -> bool {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9">{content}</svg>"#
        );
        check(&Document::parse(&svg).unwrap()).is_ok()
    }

    fn shapes(attributes: &str) -> String {
        format!(r#"<path d="M0 0L9 9H0z" {attributes}/>"#).repeat(10)
    }

    /// `depth` targets of 10 shapes, where each shape uses the target before it.
    fn nested(depth: usize, tag: &str, attributes: &str, link: &str) -> String {
        let shapes = |level: usize| match level {
            0 => shapes(""),
            _ => shapes(&link.replace('*', &format!("d{level}"))),
        };
        let defs = (0..depth).map(|level| {
            let id = level + 1;
            format!(
                r#"<{tag} id="d{id}" {attributes}>{}</{tag}>"#,
                shapes(level)
            )
        });
        defs.collect::<String>() + &shapes(depth)
    }

    #[test]
    fn nested_targets_have_a_budget() {
        for (tag, attributes, link) in [
            ("pattern", PATTERN, r#"fill="url(#*)""#),
            ("pattern", PATTERN, r#"style="stroke:url( '#*' ) red""#),
            ("mask", "", r#"mask="url(#*)""#),
            ("clipPath", "", r#"clip-path="url(#*)""#),
            ("filter", "", r#"filter="blur(1) url(#*)""#),
        ] {
            assert!(is_allowed(&nested(2, tag, attributes, link)), "{link}");
            assert!(!is_allowed(&nested(30, tag, attributes, link)), "{link}");
        }
        let marker = r#"marker-mid="url(#*)""#;
        assert!(is_allowed(&nested(1, "marker", "", marker)));
        assert!(!is_allowed(&nested(30, "marker", "", marker)));

        let uses = |level: usize| format!(r##"<use href="#u{level}"/>"##).repeat(10);
        let group = |level| format!(r#"<g id="u{}">{}</g>"#, level + 1, uses(level));
        assert!(is_allowed(&(0..2).map(group).collect::<String>()));
        assert!(!is_allowed(&(0..9).map(group).collect::<String>()));
    }

    #[test]
    fn a_paint_is_counted_for_each_shape_that_inherits_it() {
        let bomb = nested(3, "pattern", PATTERN, r#"fill="url(#*)""#);
        assert!(is_allowed(&bomb));
        let shapes = shapes("").repeat(10);
        for inherits in [
            format!(r#"<g fill="url(#d3)">{shapes}</g>"#),
            format!(r##"<g id="g">{shapes}</g><use href="#g" fill="url(#d3)"/>"##),
            format!(
                r##"<style>g > .a {{ fill: url("#d3") }}</style><g><g class="a">{shapes}</g></g>"##
            ),
            format!(r#"<text fill="url(#d3)">{}</text>"#, "a".repeat(100)),
            format!(r#"<g fill="url(#d3)"><mask id="m">{shapes}</mask></g><g mask="url(#m)"/>"#),
        ] {
            assert!(!is_allowed(&(bomb.clone() + &inherits)), "{inherits}");
        }
    }

    #[test]
    fn a_cycle_ends() {
        assert!(!is_allowed(r##"<g id="a"><use href="#a"/></g>"##));
        let pattern = r#"<pattern id="a"><path fill="url(#a)"/></pattern><path fill="url(#a)"/>"#;
        assert!(!is_allowed(pattern));
        assert!(is_allowed(r#"<path id="a" fill="url(#a)"/>"#));
    }
}
