//! The copy and the move of an entry into a folder. Neither replaces a file.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, FileType, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::Stdio;

use rustix::fs::{AtFlags, CWD, Dir, Mode, OFlags, Stat, fchmod, openat, statat, syncfs, unlinkat};
use rustix::io::Errno;
use rustix::path::Arg;
use tokio::process::{Child, Command};
use tokio::task::spawn_blocking;

use super::{exists, id, is_same, mount_points, named, protected, reason, refused, resolved};
use crate::process;

/// Entries with the same name in one folder.
const MAX_SAME: usize = 10_000;
/// The stdout of `cp`: the entry that we reserved, also when its name now leads
/// somewhere else.
const RESERVED: &str = "/proc/self/fd/1";

/// Copy `from` into the folder `dir`, under a free name, and return the new
/// path, or `None` after a `stop`. A stop and a failure leave nothing in `dir`.
/// When the future drops, a copy that started goes on to its end.
pub async fn copy_into(
    from: &Path,
    dir: &Path,
    stop: impl Future<Output = ()>,
) -> io::Result<Option<PathBuf>> {
    transfer(from, dir, false, stop).await
}

/// [`copy_into`], but `from` goes away once its copy is on the disk. When the
/// future drops, a move to another file system stays a copy.
pub async fn move_into(
    from: &Path,
    dir: &Path,
    stop: impl Future<Output = ()>,
) -> io::Result<Option<PathBuf>> {
    transfer(from, dir, true, stop).await
}

async fn transfer(
    from: &Path,
    dir: &Path,
    moves: bool,
    stop: impl Future<Output = ()>,
) -> io::Result<Option<PathBuf>> {
    // The path through the links of `dir`, as the caller knows it.
    let in_dir = |to: PathBuf| dir.join(to.file_name().unwrap_or_default());
    let (from, target) = (from.to_owned(), dir.to_owned());
    // One step, so that a drop leaves no reserved name without its `cp`.
    let (work, cp) = match spawn_blocking(move || start(&from, &target, moves)).await?? {
        Started::Renamed(to) => return Ok(Some(in_dir(to))),
        Started::Copying(work, cp) => (work, cp),
    };
    let mut stop = pin!(stop);
    let copied = match process::wait_or_kill(*cp, stop.as_mut()).await? {
        None => Ok(false),
        Some(output) if !output.status.success() => Err(failure(&output.stderr, &work.from)),
        Some(_) if moves => {
            let entry = work.entry.try_clone();
            let synced = spawn_blocking(move || Ok(syncfs(entry?)?));
            tokio::select! {
                () = stop => Ok(false),
                synced = synced => synced?.map(|()| true),
            }
        }
        Some(_) => Ok(true),
    };
    let to = spawn_blocking(move || work.end(copied, moves)).await??;
    Ok(to.map(in_dir))
}

enum Started {
    Renamed(PathBuf),
    Copying(Work, Box<Child>),
}

fn start(from: &Path, dir: &Path, moves: bool) -> io::Result<Started> {
    let (from, dir) = (resolved(from), dir.canonicalize()?);
    let kind = from.symlink_metadata()?.file_type();
    if !dir.is_dir() {
        let reason = "The target is not a folder";
        return Err(io::Error::new(ErrorKind::NotADirectory, reason));
    }
    // By identity, as a drive can ignore case.
    if kind.is_dir() && dir.ancestors().any(|above| is_same(above, &from)) {
        return Err(refused("A folder cannot go into itself"));
    }
    if moves && from.parent().is_some_and(|parent| is_same(parent, &dir)) {
        return Err(refused("It is in this folder already"));
    }
    let stays = || refused("The shell does not move this folder");
    if moves && protected(&from) {
        return Err(stays());
    }

    let to = reserve(&from, kind.is_dir(), &dir)?;
    let made = to.symlink_metadata()?;
    let renamed = match moves {
        true => fs::rename(&from, &to),
        false => Err(Errno::XDEV.into()),
    };
    let started = match renamed {
        Ok(()) => return Ok(Started::Renamed(to)),
        Err(err) if err.kind() == ErrorKind::CrossesDevices => {
            // The removal of the original would empty a drive that is mounted in it.
            match moves && mount_points().iter().any(|mount| mount.starts_with(&from)) {
                true => Err(stays()),
                false => copy(from, &to, kind, id(&made)),
            }
        }
        Err(err) => Err(err),
    };
    started.inspect_err(|_| {
        if to.symlink_metadata().is_ok_and(|now| id(&now) == id(&made)) {
            let _ = match kind.is_dir() {
                true => fs::remove_dir(&to),
                false => fs::remove_file(&to),
            };
        }
    })
}

/// Make an empty entry with a free name for `from` in `dir`, so that nobody
/// else takes the name.
fn reserve(from: &Path, is_dir: bool, dir: &Path) -> io::Result<PathBuf> {
    for number in 1..=MAX_SAME {
        let to = named(dir, &numbered(from, is_dir, number))?;
        let made = match is_dir {
            true => DirBuilder::new().mode(0o700).create(&to),
            false => {
                let mut options = OpenOptions::new();
                options.write(true).create_new(true).mode(0o600);
                options.open(&to).map(drop)
            }
        };
        match made {
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            made => return made.map(|()| to),
        }
    }
    Err(exists())
}

/// The name of `from`, or `name (2).ext` for the number 2.
fn numbered(from: &Path, is_dir: bool, number: usize) -> OsString {
    let name = from.file_name().unwrap_or_default();
    let (stem, extension) = match from.extension() {
        Some(extension) if !is_dir => (from.file_stem().unwrap_or(name), Some(extension)),
        _ => (name, None),
    };
    if number == 1 {
        return name.to_owned();
    }
    let mut numbered = stem.to_owned();
    numbered.push(format!(" ({number})"));
    if let Some(extension) = extension {
        numbered.push(".");
        numbered.push(extension);
    }
    numbered
}

/// Start the `cp` of `from` onto the empty entry `to`, which has the id `made`.
fn copy(from: PathBuf, to: &Path, kind: FileType, made: (u64, u64)) -> io::Result<Started> {
    let entry = OpenOptions::new()
        .read(kind.is_dir())
        .write(!kind.is_dir())
        .custom_flags(OFlags::NOFOLLOW.bits() as i32)
        .open(to)?;
    if id(&entry.metadata()?) != made {
        return Err(exists());
    }
    let target = match (kind.is_dir(), kind.is_file()) {
        (true, _) => Path::new(RESERVED).join("."),
        (_, true) => RESERVED.into(),
        // `cp` makes a link or a FIFO anew, and follows no link for it.
        _ => to.to_owned(),
    };
    // On a drive that ignores case, two names of `from` can be one. The entry of
    // a file is there already.
    let no_replace = kind.is_dir().then_some("--update=none-fail");
    let cp = Command::new("env")
        // Its messages find no reader when the shell is gone.
        .args(["--ignore-signal=PIPE", "LC_ALL=C", "cp", "-aT"])
        .args(no_replace)
        .arg("--")
        .args([&from, &target])
        .stdin(Stdio::null())
        .stdout(entry.try_clone()?)
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let to = to.to_owned();
    let work = Work {
        from,
        to,
        kind,
        entry,
    };
    Ok(Started::Copying(work, Box::new(cp)))
}

/// Why `cp` failed. It puts each name in quotes.
fn failure(stderr: &[u8], from: &Path) -> io::Error {
    let reason = reason(stderr, from).filter(|reason| !reason.contains('\''));
    io::Error::other(reason.unwrap_or_else(|| "The copy did not work".into()))
}

/// A copy that `cp` makes.
struct Work {
    from: PathBuf,
    to: PathBuf,
    kind: FileType,
    /// What we reserved at `to`.
    entry: File,
}

impl Work {
    /// `copied` is false after a stop.
    fn end(self, copied: io::Result<bool>, moves: bool) -> io::Result<Option<PathBuf>> {
        if let Ok(true) = copied {
            if !self.in_place() {
                return Err(io::Error::other("The copy is no longer in its folder"));
            }
            if moves && remove_held((CWD, &*self.from), (CWD, &*self.to), false).is_err() {
                return Err(io::Error::other(
                    "The copy is complete, but the original, or a part of it, stays",
                ));
            }
            return Ok(Some(self.to));
        }
        const STAYS: &str = "An incomplete copy stays in the folder";
        match (copied, self.discard()) {
            (copied, true) => copied.map(|_| None),
            (Ok(_), false) => Err(io::Error::other(STAYS)),
            (Err(err), false) => Err(io::Error::other(format!("{err}. {STAYS}"))),
        }
    }

    /// True when `to` still is our entry, and not one that somebody put there.
    fn in_place(&self) -> bool {
        let (Ok(now), Ok(entry)) = (self.to.symlink_metadata(), self.entry.metadata()) else {
            return false;
        };
        let made_anew = !self.kind.is_dir() && !self.kind.is_file();
        id(&now) == id(&entry) || (made_anew && now.file_type() == self.kind)
    }

    /// Remove what `cp` made. True when nothing of it stays.
    fn discard(&self) -> bool {
        let now = self.to.symlink_metadata();
        if now.is_err_and(|err| err.kind() == ErrorKind::NotFound) {
            return true;
        }
        self.in_place()
            && match self.kind.is_dir() {
                true => remove_held((CWD, &*self.to), (CWD, &*self.from), true).is_ok(),
                false => fs::remove_file(&self.to).is_ok(),
            }
    }
}

/// True when `copy` holds the last content of `own`.
fn arrived(own: &Stat, copy: &Stat) -> bool {
    // FAT keeps a date to 2 seconds.
    own.st_size == copy.st_size && own.st_mtime <= copy.st_mtime + 2
}

/// Remove `entry`, a name in a folder, as far as `held` has the same names. The
/// rest stays, with its folders, and is an error. An original goes only when its
/// content [`arrived`]; a copy (`is_copy`) always goes.
fn remove_held<N: Arg + Copy>(
    entry: (BorrowedFd, N),
    held: (BorrowedFd, N),
    is_copy: bool,
) -> rustix::io::Result<()> {
    let stat = |(dir, name): (BorrowedFd, N)| statat(dir, name, AtFlags::SYMLINK_NOFOLLOW);
    let own = match stat(entry) {
        Err(Errno::NOENT) => return Ok(()),
        own => own?,
    };
    let copy = stat(held)?;
    if !rustix::fs::FileType::from_raw_mode(copy.st_mode).is_dir() {
        return match is_copy || arrived(&own, &copy) {
            true => unlinkat(entry.0, entry.1, AtFlags::empty()),
            false => Err(Errno::BUSY),
        };
    }
    let open = |(dir, name): (BorrowedFd, N)| {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        openat(dir, name, flags, Mode::empty())
    };
    if let (Ok(entry), Ok(held)) = (open(entry), open(held)) {
        if is_copy {
            // `cp` can have closed the folder already.
            let _ = fchmod(&entry, Mode::RWXU);
        }
        for found in Dir::read_from(&held)?.flatten() {
            let name = found.file_name();
            if name != c"." && name != c".." {
                let _ = remove_held((entry.as_fd(), name), (held.as_fd(), name), is_copy);
            }
        }
    }
    // It fails when something stays.
    unlinkat(entry.0, entry.1, AtFlags::REMOVEDIR)
}

#[cfg(test)]
mod tests {
    use std::future::{pending, ready};
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::time::{Duration, SystemTime};

    use super::super::tests::Temp;
    use super::*;

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn names(dir: &Path) -> Vec<OsString> {
        let found = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = found.map(|found| found.unwrap().file_name()).collect();
        names.sort();
        names
    }

    /// Each entry of a tree, with all that a copy keeps.
    fn tree(path: &Path) -> Vec<(OsString, u32, i64, i64, Vec<u8>)> {
        let meta = path.symlink_metadata().unwrap();
        let content = match meta.file_type() {
            kind if kind.is_file() => fs::read(path).unwrap(),
            kind if kind.is_symlink() => fs::read_link(path).unwrap().into_os_string().into_vec(),
            _ => Vec::new(),
        };
        let name = path.file_name().unwrap().to_owned();
        let (date, part) = (meta.mtime(), meta.mtime_nsec());
        let mut all = vec![(name, meta.mode(), date, part, content)];
        if meta.is_dir() {
            all.extend(names(path).iter().flat_map(|name| tree(&path.join(name))));
        }
        all
    }

    /// `in/<bytes>` with a file, links, a FIFO, and modes and dates of its own.
    fn sample(temp: &Temp) -> PathBuf {
        let name = OsString::from_vec(b"-a \xff.d".to_vec());
        let root = temp.0.join("in").join(&name);
        let file = temp.file(root.join("sub").join(&name));
        set_mode(&file, 0o4640);
        let old = SystemTime::UNIX_EPOCH + Duration::new(981_173_106, 123_456_789);
        File::open(&file).unwrap().set_modified(old).unwrap();
        temp.file(root.join("a: b\n'"));
        symlink("sub", root.join("to-folder")).unwrap();
        symlink("/gpuishell-gone", root.join("broken")).unwrap();
        temp.fifo("in/fifo");
        fs::rename(temp.0.join("in/fifo"), root.join("fifo")).unwrap();
        set_mode(&root, 0o750);
        for folder in [root.join("sub"), root.clone()] {
            File::open(folder).unwrap().set_modified(old).unwrap();
        }
        root
    }

    #[tokio::test]
    async fn a_copy_and_a_move_keep_a_tree() {
        let temp = Temp::new("transfer");
        let (from, out) = (sample(&temp), temp.dir("out"));
        let before = tree(&from);
        let copy = copy_into(&from, &out, pending()).await.unwrap().unwrap();
        assert_eq!(copy, out.join(from.file_name().unwrap()));
        assert_eq!(tree(&copy), before);
        assert_eq!(tree(&from), before);

        let other = temp.dir("other");
        let moved = move_into(&from, &other, pending()).await.unwrap().unwrap();
        assert_eq!(tree(&moved), before);
        assert!(names(&temp.0.join("in")).is_empty());
    }

    #[tokio::test]
    async fn a_link_is_copied_and_not_its_target() {
        let temp = Temp::new("transfer-link");
        let (folder, out) = (temp.dir("folder"), temp.dir("out"));
        temp.file("folder/x");
        let link = temp.0.join("link");
        symlink(&folder, &link).unwrap();
        for from in [link.clone(), link.join(""), temp.fifo("fifo")] {
            let copy = copy_into(&from, &out, pending()).await.unwrap().unwrap();
            let kind = |path: &Path| path.symlink_metadata().unwrap().file_type();
            assert_eq!(kind(&copy), kind(&resolved(&from)));
        }
        // A link can go into the folder that it leads to.
        let moved = move_into(&link, &folder, pending()).await.unwrap().unwrap();
        assert_eq!(fs::read_link(moved).unwrap(), folder);
        assert!(!link.is_symlink() && folder.join("x").exists());
    }

    #[tokio::test]
    async fn the_new_path_goes_through_the_link_of_the_target() {
        let temp = Temp::new("transfer-through");
        let (from, link) = (temp.file("from"), temp.0.join("link"));
        symlink(temp.dir("out"), &link).unwrap();
        let copy = copy_into(&from, &link, pending()).await.unwrap();
        assert_eq!(copy, Some(link.join("from")));
        let moved = move_into(&from, &link, pending()).await.unwrap();
        assert_eq!(moved, Some(link.join("from (2)")));
    }

    #[tokio::test]
    async fn a_taken_name_gets_a_number() {
        let temp = Temp::new("transfer-taken");
        let out = temp.dir("out");
        temp.dir("v1.2");
        for (name, second, third) in [
            ("a.tar.gz", "a.tar (2).gz", "a.tar (3).gz"),
            (".env", ".env (2)", ".env (3)"),
            ("v1.2", "v1.2 (2)", "v1.2 (3)"),
        ] {
            let from = temp.0.join(name);
            if !from.exists() {
                temp.file(name);
            }
            symlink("/gpuishell-gone", out.join(name)).unwrap();
            let copy = copy_into(&from, &out, pending()).await.unwrap();
            assert_eq!(copy, Some(out.join(second)));
            let moved = move_into(&from, &out, pending()).await.unwrap();
            assert_eq!(moved, Some(out.join(third)));
            assert!(out.join(name).is_symlink());
        }

        let long = temp.file("x".repeat(255));
        temp.file(Path::new("out").join(long.file_name().unwrap()));
        let err = copy_into(&long, &out, pending()).await.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }

    #[tokio::test]
    async fn a_wrong_target_changes_nothing() {
        let temp = Temp::new("transfer-refused");
        let (folder, file) = (temp.dir("folder"), temp.file("folder/sub/file"));
        let link = temp.0.join("link");
        symlink(folder.join("sub"), &link).unwrap();
        let before = tree(&temp.0);
        for dir in [&folder, &folder.join("sub"), &link] {
            let err = copy_into(&folder, dir, pending()).await.unwrap_err();
            assert_eq!(err.kind(), ErrorKind::PermissionDenied);
            assert!(move_into(&folder, dir, pending()).await.is_err());
        }
        assert!(move_into(&file, &link, pending()).await.is_err());
        assert!(copy_into(&file, &file, pending()).await.is_err());
        let gone = temp.0.join("gone");
        assert!(copy_into(&gone, &folder, pending()).await.is_err());
        assert!(copy_into(&file, &gone, pending()).await.is_err());
        assert!(copy_into(Path::new("/"), &folder, pending()).await.is_err());
        let err = move_into(Path::new("/proc"), &folder, pending()).await;
        assert_eq!(err.unwrap_err().kind(), ErrorKind::PermissionDenied);
        assert_eq!(tree(&temp.0), before);
    }

    #[tokio::test]
    async fn a_stop_leaves_the_target_clean() {
        let temp = Temp::new("transfer-stop");
        let (from, out) = (temp.dir("in"), temp.dir("out"));
        for name in 0..3000 {
            temp.file(format!("in/{}/{name}", name % 7));
        }
        let before = tree(&from);
        let copy = out.join("in");
        let started = async {
            while !copy.join("3").exists() {
                tokio::task::yield_now().await;
            }
        };
        assert_eq!(copy_into(&from, &out, started).await.unwrap(), None);
        assert_eq!(copy_into(&from, &out, ready(())).await.unwrap(), None);
        assert!(names(&out).is_empty());
        assert_eq!(tree(&from), before);
    }

    #[tokio::test]
    async fn a_failure_leaves_the_target_clean() {
        let temp = Temp::new("transfer-fails");
        let out = temp.dir("out");
        temp.file("in/a/open");
        let secret = temp.file("in/a/private: name");
        set_mode(&secret, 0);
        if File::open(&secret).is_ok() {
            return;
        }
        for from in [temp.0.join("in"), secret] {
            let err = copy_into(&from, &out, pending()).await.unwrap_err();
            assert_eq!(err.to_string(), "Permission denied");
            assert!(names(&out).is_empty());
        }
        assert_eq!(names(&temp.0.join("in/a")).len(), 2);

        // A rename that fails: the parent of a closed folder cannot change.
        let closed = temp.dir("in/closed");
        set_mode(&temp.0.join("in"), 0o500);
        let failed = move_into(&closed, &out, pending()).await;
        set_mode(&temp.0.join("in"), 0o700);
        assert!(failed.is_err() && closed.exists());
        assert!(names(&out).is_empty());
    }

    #[test]
    fn a_reason_holds_no_name() {
        let reason = |text: &str| failure(text.as_bytes(), Path::new("/d/x")).to_string();
        assert_eq!(
            reason("cp: error writing '/d/a: b': No space left on device\n"),
            "No space left on device"
        );
        for text in ["", "cp: skipping file 'a: b', as it was replaced"] {
            assert_eq!(reason(text), "The copy did not work");
        }
    }

    /// A copy of `in` that `cp` made at `out/in`.
    async fn copied(temp: &Temp) -> Work {
        let (from, out) = (temp.0.join("in"), temp.dir("out"));
        let Started::Copying(work, cp) = start(&from, &out, false).unwrap() else {
            panic!("a copy");
        };
        let output = process::wait_or_kill(*cp, pending()).await.unwrap();
        assert!(output.unwrap().status.success());
        work
    }

    #[tokio::test]
    async fn a_removal_keeps_what_the_copy_does_not_hold() {
        let temp = Temp::new("transfer-later");
        for name in [
            "in/a/old",
            "in/b/old",
            "in/b/changed",
            "in/b/touched",
            "in/c/old",
            "away/old",
        ] {
            temp.file(name);
        }
        let work = copied(&temp).await;
        temp.file("in/a/later");
        fs::write(temp.0.join("in/b/changed"), "new").unwrap();
        let later = SystemTime::now() + Duration::from_secs(9);
        let touched = File::open(temp.0.join("in/b/touched")).unwrap();
        touched.set_modified(later).unwrap();
        fs::remove_dir_all(temp.0.join("in/c")).unwrap();
        symlink(temp.0.join("away"), temp.0.join("in/c")).unwrap();
        let err = work.end(Ok(true), true).unwrap_err();
        assert!(err.to_string().contains("original"), "{err}");
        assert_eq!(names(&temp.0.join("in/a")), ["later"]);
        assert_eq!(names(&temp.0.join("in/b")), ["changed", "touched"]);
        assert!(temp.0.join("away/old").exists());
        assert!(temp.0.join("out/in/c/old").exists());
    }

    #[tokio::test]
    async fn a_cleanup_keeps_what_is_not_of_the_copy() {
        let temp = Temp::new("transfer-foreign");
        temp.file("in/closed/old");
        set_mode(&temp.0.join("in/closed"), 0o500);
        let work = copied(&temp).await;
        set_mode(&temp.0.join("in/closed"), 0o700);
        temp.file("out/in/foreign");
        let err = work.end(Ok(false), false).unwrap_err();
        assert!(err.to_string().contains("incomplete"), "{err}");
        assert_eq!(names(&temp.0.join("out/in")), ["foreign"]);

        fs::remove_dir_all(temp.0.join("out/in")).unwrap();
        let work = copied(&temp).await;
        fs::rename(&work.to, temp.0.join("mine")).unwrap();
        temp.file("out/in/old");
        assert!(work.end(Ok(false), false).is_err());
        assert!(temp.0.join("out/in/old").exists());
    }

    #[tokio::test]
    async fn a_copy_does_not_follow_a_name_that_changed() {
        let temp = Temp::new("transfer-swap");
        let (from, victim) = (temp.file("from"), temp.file("victim"));
        let to = reserve(&from, false, &temp.dir("out")).unwrap();
        let made = to.symlink_metadata().unwrap();
        fs::rename(&to, temp.0.join("away")).unwrap();
        symlink(&victim, &to).unwrap();
        let kind = made.file_type();
        assert!(copy(from.clone(), &to, kind, id(&made)).is_err());

        let entry = OpenOptions::new().write(true).open(temp.0.join("away"));
        let work = Work {
            from,
            to: to.clone(),
            kind,
            entry: entry.unwrap(),
        };
        assert!(work.end(Ok(true), true).is_err());
        assert!(temp.0.join("from").exists() && to.is_symlink());
        assert_eq!(
            fs::read(&victim).unwrap(),
            victim.as_os_str().as_encoded_bytes()
        );
    }

    /// On a drive that ignores case, `cp` finds its own `A` when it comes to `a`.
    #[tokio::test]
    async fn a_copy_of_a_folder_replaces_nothing() {
        let temp = Temp::new("transfer-case");
        temp.file("in/name");
        let (from, victim) = (temp.0.join("in"), temp.file("victim"));
        let to = reserve(&from, true, &temp.dir("out")).unwrap();
        symlink(&victim, to.join("name")).unwrap();
        let made = to.symlink_metadata().unwrap();
        let started = copy(from, &to, made.file_type(), id(&made)).unwrap();
        let Started::Copying(_, cp) = started else {
            panic!("a copy");
        };
        let output = process::wait_or_kill(*cp, pending()).await.unwrap();
        assert!(!output.unwrap().status.success());
        assert!(to.join("name").is_symlink());
        assert_eq!(
            fs::read(&victim).unwrap(),
            victim.as_os_str().as_encoded_bytes()
        );
    }

    #[tokio::test]
    async fn a_move_leaves_a_folder_with_a_drive_in_it() {
        let from = Path::new("/sys/fs");
        let below = |mount: &PathBuf| mount != from && mount.starts_with(from);
        if !mount_points().iter().any(below) {
            return;
        }
        let temp = Temp::new("transfer-mount");
        let err = move_into(from, &temp.0, ready(())).await.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::PermissionDenied);
        assert!(names(&temp.0).is_empty());
    }

    #[tokio::test]
    async fn a_move_goes_to_another_file_system() {
        let exe = std::env::current_exe().unwrap();
        let (shm, target) = (Path::new("/dev/shm"), exe.parent().unwrap());
        let device = |path: &Path| path.metadata().map(|meta| meta.dev()).ok();
        if device(shm).is_none() || device(shm) == device(target) {
            return;
        }
        let near = Temp::below(shm, "transfer-near");
        let far = Temp::below(target, "transfer-far");
        let from = sample(&near);
        let before = tree(&from);
        assert_eq!(move_into(&from, &far.0, ready(())).await.unwrap(), None);
        assert!(names(&far.0).is_empty());
        assert_eq!(tree(&from), before);

        let moved = move_into(&from, &far.0, pending()).await.unwrap().unwrap();
        assert_eq!(tree(&moved), before);
        assert!(names(&near.0.join("in")).is_empty());
    }
}
