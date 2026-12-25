//! Per-note text rules: tags, wikilinks and the plain-text excerpt.
//!
//! These follow `extractTags`, `extractWikilinks` and `noteExcerpt` in the web version's
//! `parser.js`, including JavaScript's definitions of whitespace and string length, so the
//! two apps show the same graph. `parity/README.md` lists where they part.

use std::sync::LazyLock;

use regex::Regex;

use super::formats::markdown::split_frontmatter;
use super::scan::fold;

/// JavaScript's `\s`: WhiteSpace plus LineTerminator. Rust's `\s` differs (it includes
/// U+0085 and excludes U+FEFF), so every pattern that means `\s` uses this instead.
const JS_WS: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace("{WS}", JS_WS)).expect("valid regex")
}

// Obsidian reads `tags:` and `tag:`, in any case, as a [flow, list] (which may run over
// several lines), a block list (which may have blank lines in it) or plain text.
static TAGS_FLOW: LazyLock<Regex> = LazyLock::new(|| re(r"(?im)^tags?:[ \t]*\[([^\[\]]*)\]"));
static TAGS_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?im)^tags?:[ \t]*\r?\n((?:[ \t]*-[ \t]+[^{WS}][^\r\n]*(?:\r?\n|$)|[ \t]*\r?\n)+)")
});
static TAGS_STRING: LazyLock<Regex> = LazyLock::new(|| re(r"(?im)^tags?:[ \t]*([^{WS}\[][^\r\n]*)\r?$"));
// JS `.` stops at \r, \n, U+2028 and U+2029.
static BLOCK_ITEM: LazyLock<Regex> = LazyLock::new(|| re(r"\A[{WS}]*-[{WS}]+([^\r\n\x{2028}\x{2029}]+)"));
// Any letter or digit with its accents, emoji (and what joins and tints them), _, - and /.
static TAGS_INLINE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?:\A|[{WS}])#([\p{L}\p{M}\p{N}\p{Extended_Pictographic}\p{Emoji_Modifier}_/\-\x{200D}\x{FE0F}]+)")
});
static WIKILINK: LazyLock<Regex> = LazyLock::new(|| re(r"(!?)\[\[([^\[\]|#]+)(?:[|#][^\[\]]*)?\]\]"));
static NON_NOTE_EXT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\.(png|jpe?g|gif|webp|svg|bmp|avif|heic|pdf|mp3|mp4|m4a|wav|ogg|webm|mov|canvas|base|csv|zip)$")
});
static ANY_EXT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\.[a-z0-9]{1,6}$"));
// Excalidraw saves a drawing as "Name.excalidraw.md", which is a note, but it is linked as
// [[Name.excalidraw]]. Kept as a link; never shown when no note answers.
static EXCALIDRAW: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\.excalidraw$"));
static MD_EXT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\.md$"));

/// JavaScript's `String.prototype.trim`.
pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn is_js_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
        | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

/// Tags in order of first appearance: frontmatter flow list, block list or plain text,
/// then inline `#tags` in the body. Each tag once, whatever its case (Obsidian: #Project
/// is #project), in its first spelling. A tag of digits only is not one (#2024).
pub fn extract_tags(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut add = |t: &str| {
        let v: String = js_trim(t).chars().filter(|c| !matches!(c, '\'' | '"' | '#')).collect();
        if v.chars().all(char::is_numeric) {
            return;
        }
        let key = fold(&v);
        if !seen.contains(&key) {
            seen.push(key);
            out.push(v);
        }
    };
    let (fm, body) = split_frontmatter(content).map_or((None, 0), |(fm, body)| (Some(fm), body));
    if let Some(inner) = fm {
        let (flow, block) = (TAGS_FLOW.captures(inner), TAGS_BLOCK.captures(inner));
        if let Some(flow) = &flow {
            flow[1].split(',').for_each(&mut add);
        }
        if let Some(block) = &block {
            for line in split_lines(&block[1]) {
                if let Some(m) = BLOCK_ITEM.captures(line) {
                    add(&m[1]);
                }
            }
        }
        if flow.is_none()
            && block.is_none()
            && let Some(text) = TAGS_STRING.captures(inner)
        {
            // `null` and `~` are YAML's way to write "no value".
            let text = js_trim(&text[1]);
            if text != "~" && !text.eq_ignore_ascii_case("null") {
                text.split(|c| c == ',' || is_js_ws(c)).for_each(&mut add);
            }
        }
    }
    for m in TAGS_INLINE.captures_iter(&content[body..]) {
        add(&m[1]);
    }
    out
}

/// `str.split(/\r?\n/)`.
fn split_lines(s: &str) -> impl Iterator<Item = &str> {
    s.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l))
}

/// Whether an embedded name ends in a file type that isn't a note's. One without a letter
/// is part of the name: "Meeting 10.30", "v1.2".
fn is_other_file(target: &str) -> bool {
    ANY_EXT.find(target).is_some_and(|ext| ext.as_str().contains(|c: char| c.is_ascii_alphabetic()))
        && !MD_EXT.is_match(target)
        && !is_drawing(target)
}

/// An Excalidraw drawing, by the name links use for it.
pub(crate) fn is_drawing(target: &str) -> bool {
    EXCALIDRAW.is_match(target)
}

/// Wikilink targets that point at notes, in order, `.md` suffix removed. Links to
/// attachments (images, PDFs, audio...) and embeds of non-markdown files are skipped.
pub fn extract_wikilinks(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    for m in WIKILINK.captures_iter(content) {
        // In a table the alias bar is written "\|", so the target ends in "\".
        let target = js_trim(m[2].strip_suffix('\\').unwrap_or(&m[2]));
        if target.is_empty() || NON_NOTE_EXT.is_match(target) {
            continue;
        }
        if &m[1] == "!" && is_other_file(target) {
            continue;
        }
        out.push(MD_EXT.replace(target, "").into_owned());
    }
    out
}

static EX_FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)```.*?```"));
static EX_EMBED: LazyLock<Regex> = LazyLock::new(|| re(r"!\[\[[^\]]*\]\]"));
static EX_WIKI: LazyLock<Regex> = LazyLock::new(|| re(r"\[\[([^\]|#]+)(?:[|#]([^\]]*))?\]\]"));
static EX_MDLINK: LazyLock<Regex> = LazyLock::new(|| re(r"\[([^\]]*)\]\([^)]*\)"));
static EX_SYMBOLS: LazyLock<Regex> = LazyLock::new(|| re(r"[#>*_`~|\-]+"));
static EX_SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"[{WS}]+"));
static EX_TAIL_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[{WS}]+[^{WS}]*$"));

/// Plain-text excerpt for the "note of the hour" overlay: no frontmatter or code blocks,
/// links collapsed to their text, markdown symbols and whitespace squashed. Lengths are
/// counted in UTF-16 units, as JavaScript does.
pub fn note_excerpt(content: &str, max_length: usize) -> String {
    let text = &content[split_frontmatter(content).map_or(0, |(_, body)| body)..];
    let text = EX_FENCE.replace_all(text, " ");
    let text = EX_EMBED.replace_all(&text, " ");
    let text = EX_WIKI.replace_all(&text, |c: &regex::Captures| {
        match c.get(2).map(|m| m.as_str()) {
            Some(alias) if !alias.is_empty() => alias.to_string(),
            _ => c[1].to_string(),
        }
    });
    let text = EX_MDLINK.replace_all(&text, "$1");
    let text = EX_SYMBOLS.replace_all(&text, " ");
    let text = EX_SPACES.replace_all(&text, " ");
    let text = js_trim(&text);
    if utf16_len(text) <= max_length {
        return text.to_string();
    }
    let mut units = 0;
    let cut = text
        .char_indices()
        .find(|(_, c)| {
            units += c.len_utf16();
            units > max_length.saturating_sub(1)
        })
        .map_or(text.len(), |(i, _)| i);
    let head = EX_TAIL_WORD.replace(&text[..cut], "");
    format!("{head}…")
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_from_all_three_sources_in_order() {
        let note = "---\ntags: [alpha, \"beta\"]\n---\nbody #gamma and #alpha #nested/tag";
        assert_eq!(extract_tags(note), ["alpha", "beta", "gamma", "nested/tag"]);
        let block = "---\ntitle: x\ntags:\n  - one\n  - 'two'\n---\n#three";
        assert_eq!(extract_tags(block), ["one", "two", "three"]);
    }

    #[test]
    fn inline_tags_need_whitespace_before_hash() {
        assert_eq!(extract_tags("#a#b c#d #9x #e"), ["a", "9x", "e"]);
    }

    #[test]
    fn tags_as_obsidian_reads_them() {
        // The web version's cases (test/extract.test.js), and more.
        let rows: &[(&str, &[&str])] = &[
            ("x #caf\u{e9} #\u{65e5}\u{672c} #2024-review #2024 #y1984 #\u{fc}ber #projet-\u{e9}t\u{e9}", &["caf\u{e9}", "\u{65e5}\u{672c}", "2024-review", "y1984", "\u{fc}ber", "projet-\u{e9}t\u{e9}"]),
            ("#\u{1f331}/seed #\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940} #cafe\u{301} #\u{1f44d}\u{1f3fd}", &["\u{1f331}/seed", "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}", "cafe\u{301}", "\u{1f44d}\u{1f3fd}"]),
            ("#2024 a#b # c ## d", &[]),
            ("---\nTags: [a, b]\n---\n", &["a", "b"]),
            ("---\ntag: work\n---\n", &["work"]),
            ("---\ntags: work, home\n---\n#x", &["work", "home", "x"]),
            ("---\r\ntags: work home\r\nother: 1\r\n---\r\n", &["work", "home"]),
            ("---\ntags: [a,\n  b]\nother: 1\n---\n", &["a", "b"]),
            ("---\ntags:\n  - a\n\n  - b\nother: 1\n---\n", &["a", "b"]),
            ("---\ntags: null\n---\n#c", &["c"]),
            ("---\ntags: ~\n---\n", &[]),
            ("---\ntags:\nother: x\n---\n", &[]),
            // Empty properties, or a line that only starts with dashes, don't end or eat the text.
            ("---\n---\n#real\n---\n", &["real"]),
            ("---\ntags: [a]\n----\nb: 1\n---\n#c", &["a", "c"]),
            ("#Project #project #PROJECT/a", &["Project", "PROJECT/a"]),
        ];
        for (text, tags) in rows {
            assert_eq!(extract_tags(text), *tags, "{text}");
        }
    }

    #[test]
    fn crlf_frontmatter() {
        assert_eq!(extract_tags("---\r\ntags:\r\n  - x\r\n---\r\n#y"), ["x", "y"]);
    }

    #[test]
    fn wikilinks_skip_attachments_and_strip_md() {
        let note = "[[A]] [[B|alias]] [[C#Heading]] ![[pic.png]] [[doc.pdf]] ![[D.md]] ![[E.mov]] [[F.md]] ![[G]] [[ ]]";
        assert_eq!(extract_wikilinks(note), ["A", "B", "C", "D", "F", "G"]);
    }

    #[test]
    fn wikilinks_as_they_are_written() {
        let rows: &[(&str, &[&str])] = &[
            ("| [[Project Plan\\|the plan]] | ![[pic.png\\|100]] |", &["Project Plan"]),
            ("| [[Plan#Part\\|x]] |", &["Plan"]),
            ("![[Map.excalidraw]] [[Map.excalidraw|map]]", &["Map.excalidraw", "Map.excalidraw"]),
            ("![[Meeting 10.30]] ![[v1.2]] ![[a.mp3]] ![[b.xlsx]]", &["Meeting 10.30", "v1.2"]),
        ];
        for (text, links) in rows {
            assert_eq!(extract_wikilinks(text), *links, "{text}");
        }
    }

    #[test]
    fn excerpt_collapses_links_and_truncates() {
        let note = "---\na: 1\n---\n# Title\nSee [[Target|the alias]] and [[Other]] and [md](http://x).\n```\ncode\n```\nEnd";
        assert_eq!(note_excerpt(note, 220), "Title See the alias and Other and md. End");
        let long = "word ".repeat(100);
        let ex = note_excerpt(&long, 20);
        assert!(ex.ends_with('…') && utf16_len(&ex) <= 20, "{ex}");
    }
}
