//! The translations (`core/locales/<code>.json`) against the code: every text the interface
//! translates has its English version, and the catalog keeps no text the code no longer shows.
//!
//! The texts are the literals given to the translating calls, in the three code bases:
//! - Rust (`core`, `ffi`, `cli`, `hook`, the Tauri shell): `tr!("…")`, `trn!(n, "…", "…")`,
//!   `tr_key!("…")`;
//! - Swift (the Mac app): `tr("…")` (an interpolation `\(x)` is the placeholder `{0}`, `{1}`…),
//!   `tr(n, one: "…", other: "…")`, `trKey("…")`;
//! - TypeScript (the Windows and Linux app): `t("…")`, `tn(n, "…", "…")`, `tk("…")`.
//!
//! A text built at run time (`tr(key: x)`, `t(label)`) is not read here: mark its literal where it
//! is written (`trKey`, `tk`, `tr_key!`).
//!
//! `cargo test -p mirador-core --test i18n_catalog -- --ignored --nocapture` also lists the
//! literals of the Swift and TypeScript code that look like French shown as it is: a help to find
//! what is left to translate, not a check.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the repository")
        .to_path_buf()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lang {
    Rust,
    Swift,
    Ts,
}

/// The code read, with the extensions of each language.
const SOURCES: &[(&str, Lang)] = &[
    ("core/src", Lang::Rust),
    ("ffi/src", Lang::Rust),
    ("cli/src", Lang::Rust),
    ("hook/src", Lang::Rust),
    ("apps/desktop/src-tauri/src", Lang::Rust),
    ("apps/macos/Sources/Mirador", Lang::Swift),
    ("apps/desktop/src", Lang::Ts),
];

/// The catalogs to check, by language code.
const CATALOGS: &[&str] = &["en"];

fn source_files() -> Vec<(PathBuf, Lang)> {
    fn walk(dir: &Path, lang: Lang, out: &mut Vec<(PathBuf, Lang)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, lang, out);
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let wanted = match lang {
                Lang::Rust => ext == "rs",
                Lang::Swift => ext == "swift",
                Lang::Ts => (ext == "ts" || ext == "tsx") && !path.ends_with("vite-env.d.ts"),
            };
            if wanted {
                out.push((path, lang));
            }
        }
    }
    let root = root();
    let mut out = Vec::new();
    for (dir, lang) in SOURCES {
        walk(&root.join(dir), *lang, &mut out);
    }
    out
}

// The scanner: comments and strings are skipped as each language writes them, calls are found by
// name, and their arguments split at the top-level commas.

/// A string literal, decoded: `text` is the key it gives (`None`: not a plain literal, such as a
/// template with `${}` or a multi-line string).
struct Literal {
    text: Option<String>,
    end: usize,
    /// The code inside the interpolations (Swift `\( )`, TypeScript `${ }`), to scan too.
    inner: Vec<(usize, usize)>,
}

/// One argument of a call: its label (Swift) and, when it is a single literal, its text.
struct Arg {
    label: Option<String>,
    literal: Option<String>,
    is_literal: bool,
}

/// A call found: its name (`tr!`, `tr`, `t`…), its arguments, where it is.
struct Call {
    name: String,
    args: Vec<Arg>,
    line: usize,
    /// From its name to its closing parenthesis, in bytes.
    span: std::ops::Range<usize>,
}

/// A literal found outside the translating calls (for the ignored report).
struct Loose {
    text: String,
    line: usize,
    at: usize,
    /// The call it is the first argument of (`Text`, `Button`…), if any.
    callee: Option<String>,
}

struct Scan<'a> {
    src: &'a [u8],
    lang: Lang,
    calls: Vec<Call>,
    loose: Vec<Loose>,
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

impl<'a> Scan<'a> {
    fn new(src: &'a str, lang: Lang) -> Self {
        Scan {
            src: src.as_bytes(),
            lang,
            calls: Vec::new(),
            loose: Vec::new(),
        }
    }

    fn line_at(&self, at: usize) -> usize {
        1 + self.src[..at.min(self.src.len())]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
    }

    fn starts(&self, at: usize, text: &str) -> bool {
        self.src[at.min(self.src.len())..].starts_with(text.as_bytes())
    }

    /// Past a comment starting at `at`, or `None` when none starts there.
    fn skip_comment(&self, at: usize) -> Option<usize> {
        if self.starts(at, "//") {
            let end = self.src[at..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(self.src.len(), |p| at + p);
            return Some(end);
        }
        if self.starts(at, "/*") {
            let nests = self.lang != Lang::Ts;
            let mut depth = 0usize;
            let mut i = at;
            while i < self.src.len() {
                if self.starts(i, "/*") && (nests || depth == 0) {
                    depth += 1;
                    i += 2;
                } else if self.starts(i, "*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        return Some(i);
                    }
                } else {
                    i += 1;
                }
            }
            return Some(self.src.len());
        }
        None
    }

    /// A string literal starting at `at`, or `None` when none starts there.
    fn string_at(&self, at: usize) -> Option<Literal> {
        let b = *self.src.get(at)?;
        match self.lang {
            Lang::Rust => {
                if b == b'"' {
                    return Some(self.quoted(at + 1, b'"', false));
                }
                if (b == b'r' || b == b'b') && (at == 0 || !is_ident(self.src[at - 1])) {
                    let mut i = at + 1;
                    if b == b'b' && self.src.get(i) == Some(&b'r') {
                        i += 1;
                    } else if b == b'b' {
                        return (self.src.get(i) == Some(&b'"'))
                            .then(|| self.quoted(i + 1, b'"', false));
                    }
                    let hashes = self.src[i..].iter().take_while(|&&c| c == b'#').count();
                    if self.src.get(i + hashes) == Some(&b'"') {
                        return Some(self.raw(i + hashes + 1, hashes));
                    }
                }
                None
            }
            Lang::Swift => {
                if b == b'#' {
                    let hashes = self.src[at..].iter().take_while(|&&c| c == b'#').count();
                    if self.src.get(at + hashes) == Some(&b'"') {
                        // Extended delimiters: read for their end only.
                        let close = format!("\"{}", "#".repeat(hashes));
                        let start = at + hashes + 1;
                        let end = find(self.src, start, close.as_bytes())
                            .map_or(self.src.len(), |p| p + close.len());
                        return Some(Literal {
                            text: None,
                            end,
                            inner: Vec::new(),
                        });
                    }
                    return None;
                }
                if self.starts(at, "\"\"\"") {
                    let end = find(self.src, at + 3, b"\"\"\"").map_or(self.src.len(), |p| p + 3);
                    return Some(Literal {
                        text: None,
                        end,
                        inner: Vec::new(),
                    });
                }
                (b == b'"').then(|| self.quoted(at + 1, b'"', true))
            }
            Lang::Ts => match b {
                b'"' | b'\'' => Some(self.quoted(at + 1, b, true)),
                b'`' => Some(self.template(at + 1)),
                _ => None,
            },
        }
    }

    /// A quoted string from `start` (after the quote). `one_line`: a newline ends it (Swift,
    /// TypeScript), so a stray quote spoils one line at most.
    fn quoted(&self, start: usize, quote: u8, one_line: bool) -> Literal {
        let mut text = Vec::new();
        let mut inner = Vec::new();
        let mut placeholders = 0usize;
        let mut i = start;
        while i < self.src.len() {
            let c = self.src[i];
            if c == quote {
                return Literal {
                    text: Some(String::from_utf8_lossy(&text).into_owned()),
                    end: i + 1,
                    inner,
                };
            }
            if c == b'\n' && one_line {
                break;
            }
            if c != b'\\' {
                text.push(c);
                i += 1;
                continue;
            }
            let Some(&e) = self.src.get(i + 1) else {
                break;
            };
            i += 2;
            match e {
                b'n' => text.push(b'\n'),
                b't' => text.push(b'\t'),
                b'r' => text.push(b'\r'),
                b'0' => text.push(0),
                b'\\' | b'"' | b'\'' | b'`' | b'$' => text.push(e),
                b'(' if self.lang == Lang::Swift => {
                    let end = self.balanced(i, b'(', b')');
                    inner.push((i, end.saturating_sub(1)));
                    text.extend_from_slice(format!("{{{placeholders}}}").as_bytes());
                    placeholders += 1;
                    i = end;
                }
                b'u' => {
                    let (ch, next) = self.unicode_escape(i);
                    let mut buf = [0u8; 4];
                    text.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    i = next;
                }
                b'x' => {
                    let hex = std::str::from_utf8(&self.src[i..(i + 2).min(self.src.len())])
                        .unwrap_or("");
                    if let Ok(v) = u8::from_str_radix(hex, 16) {
                        text.push(v);
                    }
                    i += 2;
                }
                b'\n' if self.lang == Lang::Rust => {
                    while i < self.src.len() && self.src[i].is_ascii_whitespace() {
                        i += 1;
                    }
                }
                other => {
                    text.push(b'\\');
                    text.push(other);
                }
            }
        }
        Literal {
            text: None,
            end: i,
            inner,
        }
    }

    /// `\u{1F600}` (Rust, Swift, TypeScript) or `é` (TypeScript) from `at` (after the `u`).
    fn unicode_escape(&self, at: usize) -> (char, usize) {
        if self.src.get(at) == Some(&b'{') {
            let end = find(self.src, at, b"}").unwrap_or(at);
            let hex = std::str::from_utf8(&self.src[at + 1..end]).unwrap_or("");
            let ch = u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or('\u{FFFD}');
            return (ch, end + 1);
        }
        let hex = std::str::from_utf8(&self.src[at..(at + 4).min(self.src.len())]).unwrap_or("");
        let ch = u32::from_str_radix(hex, 16)
            .ok()
            .and_then(char::from_u32)
            .unwrap_or('\u{FFFD}');
        (ch, at + 4)
    }

    fn raw(&self, start: usize, hashes: usize) -> Literal {
        let close = format!("\"{}", "#".repeat(hashes));
        match find(self.src, start, close.as_bytes()) {
            Some(end) => Literal {
                text: Some(String::from_utf8_lossy(&self.src[start..end]).into_owned()),
                end: end + close.len(),
                inner: Vec::new(),
            },
            None => Literal {
                text: None,
                end: self.src.len(),
                inner: Vec::new(),
            },
        }
    }

    /// A TypeScript template: a literal when it has no `${}`.
    fn template(&self, start: usize) -> Literal {
        let mut text = Vec::new();
        let mut inner = Vec::new();
        let mut i = start;
        while i < self.src.len() {
            match self.src[i] {
                b'`' => {
                    return Literal {
                        text: inner
                            .is_empty()
                            .then(|| String::from_utf8_lossy(&text).into_owned()),
                        end: i + 1,
                        inner,
                    };
                }
                b'\\' => {
                    if let Some(&e) = self.src.get(i + 1) {
                        text.push(e);
                    }
                    i += 2;
                }
                b'$' if self.src.get(i + 1) == Some(&b'{') => {
                    let end = self.balanced(i + 2, b'{', b'}');
                    inner.push((i + 2, end.saturating_sub(1)));
                    i = end;
                }
                c => {
                    text.push(c);
                    i += 1;
                }
            }
        }
        Literal {
            text: None,
            end: i,
            inner,
        }
    }

    /// From `start` (after an opening bracket), past its closing one, strings and comments
    /// skipped.
    fn balanced(&self, start: usize, open: u8, close: u8) -> usize {
        let mut depth = 1usize;
        let mut i = start;
        while i < self.src.len() {
            if let Some(end) = self.skip_comment(i) {
                i = end;
                continue;
            }
            if let Some(lit) = self.string_at(i) {
                i = lit.end.max(i + 1);
                continue;
            }
            if self.lang == Lang::Rust
                && let Some(end) = self.char_literal(i)
            {
                i = end;
                continue;
            }
            let c = self.src[i];
            if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            i += 1;
        }
        self.src.len()
    }

    /// Past a Rust character literal (`'"'`, `'\''`) at `at`; `None` for a lifetime.
    fn char_literal(&self, at: usize) -> Option<usize> {
        if self.src.get(at) != Some(&b'\'') {
            return None;
        }
        let rest = &self.src[at + 1..];
        if rest.first() == Some(&b'\\') {
            let end = rest.iter().skip(2).position(|&b| b == b'\'')?;
            return Some(at + 1 + 2 + end + 1);
        }
        let len = std::str::from_utf8(&rest[..rest.len().min(4)])
            .ok()
            .or_else(|| {
                (1..4)
                    .rev()
                    .find_map(|n| std::str::from_utf8(&rest[..n.min(rest.len())]).ok())
            })
            .and_then(|s| s.chars().next())
            .map_or(1, char::len_utf8);
        (rest.get(len) == Some(&b'\'')).then_some(at + 1 + len + 1)
    }

    /// The translating calls of the language, by the name written before `(`.
    fn call_name(&self, ident: &str, bang: bool) -> bool {
        match self.lang {
            Lang::Rust => bang && matches!(ident, "tr" | "trn" | "trc" | "tr_key"),
            Lang::Swift => !bang && matches!(ident, "tr" | "trKey"),
            Lang::Ts => !bang && matches!(ident, "t" | "tn" | "tc" | "tk"),
        }
    }

    fn run(&mut self, start: usize, end: usize) {
        let mut i = start;
        let mut last_ident: Option<(String, usize)> = None;
        while i < end {
            if let Some(next) = self.skip_comment(i) {
                i = next;
                continue;
            }
            if let Some(lit) = self.string_at(i) {
                if let Some(text) = &lit.text {
                    let callee = last_ident
                        .as_ref()
                        .filter(|(_, at)| {
                            self.src[*at..i]
                                .iter()
                                .all(|b| b.is_ascii_whitespace() || *b == b'(')
                        })
                        .filter(|(_, at)| self.src[*at..i].contains(&b'('))
                        .map(|(name, _)| name.clone());
                    self.loose.push(Loose {
                        text: text.clone(),
                        line: self.line_at(i),
                        at: i,
                        callee,
                    });
                }
                for (a, b) in lit.inner.clone() {
                    self.run(a, b);
                }
                i = lit.end.max(i + 1);
                continue;
            }
            if self.lang == Lang::Rust
                && let Some(next) = self.char_literal(i)
            {
                i = next;
                continue;
            }
            let c = self.src[i];
            let boundary = i == 0 || !(is_ident(self.src[i - 1]) || self.src[i - 1] == b'.');
            if is_ident(c) && !c.is_ascii_digit() && boundary {
                let len = self.src[i..].iter().take_while(|&&b| is_ident(b)).count();
                let ident = String::from_utf8_lossy(&self.src[i..i + len]).into_owned();
                let mut j = i + len;
                let bang = self.src.get(j) == Some(&b'!');
                if bang {
                    j += 1;
                }
                if self.src.get(j) == Some(&b'(') && self.call_name(&ident, bang) {
                    let call = self.call(&ident, bang, j + 1, i);
                    self.calls.push(call);
                    // Inside: the arguments may hold other calls.
                    i = j + 1;
                    last_ident = None;
                    continue;
                }
                last_ident = Some((ident, i + len));
                i += len;
                continue;
            }
            if !c.is_ascii_whitespace() && c != b'(' {
                last_ident = None;
            }
            i += 1;
        }
    }

    fn call(&self, ident: &str, bang: bool, start: usize, at: usize) -> Call {
        let close = self.balanced(start, b'(', b')');
        let inside = start..close.saturating_sub(1);
        let mut args = Vec::new();
        let mut piece = inside.start;
        let mut i = inside.start;
        let mut depth = 0i32;
        while i <= inside.end {
            if i == inside.end {
                args.push(self.arg(piece, i));
                break;
            }
            if let Some(next) = self.skip_comment(i) {
                i = next;
                continue;
            }
            if let Some(lit) = self.string_at(i) {
                i = lit.end.max(i + 1);
                continue;
            }
            if self.lang == Lang::Rust
                && let Some(next) = self.char_literal(i)
            {
                i = next;
                continue;
            }
            match self.src[i] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b',' if depth == 0 => {
                    args.push(self.arg(piece, i));
                    piece = i + 1;
                }
                _ => {}
            }
            i += 1;
        }
        Call {
            name: format!("{ident}{}", if bang { "!" } else { "" }),
            args,
            line: self.line_at(at),
            span: at..close,
        }
    }

    fn arg(&self, start: usize, end: usize) -> Arg {
        let text = &self.src[start..end];
        let trimmed_start = start + text.iter().take_while(|b| b.is_ascii_whitespace()).count();
        let mut body = trimmed_start;
        let mut label = None;
        if self.lang == Lang::Swift {
            let len = self.src[body..end]
                .iter()
                .take_while(|&&b| is_ident(b))
                .count();
            let after = body + len;
            if len > 0
                && self.src.get(after) == Some(&b':')
                && self.src.get(after + 1) != Some(&b':')
            {
                label = Some(String::from_utf8_lossy(&self.src[body..after]).into_owned());
                body = after + 1;
                body += self.src[body..end]
                    .iter()
                    .take_while(|b| b.is_ascii_whitespace())
                    .count();
            }
        }
        let literal = self.string_at(body).filter(|lit| {
            self.src[lit.end.min(end)..end]
                .iter()
                .all(|b| b.is_ascii_whitespace())
                && lit.end <= end
        });
        Arg {
            label,
            is_literal: literal.is_some(),
            literal: literal.and_then(|lit| lit.text),
        }
    }
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| from + p)
}

/// A text the code translates, where it was found.
#[derive(Clone, Debug)]
struct Use {
    file: String,
    line: usize,
}

impl fmt::Display for Use {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

/// The keys a translating call gives: its texts, or with a context (`trc!`, `tc`,
/// `tr(…, context:)`) the text, U+0004, then the context. An error says why a text can't be read.
fn call_keys(call: &Call, lang: Lang) -> Result<Vec<String>, String> {
    let name = call.name.as_str();
    let unlabeled = || call.args.iter().filter(|a| a.label.is_none());
    let context = match (lang, name) {
        (Lang::Rust, "trc!") | (Lang::Ts, "tc") => Some((call.args.first(), call.args.get(1))),
        (Lang::Swift, "tr") => call
            .args
            .iter()
            .find(|a| a.label.as_deref() == Some("context"))
            .map(|c| (Some(c), unlabeled().next())),
        _ => None,
    };
    if let Some((context, text)) = context {
        return match (
            context.and_then(|c| c.literal.as_ref()),
            text.and_then(|t| t.literal.as_ref()),
        ) {
            (Some(context), Some(text)) => Ok(vec![format!("{text}\u{4}{context}")]),
            _ => Err("the text and its context must be literals".into()),
        };
    }
    let texts: Vec<&Arg> = match (lang, name) {
        (Lang::Rust, "tr!" | "tr_key!") | (Lang::Ts, "t" | "tk") | (Lang::Swift, "trKey") => {
            call.args.iter().take(1).collect()
        }
        (Lang::Rust, "trn!") | (Lang::Ts, "tn") => call.args.iter().skip(1).take(2).collect(),
        (Lang::Swift, "tr") => match call.args.first() {
            Some(first) if first.label.is_none() && first.is_literal => vec![first],
            // `tr(key: x)`: known at run time only.
            Some(first) if first.label.as_deref() == Some("key") => return Ok(Vec::new()),
            _ => call
                .args
                .iter()
                .filter(|a| matches!(a.label.as_deref(), Some("one" | "other")))
                .collect(),
        },
        _ => Vec::new(),
    };
    // `t(label)`: a text kept aside, marked with `tk` where it is written.
    let dynamic_allowed = lang == Lang::Ts && name == "t";
    if texts.is_empty() && !dynamic_allowed && name != "tr" {
        return Err("has no text".into());
    }
    let mut keys = Vec::new();
    for arg in texts {
        match &arg.literal {
            Some(text) => keys.push(text.clone()),
            None if arg.is_literal => {
                return Err("a multi-line or templated string, write it on one line".into());
            }
            None if dynamic_allowed => {}
            None => {
                return Err(
                    "the text must be a literal (mark a text kept aside with trKey, tk or tr_key!)"
                        .into(),
                );
            }
        }
    }
    Ok(keys)
}

/// Every key the code translates, and the calls whose texts could not be read.
fn keys_in_code() -> (BTreeMap<String, Vec<Use>>, Vec<String>) {
    let root = root();
    let mut keys: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    let mut unreadable = Vec::new();
    for (path, lang) in source_files() {
        let Ok(src) = std::fs::read_to_string(&path) else {
            continue;
        };
        let file = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string()
            .replace('\\', "/");
        // The helpers themselves are not uses.
        if file.ends_with("apps/desktop/src/i18n.ts")
            || file.ends_with("Sources/Mirador/System/Localization.swift")
        {
            continue;
        }
        let mut scan = Scan::new(&src, lang);
        scan.run(0, src.len());
        for call in scan.calls {
            match call_keys(&call, lang) {
                Ok(found) => {
                    for key in found {
                        keys.entry(key).or_default().push(Use {
                            file: file.clone(),
                            line: call.line,
                        });
                    }
                }
                Err(problem) => {
                    unreadable.push(format!("{file}:{} {}(…): {problem}", call.line, call.name))
                }
            }
        }
    }
    (keys, unreadable)
}

/// A catalog's entries in their order, duplicates kept.
fn catalog_entries(code: &str) -> Vec<(String, String)> {
    struct Entries(Vec<(String, String)>);
    impl<'de> serde::Deserialize<'de> for Entries {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct Visit;
            impl<'de> serde::de::Visitor<'de> for Visit {
                type Value = Entries;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("an object of French texts and their translations")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(
                    self,
                    mut map: A,
                ) -> Result<Entries, A::Error> {
                    let mut out = Vec::new();
                    while let Some(entry) = map.next_entry::<String, String>()? {
                        out.push(entry);
                    }
                    Ok(Entries(out))
                }
            }
            d.deserialize_map(Visit)
        }
    }
    let path = root().join("core/locales").join(format!("{code}.json"));
    let text = std::fs::read_to_string(&path).expect("the catalog");
    serde_json::from_str::<Entries>(&text)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .0
}

fn placeholders(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && after[digits..].starts_with('}') {
            out.insert(after[..digits].to_string());
        }
        rest = after;
    }
    out
}

/// A JSON line to paste in the catalog.
fn json_line(key: &str, value: &str) -> String {
    format!(
        "  {}: {},",
        serde_json::to_string(key).unwrap(),
        serde_json::to_string(value).unwrap()
    )
}

#[test]
fn every_text_has_its_translation_and_none_is_left_over() {
    let (keys, unreadable) = keys_in_code();
    let mut problems = Vec::new();
    for line in &unreadable {
        problems.push(line.clone());
    }
    for code in CATALOGS {
        let entries = catalog_entries(code);
        let mut seen = BTreeSet::new();
        let mut previous: Option<&str> = None;
        for (key, value) in &entries {
            if !seen.insert(key.as_str()) {
                problems.push(format!("{code}.json: « {key} » is there twice"));
            }
            if value.trim().is_empty() {
                problems.push(format!("{code}.json: « {key} » has no translation"));
            }
            if placeholders(key) != placeholders(value) {
                problems.push(format!(
                    "{code}.json: « {key} » and « {value} » do not hold the same placeholders"
                ));
            }
            if previous.is_some_and(|p| p > key.as_str()) {
                problems.push(format!(
                    "{code}.json: « {key} » is out of order (keys sorted by their bytes)"
                ));
            }
            previous = Some(key);
        }
        let missing: Vec<_> = keys.keys().filter(|k| !seen.contains(k.as_str())).collect();
        if !missing.is_empty() {
            let mut lines = vec![format!(
                "{code}.json misses {} texts (to translate, then sort):",
                missing.len()
            )];
            for key in missing {
                lines.push(format!("{}    // {}", json_line(key, ""), keys[key][0]));
            }
            problems.push(lines.join("\n"));
        }
        let unused: Vec<_> = entries
            .iter()
            .filter(|(k, _)| !keys.contains_key(k))
            .map(|(k, _)| k.as_str())
            .collect();
        if !unused.is_empty() {
            problems.push(format!(
                "{code}.json keeps {} texts the code no longer translates:\n  {}",
                unused.len(),
                unused.join("\n  ")
            ));
        }
    }
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

/// French letters and punctuation that English never writes.
fn looks_french(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c,
            'à' | 'â'
                | 'ç'
                | 'é'
                | 'è'
                | 'ê'
                | 'ë'
                | 'î'
                | 'ï'
                | 'ô'
                | 'ù'
                | 'û'
                | 'ü'
                | 'œ'
                | 'À'
                | 'Â'
                | 'Ç'
                | 'É'
                | 'È'
                | 'Ê'
                | 'Î'
                | 'Ô'
                | 'Œ'
                | '«'
                | '»'
                | '’'
        )
    })
}

/// SwiftUI's views and modifiers that show a literal as it is (a `LocalizedStringKey` Mirador
/// has no table for).
const SWIFT_SHOWN: &[&str] = &[
    "Text",
    "Button",
    "Label",
    "Toggle",
    "Section",
    "Picker",
    "Menu",
    "TextField",
    "SecureField",
    "LabeledContent",
    "help",
    "navigationTitle",
    "alert",
    "confirmationDialog",
    "accessibilityLabel",
    "accessibilityHint",
    "ContentUnavailableView",
];

#[test]
#[ignore = "a report to find what is left to translate, run with --ignored --nocapture"]
fn report_literals_that_look_shown_untranslated() {
    let root = root();
    let mut lines = Vec::new();
    for (path, lang) in source_files() {
        if lang == Lang::Rust {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(&path) else {
            continue;
        };
        let file = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string()
            .replace('\\', "/");
        let mut scan = Scan::new(&src, lang);
        scan.run(0, src.len());
        for loose in &scan.loose {
            if scan.calls.iter().any(|c| c.span.contains(&loose.at)) {
                continue;
            }
            let shown = loose
                .callee
                .as_deref()
                .is_some_and(|c| SWIFT_SHOWN.contains(&c))
                && lang == Lang::Swift
                && loose.text.chars().any(char::is_alphabetic);
            if shown || looks_french(&loose.text) {
                lines.push(format!("{file}:{}  {:?}", loose.line, loose.text));
            }
        }
        if lang == Lang::Ts && file.ends_with(".tsx") {
            // JSX text: words between a `>` and a `<` on one line.
            for (n, line) in src.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") || trimmed.starts_with('*') {
                    continue;
                }
                for piece in line.split('>').skip(1) {
                    let text = piece.split('<').next().unwrap_or("");
                    let words = text.trim();
                    if piece.contains('<')
                        && !words.is_empty()
                        && !words.contains(['{', '}', '=', ';', '(', ')', '&', '|'])
                        && words.chars().filter(|c| c.is_alphabetic()).count() >= 2
                    {
                        lines.push(format!("{file}:{}  JSX {:?}", n + 1, words));
                    }
                }
            }
        }
    }
    println!("{} literals look shown untranslated:", lines.len());
    for line in &lines {
        println!("{line}");
    }
}

#[test]
fn the_scanner_reads_each_language() {
    let swift = r#"
        Text(tr("Autoriser"))  // tr("en commentaire")
        let a = tr("Autorisation à donner dans \(app.name(of: "x")).")
        let b = tr(count, one: "\(count) demande", other: "\(count) demandes")
        let c = tr(key: title)
        let d = "\(tr("Imbriqué"))"
        let e = trKey("Général")
        Text("Laissé tel quel")
    "#;
    let mut scan = Scan::new(swift, Lang::Swift);
    scan.run(0, swift.len());
    let texts: Vec<_> = scan
        .calls
        .iter()
        .flat_map(|c| c.args.iter().filter_map(|a| a.literal.clone()))
        .collect();
    assert_eq!(
        texts,
        [
            "Autoriser",
            "Autorisation à donner dans {0}.",
            "{0} demande",
            "{0} demandes",
            "Imbriqué",
            "Général"
        ]
    );
    assert!(
        scan.loose
            .iter()
            .any(|l| l.text == "Laissé tel quel" && l.callee.as_deref() == Some("Text"))
    );

    let rust = r##"
        let quote = '"'; let life: &'static str = tr!("Non classé");
        let n = trn!(items.len(), "{0} demande", "{0} demandes", extra);
        let raw = tr!(r#"Dit « oui »"#);
        let s = include_str!("pas une clé");
        /* tr!("commenté") /* imbriqué */ tr!("toujours commenté") */
        let k = tr_key!("Gardé");
    "##;
    let mut scan = Scan::new(rust, Lang::Rust);
    scan.run(0, rust.len());
    let texts: Vec<_> = scan
        .calls
        .iter()
        .flat_map(|c| {
            let skip = usize::from(c.name == "trn!");
            c.args.iter().skip(skip).filter_map(|a| a.literal.clone())
        })
        .collect();
    assert_eq!(
        texts,
        [
            "Non classé",
            "{0} demande",
            "{0} demandes",
            "Dit « oui »",
            "Gardé"
        ]
    );

    let contexts = keys_of(
        r#"let u = tr("Annuler", context: "menu Édition")"#,
        Lang::Swift,
    );
    assert_eq!(contexts, ["Annuler\u{4}menu Édition"]);
    assert_eq!(
        keys_of(r#"const m = tc("menu Fenêtre", "Réduire");"#, Lang::Ts),
        ["Réduire\u{4}menu Fenêtre"]
    );
    assert_eq!(
        keys_of(r#"let u = trc!("menu Édition", "Annuler");"#, Lang::Rust),
        ["Annuler\u{4}menu Édition"]
    );

    let ts = r#"
        <button title={t("Ouvrir")}>{t('Autoriser')}</button>
        const label = tn(n, "{0} demande", "{0} demandes");
        const s = `${t("Dans un gabarit")} fin`;
        const dyn = t(label);
        const kept = [tk("Général")];
        const url = "https://exemple.fr"; // t("commenté")
    "#;
    let mut scan = Scan::new(ts, Lang::Ts);
    scan.run(0, ts.len());
    let texts: Vec<_> = scan
        .calls
        .iter()
        .flat_map(|c| {
            let skip = usize::from(c.name == "tn");
            c.args.iter().skip(skip).filter_map(|a| a.literal.clone())
        })
        .collect();
    assert_eq!(
        texts,
        [
            "Ouvrir",
            "Autoriser",
            "{0} demande",
            "{0} demandes",
            "Dans un gabarit",
            "Général"
        ]
    );
}

/// The keys `src` gives, as the check reads them (for the scanner's test).
fn keys_of(src: &str, lang: Lang) -> Vec<String> {
    let mut scan = Scan::new(src, lang);
    scan.run(0, src.len());
    scan.calls
        .iter()
        .flat_map(|call| call_keys(call, lang).expect("readable"))
        .collect()
}
