//! What a shell line checks: which command its exit code speaks for.
//!
//! An agent rarely types the same line twice: it puts a correction and the check that follows
//! on one line (`python3 <<EOF … EOF`, then `npx eslint a.ts`), and rewrites the correction
//! each time. Measured on 361 failures of 73 transcripts: not one whole line came back. The
//! exit code is the last command's: that one is compared.
//!
//! This is no shell: quotes, parentheses, comments and here-documents are followed so as not
//! to cut inside them, and a line it cannot follow is compared whole.

/// These exit with an error to say « no »: not found, not the same. It is an answer.
const QUESTIONS: &[&str] = &[
    "grep", "egrep", "rg", "ls", "find", "test", "[", "[[", "which", "command", "diff", "cmp",
    "pgrep", "lsof",
];
/// After a `|`, they only read what a command printed, and the exit code is theirs.
const FILTERS: &[&str] = &["tail", "head", "grep", "egrep", "rg", "sed", "cat", "less"];
/// The end of a loop or a block: what it ran is not told by its last word.
const BLOCK_ENDS: &[&str] = &["done", "fi", "esac", "}", ")", "then", "else", "do"];

/// The command a line checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// As it was typed, without the `cd` before it.
    pub command: String,
    /// What tells two checks apart: the folder the line went to, and the command without its
    /// extra spaces and its `2>&1`.
    pub key: String,
}

/// `None` when the exit code of `line` tells neither a success nor a failure: a filter's
/// (`cargo test | tail`), or the answer to a question (`grep`).
pub fn check_of(line: &str) -> Option<Check> {
    let statements = statements(line);
    let last = statements.as_ref().and_then(|s| s.last().copied());
    let command = last
        .map(after_folder)
        .filter(|command| {
            let first = first_word(command);
            !first.is_empty() && !BLOCK_ENDS.contains(&first)
        })
        .unwrap_or(line.trim());
    if QUESTIONS.contains(&first_word(command)) || ends_in_a_filter(command) {
        return None;
    }
    let folder = statements
        .iter()
        .flatten()
        .rev()
        .find_map(|statement| folder_of(statement))
        .unwrap_or_default();
    let words = command.replace("2>&1", " ");
    let words: Vec<&str> = words.split_whitespace().collect();
    Some(Check {
        command: command.to_string(),
        key: format!("{folder}\n{}", words.join(" ")),
    })
}

fn first_word(command: &str) -> &str {
    command.split_whitespace().next().unwrap_or_default()
}

fn ends_in_a_filter(command: &str) -> bool {
    command.rsplit_once('|').is_some_and(|(start, filter)| {
        !start.ends_with('|')
            && !filter.contains([';', '&', '\n'])
            && FILTERS.contains(&first_word(filter))
    })
}

/// `cd a && make` is `make`, in `a`.
fn folder_of(statement: &str) -> Option<&str> {
    let target = statement.strip_prefix("cd ")?;
    Some(target.split("&&").next().unwrap_or(target).trim())
}

/// The statement without the `cd …` and the `NAME=value` it begins with.
fn after_folder(statement: &str) -> &str {
    let mut rest = statement;
    while let Some((before, after)) = rest.split_once("&&") {
        let before = before.trim();
        let names_a_value = !before.contains(char::is_whitespace)
            && before.split_once('=').is_some_and(|(name, _)| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
        if !before.starts_with("cd ") && !names_a_value {
            break;
        }
        rest = after.trim_start();
    }
    rest
}

/// The commands of a line, cut at `;` and at the ends of lines; each keeps its
/// here-documents. `None` when a quote or a here-document has no end.
fn statements(line: &str) -> Option<Vec<&str>> {
    let bytes = line.as_bytes();
    let mut statements = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut depth = 0usize;
    let mut documents: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if let Some(open) = quote {
            match byte {
                b'\\' if open == b'"' => at += 1,
                _ if byte == open => quote = None,
                _ => {}
            }
            at += 1;
            continue;
        }
        match byte {
            b'\\' => at += 1,
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b'#' if at == 0 || bytes[at - 1].is_ascii_whitespace() => {
                at = line_end(line, at);
                continue;
            }
            b'<' if line[at..].starts_with("<<<") => at += 2,
            b'<' if line[at..].starts_with("<<") => {
                if let Some((name, length)) = document_name(&line[at + 2..]) {
                    documents.push(name);
                    at += 2 + length;
                    continue;
                }
            }
            b'\n' => {
                for name in documents.drain(..) {
                    at = after_document(line, at, name)?;
                }
                if depth == 0 {
                    close(line, &mut start, at, &mut statements);
                }
            }
            b';' if depth == 0 => close(line, &mut start, at, &mut statements),
            _ => {}
        }
        at += 1;
    }
    if quote.is_some() || !documents.is_empty() {
        return None;
    }
    close(line, &mut start, line.len(), &mut statements);
    Some(statements)
}

/// Ends the statement begun at `start`, unless it goes on after `&&`, `||` or `|`.
fn close<'a>(line: &'a str, start: &mut usize, end: usize, statements: &mut Vec<&'a str>) {
    let statement = line[*start..end].trim();
    if statement.ends_with("&&") || statement.ends_with('|') {
        return;
    }
    if !statement.is_empty() {
        statements.push(statement);
    }
    *start = (end + 1).min(line.len());
}

/// The end of the line `at` is in: its `\n`, or the end of the text.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |end| at + end)
}

/// After `<<`: the here-document's end word, and the length read.
fn document_name(after: &str) -> Option<(&str, usize)> {
    let rest = after
        .strip_prefix('-')
        .unwrap_or(after)
        .trim_start_matches(' ');
    let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'));
    let word = quote.map_or(rest, |_| &rest[1..]);
    let length = word
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .unwrap_or(word.len());
    let name = &word[..length];
    let closing = usize::from(quote.is_some_and(|q| word[length..].starts_with(q)));
    let read = after.len() - word.len() + length + closing;
    (!name.is_empty()).then_some((name, read))
}

/// From the `\n` at `at`, the end of the here-document's last line (its end word).
fn after_document(text: &str, at: usize, name: &str) -> Option<usize> {
    let mut at = at;
    while at < text.len() {
        let end = line_end(text, at + 1);
        if text[at + 1..end].trim() == name {
            return Some(end);
        }
        at = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(line: &str) -> Option<String> {
        check_of(line).map(|check| check.command)
    }

    fn same(a: &str, b: &str) -> bool {
        check_of(a).unwrap().key == check_of(b).unwrap().key
    }

    #[test]
    fn a_line_is_known_by_its_last_command() {
        let corrected = |by: &str| {
            format!(
                "python3 - <<'EOF'\ns = open('a.ts').read(); s = s.replace('x', '{by}')\nEOF\nnpx eslint src/a.ts"
            )
        };
        assert_eq!(
            command(&corrected("y")).as_deref(),
            Some("npx eslint src/a.ts")
        );
        assert!(same(&corrected("y"), &corrected("it's")));
        assert!(same("npx  eslint src/a.ts 2>&1", &corrected("z")));
        assert!(!same("npx eslint src/b.ts", "npx eslint src/a.ts"));
        assert_eq!(
            command("npm run build; npm test").as_deref(),
            Some("npm test")
        );
    }

    #[test]
    fn a_folder_tells_two_checks_apart_and_is_not_quoted() {
        assert_eq!(
            command("cd web && CI=1 && npm test").as_deref(),
            Some("npm test")
        );
        assert!(same("cd web && npm test", "cd web\nnpm test"));
        assert!(!same("cd web && npm test", "cd api && npm test"));
    }

    #[test]
    fn nothing_is_cut_inside_quotes_parentheses_comments_or_documents() {
        for whole in [
            "node -e 'a(); b()'",
            "echo $(cd a; pwd)",
            "git commit -m \"un; \\\"deux\\\"\ntrois\"",
            "python3 - <<EOF\nprint(1); print(2)\nEOF",
            "make build &&\n  make test",
            "cat <<< 'a' | node run.mjs",
        ] {
            assert_eq!(command(whole).as_deref(), Some(whole), "{whole}");
        }
        assert_eq!(
            command("npm test # puis l'autre; rien").as_deref(),
            Some("npm test # puis l'autre; rien")
        );
        // Two documents on one line, the second with its end word indented.
        assert_eq!(
            command("paste <<A <<-'B'\n1; 2\nA\n3\n\tB\nnpm test").as_deref(),
            Some("npm test")
        );
    }

    #[test]
    fn what_it_cannot_follow_is_compared_whole() {
        for whole in [
            "echo 'sans fin; npm test",
            "cat <<EOF\nsans fin; npm test",
            "for f in a b; do node $f; done",
        ] {
            assert_eq!(command(whole).as_deref(), Some(whole), "{whole}");
        }
        assert_eq!(command("é; à\n\\").as_deref(), Some("\\"));
        assert_eq!(command("").as_deref(), Some(""));
    }

    #[test]
    fn an_answer_or_a_filters_exit_code_tells_nothing() {
        for line in [
            "cargo test 2>&1 | grep FAILED",
            "cargo test | tail -5",
            "npm run build; ls dist",
            "cd web && grep -rn total src",
            "test -f a.txt",
        ] {
            assert_eq!(command(line), None, "{line}");
        }
        assert!(command("make || tail log").is_some());
        assert!(command("cat a.txt | wc -l").is_some());
    }
}
