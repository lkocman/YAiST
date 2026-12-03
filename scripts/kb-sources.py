#!/usr/bin/python3
"""Watches the upstream documentation that some knowledge-base pages
summarise (docs/knowledge-base/sources.toml): Agama's and Rancher Desktop's
docs. The pages are our own summaries, not copies; this only tells when the
documentation behind them changed, so someone refreshes the summary.

  scripts/kb-sources.py check [--report FILE]   exit 1 when a source changed
  scripts/kb-sources.py update                  record the current state

A page's state is a SHA-256 of its article text (the HTML's <article> or
<main>, tags and whitespace dropped), so a site rebuild alone doesn't count
as a change. Standard library only, one request a second.
"""
import hashlib
import html
import re
import sys
import time
import tomllib
import urllib.request
from pathlib import Path

SOURCES = Path(__file__).resolve().parent.parent / "docs/knowledge-base/sources.toml"
HEADER = """\
# The upstream documentation that knowledge-base pages summarise, and a
# SHA-256 of each page's article text when the summary was last checked.
# scripts/kb-sources.py check (weekly in CI) reports the pages whose sources
# changed; after updating the summary, run scripts/kb-sources.py update.
# Keys: the knowledge-base page (docs/knowledge-base/<page>.md).
"""


def text_of(url: str) -> str:
    req = urllib.request.Request(url, headers={"User-Agent": "yaist-kb-sources"})
    with urllib.request.urlopen(req, timeout=30) as r:
        page = r.read().decode("utf-8", "replace")
    m = re.search(r"<article\b.*?</article>", page, re.S | re.I) or re.search(r"<main\b.*?</main>", page, re.S | re.I)
    body = m.group(0) if m else page
    body = re.sub(r"<(script|style|nav|footer)\b.*?</\1>", " ", body, flags=re.S | re.I)
    body = html.unescape(re.sub(r"<[^>]+>", " ", body))
    return " ".join(body.split())


def digest(url: str) -> str:
    return hashlib.sha256(text_of(url).encode()).hexdigest()


def load() -> dict:
    with open(SOURCES, "rb") as f:
        return tomllib.load(f)


def save(sources: dict) -> None:
    out = [HEADER]
    for page, urls in sources.items():
        out.append(f"\n[{page}]\n")
        for url, sha in urls.items():
            out.append(f'"{url}" = "{sha}"\n')
    SOURCES.write_text("".join(out))


def main(argv: list[str]) -> int:
    if not argv or argv[0] not in ("check", "update"):
        print(__doc__)
        return 2
    sources = load()
    changed: dict[str, list[str]] = {}
    for page, urls in sources.items():
        for url, sha in urls.items():
            try:
                now = digest(url)
            except Exception as e:  # unreachable today: not a change
                print(f"{page}: {url}: {e}", file=sys.stderr)
                continue
            if now != sha:
                changed.setdefault(page, []).append(url)
                urls[url] = now
            time.sleep(1)
    if argv[0] == "update":
        save(sources)
        print(f"recorded {sum(len(u) for u in sources.values())} sources")
        return 0
    if not changed:
        print("no knowledge-base source changed")
        return 0
    lines = ["The documentation behind these knowledge-base pages changed. Check each summary against it,",
             "update the page, then run `scripts/kb-sources.py update` and commit `sources.toml`.", ""]
    for page, urls in changed.items():
        lines.append(f"- `docs/knowledge-base/{page}.md`:")
        lines += [f"  - {u}" for u in urls]
    report = "\n".join(lines) + "\n"
    print(report)
    if "--report" in argv:
        Path(argv[argv.index("--report") + 1]).write_text(report)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
