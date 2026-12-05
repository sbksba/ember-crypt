#!/usr/bin/env python3
"""Assembles the static site published to GitHub Pages.

    _site/
      index.html      landing page, hero generated from the shipped arena
      .nojekyll       keeps Pages from running the files through Jekyll
      play/           the game
      editor/         the prefab editor

Everything the site serves is referenced relatively, so the whole tree works
from a repository subpath (`/ember-crypt/`) as well as from a domain root.

The same script runs locally via `make site` and in the deploy workflow, so
there is no second build to keep in step with this one.
"""

import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "_site")
# Used only when there is no remote and no CI to ask.
DEFAULT_SLUG = "sbksba/ember-crypt"


def fail(msg):
    sys.exit(f"site build: {msg}")


def repo_slug():
    """`owner/name` for the links on the landing page.

    Actions sets GITHUB_REPOSITORY, so a deploy always labels itself correctly.
    Locally it comes from the origin remote, which means renaming the repository
    or forking it does not leave the published page pointing at someone else's.
    """
    env = os.environ.get("GITHUB_REPOSITORY")
    if env:
        return env
    try:
        url = subprocess.run(
            ["git", "remote", "get-url", "origin"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        ).stdout.strip()
    except (subprocess.CalledProcessError, FileNotFoundError):
        return DEFAULT_SLUG
    m = re.search(r"[:/]([^/:]+/[^/]+?)(?:\.git)?$", url)
    return m.group(1) if m else DEFAULT_SLUG


def main():
    pkg = os.path.join(ROOT, "web", "pkg")
    if not os.path.isfile(os.path.join(pkg, "ocd_wasm.js")):
        # Publishing a site whose game silently fails to boot is worse than not
        # publishing: the page looks fine until someone presses play.
        fail("web/pkg is missing — run `make wasm` first")

    if os.path.isdir(OUT):
        shutil.rmtree(OUT)
    os.makedirs(OUT)

    # Pages runs Jekyll unless told otherwise, which drops files and folders
    # whose names begin with an underscore. wasm-pack emits some.
    open(os.path.join(OUT, ".nojekyll"), "w").close()

    shutil.copytree(
        os.path.join(ROOT, "web"),
        os.path.join(OUT, "play"),
        # nginx.conf belongs to the container image, not to a static host.
        ignore=shutil.ignore_patterns("nginx.conf"),
    )

    os.makedirs(os.path.join(OUT, "editor"))
    shutil.copy(
        os.path.join(ROOT, "tools", "editor.html"),
        os.path.join(OUT, "editor", "index.html"),
    )

    hero = subprocess.run(
        [sys.executable, os.path.join(ROOT, "site", "hero.py")],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()

    with open(os.path.join(ROOT, "site", "index.html"), encoding="utf-8") as fh:
        page = fh.read()
    if "<!--HERO-->" not in page:
        fail("site/index.html has lost its <!--HERO--> placeholder")
    page = page.replace("<!--HERO-->", hero)

    slug = repo_slug()
    page = page.replace("{{REPO}}", slug)
    if "{{" in page:
        fail(f"an unsubstituted placeholder is left in the page: {re.findall(r'{{[^}]*}}', page)}")
    with open(os.path.join(OUT, "index.html"), "w", encoding="utf-8") as fh:
        fh.write(page)

    # Catch a dead internal link before a visitor does. Only same-site targets
    # are checked; external links are nobody's business here.
    missing = []
    for href in re.findall(r'href="([^"#?]+)"', page):
        if href.startswith(("http://", "https://", "data:", "mailto:")):
            continue
        target = os.path.join(OUT, href.rstrip("/"))
        if not (os.path.exists(target) or os.path.exists(os.path.join(target, "index.html"))):
            missing.append(href)
    if missing:
        fail(f"landing page links to something the site does not contain: {missing}")

    total = sum(
        os.path.getsize(os.path.join(d, f))
        for d, _, files in os.walk(OUT)
        for f in files
    )
    count = sum(len(files) for _, _, files in os.walk(OUT))
    print(f"_site ready: {count} files, {total / 1024:.0f} KiB, linking to {slug}")


if __name__ == "__main__":
    main()
