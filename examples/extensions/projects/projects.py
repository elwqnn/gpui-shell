#!/usr/bin/env python3
"""List the git repositories under ~/code for the GPUi Shell launcher.

It reads .git/HEAD and does not run `git status`: a filter in the config of a
repository can start a command from there.
"""

import json
import os
import re
import stat
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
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


def read(path):
    """The start of a regular file: a link, a pipe or a device can have no end."""
    file = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        if not stat.S_ISREG(os.fstat(file).st_mode):
            raise OSError(f"{path} is not a file")
        return os.read(file, 4096).decode().strip()
    finally:
        os.close(file)


def branch(repository):
    git = repository / ".git"
    try:
        if not os.path.isdir(git):  # a worktree or a submodule
            git = repository / read(git).removeprefix("gitdir:").strip()
        head = read(git / "HEAD")
    except (OSError, ValueError):
        return ""
    name = head.removeprefix("ref: refs/heads/")
    return name if name != head else head[:8]


def web_link(remote):
    """The web page of a remote, without its user, password and query."""
    short = re.fullmatch(r"(?:[^@/:]+@)?([^@/:]+\.[^@/:]+):(?!/)(.+)", remote)
    scheme = "https"
    try:
        if short:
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


def remote(repository):
    try:
        done = subprocess.run(
            ["git", "-C", repository, "remote", "get-url", "origin"],
            capture_output=True,
            text=True,
            timeout=3,
        )
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return None
    return web_link(done.stdout.strip()) if done.returncode == 0 else None


def row(repository):
    path = str(repository)
    name = str(repository.relative_to(ROOT))
    actions = [
        {"title": "Open in Zed", "run": ["zeditor", path]},
        {"title": "Open Terminal", "run": ["kitty", "--directory", path]},
        {"title": "Copy Path", "copy": path},
    ]
    head = branch(repository)
    # git waits for a HEAD that is a pipe.
    if head and (link := remote(repository)):
        actions.append({"title": "Open Remote", "open": link})
    return {
        "id": name,
        "title": repository.name,
        "subtitle": name,
        "meta": {"text": head},
        "actions": actions,
    }


def is_clean(path):
    """A path that is safe to paste, and a name that a row can show."""
    return str(path).isprintable() and bool(path.name.strip())


def main():
    if not ROOT.is_dir():
        sys.exit(f"There is no folder {ROOT}")
    found = [path for path in repositories(ROOT) if is_clean(path)][:MAX_ROWS]
    with ThreadPoolExecutor(16) as pool:
        print(json.dumps({"items": list(pool.map(row, found))}))


if __name__ == "__main__":
    main()
