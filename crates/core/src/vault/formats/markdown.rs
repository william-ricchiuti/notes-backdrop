//! Markdown beyond wikilinks: standard links `[text](path.md)`, reference definitions
//! `[id]: path.md`, frontmatter `title:` and `aliases:`, and blanking out code so links
//! and tags inside it don't count.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;
use rustc_hash::FxHashMap as HashMap;

use super::super::kind::{is_note_name, note_stem};

/// Links found by path, already resolved to root-relative, "/"-separated keys without
/// the note extension.
#[derive(Debug, Default, PartialEq)]
pub struct PathLinks {
    /// Links that name a note file (`x.md`, `x.org`): a ghost when it is missing.
    pub hard: Vec<String>,
    /// Links without an extension (`[x](other)`): count only when a note answers.
    pub soft: Vec<String>,
}

impl PathLinks {
    pub fn len(&self) -> usize {
        self.hard.len() + self.soft.len()
    }
}

// The destination may hold one level of (parentheses), as in "Meeting%20(Q1).md".
static INLINE_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(!?)\[(?:[^\[\]]|\[[^\[\]]*\])*\]\([ \t]*(<[^<>\n]*>|(?:[^\s()<>]|\([^\s()<>]*\))+)(?:[ \t]+(?:"[^"\n]*"|'[^'\n]*'|\([^()\n]*\)))?[ \t]*\)"#)
        .expect("valid regex")
});
static REF_DEF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ ]{0,3}\[([^\]\n]+)\]:[ \t]*(<[^<>\n]*>|\S+)").expect("valid regex")
});
static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.\-]*:").expect("valid regex"));
static EXTENSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.[A-Za-z0-9]{1,8}$").expect("valid regex"));

/// Decodes `%XX` escapes (as UTF-8); anything malformed is kept as written.
pub fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|d| d as u8)
}

/// Resolves a link destination written in a note in folder `dir` (root-relative,
/// "/"-separated, "" at the root) to a root-relative key without the note extension.
/// `None` for URLs, anchors, links leaving the root and links to files that aren't notes.
/// The flag says whether the link named a note file (true) or had no extension (false).
pub fn resolve_link_path(dir: &str, dest: &str) -> Option<(String, bool)> {
    let dest = dest.trim();
    let dest = dest.strip_prefix('<').and_then(|d| d.strip_suffix('>')).unwrap_or(dest);
    if dest.starts_with("//") || SCHEME.is_match(dest) {
        return None;
    }
    let dest = dest.split(['#', '?']).next().unwrap_or("");
    let dest = percent_decode(dest);
    if dest.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    if !dest.starts_with('/') {
        parts.extend(dir.split('/').filter(|s| !s.is_empty()));
    }
    for seg in dest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    let last = parts.pop()?;
    let hard = if is_note_name(last) {
        true
    } else if EXTENSION.is_match(last) {
        return None;
    } else {
        false
    };
    let stem = note_stem(last);
    let mut key = parts.join("/");
    if !key.is_empty() {
        key.push('/');
    }
    key.push_str(stem);
    Some((key, hard))
}

/// Markdown links and reference definitions to notes, in order. Images are skipped.
pub fn extract_path_links(content: &str, dir: &str) -> PathLinks {
    let mut out = PathLinks::default();
    let mut push = |dest: &str| {
        if let Some((key, hard)) = resolve_link_path(dir, dest) {
            if hard { out.hard.push(key) } else { out.soft.push(key) }
        }
    };
    for m in INLINE_LINK.captures_iter(content) {
        if &m[1] != "!" {
            push(&m[2]);
        }
    }
    for m in REF_DEF.captures_iter(content) {
        // `[^1]: …` is a footnote, not a link.
        if !m[1].starts_with('^') {
            push(&m[2]);
        }
    }
    out
}

/// Where a fence (three or more backticks or tildes) starts on a line, after any
/// indentation, list markers and callout bars: "- ```", "1. ```", "> ```". Gives the byte
/// offset, the character and how many of it.
fn fence_at(line: &str) -> Option<(usize, u8, usize)> {
    let b = line.as_bytes();
    let blank = |i: usize| matches!(b.get(i), Some(b' ' | b'\t'));
    let mut i = 0;
    loop {
        match b.get(i)? {
            b' ' | b'\t' | b'>' => i += 1,
            b'-' | b'*' | b'+' if blank(i + 1) => i += 2,
            b'0'..=b'9' => {
                let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
                if digits > 9 || !matches!(b.get(i + digits), Some(b'.' | b')')) || !blank(i + digits + 1) {
                    return None;
                }
                i += digits + 2;
            }
            &c @ (b'`' | b'~') => {
                let run = b[i..].iter().take_while(|&&x| x == c).count();
                return (run >= 3).then_some((i, c, run));
            }
            _ => return None,
        }
    }
}

/// An open code block: its fence, and whether it sits in a callout or a list item, with
/// which it ends when it is never closed.
struct Fence {
    mark: u8,
    run: usize,
    quoted: bool,
    nested: bool,
}

/// The text with fenced code blocks and inline code spans replaced by spaces (newlines
/// kept), so links and tags inside code don't count.
pub fn blank_code(content: &str) -> Cow<'_, str> {
    if !content.contains('`') && !content.contains("~~~") {
        return Cow::Borrowed(content);
    }
    let mut out = String::with_capacity(content.len());
    // Properties are not code, whatever they hold.
    let body = split_frontmatter(content).map_or(0, |(_, body)| body);
    out.push_str(&content[..body]);
    let mut fence: Option<Fence> = None;
    for line in content[body..].split_inclusive('\n') {
        let found = fence_at(line);
        if let Some(f) = &fence {
            let closes = found.is_some_and(|(at, mark, run)| {
                mark == f.mark
                    && run >= f.run
                    && line[at + run..].trim().is_empty()
                    && line[..at].bytes().all(|c| matches!(c, b' ' | b'\t' | b'>'))
            });
            // The callout or list item is over, and the block with it.
            let left = (f.quoted && !line.trim_start_matches([' ', '\t']).starts_with('>'))
                || (f.nested && !line.starts_with([' ', '\t', '\r', '\n']));
            if closes {
                fence = None;
            }
            if closes || !left {
                out.push_str(&blank(line));
                continue;
            }
            fence = None;
        }
        match found {
            // A backtick after the fence means it is inline code: "```x```".
            Some((at, mark, run)) if mark == b'~' || !line[at + run..].contains('`') => {
                let quoted = line[..at].contains('>');
                let nested = !quoted && (line[..at].contains(|c| c != ' ') || at >= 4);
                fence = Some(Fence { mark, run, quoted, nested });
                out.push_str(&blank(line));
            }
            _ => out.push_str(&blank_inline_code(line)),
        }
    }
    Cow::Owned(out)
}

fn blank(s: &str) -> String {
    s.chars().map(|c| if c == '\n' || c == '\r' { c } else { ' ' }).collect()
}

/// Blanks `code` spans on one line: a run of n backticks up to the next run of exactly n.
fn blank_inline_code(line: &str) -> String {
    if !line.contains('`') {
        return line.to_string();
    }
    // Every run of backticks, and the next one as long: found once from the back, so a long
    // line of stray backticks isn't searched to its end for each of them.
    let b = line.as_bytes();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let n = b[i..].iter().take_while(|&&c| c == b'`').count();
        if n > 0 {
            runs.push((i, n));
        }
        i += n.max(1);
    }
    let mut closes: Vec<Option<usize>> = vec![None; runs.len()];
    let mut last: HashMap<usize, usize> = HashMap::default();
    for (r, &(_, n)) in runs.iter().enumerate().rev() {
        closes[r] = last.insert(n, r);
    }
    let mut out = String::with_capacity(line.len());
    let mut copied = 0;
    let mut r = 0;
    while r < runs.len() {
        if let Some(close) = closes[r] {
            let (start, end) = (runs[r].0, runs[close].0 + runs[close].1);
            out.push_str(&line[copied..start]);
            out.push_str(&" ".repeat(line[start..end].chars().count()));
            copied = end;
            r = close;
        }
        r += 1;
    }
    out.push_str(&line[copied..]);
    out
}

/// The YAML frontmatter between the leading `---` lines, if any, and where the body
/// after it starts.
pub fn split_frontmatter(content: &str) -> Option<(&str, usize)> {
    let rest = content.strip_prefix("---\n").or_else(|| content.strip_prefix("---\r\n"))?;
    let start = content.len() - rest.len();
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some((&rest[..offset], start + offset + line.len()));
        }
        offset += line.len();
    }
    None
}

/// Only the YAML of [`split_frontmatter`].
pub fn frontmatter(content: &str) -> Option<&str> {
    split_frontmatter(content).map(|(fm, _)| fm)
}

/// A frontmatter key's value: a scalar, a flow list `[a, b]` or a block list of `- a`
/// lines. Quotes are removed; empty items dropped.
pub fn fm_values(fm: &str, key: &str) -> Vec<String> {
    let lines: Vec<&str> = fm.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix(key).and_then(|r| r.strip_prefix(':')) else { continue };
        let rest = rest.trim();
        if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            return inner.split(',').map(unquote).filter(|s| !s.is_empty()).collect();
        }
        if !rest.is_empty() {
            let v = unquote(rest);
            return if v.is_empty() { Vec::new() } else { vec![v] };
        }
        return lines[i + 1..]
            .iter()
            .map_while(|l| l.trim_start().strip_prefix("- ").or_else(|| (l.trim() == "-").then_some("")))
            .map(unquote)
            .filter(|s| !s.is_empty())
            .collect();
    }
    Vec::new()
}

pub fn unquote(s: &str) -> String {
    let s = s.trim();
    let s = s
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')))
        .unwrap_or(s);
    s.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(content: &str, dir: &str) -> (Vec<String>, Vec<String>) {
        let l = extract_path_links(content, dir);
        (l.hard, l.soft)
    }

    #[test]
    fn inline_links_resolve_against_the_note_folder() {
        let (hard, soft) = links(
            "[a](b.md) [up](../c.md) [root](/d/e.md) [sp](<f g.md>) [enc](h%20i.md) \
             [anchor](j.md#sec) [q](k.md?x=1) [title](l.md \"T\") [noext](m) [org](n.org) [mk](o.markdown)",
            "x/y",
        );
        assert_eq!(hard, ["x/y/b", "x/c", "d/e", "x/y/f g", "x/y/h i", "x/y/j", "x/y/k", "x/y/l", "x/y/n", "x/y/o"]);
        assert_eq!(soft, ["x/y/m"]);
    }

    #[test]
    fn skips_images_urls_files_and_escapes() {
        let (hard, soft) = links(
            "![img](p.md) [web](https://x.com/a.md) [mail](mailto:a@b.c) [pdf](doc.pdf) \
             [png](pic.PNG) [anchor](#top) [out](../../z.md) [proto](//cdn/x.md) [ok](ok.md)",
            "a",
        );
        assert_eq!(hard, ["a/ok"]);
        assert!(soft.is_empty());
    }

    #[test]
    fn reference_definitions_but_not_footnotes() {
        let (hard, soft) = links("text [x]\n\n[x]: other.md \"Other\"\n[y]: <sub/y z.md>\n[^1]: note.md\n[w]: wiki\n", "");
        assert_eq!(hard, ["other", "sub/y z"]);
        assert_eq!(soft, ["wiki"]);
    }

    #[test]
    fn parentheses_in_the_destination() {
        let (hard, soft) = links("[a](Meeting%20(Q1).md) ([b](b.md)) [c](<Meeting (Q2).md> \"T\") [d](d(1).md \"T\") [e](C%23%20notes.md)", "");
        assert_eq!(hard, ["Meeting (Q1)", "b", "Meeting (Q2)", "d(1)", "C# notes"]);
        assert!(soft.is_empty());
    }

    #[test]
    fn nested_brackets_in_link_text() {
        assert_eq!(links("[see [this]](a.md)", "").0, ["a"]);
    }

    #[test]
    fn code_is_blanked() {
        let text = "a [x](x.md)\n```\n[y](y.md) #tag\n```\nb `[z](z.md)` c ``[[w]] ` `` [v](v.md)\n~~~md\n[[u]]\n~~~\n";
        let blanked = blank_code(text);
        assert_eq!(blanked.len(), text.len());
        assert_eq!(links(&blanked, "").0, ["x", "v"]);
        assert!(!blanked.contains("[[w]]") && !blanked.contains("[[u]]") && !blanked.contains("#tag"));
        // Fences inside list items, as Logseq writes them.
        let blanked = blank_code("- ```clojure\n  [[a]]\n  ```\n- [[b]]\n");
        assert!(!blanked.contains("[[a]]") && blanked.contains("[[b]]"));
        // An unclosed backtick is just text.
        assert_eq!(blank_code("a ` [b](b.md)"), "a ` [b](b.md)");
    }

    #[test]
    fn code_blocks_in_lists_and_callouts() {
        // Text, and which of the words in it must still be there.
        let rows: [(&str, &str, &[&str]); 14] = [
            ("list, 4 spaces", "- step\n    ```bash\n    if [[ -f x ]]; then #no\n    ```\n[[After]]", &["[[After]]"]),
            ("list, tab", "1. step\n\t```\n\t[[x]] #no\n\t```\n[[After]]", &["[[After]]"]),
            ("on the list line", "- ```\n  [[x]]\n  ```\n[[After]]", &["[[After]]"]),
            ("on a numbered line", "1. ```sh\n   [[a]]\n   ```\n[[After]] #tag", &["[[After]]", "#tag"]),
            ("on a numbered line with )", "12) ```\n    [[a]]\n    ```\n[[After]]", &["[[After]]"]),
            ("callout", "> [!note]\n> ```sh\n> [[ -f x ]] #no\n> ```\n> [[Inside]]\n[[After]]", &["[[Inside]]", "[[After]]"]),
            ("left open in a callout", "> ```\n> [[x]]\n\n[[After]]", &["[[After]]"]),
            ("left open in a list", "- a\n    ```\n    [[x]]\n\nBack [[After]]", &["[[After]]"]),
            ("left open, then another", "- ```\n  [[x]]\n- ```\n  [[y]]\n  ```\n- [[After]]", &["[[After]]"]),
            ("at the margin", "```\n[[x]]\n```\n[[After]]", &["[[After]]"]),
            ("left open at the margin", "```\n[[x]]\n\n[[y]]", &[]),
            ("other fence inside", "~~~\n```\n[[x]]\n```\n~~~\n[[After]]", &["[[After]]"]),
            ("longer fence", "````\n```\n[[x]]\n````\n[[After]]", &["[[After]]"]),
            ("CRLF", "- ```\r\n  [[x]]\r\n\r\n  ```\r\n[[After]]\r\n", &["[[After]]"]),
        ];
        for (name, text, kept) in rows {
            let blanked = blank_code(text);
            assert_eq!(blanked.lines().count(), text.lines().count(), "{name}");
            let left: Vec<&str> = blanked.split_whitespace().filter(|w| w.contains("[[") || w.contains('#')).collect();
            assert_eq!(left, kept, "{name}");
        }
    }

    #[test]
    fn frontmatter_is_not_code() {
        let text = "---\nfence: |\n  ```\ntags: [a]\n---\n#b `#c`\n";
        assert_eq!(blank_code(text), "---\nfence: |\n  ```\ntags: [a]\n---\n#b     \n");
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
        assert_eq!(percent_decode("caf%C3%A9"), "café");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn frontmatter_values() {
        let fm = frontmatter("---\ntitle: \"My Note\"\naliases: [one, 'two']\nalias:\n  - three\n  - \"four\"\nx: y\n---\nbody").unwrap();
        assert_eq!(fm_values(fm, "title"), ["My Note"]);
        assert_eq!(fm_values(fm, "aliases"), ["one", "two"]);
        assert_eq!(fm_values(fm, "alias"), ["three", "four"]);
        assert!(fm_values(fm, "missing").is_empty());
        assert!(frontmatter("no\n---\n").is_none());
        assert_eq!(frontmatter("---\r\na: 1\r\n---\r\n"), Some("a: 1\r\n"));
    }
}
