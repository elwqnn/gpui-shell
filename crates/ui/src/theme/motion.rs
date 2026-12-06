//! Motion tokens and the few transitions built on them. `animations = false`
//! in `theme.toml` sets gpui's reduce-motion, which snaps every one of them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationElement, AnimationExt, App, Div, Element, ElementId, Hsla, Interpolate,
    IntoElement, Pixels, Point, Rgba, SpringAnimation, SpringAnimationElement, SpringConfig,
    SpringPlayback, SpringState, Stateful, StatefulInteractiveElement, Styled, Window,
    ease_out_quint, px,
};

use super::tokens::{self, SpringTokens, Tokens};
use crate::traits::HoverHandler;

fn ms(ms: f32) -> Duration {
    Duration::from_secs_f32(ms.max(0.) / 1000.)
}

/// Hover in, fades. `[tokens.motion] fast_ms`.
pub fn fast() -> Duration {
    ms(tokens::with(|t| t.motion.fast_ms))
}

/// Hover out and state changes. `[tokens.motion] normal_ms`.
pub fn normal() -> Duration {
    ms(tokens::with(|t| t.motion.normal_ms))
}

/// Enters. `[tokens.motion] slow_ms`.
pub fn slow() -> Duration {
    ms(tokens::with(|t| t.motion.slow_ms))
}

/// Between two parts of a cascade. `[tokens.motion] stagger_ms`.
pub fn stagger() -> Duration {
    ms(tokens::with(|t| t.motion.stagger_ms))
}

/// Later parts of a cascade land with the last of these.
pub fn stagger_steps() -> u32 {
    tokens::with(|t| t.motion.stagger_steps.round() as u32)
}

/// The enter easing.
pub fn ease_out() -> impl Fn(f32) -> f32 {
    ease_out_quint()
}

/// Distance to the target, as a share of the travel, under which a spring
/// counts as settled; `settle_ms` is measured to it.
pub const SETTLE_EPSILON: f32 = 0.005;

/// A spring from rest that settles in `settle_ms` and overshoots by `bounce`
/// of its travel.
pub fn spring_config(spring: &SpringTokens) -> SpringConfig {
    let bounce = spring.bounce.clamp(0., 0.9);
    let zeta = if bounce <= 0. {
        1.
    } else {
        let l = -bounce.ln();
        l / (std::f32::consts::PI.powi(2) + l * l).sqrt()
    };
    // Settling time scales as 1/omega, so time it at omega = 1 and rescale.
    let unit = SpringConfig::new(1., 2. * zeta, 1.)
        .settle_time(SpringState::default(), 1., SETTLE_EPSILON)
        .as_secs_f32();
    let omega = unit / (spring.settle_ms.max(1.) / 1000.);
    SpringConfig::new(omega * omega, 2. * zeta * omega, 1.)
}

/// How far a spring released from rest passes its target, as a share of
/// the travel.
pub fn overshoot(config: SpringConfig) -> f32 {
    let (_, zeta) = config.canonical();
    if zeta >= 1. {
        0.
    } else {
        (-zeta * std::f32::consts::PI / (1. - zeta * zeta).sqrt()).exp()
    }
}

fn settle_ms(config: SpringConfig) -> f32 {
    config
        .settle_time(SpringState::default(), 1., SETTLE_EPSILON)
        .as_secs_f32()
        * 1000.
}

/// Colours and positions in, no overshoot. `[tokens.motion.snappy]`.
pub fn snappy() -> SpringConfig {
    spring_config(&tokens::with(|t| t.motion.snappy.clone()))
}

/// Hover out and state changes, no overshoot. `[tokens.motion.smooth]`.
pub fn smooth() -> SpringConfig {
    spring_config(&tokens::with(|t| t.motion.smooth.clone()))
}

/// Lifts and pops. `[tokens.motion.bouncy]`.
pub fn bouncy() -> SpringConfig {
    spring_config(&tokens::with(|t| t.motion.bouncy.clone()))
}

/// A kind of transition, each with its switch in
/// `[tokens.motion.transitions]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Transition {
    /// Hover in and out.
    Hover,
    /// An on/off or selected state.
    Toggle,
    /// A level, a fraction, a position.
    Value,
    /// A surface or element appearing.
    Enter,
    /// The parts of an enter landing one after another.
    Cascade,
    /// Content swapping or leaving.
    Fade,
    /// A pop that calls attention.
    Bounce,
}

/// What the user did, or what happened, that starts a transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interaction {
    Hover,
    Select,
    Adjust,
    Open,
    Change,
    Signal,
}

impl Transition {
    pub const ALL: [Self; 7] = [
        Self::Hover,
        Self::Toggle,
        Self::Value,
        Self::Enter,
        Self::Cascade,
        Self::Fade,
        Self::Bounce,
    ];

    pub fn interaction(self) -> Interaction {
        match self {
            Self::Hover => Interaction::Hover,
            Self::Toggle => Interaction::Select,
            Self::Value => Interaction::Adjust,
            Self::Enter | Self::Cascade => Interaction::Open,
            Self::Fade => Interaction::Change,
            Self::Bounce => Interaction::Signal,
        }
    }

    /// Its switch in `tokens`.
    pub fn on_in(self, tokens: &Tokens) -> bool {
        let t = &tokens.motion.transitions;
        match self {
            Self::Hover => t.hover,
            Self::Toggle => t.toggle,
            Self::Value => t.value,
            Self::Enter => t.enter,
            Self::Cascade => t.cascade,
            Self::Fade => t.fade,
            Self::Bounce => t.bounce,
        }
    }

    /// Its switch in the global tokens.
    pub fn on(self) -> bool {
        tokens::with(|t| self.on_in(t))
    }

    /// Whether it runs: its switch is on and motion is not reduced.
    pub fn runs(self, cx: &App) -> bool {
        enabled(cx) && self.on()
    }

    /// Running, or snapped to the target when the switch is off.
    pub fn playback(self) -> SpringPlayback {
        if self.on() {
            SpringPlayback::Running
        } else {
            SpringPlayback::Completed
        }
    }
}

/// A `kind` spring on `config`, settled at [`SETTLE_EPSILON`].
pub fn spring(kind: Transition, config: SpringConfig) -> SpringAnimation {
    SpringAnimation::new(config)
        .with_epsilon(SETTLE_EPSILON)
        .playback(kind.playback())
}

/// A `kind` animation over `duration`, done at once when the switch is off.
pub fn animation(
    kind: Transition,
    duration: Duration,
    easing: impl Fn(f32) -> f32 + 'static,
) -> Animation {
    if kind.on() {
        Animation::new(duration).with_easing(easing)
    } else {
        Animation::new(Duration::from_millis(1)).with_easing(|_| 1.)
    }
}

/// Every way `tokens` breaks the motion budget: a duration, a spring's
/// settle time or a cascade past `max_duration_ms`, an overshoot past
/// `max_bounce`, or two transitions on one interaction.
pub fn budget_violations(tokens: &Tokens) -> Vec<String> {
    let m = &tokens.motion;
    let max = m.max_duration_ms;
    let mut out = Vec::new();
    for (name, value) in [
        ("fast_ms", m.fast_ms),
        ("normal_ms", m.normal_ms),
        ("slow_ms", m.slow_ms),
    ] {
        if value > max {
            out.push(format!("{name} = {value} ms runs past {max} ms"));
        }
    }
    for (name, spring) in [
        ("snappy", &m.snappy),
        ("smooth", &m.smooth),
        ("bouncy", &m.bouncy),
    ] {
        let config = spring_config(spring);
        // Half a ms for the settle-time search.
        let settle = settle_ms(config);
        if settle > max + 0.5 {
            out.push(format!("{name} settles in {settle:.1} ms, past {max} ms"));
        }
        let over = overshoot(config);
        if over > m.max_bounce + 1e-4 {
            out.push(format!(
                "{name} overshoots {over:.3}, past {}",
                m.max_bounce
            ));
        }
    }
    let cascade = m.stagger_steps.round() * m.stagger_ms + m.fast_ms;
    if cascade > max {
        out.push(format!("a cascade ends at {cascade} ms, past {max} ms"));
    }
    let mut seen: Vec<Interaction> = Vec::new();
    for kind in Transition::ALL {
        if kind == Transition::Cascade || !kind.on_in(tokens) {
            continue;
        }
        if seen.contains(&kind.interaction()) {
            out.push(format!(
                "{:?} starts a second transition on {:?}",
                kind,
                kind.interaction()
            ));
        }
        seen.push(kind.interaction());
    }
    out
}

/// Whether transitions run at all.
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
/// on [`snappy`] and out on [`smooth`]. An `.active(..)` style still applies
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
        spring(Transition::Hover, if hovered { snappy() } else { smooth() }).to(hovered),
        move |el, phase| animate(el, phase.0.clamp(0., 1.)),
    )
}

/// [`hover`] plus a [`smooth`] spring toward `on`: `animate` gets the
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
        spring(Transition::Toggle, smooth()).to(on),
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
    el.with_animation(
        id,
        animation(Transition::Enter, slow(), ease_out()),
        |el, t| el.opacity(t).relative().top(px((1. - t) * 4.)),
    )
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
    let fast = fast();
    let delay = stagger() * (step as u32).min(stagger_steps());
    let end = delay + fast;
    // The duration only drives frames: the phase comes from `since`, so it
    // stays right however late the element mounts.
    let off = !Transition::Cascade.on();
    let frames = if !off && since.elapsed() < end {
        end
    } else {
        Duration::from_millis(1)
    };
    let ease = ease_out();
    el.with_animation(id, Animation::new(frames), move |el, done| {
        let t = if off || done >= 1. {
            1.
        } else {
            let run = since.elapsed().saturating_sub(delay);
            ease((run.as_secs_f32() / fast.as_secs_f32().max(1e-3)).min(1.))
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
