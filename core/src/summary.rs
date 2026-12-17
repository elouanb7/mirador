//! The short summary shown under a session that finished its turn.

use crate::util::truncate;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAX_SUMMARY_CHARS: usize = 280;
/// How much of the end of a transcript is read to find the last answer.
const TRANSCRIPT_TAIL_BYTES: u64 = 512 * 1024;
const CLOSING_MARKERS: [&str; 9] = [
    "fait",
    "à valider",
    "a valider",
    "suite",
    "done",
    "to validate",
    "to check",
    "to review",
    "next",
];

/// The closing "Fait — À valider — Suite" lines (or "Done — To check — Next") when Claude wrote
/// them, else the start of the message.
pub fn summarize(message: &str) -> Option<String> {
    let lines: Vec<&str> = message
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let closing: Vec<&str> = lines
        .iter()
        .rev()
        .take(3)
        .rev()
        .copied()
        .filter(|l| is_closing_line(l))
        .collect();
    if closing.len() >= 2 {
        let closing: Vec<String> = closing.into_iter().map(plain_line).collect();
        return Some(truncate(&closing.join("\n"), MAX_SUMMARY_CHARS * 2));
    }
    let body: Vec<String> = lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with('#') && !l.starts_with("```"))
        .take(3)
        .map(plain_line)
        .collect();
    Some(truncate(&body.join(" "), MAX_SUMMARY_CHARS))
}

/// A line as the lists show it, in plain text: no bullet in front, `**Fait**` → Fait,
/// `` `invoice.ts` `` → invoice.ts, `[la PR](url)` → la PR. The rest stays as Claude wrote it
/// (`a < b`, `snake_case`).
fn plain_line(line: &str) -> String {
    let mut line = line.trim();
    if let Some(rest) = ["- ", "* ", "• ", "> "]
        .iter()
        .find_map(|bullet| line.strip_prefix(bullet))
    {
        line = rest.trim_start();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        let link = tail
            .find("](")
            .filter(|&mid| !tail[1..mid].contains('['))
            .and_then(|mid| tail[mid..].find(')').map(|close| (mid, mid + close)));
        match link {
            Some((mid, close)) => {
                out.push_str(&tail[1..mid]);
                rest = &tail[close + 1..];
            }
            None => {
                out.push('[');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

fn is_closing_line(line: &str) -> bool {
    let bare = line
        .trim_start_matches(['-', '*', '•', ' '])
        .trim_start_matches("**")
        .to_lowercase();
    CLOSING_MARKERS.iter().any(|m| bare.starts_with(m))
}

/// Text of the last assistant message in a transcript (`.jsonl`), reading only its end.
pub fn last_assistant_text(transcript: &Path) -> Option<String> {
    let mut file = std::fs::File::open(transcript).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(TRANSCRIPT_TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    text.lines().rev().find_map(|line| {
        let entry: Value = serde_json::from_str(line).ok()?;
        if entry.get("type")?.as_str()? != "assistant" {
            return None;
        }
        let content = entry.get("message")?.get("content")?.as_array()?;
        let parts: Vec<&str> = content
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn keeps_the_closing_block() {
        let message = "J'ai fait des choses.\n\nFait — Export CSV ajouté.\nÀ valider — Le nom des colonnes.\nSuite — Les filtres.";
        assert_eq!(
            summarize(message).unwrap(),
            "Fait — Export CSV ajouté.\nÀ valider — Le nom des colonnes.\nSuite — Les filtres."
        );
    }

    #[test]
    fn keeps_the_closing_block_in_english() {
        let message = "Fixed the export.\n\nDone — CSV export added.\nTo check — The column names.\nNext — The filters.";
        assert_eq!(
            summarize(message).unwrap(),
            "Done — CSV export added.\nTo check — The column names.\nNext — The filters."
        );
    }

    #[test]
    fn leaves_markdown_out_of_the_closing_block() {
        let message = "Voilà.\n\n**Fait** — Export `csv` ajouté.\n- **À valider** — [la PR #40](https://github.com/o/r/pull/40), si `a < b`.\n**Suite** — Les filtres [à voir].";
        assert_eq!(
            summarize(message).unwrap(),
            "Fait — Export csv ajouté.\nÀ valider — la PR #40, si a < b.\nSuite — Les filtres [à voir]."
        );
    }

    #[test]
    fn leaves_markdown_out_of_the_start() {
        assert_eq!(
            summarize("## Bilan\n- Le bug venait de **`cache_key`**.\n* -5 % de tokens").unwrap(),
            "Le bug venait de cache_key. -5 % de tokens"
        );
    }

    #[test]
    fn falls_back_to_the_start() {
        assert_eq!(
            summarize("# Titre\nLe bug venait du cache.").unwrap(),
            "Le bug venait du cache."
        );
        assert_eq!(summarize("   \n"), None);
    }

    #[test]
    fn reads_the_last_assistant_text() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, r#"{{"type":"user","message":{{"content":"salut"}}}}"#).unwrap();
        writeln!(
            file,
            r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"premier"}}]}}}}"#
        )
        .unwrap();
        writeln!(file, r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","name":"Bash"}},{{"type":"text","text":"dernier"}}]}}}}"#).unwrap();
        writeln!(file, r#"{{"type":"system"}}"#).unwrap();
        assert_eq!(last_assistant_text(file.path()).unwrap(), "dernier");
    }
}
