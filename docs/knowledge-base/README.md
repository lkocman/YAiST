# Knowledge base: what openSUSE users ask, and what solved it

One page per theme, built from the most-viewed threads of the past two
years on [forums.opensuse.org](https://forums.opensuse.org): the questions
people ask, what caused them, what fixed them, and where YAiST does it.
The themes, their counts and how well YAiST covers them are in
[the forum analysis](../forums/README.md).

The answers come from the community. They are summarised in our own
words, with links to the threads, and each one says how far to trust it.

## Confidence

Every answer ends with a line like

    Confidence: high (accepted, answered by a moderator, Leap 16.0, 2026); reviewed: no

- **high**: the asker or a moderator accepted the answer, it comes from an
  experienced member (Discourse trust level 3 or more, or staff) or others
  liked it, and it still applies to current releases (Tumbleweed,
  Slowroll, Leap 16).
- **medium**: accepted but older or from a newer member; or not accepted,
  but the asker confirmed that it worked, or others liked it.
- **low**: anything else. Kept as a pointer to the thread ("what people
  tried"), not as advice.

Some pages summarise a project's own documentation instead of forum
threads (rancher.md: the Rancher Desktop FAQ). Their answers are **high**
when they come straight from that documentation or were checked on a
current release, and each points to the documentation for anything more.

The level can only be lowered by a reviewer's judgement (an answer that
doesn't really fit the question, applies only to an old release, or is
risky), never raised above what the signals give.

## How YAiST's assistant uses it

The knowledge base is a lookaside, not a source of commands:

- **high**: the assistant may explain the fix, and offer the YAiST action
  that does it.
- **medium**: "others solved it like this", with the thread link.
- **low**: only the thread link.

Changes still go through YAiST's actions and a plan you confirm; nothing
here is run because a page says so.

In practice: the pages are compiled into YAiST
(`crates/yaist-modules/build.rs`, `crates/yaist-modules/src/knowledge.rs`),
so they work offline; a changed page needs a rebuild. The *Knowledge base*
module lists the themes (`knowledge.topics`), shows one
(`knowledge.theme`) and searches them (`knowledge.search`, also
`/knowledge search <words>`). All three only read. A search returns at
most four answers, each with its confidence first; high and medium ones
bring a short summary of the fix, low ones only their thread links. The
rules above are in the search tool's description and, in one line, in the
assistant's system prompt. The `knowledge` demo scene (`/demo knowledge`)
shows it end to end.

The parser is strict: every `## question` needs its `In YAiST:`,
`Threads:` and `Confidence: high|medium|low (...); reviewed: ...` lines,
and `cargo test` fails on a page that lacks one.

## Reviewing an entry

Check the fix on a current release (or against current documentation),
correct what's outdated, and replace `reviewed: no` with
`reviewed: <date>, <name>`. A reviewed entry may then be raised to the
level it deserves.

## Adding or updating pages

The threads come from `scripts/forum-report.py` (see
[the forum analysis](../forums/README.md)). On the 1st of each month CI
(`.github/workflows/forum-trends.yml`) opens an issue, "Forum trends:
YYYY-MM", with the month's most active threads: the ones to read for new
or updated answers. Keep to the page layout: a
short intro with the theme's topic count, then per question what causes
it, what fixed it, caveats, "In YAiST", the threads, and the confidence
line.

Pages built from a project's documentation (agama.md, rancher.md) are
our own summaries, never copies, each pointing to the documentation for
more. `sources.toml` lists the upstream pages each one summarises, with a
fingerprint of their text. Once a week, CI (`.github/workflows/kb-sources.yml`)
runs `scripts/kb-sources.py check` and opens or updates an issue,
"Knowledge base: upstream documentation changed", naming the pages to
refresh. After refreshing one, run `scripts/kb-sources.py update` and commit
`sources.toml`. A new documentation-based page gets its sources there too.

YAiST compiles the pages in: after adding or changing one, rebuild, and run
`cargo test -p yaist-modules knowledge` to check the layout. A new page
is picked up on its own (any `*.md` here but this README).
