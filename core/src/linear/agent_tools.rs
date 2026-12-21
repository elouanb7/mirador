//! Linear's own MCP server, with which an agent reads an issue and answers in it. Mirador says
//! whether Claude Code has it and gives the command to add it: the user runs it, Mirador never
//! writes in Claude Code's configuration.

use serde_json::Value;
use std::path::Path;

/// Linear's MCP server (its docs, « MCP server »), for every project of the user's.
pub const CLAUDE_COMMAND: &str =
    "claude mcp add --transport http --scope user linear https://mcp.linear.app/mcp";

/// What having them changes, or how to get them.
pub fn label(installed: bool) -> String {
    if installed {
        tr!("Claude Code lit et met à jour les issues avec le serveur MCP de Linear.").to_string()
    } else {
        tr!("Claude Code n'a pas encore les outils de Linear : Claude ne peut pas lire l'issue. La commande se lance une fois dans un terminal, puis « /mcp » dans une session ouvre la connexion.").to_string()
    }
}

/// Whether Claude Code has Linear's tools everywhere: its user configuration names the server, or
/// the claude.ai account it is signed in with has Linear's connector. `state_file`:
/// `~/.claude.json`.
pub fn claude_has_linear(state_file: &Path) -> bool {
    std::fs::read(state_file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .is_some_and(|state| names_linear(&state))
}

fn names_linear(state: &Value) -> bool {
    let is_linear = |text: &str| text.to_lowercase().contains("linear");
    let server = state
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_some_and(|servers| {
            servers.iter().any(|(name, server)| {
                // Whatever it is called, by its address or its command's arguments.
                is_linear(name)
                    || server
                        .get("url")
                        .and_then(Value::as_str)
                        .is_some_and(|url| url.contains("linear.app"))
                    || server
                        .get("args")
                        .and_then(Value::as_array)
                        .is_some_and(|args| {
                            args.iter()
                                .filter_map(Value::as_str)
                                .any(|arg| arg.contains("linear.app"))
                        })
            })
        });
    let connector = state
        .get("claudeAiMcpEverConnected")
        .and_then(Value::as_array)
        .is_some_and(|names| names.iter().filter_map(Value::as_str).any(is_linear));
    server || connector
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn linear_s_server_is_found_under_any_name() {
        for state in [
            json!({"mcpServers": {"linear": {"type": "http", "url": "https://mcp.linear.app/mcp"}}}),
            json!({"mcpServers": {"issues": {"url": "https://mcp.linear.app/mcp"}}}),
            json!({"mcpServers": {"issues": {"command": "npx", "args": ["-y", "mcp-remote", "https://mcp.linear.app/sse"]}}}),
            json!({"claudeAiMcpEverConnected": ["claude.ai Gmail", "claude.ai Linear"]}),
        ] {
            assert!(names_linear(&state), "{state}");
        }
        for state in [
            json!({}),
            json!({"mcpServers": {"github": {"url": "https://api.githubcopilot.com/mcp"}}}),
            // One project's only: a session elsewhere does not have it.
            json!({"projects": {"/w/a": {"mcpServers": {"linear": {"url": "https://mcp.linear.app/mcp"}}}}}),
            json!({"claudeAiMcpEverConnected": ["claude.ai Gmail"]}),
        ] {
            assert!(!names_linear(&state), "{state}");
        }
        assert!(!claude_has_linear(Path::new("/nowhere/.claude.json")));
    }
}
