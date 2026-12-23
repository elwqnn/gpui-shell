//! Motion tokens and the few transitions built on them. `animations = false`
//! in `theme.toml` sets gpui's reduce-motion, which snaps every one of them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationElement, AnimationExt, App, Div, Element, ElementId, Global, Hsla,
    Interpolate, IntoElement, Pixels, Point, Rgba, SpringAnimation, SpringAnimationElement,
    SpringConfig, SpringPlayback, SpringState, SpringTarget, Stateful, StatefulInteractiveElement,
    Styled, Window, WindowId, ease_out_quint,
};

use super::ThemeColors;
use super::contrast::composite;
use super::tokens::{self, SpringTokens, Tokens, dimension};
use crate::traits::HoverHandler;

fn ms(ms: f32) -> Duration {
    Duration::from_secs_f32(ms.max(0.) / 1000.)
}

/// One spinner turn.
pub fn spin() -> Duration {
    ms(tokens::with(|t| t.motion.spin_ms))
}

/// One skeleton pulse.
pub fn pulse() -> Duration {
    ms(tokens::with(|t| t.motion.pulse_ms))
}

/// How long a transient confirmation stays.
pub fn hold() -> Duration {
    ms(tokens::with(|t| t.motion.hold_ms))
}

/// Hover in, fades.
pub fn fast() -> Duration {
    ms(tokens::with(|t| t.motion.fast_ms))
}

/// Hover out and state changes.
pub fn normal() -> Duration {
    ms(tokens::with(|t| t.motion.normal_ms))
}

/// Enters.
pub fn slow() -> Duration {
    ms(tokens::with(|t| t.motion.slow_ms))
}

/// Between two parts of a cascade.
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

/// Colours and positions in, no overshoot.
pub fn snappy() -> SpringConfig {
    spring_config(&tokens::with(|t| t.motion.snappy.clone()))
}

/// Hover out and state changes, no overshoot.
pub fn smooth() -> SpringConfig {
    spring_config(&tokens::with(|t| t.motion.smooth.clone()))
}

/// Lifts and pops.
pub fn bouncy() -> SpringConfig {
    spring_config(&tokens::with(|t| t.motion.bouncy.clone()))
}

/// A kind of transition, each with its own switch.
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
        let animations = enabled(cx);
        tokens::with(|t| self.runs_with(t, animations))
    }

    /// [`Self::runs`] for `tokens`, with the theme's `animations` on or off.
    pub fn runs_with(self, tokens: &Tokens, animations: bool) -> bool {
        animations && self.on_in(tokens)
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

/// [`spring`] toward `target`, seen by the [`meter`] while it moves.
pub fn spring_to<T: SpringTarget>(
    kind: Transition,
    config: SpringConfig,
    target: T,
) -> SpringAnimation<Metered<T>> {
    spring(kind, config).to(Metered(target))
}

/// A spring target that ticks the [`meter`] on every frame off its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metered<T>(pub T);

impl<T: SpringTarget> SpringTarget for Metered<T> {
    type Output = T::Output;

    fn target(&self) -> f32 {
        self.0.target()
    }

    fn resolve(&self, value: f32) -> T::Output {
        // A settled spring sits exactly on its target.
        if meter::enabled() && value != self.0.target() {
            meter::tick();
        }
        self.0.resolve(value)
    }
}

/// A `kind` animation over `duration`, done at once when the switch is off.
pub fn animation(
    kind: Transition,
    duration: Duration,
    easing: impl Fn(f32) -> f32 + 'static,
) -> Animation {
    if kind.on() {
        Animation::new(duration).with_easing(move |t| {
            if t < 1. {
                meter::tick();
            }
            easing(t)
        })
    } else {
        Animation::new(Duration::from_millis(1)).with_easing(|_| 1.)
    }
}

/// Every way `tokens` breaks the motion budget: a duration, a spring's
/// settle time or a cascade past `max_duration_ms`, an overshoot past
/// `max_bounce`.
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
    // One transition per interaction holds by construction: each kind maps to its own trigger.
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

/// `fill` while a mouse button holds the element down, for `.active(..)`,
/// which replaces the fill: the press tint over it, with no ease.
pub fn pressed(fill: Hsla, colors: &ThemeColors) -> Hsla {
    composite(colors.ghost_element_active, fill)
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
    let (hovered, track) = hover_state(&id, window, cx);
    el.on_hover(move |hovered, window, cx| {
        track(hovered, window, cx);
        if let Some(listener) = &listener {
            listener(hovered, window, cx);
        }
    })
    .with_spring(
        (id, "hover"),
        hover_spring(hovered, snappy()),
        move |el, phase| animate(el, phase.0.clamp(0., 1.)),
    )
}

/// The window whose hover looks are held off.
struct HoverHeld(WindowId);

impl Global for HoverHeld {}

/// Keep the hover looks of `window` off until [`release_hover`], for a window
/// that opens under a resting pointer. Clicks still work.
pub fn hold_hover(window: &Window, cx: &mut App) {
    cx.set_global(HoverHeld(window.window_handle().window_id()));
}

pub fn release_hover(window: &mut Window, cx: &mut App) {
    if hover_held(window, cx) {
        cx.remove_global::<HoverHeld>();
        window.refresh();
    }
}

fn hover_held(window: &Window, cx: &App) -> bool {
    cx.try_global::<HoverHeld>()
        .is_some_and(|held| held.0 == window.window_handle().window_id())
}

/// Whether the pointer is over `id`, kept across frames, and the hover
/// listener that keeps it: for a hover that animates a child, not its target.
pub(crate) fn hover_state(
    id: &ElementId,
    window: &mut Window,
    cx: &mut App,
) -> (bool, impl Fn(&bool, &mut Window, &mut App) + 'static) {
    let state = window.use_keyed_state((id.clone(), "hovered"), cx, |_, _| false);
    // After a leave with no last move, gpui finds the old position hovered again.
    let hovered = *state.read(cx) && window.is_window_hovered() && !hover_held(window, cx);
    let track = move |hovered: &bool, _: &mut Window, cx: &mut App| {
        state.update(cx, |state, cx| {
            if *state != *hovered {
                *state = *hovered;
                cx.notify();
            }
        });
    };
    (hovered, track)
}

/// The hover spring toward `hovered`: `config` in, [`smooth`] out.
pub(crate) fn hover_spring(hovered: bool, config: SpringConfig) -> SpringAnimation<Metered<bool>> {
    spring_to(
        Transition::Hover,
        if hovered { config } else { smooth() },
        hovered,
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
        spring_to(Transition::Toggle, smooth(), on),
        move |el, on| {
            phase.set(on.0);
            el
        },
    )
}

/// How far an entering element rises: `size.panel_enter`.
pub fn lift() -> Pixels {
    dimension(|s| s.panel_enter)
}

/// How an element enters, the first time its id renders.
#[derive(Clone, Copy, Debug)]
pub enum Enter {
    /// Fades in as it rises by [`lift`]: a menu, a chip, a popup.
    Fade,
    /// Rises by [`lift`] without fading, for a surface whose fade would let
    /// the window below show through.
    Lift,
    /// Fades in from `from`, `step` places into a cascade that began at
    /// `since`. A late mount, such as a row scrolled back in, lands at rest.
    Cascade {
        since: Instant,
        step: usize,
        from: Point<Pixels>,
    },
}

/// The one enter path: `el` enters as `how` says.
pub fn enter<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
    how: Enter,
) -> AnimationElement<E> {
    let fade = match how {
        Enter::Fade => true,
        Enter::Lift => false,
        Enter::Cascade { since, step, from } => return cascade(el, id, since, step, from),
    };
    let lift = lift();
    el.with_animation(
        id,
        animation(Transition::Enter, slow(), ease_out()),
        move |el, t| {
            let el = if fade { el.opacity(t) } else { el };
            el.relative().top(lift * (1. - t))
        },
    )
}

fn cascade<E: IntoElement + Styled + 'static>(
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
            meter::tick();
            let run = since.elapsed().saturating_sub(delay);
            ease((run.as_secs_f32() / fast.as_secs_f32().max(1e-3)).min(1.))
        };
        el.opacity(t)
            .relative()
            .left(from.x * (1. - t))
            .top(from.y * (1. - t))
    })
}

/// Whether looping animations (spinner, skeleton) run; a [`Loops`] global
/// of `false` draws their first frame instead.
pub fn loops(cx: &App) -> bool {
    cx.try_global::<Loops>().is_none_or(|loops| loops.0)
}

/// Set by the workbench so an idle page draws no frames.
pub struct Loops(pub bool);

impl gpui::Global for Loops {}

/// Opt-in count of the transitions moving; off, it costs one relaxed load.
pub mod meter {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    static ON: AtomicBool = AtomicBool::new(false);
    static FRAME: AtomicU64 = AtomicU64::new(0);
    /// Ticks further apart start a new frame: a spring in a child view does not bump the epoch.
    const FRAME_GAP: Duration = Duration::from_millis(4);
    /// A pause this long ends an interaction.
    const IDLE: Duration = Duration::from_millis(100);

    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct Reading {
        /// Transitions that moved in the latest frame; 0 once idle.
        pub running: usize,
        /// The most at once in the current or last interaction.
        pub peak: usize,
        /// First to last moving frame of the last interaction that ended.
        pub last: Option<Duration>,
    }

    #[derive(Default)]
    struct State {
        tick_at: Option<Instant>,
        tick_frame: u64,
        frame: usize,
        run_start: Option<Instant>,
        peak: usize,
        last: Option<Duration>,
    }

    impl State {
        fn settle(&mut self, now: Instant) {
            if let (Some(start), Some(at)) = (self.run_start, self.tick_at)
                && now.duration_since(at) > IDLE
            {
                self.last = Some(at.duration_since(start));
                self.run_start = None;
                self.frame = 0;
            }
        }
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::default();
    }

    pub fn set_enabled(on: bool) {
        ON.store(on, Ordering::Relaxed);
    }

    pub fn enabled() -> bool {
        ON.load(Ordering::Relaxed)
    }

    /// Starts a frame: the caller's root view calls it on every render.
    pub fn frame() {
        FRAME.fetch_add(1, Ordering::Relaxed);
    }

    /// One transition moved this frame.
    pub(crate) fn tick() {
        if !enabled() {
            return;
        }
        let now = Instant::now();
        let epoch = FRAME.load(Ordering::Relaxed);
        STATE.with_borrow_mut(|s| {
            s.settle(now);
            let same_frame =
                s.tick_at.is_some_and(|at| now - at < FRAME_GAP) && s.tick_frame == epoch;
            s.frame = if same_frame { s.frame + 1 } else { 1 };
            if s.run_start.is_none() {
                s.run_start = Some(now);
                s.peak = 0;
            }
            s.peak = s.peak.max(s.frame);
            s.tick_at = Some(now);
            s.tick_frame = epoch;
        });
    }

    pub fn read() -> Reading {
        STATE.with_borrow_mut(|s| {
            s.settle(Instant::now());
            Reading {
                running: s.frame,
                peak: s.peak,
                last: s.last,
            }
        })
    }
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

    #[test]
    fn a_press_tints_any_fill() {
        let theme = crate::Theme::default();
        let colors = theme.colors();
        let near = |a: Hsla, b: Hsla| {
            let (a, b) = (Rgba::from(a), Rgba::from(b));
            [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
                .iter()
                .all(|(a, b)| (a - b).abs() < 1e-3)
        };
        let tint = colors.ghost_element_active;
        assert!(near(pressed(transparent_black(), colors), tint));
        for fill in [colors.element_hover, colors.accent] {
            let held = pressed(fill, colors);
            assert_eq!(held.a, 1.);
            assert!(!near(held, fill));
        }
    }

    #[test]
    fn the_meter_counts_a_frame_and_times_the_run() {
        meter::tick();
        assert_eq!(meter::read().running, 0, "off, it sees nothing");
        meter::set_enabled(true);
        meter::frame();
        meter::tick();
        meter::tick();
        assert_eq!(meter::read().running, 2);
        meter::frame();
        meter::tick();
        assert_eq!(meter::read().running, 1, "a new frame starts a new count");
        std::thread::sleep(Duration::from_millis(10));
        meter::tick();
        assert_eq!(
            meter::read().running,
            1,
            "a gap starts a new count without frame()"
        );
        std::thread::sleep(Duration::from_millis(150));
        let reading = meter::read();
        meter::set_enabled(false);
        assert_eq!((reading.running, reading.peak), (0, 2));
        assert!(reading.last.is_some());
    }
}
