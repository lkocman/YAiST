//! The little Markdown the assistant writes, for both clients to show
//! formatted instead of raw: **bold**, `code`, links (bare or
//! `[text](url)`), `- ` and `1.` lists, `#` headings and ``` code blocks.
//! Italics stay plain text: package names such as `libheif_*` contain the
//! underscores and asterisks they would use.

/// A piece of a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text(String),
    Bold(String),
    Code(String),
    /// Shown text and where it leads.
    Link(String, String),
}

/// A line, or a code block.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    /// A list item: its marker ("•", "1.") and text.
    Item(String, Vec<Inline>),
    Heading(Vec<Inline>),
    Code(Vec<String>),
    Blank,
}

/// The blocks of `text`, line by line.
pub fn parse(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut code: Option<Vec<String>> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            match code.take() {
                Some(lines) => out.push(Block::Code(lines)),
                None => code = Some(Vec::new()),
            }
            continue;
        }
        if let Some(lines) = code.as_mut() {
            lines.push(line.to_owned());
            continue;
        }
        if trimmed.is_empty() {
            out.push(Block::Blank);
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).or_else(|| trimmed.strip_prefix("• ")) {
            out.push(Block::Item("•".into(), inline(rest)));
        } else if let Some((n, rest)) = numbered(trimmed) {
            out.push(Block::Item(n, inline(rest)));
        } else if let Some(rest) = trimmed.strip_prefix('#') {
            out.push(Block::Heading(inline(rest.trim_start_matches('#').trim())));
        } else {
            out.push(Block::Paragraph(inline(line)));
        }
    }
    // An unclosed block is still code.
    if let Some(lines) = code {
        out.push(Block::Code(lines));
    }
    out
}

/// "3. text" → ("3.", "text").
fn numbered(line: &str) -> Option<(String, &str)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = line.get(digits..)?;
    (digits > 0 && digits < 4).then_some(())?;
    let rest = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    Some((format!("{}.", &line[..digits]), rest))
}

/// The pieces of one line: bold, code, links, text.
pub fn inline(line: &str) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut text = String::new();
    let mut rest = line;
    let flush = |text: &mut String, out: &mut Vec<Inline>| {
        if !text.is_empty() {
            for (part, link) in crate::split_links(text) {
                out.push(if link { Inline::Link(part.to_owned(), part.to_owned()) } else { Inline::Text(part.to_owned()) });
            }
            text.clear();
        }
    };
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**").filter(|&e| e > 0) {
                flush(&mut text, &mut out);
                out.push(Inline::Bold(after[..end].to_owned()));
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`').filter(|&e| e > 0) {
                flush(&mut text, &mut out);
                out.push(Inline::Code(after[..end].to_owned()));
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('[') {
            if let Some((label, url, used)) = md_link(after) {
                flush(&mut text, &mut out);
                out.push(Inline::Link(label.to_owned(), url.to_owned()));
                rest = &after[used..];
                continue;
            }
        }
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    flush(&mut text, &mut out);
    out
}

/// "text](https://…)" after a "[": (text, url, bytes used).
fn md_link(after: &str) -> Option<(&str, &str, usize)> {
    let close = after.find("](")?;
    let label = &after[..close];
    let url_start = close + 2;
    let url_end = url_start + after[url_start..].find(')')?;
    let url = &after[url_start..url_end];
    (url.starts_with("https://") || url.starts_with("http://")).then_some((label, url, url_end + 1))
}

/// The text without its formatting, for places that show plain text.
pub fn plain(pieces: &[Inline]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Inline::Text(t) | Inline::Bold(t) | Inline::Code(t) => t.as_str(),
            Inline::Link(label, _) => label.as_str(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_assistants_summary() {
        let reply = "Here is a summary:\n\n- **Google Chrome**: from `google-chrome`.\n2. Second\n## Done\nSee https://example.org.";
        let blocks = parse(reply);
        assert_eq!(blocks[0], Block::Paragraph(vec![Inline::Text("Here is a summary:".into())]));
        assert_eq!(blocks[1], Block::Blank);
        assert_eq!(
            blocks[2],
            Block::Item(
                "•".into(),
                vec![
                    Inline::Bold("Google Chrome".into()),
                    Inline::Text(": from ".into()),
                    Inline::Code("google-chrome".into()),
                    Inline::Text(".".into())
                ]
            )
        );
        assert_eq!(blocks[3], Block::Item("2.".into(), vec![Inline::Text("Second".into())]));
        assert_eq!(blocks[4], Block::Heading(vec![Inline::Text("Done".into())]));
        assert_eq!(
            blocks[5],
            Block::Paragraph(vec![
                Inline::Text("See ".into()),
                Inline::Link("https://example.org".into(), "https://example.org".into()),
                Inline::Text(".".into())
            ])
        );
    }

    #[test]
    fn links_code_blocks_and_plain_stars() {
        assert_eq!(
            inline("[the thread](https://forums.opensuse.org/t/1)"),
            vec![Inline::Link("the thread".into(), "https://forums.opensuse.org/t/1".into())]
        );
        // Not formatting: a lone star, an empty pair, a glob.
        assert_eq!(inline("libheif-* and ** and 2*3"), vec![Inline::Text("libheif-* and ** and 2*3".into())]);
        assert_eq!(parse("```\nzypper dup\n```"), vec![Block::Code(vec!["zypper dup".into()])]);
        assert_eq!(plain(&inline("**a** `b`")), "a b");
    }
}
