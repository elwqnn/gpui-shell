#!/usr/bin/env python3
"""List the git repositories under ~/code for the GPUi Shell launcher.

It reads .git/HEAD and does not run `git status`: a filter in the config of a
repository can start a command from there.
"""

import json
import os
import re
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
    except OSError:
        return
    for entry in entries:
        if entry.name.startswith(".") or not entry.is_dir(follow_symlinks=False):
            continue
        path = Path(entry.path)
        if (path / ".git").exists():
            yield path
        elif depth > 1:
            yield from repositories(path, depth - 1)


def branch(repository):
    git = repository / ".git"
    try:
        if git.is_file():  # a worktree or a submodule
            git = repository / git.read_text().removeprefix("gitdir:").strip()
        head = (git / "HEAD").read_text().strip()
    except (OSError, ValueError):
        return ""
    name = head.removeprefix("ref: refs/heads/")
    return name if name != head else head[:8]


def web_link(remote):
    """The https page of a remote, without its user, password and query."""
    short = re.fullmatch(r"(?:[^@/:]+@)?([^@/:]+\.[^@/:]+):(?!/)(.+)", remote)
    try:
        if short:
            host, path = short.groups()
        else:
            url = urlsplit(remote)
            if url.scheme not in ("http", "https", "ssh"):
                return None
            host, path = url.hostname or "", url.path
            if url.port and url.scheme != "ssh":
                host += f":{url.port}"
    except ValueError:
        return None
    path = quote(path.strip("/").removesuffix(".git"), safe="/~%")
    if not path or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*(:\d+)?", host):
        return None
    return f"https://{host}/{path}"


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
    if link := remote(repository):
        actions.append({"title": "Open Remote", "open": link})
    return {
        "id": name,
        "title": repository.name,
        "subtitle": name,
        "meta": {"text": branch(repository)},
        "actions": actions,
    }


def is_text(path):
    try:
        return bool(str(path).encode())
    except UnicodeEncodeError:
        return False


def main():
    if not ROOT.is_dir():
        sys.exit(f"There is no folder {ROOT}")
    found = [path for path in repositories(ROOT) if is_text(path)][:MAX_ROWS]
    with ThreadPoolExecutor(16) as pool:
        print(json.dumps({"items": list(pool.map(row, found))}))


if __name__ == "__main__":
    main()
