#!/usr/bin/env python3
"""List the git repositories under ~/code for the GPUi Shell launcher.

It starts no git process: the config of a repository can hold a command for git
to run, and git reads a file of the repository to its end, which can be a link
to /dev/zero.
"""

import json
import os
import re
import stat
import sys
from pathlib import Path
from urllib.parse import quote, urlsplit

ROOT = Path.home() / "code"
DEPTH = 3
MAX_ROWS = 1000


def repositories(folder, depth=DEPTH):
    try:
        entries = sorted(os.scandir(folder), key=lambda entry: entry.name)
        names = [entry.name for entry in entries if entry.is_dir(follow_symlinks=False)]
    except OSError:
        return
    for name in names:
        if name.startswith("."):
            continue
        path = Path(folder, name)
        # Path.exists raises for an unreadable folder before Python 3.14.
        if os.path.exists(path / ".git"):
            yield path
        elif depth > 1:
            yield from repositories(path, depth - 1)


def read(path, limit):
    """A short regular file: a link, a pipe or a device can have no end."""
    file = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        if not stat.S_ISREG(os.fstat(file).st_mode):
            raise OSError(f"{path} is not a file")
        data = os.read(file, limit + 1)
        if len(data) > limit:
            raise OSError(f"{path} is too long")
        return data.decode().strip()
    finally:
        os.close(file)


def git_file(repository, name, limit):
    """A file of the git folder, or nothing if it is missing or not safe."""
    git = repository / ".git"
    try:
        if not os.path.isdir(git):  # a worktree or a submodule
            git = repository / read(git, 4096).removeprefix("gitdir:").strip()
        return read(git / name, limit)
    except (OSError, ValueError):
        return ""


def branch(head):
    name = head.removeprefix("ref: refs/heads/")
    # The output of the program has a limit of 1 MiB for all rows.
    return name[:200] if name != head else head[:8]


def origin(config):
    """The url of the remote "origin", without includes and insteadOf."""
    inside = False
    for line in config.split("\n"):
        if header := re.match(r"\s*\[(.*?)\]", line):
            inside = re.fullmatch(r'\s*(?i:remote)\s+"origin"\s*', header[1])
        elif inside and (
            url := re.fullmatch(
                r'\s*(?i:url)\s*=\s*(?:"([^"\\]*)"|([^"\\#;\s]+))\s*([#;].*)?', line
            )
        ):
            return url[1] or url[2]
    return ""


def web_link(remote):
    """The web page of a remote, without its user, password and query."""
    # The shell refuses the whole list for a link of more than 8 KiB.
    if len(remote.encode()) > 2000:
        return None
    short = re.fullmatch(r"(?:[^@/:]+@)?([^@/:]+):(?!/)(.+)", remote)
    scheme = "https"
    try:
        if short and "." in short[1]:
            host, path = short.groups()
        else:
            url = urlsplit(remote)
            if url.scheme not in ("http", "https", "ssh"):
                return None
            if url.scheme == "http":
                scheme = "http"
            host, path = url.hostname or "", url.path
            if url.port and url.scheme != "ssh":
                host += f":{url.port}"
    except ValueError:
        return None
    path = quote(path.strip("/").removesuffix(".git"), safe="/~%")
    if not path or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*(:\d+)?", host):
        return None
    return f"{scheme}://{host}/{path}"


def row(repository):
    path = str(repository)
    name = str(repository.relative_to(ROOT))
    actions = [
        {"title": "Open in Zed", "run": ["zeditor", path]},
        {"title": "Open Terminal", "run": ["kitty", "--directory", path]},
        {"title": "Copy Path", "copy": path},
    ]
    if link := web_link(origin(git_file(repository, "config", 64 * 1024))):
        actions.append({"title": "Open Remote", "open": link})
    return {
        "id": name,
        "title": repository.name,
        "subtitle": name,
        "meta": {"text": branch(git_file(repository, "HEAD", 4096))},
        "actions": actions,
    }


def is_clean(path):
    """A path that is safe to paste, and a name that a row can show."""
    return str(path).isprintable() and bool(path.name.strip())


def main():
    if not ROOT.is_dir():
        sys.exit(f"There is no folder {ROOT}")
    found = [path for path in repositories(ROOT) if is_clean(path)][:MAX_ROWS]
    print(json.dumps({"items": [row(path) for path in found]}))


if __name__ == "__main__":
    main()
