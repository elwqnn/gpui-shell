//! Bar widget content from plain data, shared by the shell and the stories.

use std::rc::Rc;

use gpui::{
    AnimationExt as _, AnyElement, App, ClickEvent, Div, ElementId, FontStyle, Hsla, IntoElement,
    Pixels, RenderOnce, SharedString, StyledText, TextRun, Window, div, font, prelude::*, px,
};

use super::{BarChip, BarCtx, BarSegment, IslandEnds};
use crate::patterns::surface::artwork;
use crate::{
    ActiveTheme, ClickHandler, Color, FontFamily, Icon, IconName, IconSize, IconSource, Label,
    LabelCommon, Level, StyledExt, TextRole, border_width, h_flex, motion, v_flex,
};
use motion::mix;

pub const WORKSPACE_GLYPHS: [IconName; 10] = [
    IconName::GlyphCircle,
    IconName::GlyphSquircle,
    IconName::GlyphPie,
    IconName::GlyphSoftCross,
    IconName::GlyphRing,
    IconName::GlyphEye,
    IconName::GlyphArch,
    IconName::GlyphTarget,
    IconName::GlyphEllipse,
    IconName::GlyphRings,
];

pub fn workspace_glyph(n: i32) -> IconName {
    WORKSPACE_GLYPHS[(n - 1).rem_euclid(WORKSPACE_GLYPHS.len() as i32) as usize]
}

pub fn stack(ctx: &BarCtx) -> Div {
    if ctx.vertical {
        v_flex().items_center().justify_center()
    } else {
        h_flex().justify_center()
    }
}

pub fn icon(ctx: &BarCtx, icon: impl Into<IconSource>, color: Hsla) -> Icon {
    Icon::new(icon)
        .size(ctx.metrics.icon)
        .color(Color::Custom(color))
}

/// Never wider than a chip, which a thin island shrinks below the glyph.
fn small_icon(ctx: &BarCtx, icon: impl Into<IconSource>, color: Hsla) -> Div {
    div()
        .flex_none()
        .size(ctx.metrics.small_icon.pixels().min(ctx.metrics.chip))
        .child(
            Icon::new(icon)
                .size(IconSize::Fill)
                .color(Color::Custom(color)),
        )
}

pub fn value(ctx: &BarCtx, text: impl Into<SharedString>, color: Hsla) -> Label {
    Label::new(text)
        .size(ctx.metrics.value)
        .color(Color::Custom(color))
        .single_line()
}

pub fn launcher_button(ctx: &BarCtx, logo: impl Into<IconSource>) -> Div {
    let logo = Icon::new(logo)
        .size(ctx.metrics.logo)
        .color(Color::Custom(ctx.ink.text));
    if !ctx.islands {
        return div().flex().child(logo);
    }
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(ctx.metrics.launcher)
        .rounded(ctx.inner_radius(ctx.metrics.launcher))
        .bg(ctx.ink.launcher)
        .child(logo)
}

pub fn workspace_strip(ctx: &BarCtx) -> Div {
    stack(ctx).gap(ctx.metrics.cell_gap)
}

pub fn workspace_cell(
    ctx: &BarCtx,
    id: impl Into<ElementId>,
    n: i32,
    active: bool,
    urgent: bool,
) -> WorkspaceCell {
    let cell = ctx.metrics.cell;
    let ink = ctx.ink;
    WorkspaceCell {
        id: id.into(),
        n,
        active,
        idle: (cell.width, cell.height),
        lit: if ctx.vertical {
            (cell.height, cell.width_active)
        } else {
            (cell.width_active, cell.height)
        },
        radius: cell.radius,
        glyph_size: ctx.metrics.glyph,
        fill: ink.workspace(n),
        hover: ink.hover,
        glyph: if urgent {
            ink.level(Level::Error)
        } else {
            ink.muted
        },
        glyph_active: ink.on_accent,
        on_click: None,
    }
}

/// One workspace; it grows and fills as it turns active.
#[derive(IntoElement)]
#[must_use = "WorkspaceCell does nothing unless rendered"]
pub struct WorkspaceCell {
    id: ElementId,
    n: i32,
    active: bool,
    idle: (Pixels, Pixels),
    lit: (Pixels, Pixels),
    radius: Pixels,
    glyph_size: IconSize,
    fill: Hsla,
    hover: Hsla,
    glyph: Hsla,
    glyph_active: Hsla,
    on_click: Option<ClickHandler>,
}

impl WorkspaceCell {
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for WorkspaceCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let pressable = self.on_click.is_some();
        let cell = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(self.radius)
            .when_some(self.on_click, |el, handler| {
                el.cursor_pointer()
                    .on_click(move |event, window, cx| handler(event, window, cx))
            });
        let lerp = |a: Pixels, b: Pixels, t: f32| a + (b - a) * t;
        motion::hover_toggle(cell, self.active, window, cx, move |el, hovered, on| {
            let hover = mix(gpui::transparent_black(), self.hover, hovered);
            let fill = mix(hover, self.fill, on);
            el.w(lerp(self.idle.0, self.lit.0, on))
                .h(lerp(self.idle.1, self.lit.1, on))
                .bg(fill)
                .when(pressable, |el| {
                    el.active(move |s| s.bg(motion::pressed(fill, &colors)))
                })
                .child(
                    Icon::new(workspace_glyph(self.n))
                        .size(self.glyph_size)
                        .color(Color::Custom(mix(self.glyph, self.glyph_active, on))),
                )
        })
    }
}

pub fn stats(ctx: &BarCtx) -> Div {
    stack(ctx).gap(ctx.metrics.stats_gap)
}

pub fn stat(
    ctx: &BarCtx,
    name: impl Into<IconSource>,
    text: impl Into<SharedString>,
    level: Level,
) -> Div {
    let (icon_ink, value_ink) = match level {
        Level::Neutral => (ctx.ink.muted, ctx.ink.text),
        level => (ctx.ink.level(level), ctx.ink.level(level)),
    };
    stack(ctx)
        .gap(ctx.metrics.stat_gap)
        .child(icon(ctx, name, icon_ink))
        .child(value(ctx, text, value_ink))
}

pub fn window_title(
    ctx: &BarCtx,
    name: Option<IconName>,
    app: Option<SharedString>,
    title: SharedString,
) -> Div {
    let el = stack(ctx)
        .gap(ctx.metrics.title_gap)
        .children(name.map(|name| icon(ctx, name, ctx.ink.accent)));
    if ctx.vertical {
        return el;
    }
    let title = (!same_name(app.as_deref(), &title)).then_some(title);
    el.min_w_0()
        .children(app.map(|app| {
            Label::new(app)
                .size(TextRole::ModuleStrong)
                .color(Color::Custom(ctx.ink.text))
                .single_line()
        }))
        .children(title.map(|title| {
            div().min_w_0().max_w(ctx.metrics.title_width).child(
                Label::new(title)
                    .size(TextRole::Module)
                    .color(Color::Custom(ctx.ink.muted))
                    .truncate(),
            )
        }))
}

/// A window titled after its app ("Claude" in Claude) shows the name once.
fn same_name(app: Option<&str>, title: &str) -> bool {
    app.is_some_and(|app| app.trim().to_lowercase() == title.trim().to_lowercase())
}

pub fn media_cover(ctx: &BarCtx) -> Div {
    let side = ctx.metrics.cover;
    // Nested in a bar chip, so it takes the chip's inner corner.
    artwork(side)
        .flex()
        .rounded(ctx.inner_radius(side))
        .bg(ctx.ink.cover)
        .child(
            Icon::new(IconName::GlyphRings)
                .size(IconSize::Fill)
                .color(Color::Custom(ctx.ink.cover_glyph)),
        )
}

/// How wide [`media`]'s text runs by default.
pub const MEDIA_MAX_WIDTH: f32 = 220.;

pub fn media(
    ctx: &BarCtx,
    cover: bool,
    title: Option<SharedString>,
    artist: Option<SharedString>,
    state: IconName,
    max_width: Pixels,
) -> Div {
    let text = (!ctx.vertical).then(|| {
        h_flex()
            .min_w_0()
            .max_w(max_width)
            .gap(ctx.metrics.media_gap)
            .children(title.map(|title| {
                Label::new(title)
                    .size(TextRole::ModuleStrong)
                    .color(Color::Custom(ctx.ink.text))
                    .truncate()
            }))
            .children(artist.map(|artist| {
                Label::new(artist)
                    .size(TextRole::Module)
                    .color(Color::Custom(ctx.ink.muted))
                    .truncate()
            }))
    });
    stack(ctx)
        .gap(ctx.metrics.media_gap)
        .when(cover, |el| el.child(media_cover(ctx)))
        .children(text)
        .child(small_icon(ctx, state, ctx.ink.text))
}

pub fn icon_row(ctx: &BarCtx) -> Div {
    stack(ctx).gap(ctx.metrics.item_gap)
}

pub fn layout_code(ctx: &BarCtx, code: impl Into<SharedString>) -> Label {
    Label::new(code)
        .size(ctx.metrics.small_value)
        .color(Color::Custom(ctx.ink.text))
        .single_line()
}

pub fn divider(ctx: &BarCtx) -> Div {
    let line = div().flex_none().bg(ctx.divider_color());
    if ctx.vertical {
        line.w(ctx.metrics.divider).h(border_width())
    } else {
        line.w(border_width()).h(ctx.metrics.divider)
    }
}

pub fn chip(ctx: &BarCtx, fill: Hsla, round: bool) -> Div {
    let side = ctx.metrics.chip;
    let (start, end) = ctx.metrics.chip_ends;
    let el = stack(ctx)
        .flex_none()
        .rounded(ctx.inner_radius(side))
        .bg(fill);
    match (round, ctx.vertical) {
        (true, _) => el.size(side),
        (false, false) => el.h(side).pl(start).pr(end),
        (false, true) => el.w(side).pt(start).pb(end),
    }
}

pub fn privacy_chip(ctx: &BarCtx, name: impl Into<IconSource>) -> Div {
    chip(ctx, ctx.ink.accent, true).child(small_icon(ctx, name, ctx.ink.on_chip))
}

/// Only the icon fits a vertical bar.
pub fn recording(ctx: &BarCtx, time: impl Into<SharedString>) -> Div {
    chip(ctx, ctx.ink.level(Level::Error), ctx.vertical)
        .gap(ctx.metrics.bell_gap)
        .child(small_icon(ctx, IconName::Stop, ctx.ink.text))
        .when(!ctx.vertical, |el| el.child(layout_code(ctx, time)))
}

pub fn status(ctx: &BarCtx, privacy: &[IconName], icons: &[IconName], battery: Option<Div>) -> Div {
    icon_row(ctx)
        .children(privacy.iter().map(|name| privacy_chip(ctx, *name)))
        .children(icons.iter().map(|name| icon(ctx, *name, ctx.ink.text)))
        .children(battery)
}

pub fn battery(
    ctx: &BarCtx,
    profile: Option<IconName>,
    name: Option<IconName>,
    charge: Option<SharedString>,
    level: Level,
) -> Div {
    // A low battery fills a chip in its level; anything calmer stays plain text.
    let fill = matches!(level, Level::Warning | Level::Error).then(|| ctx.ink.level(level));
    let (icons, text) = match fill {
        Some(_) => (ctx.ink.on_chip, ctx.ink.on_accent),
        None => (ctx.ink.text, ctx.ink.text),
    };
    let role = match fill {
        Some(_) => ctx.metrics.small_value,
        None => ctx.metrics.value,
    };
    let base = match fill {
        Some(fill) => chip(ctx, fill, false),
        None => stack(ctx),
    };
    base.gap(ctx.metrics.battery_gap)
        .children(profile.map(|profile| icon(ctx, profile, icons)))
        .children(name.map(|name| icon(ctx, name, icons)))
        .children(charge.map(|charge| {
            Label::new(charge)
                .size(role)
                .color(Color::Custom(text))
                .single_line()
        }))
}

/// Each rise of `pops` hops the count once.
pub fn bell(ctx: &BarCtx, name: impl Into<IconSource>, unread: usize, pops: usize) -> Div {
    if unread == 0 {
        return chip(ctx, ctx.ink.chip, true).child(small_icon(ctx, name, ctx.ink.muted));
    }
    chip(ctx, ctx.ink.level(Level::Error), false)
        .gap(ctx.metrics.bell_gap)
        .child(small_icon(ctx, name, ctx.ink.text))
        .child(
            div()
                .relative()
                .child(
                    Label::new(unread_count(unread))
                        .size(ctx.metrics.small_value)
                        .color(Color::Custom(ctx.ink.text))
                        .single_line(),
                )
                // A spring, not an enter: the pop overshoots on purpose to call attention.
                .with_spring(
                    ("notification-bell-pop", pops),
                    motion::spring_to(motion::Transition::Bounce, motion::bouncy(), 0.)
                        .from(motion::Metered(if pops > 0 {
                            -motion::lift().as_f32()
                        } else {
                            0.
                        }))
                        .with_epsilon(0.05),
                    |count, y| count.top(px(y)),
                ),
        )
}

fn unread_count(unread: usize) -> String {
    if unread > 99 {
        "99+".into()
    } else {
        unread.to_string()
    }
}

/// A double space splits the date from the time.
pub fn clock(ctx: &BarCtx, lines: &[String]) -> Div {
    if ctx.vertical {
        return v_flex()
            .items_center()
            .text_role(TextRole::ClockStacked)
            .whitespace_nowrap()
            .children(lines.iter().enumerate().map(|(ix, line)| {
                let color = if ix < 2 { ctx.ink.text } else { ctx.ink.muted };
                div().text_color(color).child(line.clone())
            }));
    }
    let text = lines.first().map(String::as_str).unwrap_or_default();
    let (date, time) = match text.rsplit_once("  ") {
        Some((date, time)) => (Some(date.trim()), time.trim()),
        None => (None, text.trim()),
    };
    h_flex()
        .gap(ctx.metrics.clock_gap)
        .whitespace_nowrap()
        .children(date.filter(|date| !date.is_empty()).map(|date| {
            div()
                .text_role(TextRole::Module)
                .text_color(ctx.ink.muted)
                .child(mono_digits(date, ctx.ink.muted))
        }))
        .child(
            div()
                .text_role(TextRole::Clock)
                .text_color(ctx.ink.text)
                .child(time.to_string()),
        )
}

/// Digits in DM Mono so a date keeps its width.
fn mono_digits(text: &str, color: Hsla) -> StyledText {
    let font = |digit: bool| {
        let family = if digit {
            FontFamily::Mono
        } else {
            FontFamily::Sans
        };
        gpui::Font {
            features: family.features(),
            weight: TextRole::Module.weight(),
            style: FontStyle::Normal,
            ..font(family.name())
        }
    };
    let mut runs: Vec<TextRun> = Vec::new();
    for ch in text.chars() {
        let font = font(ch.is_ascii_digit());
        match runs.last_mut() {
            Some(run) if run.font == font => run.len += ch.len_utf8(),
            _ => runs.push(TextRun {
                len: ch.len_utf8(),
                font,
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }),
        }
    }
    StyledText::new(text.to_string()).with_runs(runs)
}

/// The box a widget kind asks the bar for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// Nothing to show: no chip and no island.
    Hidden,
    /// Draws its own shape, so alone it gets no island; a chip bar still
    /// gives it a chip.
    Bare,
    /// One icon and a value.
    Standard,
    /// Several items side by side (workspaces, tray).
    Group,
}

/// How the bar places one widget kind: its box, its island ends and
/// whether it takes clicks. The shell and the stories read the same one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chrome {
    pub shell: Shell,
    /// Clickable: the chip paints a hover and a pointer cursor.
    interactive: bool,
    ends: IslandEnds,
    /// Drawn as a chip, so it needs no divider beside it.
    chip: bool,
}

impl Chrome {
    pub const LAUNCHER: Self = Self::new(Shell::Bare, IslandEnds::STATUS).interactive();
    pub const WORKSPACES: Self = Self::new(Shell::Group, IslandEnds::WORKSPACES);
    pub const STATS: Self = Self::new(Shell::Standard, IslandEnds::STATS).interactive();
    pub const TITLE: Self = Self::new(Shell::Standard, IslandEnds::TITLE);
    pub const MEDIA: Self = Self::new(Shell::Standard, IslandEnds::MEDIA).interactive();
    pub const TRAY: Self = Self::new(Shell::Group, IslandEnds::ICONS);
    pub const LAYOUT: Self = Self::new(Shell::Standard, IslandEnds::ICONS).interactive();
    /// The quick-settings status icons; [`with_chips`](Self::with_chips)
    /// for a recording, privacy or battery chip at an end.
    pub const STATUS: Self = Self::new(Shell::Standard, IslandEnds::STATUS).interactive();
    pub const BATTERY: Self = Self::new(Shell::Standard, IslandEnds::STATUS);
    pub const CLOCK: Self = Self::new(Shell::Standard, IslandEnds::CLOCK).interactive();
    pub const BELL: Self = Self {
        chip: true,
        ..Self::new(Shell::Standard, IslandEnds::CHIP).interactive()
    };

    const fn new(shell: Shell, ends: IslandEnds) -> Self {
        Self {
            shell,
            interactive: false,
            ends,
            chip: false,
        }
    }

    const fn interactive(mut self) -> Self {
        self.interactive = true;
        self
    }

    /// No box at all while `hidden`, e.g. a media widget with no player.
    pub fn hidden(mut self, hidden: bool) -> Self {
        if hidden {
            self.shell = Shell::Hidden;
        }
        self
    }

    /// A chip at the start or end of the content sits concentric with the island.
    pub fn with_chips(mut self, start: bool, end: bool) -> Self {
        self.ends = self.ends.with_chips(start, end);
        self
    }
}

/// One widget of a section entry, as the bar sees it.
pub struct IslandMember {
    element: AnyElement,
    chrome: Chrome,
}

impl IslandMember {
    pub fn new(element: impl IntoElement, chrome: Chrome) -> Self {
        Self {
            element: element.into_any_element(),
            chrome,
        }
    }
}

/// One element per entry with something to show; `shrink` for the centre.
pub fn section(ctx: &BarCtx, entries: Vec<Vec<IslandMember>>, shrink: bool) -> Vec<AnyElement> {
    entries
        .into_iter()
        .enumerate()
        .filter_map(|(ix, members)| entry(ctx, ix, members, shrink))
        .collect()
}

fn entry(ctx: &BarCtx, ix: usize, members: Vec<IslandMember>, shrink: bool) -> Option<AnyElement> {
    let mut members: Vec<_> = members
        .into_iter()
        .filter(|m| m.chrome.shell != Shell::Hidden)
        .collect();
    if let [member] = members.as_slice()
        && ctx.islands
        && member.chrome.shell == Shell::Bare
    {
        return members.pop().map(|member| member.element);
    }
    let hover = match members.as_slice() {
        [member] if ctx.islands && member.chrome.interactive => Some(ctx.ink.chip),
        _ => None,
    };
    (!members.is_empty()).then(|| {
        island(ctx, members, hover, shrink)
            .id(("island", ix))
            .into_any_element()
    })
}

/// A widget in its chip, as a chip bar draws every one; islands draw none.
fn wrap(ctx: &BarCtx, ix: usize, member: IslandMember) -> AnyElement {
    BarChip::new(ctx, member.element)
        .id(("bar-chip", ix))
        .grouped(member.chrome.shell == Shell::Group)
        .interactive(member.chrome.interactive)
        .into_any_element()
}

fn island(
    ctx: &BarCtx,
    members: Vec<IslandMember>,
    hover: Option<Hsla>,
    shrink: bool,
) -> BarSegment {
    let segment = &ctx.segment;
    let base = BarSegment::new(ctx.vertical)
        .fill(segment.fill)
        .border(segment.border)
        .radius(segment.radius)
        .thickness(Some(segment.thickness))
        .hover(hover)
        .shrink(shrink);
    if !ctx.islands {
        let padding = segment.padding.unwrap_or_default();
        return base.ends(padding, padding).children(
            members
                .into_iter()
                .enumerate()
                .map(|(ix, member)| wrap(ctx, ix, member)),
        );
    }
    let ends = |member: Option<&IslandMember>, start: bool| {
        let (first, last) = member.map_or((px(0.), px(0.)), |m| m.chrome.ends.get(ctx.vertical));
        segment
            .padding
            .unwrap_or((if start { first } else { last }) * ctx.scale)
    };
    let start = ends(members.first(), true);
    let end = ends(members.last(), false);
    let spacer = |length: Pixels| {
        let el = div().flex_none();
        if ctx.vertical {
            el.h(length)
        } else {
            el.w(length)
        }
        .into_any_element()
    };
    let mut children = Vec::new();
    let mut previous_chip: Option<bool> = None;
    for member in members {
        if let Some(previous_chip) = previous_chip {
            if previous_chip || member.chrome.chip {
                children.push(spacer(ctx.metrics.chip_gap));
            } else {
                children.push(spacer(ctx.metrics.item_gap));
                children.push(divider(ctx).into_any_element());
                children.push(spacer(ctx.metrics.item_gap));
            }
        }
        previous_chip = Some(member.chrome.chip);
        children.push(member.element);
    }
    base.ends(start, end).children(children)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unread_count_stops_at_99() {
        assert_eq!(unread_count(3), "3");
        assert_eq!(unread_count(99), "99");
        assert_eq!(unread_count(100), "99+");
    }

    #[test]
    fn a_title_equal_to_its_app_is_dropped() {
        assert!(same_name(Some("Claude"), " claude "));
        assert!(same_name(Some("Ärger"), "ärger"));
        assert!(!same_name(Some("Firefox"), "GitHub - Firefox"));
        assert!(!same_name(None, "Claude"));
    }
}
