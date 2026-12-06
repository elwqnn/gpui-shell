//! Motion tokens and the few transitions built on them. `animations = false`
//! in `theme.toml` sets gpui's reduce-motion, which snaps every one of them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationElement, AnimationExt, App, Div, Element, ElementId, Hsla, Interpolate,
    IntoElement, Pixels, Point, Rgba, SpringAnimation, SpringAnimationElement, SpringConfig,
    Stateful, StatefulInteractiveElement, Styled, Window, ease_out_quint, px,
};

use crate::traits::HoverHandler;

/// Hover in.
pub const FAST: Duration = Duration::from_millis(120);
/// Hover out and state changes.
pub const NORMAL: Duration = Duration::from_millis(180);
/// Enters.
pub const SLOW: Duration = Duration::from_millis(260);
/// Between two parts of a cascade.
pub const STAGGER: Duration = Duration::from_millis(15);
/// Later parts land with the last of these, so a cascade ends within 210 ms.
const STAGGER_STEPS: u32 = 6;

/// The enter easing.
pub fn ease_out() -> impl Fn(f32) -> f32 {
    ease_out_quint()
}

/// A critically damped spring that covers 95% of its travel in `duration`.
pub const fn settle_in(duration: Duration) -> SpringConfig {
    // (1 + x)e^-x = 0.05 at x = 4.74.
    let omega = 4.74 / duration.as_secs_f32();
    SpringConfig::new(omega * omega, 2. * omega, 1.)
}

/// Colors and positions, no overshoot.
pub const SNAPPY: SpringConfig = settle_in(FAST);
/// Hover out and state changes, no overshoot.
pub const SMOOTH: SpringConfig = settle_in(NORMAL);
/// Lifts: overshoots about 15% and settles back.
pub const BOUNCY: SpringConfig = SpringConfig::new(500., 22., 1.);

/// Whether transitions run.
pub fn enabled(cx: &App) -> bool {
    !cx.reduce_motion()
}

/// `from` to `to` at `t`, through RGB. A transparent end takes the other
/// end's color, so a fade never passes through black.
pub fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let clear = |color: Hsla, other: Hsla| {
        if color.a == 0. {
            Hsla { a: 0., ..other }
        } else {
            color
        }
    };
    Rgba::interpolate(clear(from, to).into(), clear(to, from).into(), t).into()
}

/// Use in place of `.hover(..)`: `animate` gets 0 at rest to 1 hovered, in
/// over [`FAST`] and out over [`NORMAL`]. An `.active(..)` style still applies
/// at once.
pub fn hover(
    el: Stateful<Div>,
    window: &mut Window,
    cx: &mut App,
    animate: impl FnOnce(Stateful<Div>, f32) -> Stateful<Div> + 'static,
) -> SpringAnimationElement<Stateful<Div>> {
    hover_with(el, None, window, cx, animate)
}

/// [`hover`], for an element that has its own hover listener too.
pub(crate) fn hover_with(
    el: Stateful<Div>,
    listener: Option<HoverHandler>,
    window: &mut Window,
    cx: &mut App,
    animate: impl FnOnce(Stateful<Div>, f32) -> Stateful<Div> + 'static,
) -> SpringAnimationElement<Stateful<Div>> {
    let id = Element::id(&el).expect("a stateful element has an id");
    let state = window.use_keyed_state((id.clone(), "hovered"), cx, |_, _| false);
    let hovered = *state.read(cx);
    el.on_hover(move |hovered, window, cx| {
        state.update(cx, |state, cx| {
            if *state != *hovered {
                *state = *hovered;
                cx.notify();
            }
        });
        if let Some(listener) = &listener {
            listener(hovered, window, cx);
        }
    })
    .with_spring(
        (id, "hover"),
        SpringAnimation::new(if hovered { SNAPPY } else { SMOOTH })
            .to(hovered)
            .with_epsilon(0.005),
        move |el, phase| animate(el, phase.0.clamp(0., 1.)),
    )
}

/// [`hover`] plus a spring toward `on` over [`NORMAL`]: `animate` gets the
/// hover phase, then the `on` phase.
pub fn hover_toggle(
    el: Stateful<Div>,
    on: bool,
    window: &mut Window,
    cx: &mut App,
    animate: impl FnOnce(Stateful<Div>, f32, f32) -> Stateful<Div> + 'static,
) -> SpringAnimationElement<SpringAnimationElement<Stateful<Div>>> {
    hover_toggle_with(el, None, on, window, cx, animate)
}

/// [`hover_toggle`], for an element that has its own hover listener too.
pub(crate) fn hover_toggle_with(
    el: Stateful<Div>,
    listener: Option<HoverHandler>,
    on: bool,
    window: &mut Window,
    cx: &mut App,
    animate: impl FnOnce(Stateful<Div>, f32, f32) -> Stateful<Div> + 'static,
) -> SpringAnimationElement<SpringAnimationElement<Stateful<Div>>> {
    let id = Element::id(&el).expect("a stateful element has an id");
    let phase = Rc::new(Cell::new(f32::from(u8::from(on))));
    let read = phase.clone();
    hover_with(el, listener, window, cx, move |el, hovered| {
        animate(el, hovered, read.get())
    })
    // The outer spring lays out first, so the phase is set before the hover reads it.
    .with_spring(
        (id, "on"),
        SpringAnimation::new(SMOOTH).to(on),
        move |el, on| {
            phase.set(on.0);
            el
        },
    )
}

/// Fades `el` in and lifts it a few px the first time `id` renders.
pub fn enter<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    el.with_animation(id, Animation::new(SLOW).with_easing(ease_out()), |el, t| {
        el.opacity(t).relative().top(px((1. - t) * 4.))
    })
}

/// Fades `el` in from `from`, `step` places into a cascade that began at
/// `since`. A late mount, such as a row scrolled back in, lands at rest.
pub fn cascade<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
    since: Instant,
    step: usize,
    from: Point<Pixels>,
) -> AnimationElement<E> {
    let delay = STAGGER * (step as u32).min(STAGGER_STEPS);
    let end = delay + FAST;
    // The duration only drives frames: the phase comes from `since`, so it
    // stays right however late the element mounts.
    let frames = if since.elapsed() < end {
        end
    } else {
        Duration::from_millis(1)
    };
    let ease = ease_out();
    el.with_animation(id, Animation::new(frames), move |el, done| {
        let t = if done >= 1. {
            1.
        } else {
            let run = since.elapsed().saturating_sub(delay);
            ease((run.as_secs_f32() / FAST.as_secs_f32()).min(1.))
        };
        el.opacity(t)
            .relative()
            .left(from.x * (1. - t))
            .top(from.y * (1. - t))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{hsla, transparent_black};

    #[test]
    fn a_fade_from_transparent_keeps_the_color() {
        let accent = hsla(0.6, 0.5, 0.5, 1.);
        let mid = mix(transparent_black(), accent, 0.5);
        let rgb = Rgba::from(accent);
        let mid = Rgba::from(mid);
        assert!((mid.r - rgb.r).abs() < 1e-4 && (mid.b - rgb.b).abs() < 1e-4);
        assert!((mid.a - 0.5).abs() < 1e-4);
    }
}
