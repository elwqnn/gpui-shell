use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime};
use gpui::{AnyElement, App, Context, prelude::*};
use services::process;
use ui::IconName;
use ui::media::expand_home;
use ui::patterns::cards::{self, CardButton, CardFace, CommitDay, commit_weeks};

use super::kept::Kept;
use super::{Card, CardDescriptor};
use crate::config::Config;
use crate::launcher::action::Action;
use crate::launcher::modules::config::edit_cards;

const KEEP: Duration = Duration::from_mins(5);
const DEPTH: usize = 3;
const REPOSITORIES: usize = 200;
/// The limits of one run of git.
const GIT_TIME: Duration = Duration::from_mins(1);
const GIT_BYTES: usize = 16 << 20;

/// The commits of each day. `None` with no repository.
type Answer = Option<HashMap<NaiveDate, u32>>;

pub struct CommitsCard {
    folder: String,
}

impl Card for CommitsCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "commits",
        name: "Commits",
        icon: IconName::GlyphSquircle,
        description: "Your commits of this week and of the last weeks",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        let folder = Config::global(cx).launcher.cards.commits_folder.trim();
        let folder = folder.to_string();
        if !folder.is_empty() {
            let load = load(expand_home(&folder), Local::now().date_naive());
            // The children of `process` need the runtime.
            let load = async move { tokio::spawn(load).await.unwrap_or(Err("the search ended")) };
            Kept::refresh(&folder, KEEP, load, cx);
        }
        cx.observe_global::<Kept<Answer>>(|_, cx| cx.notify())
            .detach();
        Self { folder }
    }

    fn actions(&self, cx: &App) -> Vec<Action> {
        if self.folder.is_empty() || matches!(self.last(cx), Some(None)) {
            vec![edit_cards()]
        } else {
            Vec::new()
        }
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement {
        let today = Local::now().date_naive();
        let mut card = look(face, &self.folder, self.last(cx), today);
        card.set_up = buttons.into_iter().next();
        card.into_any_element()
    }
}

impl CommitsCard {
    /// The last answer, if there is one.
    fn last<'a>(&self, cx: &'a App) -> Option<Option<&'a HashMap<NaiveDate, u32>>> {
        let (_, answer) = Kept::<Answer>::get(&self.folder, cx)?.last.as_ref()?;
        Some(answer.as_ref())
    }
}

fn look(
    face: CardFace,
    folder: &str,
    last: Option<Option<&HashMap<NaiveDate, u32>>>,
    today: NaiveDate,
) -> cards::CommitsCard {
    let set_up = "Set it in the settings";
    let (total, title, detail) = match last {
        _ if folder.is_empty() => (None, "No folder", set_up),
        Some(None) => (None, "No repository", set_up),
        None => (Some("--".to_string()), "commits", "this week"),
        Some(Some(days)) => {
            let week = monday(today).iter_days().take_while(|day| *day <= today);
            let total: u32 = week.filter_map(|day| days.get(&day)).sum();
            let title = if total == 1 { "commit" } else { "commits" };
            let total = match total {
                0..1000 => total.to_string(),
                _ => format!("{}k", total / 1000),
            };
            (Some(total), title, "this week")
        }
    };
    let weeks = commit_weeks(face, total.is_none());
    let mark = |day: NaiveDate| match last.flatten().and_then(|days| days.get(&day)) {
        _ if day > today => CommitDay::ToCome,
        count => CommitDay::Commits(count.copied().unwrap_or(0)),
    };
    let week = |back| {
        let start = monday(today) - Days::new(7 * back as u64);
        std::array::from_fn(|day| mark(start + Days::new(day as u64)))
    };
    cards::CommitsCard {
        face,
        total: total.map(Into::into),
        title: title.into(),
        detail: detail.into(),
        weeks: (0..weeks).rev().map(week).collect(),
        set_up: None,
    }
}

fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday().into())
}

fn load(
    folder: PathBuf,
    today: NaiveDate,
) -> impl Future<Output = Result<Answer, &'static str>> + Send {
    let weeks = commit_weeks(CardFace::default(), false) as u64;
    // One more day for each time zone.
    let since = monday(today) - Days::new(7 * (weeks - 1) + 1);
    let since = since.and_time(NaiveTime::MIN).and_utc().timestamp();
    async move {
        let found = tokio::task::spawn_blocking(move || {
            let mut found = Vec::new();
            repositories(&folder, DEPTH, &mut found);
            found
        });
        let found = found.await.map_err(|_| "the search ended")?;
        if found.is_empty() {
            return Ok(None);
        }
        let mut commits = HashMap::new();
        let mut seen = HashSet::new();
        for repository in found {
            for (hash, at) in own_commits(&repository, since).await? {
                let day = DateTime::from_timestamp(at, 0).map(|at| at.with_timezone(&Local));
                if let Some(day) = day
                    && seen.insert(hash)
                {
                    *commits.entry(day.date_naive()).or_default() += 1;
                }
            }
        }
        Ok(Some(commits))
    }
}

/// Adds the repositories of `folder` and of the folders `depth` levels under
/// it. Follows no link.
fn repositories(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if found.len() == REPOSITORIES {
        return;
    }
    if folder.join(".git").exists() {
        found.push(folder.to_path_buf());
        return;
    }
    let Some(depth) = depth.checked_sub(1) else {
        return;
    };
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let shown = entries.filter(|entry| {
        let hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        !hidden && entry.file_type().is_ok_and(|kind| kind.is_dir())
    });
    let mut folders: Vec<_> = shown.map(|entry| entry.path()).collect();
    folders.sort();
    for folder in folders {
        repositories(&folder, depth, found);
    }
}

/// The hash and the time of each commit since `since` that the user of
/// `repository` wrote. A repository that git cannot read has none.
async fn own_commits(repository: &Path, since: i64) -> Result<Vec<(String, i64)>, &'static str> {
    let Some(email) = git(repository, &["config", "user.email"]).await? else {
        return Ok(Vec::new());
    };
    let since = format!("--since=@{since} +0000");
    let log = [
        // A signature check would start gpg for each commit.
        "-c",
        "log.showSignature=false",
        "log",
        "--exclude=refs/stash",
        "--all",
        &since,
        "--format=%H %at %ae",
    ];
    let log = git(repository, &log).await?.unwrap_or_default();
    let own = |line: &str| {
        let mut parts = line.splitn(3, ' ');
        let (hash, at, author) = (parts.next()?, parts.next()?, parts.next()?);
        (author == email.trim()).then_some((hash.to_string(), at.parse().ok()?))
    };
    Ok(log.lines().filter_map(own).collect())
}

/// What git prints. `None` when it fails in `repository`, an error when it
/// does not start.
async fn git(repository: &Path, args: &[&str]) -> Result<Option<String>, &'static str> {
    let Some(path) = repository.to_str() else {
        return Ok(None);
    };
    // A fetch of a missing object runs commands from the config of `repository`.
    let args = [&["--no-lazy-fetch", "-C", path], args].concat();
    match process::run("git", &args, b"", GIT_TIME, GIT_BYTES).await {
        Ok(output) if output.status.success() => {
            Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err("git is not installed"),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn the_week_starts_on_monday_and_ends_today() {
        let days = [
            ("2026-12-20", 9),
            ("2026-12-21", 40),
            ("2026-12-23", 7),
            // The clock of a commit can be wrong.
            ("2026-12-24", 5),
        ];
        let days = HashMap::from(days.map(|(date, count)| (day(date), count)));
        let today = day("2026-12-23");
        for (compact, weeks) in [(false, 16), (true, 8)] {
            let card = look(CardFace { compact }, "~/code", Some(Some(&days)), today);
            assert_eq!(card.total.as_deref(), Some("47"));
            assert_eq!(card.weeks.len(), weeks);
            let to_come = CommitDay::ToCome;
            let commits = CommitDay::Commits;
            let week = [
                commits(40),
                commits(0),
                commits(7),
                to_come,
                to_come,
                to_come,
                to_come,
            ];
            assert_eq!(card.weeks[weeks - 1], week);
            assert_eq!(card.weeks[weeks - 2][6], commits(9));
        }
    }

    #[test]
    fn a_big_number_is_short_and_a_state_has_no_number() {
        let today = day("2027-01-01");
        let face = CardFace::default();
        for (count, total, title) in [(1, "1", "commit"), (999, "999", "commits")] {
            let days = HashMap::from([(today, count)]);
            let card = look(face, "~/code", Some(Some(&days)), today);
            assert_eq!((card.total.as_deref(), &*card.title), (Some(total), title));
        }
        let days = HashMap::from([(today, 1234)]);
        let card = look(face, "~/code", Some(Some(&days)), today);
        assert_eq!(card.total.as_deref(), Some("1k"));

        for (folder, last, total, title) in [
            ("", None, None, "No folder"),
            ("~/code", Some(None), None, "No repository"),
            ("~/code", None, Some("--"), "commits"),
        ] {
            let card = look(face, folder, last, today);
            assert_eq!((card.total.as_deref(), &*card.title), (total, title));
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("gpuishell-commits-{name}-{}", std::process::id());
            let folder = Self(std::env::temp_dir().join(name));
            std::fs::create_dir(&folder.0).unwrap();
            folder
        }

        fn git(&self, path: &str, args: &[&str], date: &str) {
            let mut git = Command::new("git");
            git.arg("-C").arg(self.0.join(path)).args(args);
            for name in ["GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"] {
                git.env(name, "/dev/null");
            }
            git.env("GIT_AUTHOR_DATE", date)
                .env("GIT_COMMITTER_DATE", date);
            assert!(git.output().unwrap().status.success(), "{args:?}");
        }

        fn repository(&self, path: &str) {
            std::fs::create_dir_all(self.0.join(path)).unwrap();
            self.git(path, &["init", "-q", "-b", "main"], "");
            self.git(path, &["config", "user.name", "Test"], "");
            self.git(path, &["config", "user.email", "me@test.example"], "");
        }

        fn commit(&self, path: &str, date: &str, more: &[&str]) {
            let commit = ["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", "x"];
            self.git(path, &[&commit[..], more].concat(), date);
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn the_search_goes_three_levels_deep() {
        let folder = Folder::new("search");
        for path in [
            "one/.git",
            "one/inside/.git",
            "a/b/three/.git",
            "a/b/c/four/.git",
            ".hidden/.git",
        ] {
            std::fs::create_dir_all(folder.0.join(path)).unwrap();
        }
        // The `.git` of a worktree is a file.
        std::fs::create_dir(folder.0.join("tree")).unwrap();
        std::fs::write(folder.0.join("tree/.git"), "gitdir: x").unwrap();
        std::os::unix::fs::symlink(&folder.0, folder.0.join("loop")).unwrap();

        let mut found = Vec::new();
        repositories(&folder.0, DEPTH, &mut found);
        let expected = ["a/b/three", "one", "tree"].map(|path| folder.0.join(path));
        assert_eq!(found, expected);

        for ix in 0..=REPOSITORIES {
            std::fs::create_dir_all(folder.0.join(format!("many/{ix}/.git"))).unwrap();
        }
        found.clear();
        repositories(&folder.0, DEPTH, &mut found);
        assert_eq!(found.len(), REPOSITORIES);
    }

    #[tokio::test]
    async fn the_commits_of_the_user_count_one_time() {
        let folder = Folder::new("log");
        let today = day("2026-12-23");
        assert_eq!(load(folder.0.clone(), today).await, Ok(None));

        // No zone: the local day of the reader.
        folder.repository("work/one");
        folder.commit("work/one", "2026-08-01T12:00:00", &[]);
        folder.commit("work/one", "2026-09-07T00:10:00", &[]);
        folder.commit("work/one", "2026-12-22T23:50:00", &[]);
        let other = "--author=Other <other@test.example>";
        folder.commit("work/one", "2026-12-22T12:00:00", &[other]);
        folder.git("work/one", &["checkout", "-q", "-b", "side"], "");
        folder.commit("work/one", "2026-12-23T00:10:00", &[]);
        folder.git("work/one", &["checkout", "-q", "main"], "");
        // The same commits, one more, and a folder that git cannot read.
        folder.git(".", &["clone", "-q", "work/one", "two"], "");
        folder.git("two", &["config", "user.name", "Test"], "");
        folder.git("two", &["config", "user.email", "me@test.example"], "");
        folder.commit("two", "2026-12-23T08:00:00", &[]);
        std::fs::create_dir_all(folder.0.join("broken/.git")).unwrap();

        let expected = [("2026-09-07", 1), ("2026-12-22", 1), ("2026-12-23", 2)];
        let expected = HashMap::from(expected.map(|(date, count)| (day(date), count)));
        assert_eq!(load(folder.0.clone(), today).await, Ok(Some(expected)));
    }

    #[tokio::test]
    async fn a_repository_runs_no_command_of_its_config() {
        let folder = Folder::new("fetch");
        folder.repository("one");
        let ran = folder.0.join("ran");
        let command = format!("touch '{}'; false", ran.display());
        for (key, value) in [
            ("core.repositoryFormatVersion", "1"),
            ("extensions.partialClone", "origin"),
            ("remote.origin.promisor", "true"),
            ("remote.origin.url", "/"),
            ("remote.origin.uploadpack", &command),
        ] {
            folder.git("one", &["config", key, value], "");
        }
        let missing = folder.0.join("one/.git/refs/heads/missing");
        std::fs::write(missing, "1".repeat(40)).unwrap();

        let answer = load(folder.0.clone(), day("2026-12-23")).await;
        assert_eq!(answer, Ok(Some(HashMap::new())));
        assert!(!ran.exists());
    }
}
