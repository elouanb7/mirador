//! What Claude wrote just before a request: the context of a question or a permission, read
//! from the session's transcript, so it can be answered from Mirador without opening the editor.

use crate::conversation::{ChatMessage, ChatRole};

/// Messages read back from the end of the transcript to find the context.
pub const CONTEXT_MESSAGES: usize = 40;

/// Characters kept, from the end: the last paragraphs are the ones the request follows.
const CONTEXT_CHARS: usize = 4_000;

/// Claude's texts after the user's last message and up to the request (`at`, ms), oldest first,
/// joined by a blank line; the tools Claude ran in between are skipped. `None` when Claude
/// wrote nothing in that turn.
pub fn context_of(messages: &[ChatMessage], at: i64) -> Option<String> {
    let mut texts: Vec<&str> = Vec::new();
    for message in messages.iter().rev() {
        // A line that does not tell its time counts as before the request.
        if message.at > at && at > 0 {
            continue;
        }
        match message.role {
            ChatRole::User => break,
            ChatRole::Assistant => {
                let text = message.text.trim();
                if !text.is_empty() {
                    texts.push(text);
                }
            }
            ChatRole::Tool => {}
        }
    }
    if texts.is_empty() {
        return None;
    }
    texts.reverse();
    Some(keep_end(&texts.join("\n\n"), CONTEXT_CHARS))
}

/// The last `max` characters of `text`, starting at a line when one is near, after « … ».
fn keep_end(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let tail: String = text.chars().skip(count - max).collect();
    let tail = match tail.find('\n') {
        Some(i) if i < max / 4 => &tail[i + 1..],
        _ => tail.as_str(),
    };
    format!("…\n{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: ChatRole, text: &str, at: i64) -> ChatMessage {
        ChatMessage {
            id: format!("{at}"),
            role,
            text: text.into(),
            detail: None,
            at,
            tool_use_id: None,
            output: None,
            output_error: false,
            diff: Vec::new(),
            added: 0,
            removed: 0,
            tool_name: None,
            tool_target: None,
            tool_description: None,
            tool_meta: None,
            images: Vec::new(),
            files: Vec::new(),
        }
    }

    #[test]
    fn keeps_claudes_texts_of_the_turn_and_skips_tools() {
        let messages = vec![
            message(ChatRole::Assistant, "Ancien tour.", 1),
            message(ChatRole::User, "Refais l'atelier.", 2),
            message(ChatRole::Assistant, "Je regarde les tuiles.", 3),
            message(ChatRole::Tool, "Read · tile.ts", 4),
            message(ChatRole::Assistant, "Deux familles de tuiles existent.", 5),
            message(ChatRole::Tool, "AskUserQuestion", 6),
            message(ChatRole::Assistant, "Après la question.", 9),
        ];
        assert_eq!(
            context_of(&messages, 6).as_deref(),
            Some("Je regarde les tuiles.\n\nDeux familles de tuiles existent.")
        );
    }

    #[test]
    fn nothing_when_claude_did_not_write() {
        let messages = vec![
            message(ChatRole::User, "Lance les tests.", 1),
            message(ChatRole::Tool, "Bash · cargo test", 2),
        ];
        assert_eq!(context_of(&messages, 3), None);
        assert_eq!(context_of(&[], 3), None);
    }

    #[test]
    fn long_contexts_keep_their_end() {
        let long = format!("{}\nfin du texte", "a".repeat(5_000));
        let messages = vec![message(ChatRole::Assistant, &long, 1)];
        let context = context_of(&messages, 2).unwrap();
        assert!(context.starts_with("…\n"));
        assert!(context.ends_with("fin du texte"));
        assert!(context.chars().count() <= CONTEXT_CHARS + 2);
    }
}
