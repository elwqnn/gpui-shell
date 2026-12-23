use std::time::{Duration, SystemTime};

use gpui::{AnyElement, App, Context, Global, SharedString, prelude::*};
use services::Latest;
use services::notification::LocalSlot;
use ui::patterns::cards::{self, CardButton, CardFace, FOCUS_ROUNDS, FocusRun};
use ui::{IconName, format};

use super::{Card, CardDescriptor};
use crate::launcher::action::{Action, Outcome};
use crate::state::AppState;
use crate::task::spawn_latest;

const MINUTES: [u64; 3] = [15, 25, 50];
const SECOND: Duration = Duration::from_secs(1);

pub struct FocusCard;

impl Card for FocusCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "focus",
        name: "Focus",
        icon: IconName::GlyphPills,
        description: "A timer of 15, 25 or 50 minutes",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Timer>(|_, cx| cx.notify()).detach();
        Self
    }

    fn actions(&self, cx: &App) -> Vec<Action> {
        let press = |title: String, change: fn(&mut Timer, SystemTime, u64), minutes| {
            Action::new(title, move |_, cx| {
                change(cx.default_global(), SystemTime::now(), minutes);
                tick(cx);
                Outcome::Stay
            })
        };
        let run = cx.try_global::<Timer>().and_then(|timer| timer.run);
        let toggle = match run {
            None => {
                let start = |minutes| press(format!("Start {minutes} min"), Timer::start, minutes);
                return MINUTES.map(start).to_vec();
            }
            Some(Run::Until(_)) => "Pause",
            Some(Run::Paused(_)) => "Resume",
        };
        vec![
            press(toggle.into(), |timer, now, _| timer.toggle(now), 0),
            press("Stop".into(), |timer, _, _| timer.run = None, 0),
        ]
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement {
        let timer = cx.try_global::<Timer>();
        let run = timer.and_then(|timer| timer.look(SystemTime::now()));
        let text = |minutes: &u64| -> SharedString {
            // Three units do not fit beside the title.
            match face.compact {
                true => minutes.to_string().into(),
                false => format!("{minutes} min").into(),
            }
        };
        let texts = MINUTES.iter().map(text);
        cards::FocusCard {
            face,
            run,
            buttons: texts.zip(buttons).collect(),
        }
        .into_any_element()
    }
}

/// The focus of the shell. It goes on while the launcher is closed.
#[derive(Default)]
struct Timer {
    length: Duration,
    /// The rounds of the cycle that are done.
    rounds: usize,
    run: Option<Run>,
    latest: Latest,
}

impl Global for Timer {}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Run {
    /// The end is a time of the clock, so a suspend does not move it.
    Until(SystemTime),
    Paused(Duration),
}

impl Timer {
    fn start(&mut self, now: SystemTime, minutes: u64) {
        self.length = Duration::from_mins(minutes);
        self.run = Some(Run::Until(now + self.length));
    }

    fn toggle(&mut self, now: SystemTime) {
        self.run = self.left(now).map(|left| match self.run {
            Some(Run::Paused(_)) => Run::Until(now + left),
            _ => Run::Paused(left),
        });
    }

    fn left(&self, now: SystemTime) -> Option<Duration> {
        self.run.map(|run| match run {
            // More than the length after the clock went back.
            Run::Until(end) => end.duration_since(now).unwrap_or_default().min(self.length),
            Run::Paused(left) => left,
        })
    }

    /// Ends a focus whose time is over. Gives the text of its notification.
    fn end(&mut self, now: SystemTime) -> Option<String> {
        if !matches!(self.run, Some(Run::Until(_))) || self.left(now) != Some(Duration::ZERO) {
            return None;
        }
        self.run = None;
        let round = self.rounds + 1;
        self.rounds = round % FOCUS_ROUNDS;
        let minutes = self.length.as_secs() / 60;
        Some(format!("{minutes} min. Round {round} of {FOCUS_ROUNDS}."))
    }

    /// How long the time on the card stays the same.
    fn wait(&self, now: SystemTime) -> Option<Duration> {
        let left = self.left(now)?;
        let part = left - Duration::from_secs(left.as_secs());
        match self.run {
            Some(Run::Paused(_)) => None,
            _ if part.is_zero() => Some(SECOND),
            _ => Some(part),
        }
    }

    fn look(&self, now: SystemTime) -> Option<FocusRun> {
        let left = self.left(now)?;
        let seconds = left.as_millis().div_ceil(1000) as i64;
        Some(FocusRun {
            time: format::track_time(seconds * 1_000_000).into(),
            rounds: self.rounds,
            minutes: (self.length.as_secs() / 60) as usize,
            spent: 1. - left.as_secs_f32() / self.length.as_secs_f32(),
            paused: matches!(self.run, Some(Run::Paused(_))),
        })
    }
}

/// Shows the time that is left, each second until the end. Stops the ticks of
/// the call before.
fn tick(cx: &mut App) {
    let now = SystemTime::now();
    let timer = cx.global_mut::<Timer>();
    let done = timer.end(now);
    let wait = timer.wait(now);
    let latest = timer.latest.clone();
    if let Some(body) = done {
        let summary = "Focus done".to_string();
        AppState::notification(cx).post_local(LocalSlot::Focus, summary, body);
    }
    match wait {
        Some(wait) => {
            let wait = cx.background_executor().timer(wait);
            spawn_latest(cx, &latest, wait, |(), cx| tick(cx));
        }
        None => {
            latest.begin();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: SystemTime = SystemTime::UNIX_EPOCH;

    fn at(seconds: u64) -> SystemTime {
        // Room for a clock that goes back.
        START + Duration::from_secs(10_000 + seconds)
    }

    fn time(timer: &Timer, seconds: u64) -> String {
        timer.look(at(seconds)).unwrap().time.to_string()
    }

    #[test]
    fn a_pause_keeps_the_time_that_is_left() {
        let mut timer = Timer::default();
        assert!(timer.look(at(0)).is_none());
        timer.start(at(0), 25);
        assert_eq!(time(&timer, 0), "25:00");
        assert_eq!(time(&timer, 438), "17:42");
        assert!((timer.look(at(438)).unwrap().spent - 438. / 1500.).abs() < 1e-6);

        timer.toggle(at(438));
        assert!(timer.look(at(9000)).unwrap().paused);
        assert_eq!(time(&timer, 9000), "17:42");
        assert_eq!((timer.end(at(9000)), timer.wait(at(9000))), (None, None));

        timer.toggle(at(9000));
        assert_eq!(time(&timer, 9001), "17:41");
        assert_eq!(timer.end(at(9000 + 1061)), None);
        assert!(timer.end(at(9000 + 1062)).is_some());
    }

    #[test]
    fn a_focus_ends_one_time_and_counts_a_round() {
        let mut timer = Timer::default();
        for round in [1, 2, 3, 4, 1] {
            timer.start(at(0), 25);
            assert_eq!(timer.look(at(0)).unwrap().rounds, round - 1);
            // The end can come late, after a suspend.
            let body = format!("25 min. Round {round} of 4.");
            assert_eq!(timer.end(at(5000)), Some(body));
            assert_eq!(timer.end(at(5000)), None);
            assert!(timer.look(at(5000)).is_none());
        }
        timer.start(at(0), 50);
        timer.run = None;
        assert_eq!((timer.end(at(5000)), timer.rounds), (None, 1));
    }

    #[test]
    fn a_clock_that_goes_back_shows_the_length_at_most() {
        let mut timer = Timer::default();
        timer.start(at(500), 15);
        assert_eq!(time(&timer, 0), "15:00");
        assert_eq!(timer.look(at(0)).unwrap().spent, 0.);
    }

    #[test]
    fn a_tick_waits_for_the_next_second() {
        let mut timer = Timer::default();
        timer.start(at(0), 15);
        assert_eq!(timer.wait(at(0)), Some(SECOND));
        let part = Duration::from_millis(300);
        assert_eq!(timer.wait(at(0) + part), Some(SECOND - part));
        assert_eq!(timer.look(at(0) + part).unwrap().time, "15:00");
    }
}
