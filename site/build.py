#!/usr/bin/env python3
"""Makes the documentation site from docs/, and checks it. Needs mdBook.

    python3 site/build.py            # into target/site/html
    python3 site/build.py --open     # and shows it in the browser

The pages stay as GitHub shows them. Here, the menu is made from the lists of
docs/README.md, and the links that leave docs/ are changed: the drawings are
copied, the rest opens on GitHub.
"""

import html.parser
import pathlib
import re
import shutil
import subprocess
import sys
import urllib.parse
import webbrowser

ROOT = pathlib.Path(__file__).resolve().parent.parent
GITHUB = "https://github.com/MidiWeaver/MidiWeaver/blob/main/"
DRAWINGS = "drawings"
# Only the end of a link, as its text may be code: [`range`](range.md).
LINK = re.compile(r"(?<=\]\()([^)\s]+)(?=\))")
# The code is left as it is.
CODE = re.compile(r"(^```.*?^```|`[^`\n]*`)", re.M | re.S)


class Problem(Exception):
    pass


def outside(text, change):
    """Applies `change` to each link of a page, except in the code."""
    parts = CODE.split(text)
    parts[::2] = [LINK.sub(lambda link: change(link[1]), part) for part in parts[::2]]
    return "".join(parts)


def move_links(page, text, drawings, root=ROOT):
    """The text of a page, whose links that leave docs/ are changed."""
    docs = root / "docs"

    def change(link):
        path, hash_, anchor = link.partition("#")
        if not path or re.match(r"[a-z]+:", path):
            return link
        target = (page.parent / urllib.parse.unquote(path)).resolve()
        if target.is_relative_to(docs):
            # mdBook calls these pages index.html, but leaves the links to them.
            return re.sub(r"README\.md$", "index.md", path) + hash_ + anchor
        if not target.exists():
            raise Problem(f"{page.relative_to(root)}: {link} does not exist")
        if target.suffix in (".svg", ".pdf"):
            drawings.add(target)
            up = "../" * (len(page.relative_to(docs).parts) - 1)
            return f"{up}{DRAWINGS}/{target.name}"
        return GITHUB + target.relative_to(root).as_posix() + hash_ + anchor

    return outside(text, change)


def links_of_list(text):
    return re.findall(r"^(?:-|\d+\.) \[(.+?)\]\(([^)#]+\.md)\)", text, re.M)


def menu(docs):
    """SUMMARY.md: the lists of docs/README.md, with the nodes under their page."""
    readme = (docs / "README.md").read_text()
    lines = ["# Summary", "", "[MidiWeaver](README.md)"]
    listed = {"README.md"}
    for section in re.split(r"^## ", readme, flags=re.M)[1:]:
        title, _, body = section.partition("\n")
        pages = [page for page in links_of_list(body) if not page[1].startswith("..")]
        if not pages:
            continue
        lines += ["", f"# {title}", ""]
        for name, page in pages:
            lines.append(f"- [{name}]({page})")
            listed.add(page)
            if page == "nodes/README.md":
                table = re.findall(r"^\| \[(`\w+`)\]\((\w+\.md)\)", (docs / page).read_text(), re.M)
                for node, file in table:
                    lines.append(f"  - [{node}](nodes/{file})")
                    listed.add(f"nodes/{file}")
    there = {page.relative_to(docs).as_posix() for page in docs.rglob("*.md")}
    if forgotten := sorted(there - listed):
        raise Problem(f"not in the lists of docs/README.md: {', '.join(forgotten)}")
    return "\n".join(lines) + "\n"


def prepare(out, root=ROOT):
    """Writes in `out` what mdBook reads."""
    docs, source = root / "docs", out / "docs"
    shutil.rmtree(out, ignore_errors=True)
    shutil.copytree(docs, source)
    drawings = set()
    for page in docs.rglob("*.md"):
        text = move_links(page, page.read_text(), drawings, root)
        (source / page.relative_to(docs)).write_text(text)
    (source / DRAWINGS).mkdir()
    for drawing in drawings:
        shutil.copy(drawing, source / DRAWINGS)
    (source / "SUMMARY.md").write_text(menu(docs))
    for file in ("book.toml", "site.css"):
        shutil.copy(root / "site" / file, out)
    (out / "theme").mkdir()
    shutil.copy(root / "media/midiweaver-icon-small.svg", out / "theme/favicon.svg")
    # Shown by site.css, at the top of each page.
    shutil.copy(root / "media/midiweaver-icon.svg", source / "icon.svg")


class Page(html.parser.HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.ids, self.links = set(), []
        self.feed(text)

    def handle_starttag(self, tag, attributes):
        attributes = dict(attributes)
        if "id" in attributes:
            self.ids.add(attributes["id"])
        for name in ("href", "src"):
            if attributes.get(name):
                self.links.append(attributes[name])


def check(site):
    """The links of the site that lead nowhere."""
    # print.html holds all the pages, and 404.html is shown at any address.
    files = [f for f in site.rglob("*.html") if f.name not in ("print.html", "404.html", "toc.html")]
    pages = {file: Page(file.read_text()) for file in files}
    wrong, count = [], 0
    for file, page in pages.items():
        for link in page.links:
            if re.match(r"[a-z]+:", link):
                continue
            count += 1
            path, _, anchor = link.partition("#")
            target = (file.parent / urllib.parse.unquote(path)).resolve() if path else file
            if target.is_dir():
                target /= "index.html"
            known = pages.get(target)
            if not target.exists() or (anchor and known and urllib.parse.unquote(anchor) not in known.ids):
                wrong.append(f"{file.relative_to(site)}: {link}")
    if wrong:
        raise Problem("links that lead nowhere:\n  " + "\n  ".join(wrong))
    return f"{len(pages)} pages, {count} links: no problem found"


def main():
    out = ROOT / "target/site"
    prepare(out)
    subprocess.run(["mdbook", "build", out], check=True)
    print(check(out / "html"))
    if "--open" in sys.argv[1:]:
        webbrowser.open((out / "html/index.html").as_uri())


if __name__ == "__main__":
    try:
        main()
    except (Problem, subprocess.CalledProcessError) as problem:
        sys.exit(f"error: {problem}")
