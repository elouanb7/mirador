//! « Mode API » : a session started in Mirador is paid by the user's Claude subscription, or by
//! one of their API keys, Anthropic's or another provider's. It stays the user's own interactive
//! `claude`; only its environment says which key and which address it uses.
//!
//! - The subscription is the default. A key pays only for a session the user launched with it,
//!   or once they chose it as « Compte par défaut » (Réglages › Clés API).
//! - The key goes in the process's environment, given to the keeper on its stdin: never on a
//!   command line, in a file or in a log.
//! - Only the key chosen leaves, and only to its provider, whatever the user's own Claude Code
//!   settings say (each case tried with claude 2.1.355 and a local server that logs what it gets):
//!   - Anthropic: `ANTHROPIC_API_KEY` would open a question in the terminal, so the key comes
//!     from `apiKeyHelper`, given with `--settings`, which wins over the user's and the
//!     project's files. The same settings empty what these files could set besides;
//!   - the others: `ANTHROPIC_AUTH_TOKEN` and `ANTHROPIC_BASE_URL`, as their own guides say,
//!     with `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST`: Claude Code then leaves out the keys,
//!     addresses and models of the settings files. Without it, a user's own `apiKeyHelper` or
//!     token would be sent to that provider.
//! - A resumed session keeps the account it was started with (`hosted::history`): its thread
//!   never moves to another bill in silence.
//!
//! Anthropic does not support Claude Code with the models of others
//! (https://code.claude.com/docs/en/llm-gateway); DeepSeek, Moonshot (Kimi), Meta, Z.ai and
//! OpenRouter each document it. OpenAI, Mistral and xAI have no address that speaks the Messages
//! API: their models come through OpenRouter. Guides read on 2026-12-22.

use crate::api_keys::Provider;
use crate::chat_tools::compose::{ModelOption, SessionChoice, models as claude_models};
use crate::hosted::Spawn;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub mod openrouter;

/// The account that is no key: the login of the user's `claude`.
pub const SUBSCRIPTION: &str = "subscription";

/// Where `apiKeyHelper` finds the key.
const KEY_VARIABLE: &str = "MIRADOR_SESSION_KEY";
/// Variables that would send a session elsewhere, or as someone else.
const FOREIGN_PREFIXES: [&str; 2] = ["ANTHROPIC_", "CLAUDE_CODE_USE_"];

/// What a provider's guide for Claude Code asks for.
struct Guide {
    base_url: &'static str,
    /// Its models: the id Claude Code is given (`[1m]`, for a window of a million tokens, is
    /// never sent), then the name. The first is the default.
    models: &'static [(&'static str, &'static str)],
    /// Behind the `sonnet` alias; `None`: the session's model.
    middle: Option<&'static str>,
    /// Behind `haiku` and for the subagents; `None`: the session's model.
    small: Option<&'static str>,
    more: &'static [(&'static str, &'static str)],
}

/// `None` for Anthropic (Claude Code's own ways) and for the keys that run no session.
fn guide(provider: Provider) -> Option<Guide> {
    Some(match provider {
        // https://api-docs.deepseek.com/quick_start/agent_integrations/claude_code
        Provider::DeepSeek => Guide {
            base_url: "https://api.deepseek.com/anthropic",
            models: &[
                ("deepseek-flash[1m]", "DeepSeek Flash"),
                ("deepseek-v4-pro[1m]", "DeepSeek V4 Pro"),
            ],
            middle: None,
            small: Some("deepseek-flash"),
            more: &[("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "786432")],
        },
        // https://platform.kimi.ai/docs/guide/agent-support
        Provider::Kimi => Guide {
            base_url: "https://api.moonshot.ai/anthropic",
            models: &[("kimi-k3[1m]", "Kimi K3")],
            middle: None,
            small: None,
            more: &[("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "1000000")],
        },
        // https://dev.meta.ai/docs
        Provider::Meta => Guide {
            base_url: "https://api.meta.ai",
            models: &[
                ("muse-wonder-1.0", "Muse Wonder 1.0"),
                ("muse-spark-1.3", "Muse Spark 1.3"),
                ("muse-ember-1.1", "Muse Ember 1.1"),
            ],
            middle: Some("muse-spark-1.3"),
            small: Some("muse-ember-1.1"),
            more: &[("ENABLE_TOOL_SEARCH", "true")],
        },
        // https://docs.z.ai/devpack/tool/claude
        Provider::Zai => Guide {
            base_url: "https://api.z.ai/api/anthropic",
            models: &[
                ("glm-5.4[1m]", "GLM-5.4"),
                ("glm-5.3-flash[1m]", "GLM-5.3 Flash"),
            ],
            middle: None,
            small: Some("glm-5.3-flash[1m]"),
            more: &[
                ("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "1000000"),
                ("API_TIMEOUT_MS", "3000000"),
            ],
        },
        // https://openrouter.ai/docs/guides/coding-agents/claude-code-integration
        Provider::OpenRouter => Guide {
            base_url: "https://openrouter.ai/api",
            // Those the user picked (`AppSettings::openrouter_models`).
            models: &[],
            middle: None,
            small: None,
            // « Must be an empty string », says the guide.
            more: &[("ANTHROPIC_API_KEY", "")],
        },
        _ => return None,
    })
}

/// The key that pays for a session, and the model it was started with. Kept with the session
/// (`hosted::history`): the key itself is not in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAccount {
    /// [`Provider::account`].
    pub provider: String,
    /// `None` for Anthropic left on Claude Code's own default.
    #[serde(default)]
    pub model: Option<String>,
    /// The model's window in tokens, when Claude Code has to be told (OpenRouter).
    #[serde(default)]
    pub context: Option<u64>,
}

/// The provider behind an account's id, when its key can run a session.
pub fn provider(id: &str) -> Option<Provider> {
    Provider::ALL
        .into_iter()
        .find(|p| p.runs_sessions() && p.account() == id)
}

/// The models offered with a provider's key.
pub fn models(provider: Provider, settings: &AppSettings) -> Vec<ModelOption> {
    match guide(provider) {
        _ if provider == Provider::OpenRouter => settings
            .openrouter_models
            .iter()
            .map(|model| ModelOption {
                alias: model.id.clone(),
                label: model.name.clone(),
                detail: String::new(),
            })
            .collect(),
        Some(guide) => guide
            .models
            .iter()
            .map(|(id, label)| ModelOption {
                alias: id.to_string(),
                label: label.to_string(),
                detail: String::new(),
            })
            .collect(),
        None if provider == Provider::Anthropic => claude_models(),
        None => Vec::new(),
    }
}

/// « Kimi K3 » for `kimi-k3`, as the conversations name it; `None` for a model of no guide.
pub fn model_name(id: &str) -> Option<&'static str> {
    let bare = |id: &str| id.strip_suffix("[1m]").unwrap_or(id).to_string();
    Provider::ALL
        .into_iter()
        .filter_map(guide)
        .flat_map(|guide| guide.models)
        .find(|(known, _)| bare(known) == bare(id))
        .map(|(_, name)| *name)
}

/// The key a new session is paid with: the one picked for it, else the default account of the
/// settings; `None`: the subscription. Errors are sentences.
pub fn chosen(
    choice: &SessionChoice,
    settings: &AppSettings,
) -> Result<Option<SessionAccount>, String> {
    let id = match (&choice.account, &settings.session_account) {
        (Some(id), _) | (None, Some(id)) => id.as_str(),
        (None, None) => return Ok(None),
    };
    if id == SUBSCRIPTION {
        return Ok(None);
    }
    let Some(provider) = provider(id) else {
        return Err(tr!("Compte inconnu : {0}", id));
    };
    let offered = models(provider, settings);
    let picked = choice
        .model
        .as_deref()
        .and_then(|model| offered.iter().find(|m| m.alias == model));
    let model = match provider {
        // Without a pick, Claude Code's own default.
        Provider::Anthropic => picked.map(|m| m.alias.clone()),
        _ => match picked.or(offered.first()) {
            Some(model) => Some(model.alias.clone()),
            None => {
                return Err(tr!(
                    "Aucun modèle {0} choisi : la liste est dans Réglages › Clés API.",
                    provider.name()
                ));
            }
        },
    };
    let context = settings
        .openrouter_models
        .iter()
        .find(|m| provider == Provider::OpenRouter && Some(&m.id) == model.as_ref())
        .map(|m| m.context);
    Ok(Some(SessionAccount {
        provider: id.to_string(),
        model,
        context,
    }))
}

impl SessionAccount {
    /// « DeepSeek ».
    pub fn provider_name(&self) -> &'static str {
        provider(&self.provider).map_or("API", Provider::name)
    }

    /// « API · DeepSeek ».
    pub fn label(&self) -> String {
        match provider(&self.provider) {
            Some(provider) => format!("API · {}", provider.name()),
            None => "API".to_string(),
        }
    }

    /// Makes `spawn` a session paid with `key`.
    pub fn pay(&self, spawn: &mut Spawn, key: &str) -> Result<(), String> {
        let Some(provider) = provider(&self.provider) else {
            return Err(tr!("Compte inconnu : {0}", self.provider));
        };
        spawn
            .env
            .retain(|(name, _)| !FOREIGN_PREFIXES.iter().any(|p| name.starts_with(p)));
        let mut set: Vec<(String, String)> = Vec::new();
        let mut add = |name: &str, value: &str| set.push((name.into(), value.into()));
        match guide(provider) {
            None => {
                add(KEY_VARIABLE, key);
                let options = ["--settings".to_string(), anthropic_settings()];
                spawn.args.splice(0..0, options);
            }
            Some(guide) => {
                let Some(model) = self.model.as_deref() else {
                    return Err(tr!("Compte inconnu : {0}", self.provider));
                };
                let middle = guide.middle.unwrap_or(model);
                let small = guide.small.unwrap_or(model);
                add("CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST", "1");
                add("ANTHROPIC_BASE_URL", guide.base_url);
                add("ANTHROPIC_AUTH_TOKEN", key);
                add("ANTHROPIC_DEFAULT_OPUS_MODEL", model);
                add("ANTHROPIC_DEFAULT_FABLE_MODEL", model);
                add("ANTHROPIC_DEFAULT_SONNET_MODEL", middle);
                add("ANTHROPIC_DEFAULT_HAIKU_MODEL", small);
                add("CLAUDE_CODE_SUBAGENT_MODEL", small);
                if let Some(context) = self.context {
                    add("CLAUDE_CODE_MAX_CONTEXT_TOKENS", &context.to_string());
                }
                for (name, value) in guide.more {
                    add(name, value);
                }
                take_model(&mut spawn.args);
                let options = ["--model".to_string(), model.to_string()];
                spawn.args.splice(0..0, options);
            }
        }
        spawn
            .env
            .retain(|(name, _)| !set.iter().any(|(mine, _)| mine == name));
        spawn.env.extend(set);
        spawn.env.sort();
        Ok(())
    }
}

/// Takes `--model` and its value off the options (what follows `--` is the user's message).
fn take_model(args: &mut Vec<String>) {
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    if let Some(at) = args[..end].iter().position(|a| a == "--model") {
        args.drain(at..(at + 2).min(end));
    }
}

/// The settings that make Claude Code ask for the key and send it to Anthropic, whatever the
/// user's own files say. The key is not in them.
fn anthropic_settings() -> String {
    let helper = if cfg!(windows) {
        format!("powershell -NoProfile -Command \"$env:{KEY_VARIABLE}\"")
    } else {
        format!("printenv {KEY_VARIABLE}")
    };
    let mut env = serde_json::Map::new();
    env.insert("ANTHROPIC_BASE_URL".into(), ANTHROPIC_URL.into());
    for name in EMPTIED {
        env.insert(name.into(), "".into());
    }
    json!({ "apiKeyHelper": helper, "env": env }).to_string()
}

const ANTHROPIC_URL: &str = "https://api.anthropic.com";
/// What a user's settings may hold for another provider: its keys, its clouds, its models.
const EMPTIED: [&str; 13] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_CUSTOM_HEADERS",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_VERTEX",
];

#[cfg(test)]
mod tests {
    use super::*;
    use openrouter::OpenRouterModel;
    use std::path::PathBuf;

    const KEY: &str = "secret-key";

    fn spawn(args: &[&str]) -> Spawn {
        Spawn {
            session_id: "0a1b".into(),
            program: PathBuf::from("/usr/local/bin/claude"),
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: PathBuf::from("/"),
            env: [
                ("ANTHROPIC_API_KEY", "the-user-own"),
                ("ANTHROPIC_MODEL", "their-model"),
                ("API_TIMEOUT_MS", "1"),
                ("CLAUDE_CODE_USE_BEDROCK", "1"),
                ("PATH", "/usr/bin"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .to_vec(),
            terminal: None,
        }
    }

    fn get<'a>(spawn: &'a Spawn, name: &str) -> Option<&'a str> {
        let mut found = spawn.env.iter().filter(|(k, _)| k == name);
        let value = found.next().map(|(_, v)| v.as_str());
        assert!(found.next().is_none(), "{name} twice");
        value
    }

    fn picked(account: &str, model: Option<&str>) -> SessionChoice {
        SessionChoice {
            account: Some(account.into()),
            model: model.map(Into::into),
            ..SessionChoice::default()
        }
    }

    #[test]
    fn the_subscription_unless_a_key_is_chosen() {
        let mut settings = AppSettings::default();
        assert_eq!(chosen(&SessionChoice::default(), &settings), Ok(None));
        settings.session_account = Some("deepseek".into());
        let default = chosen(&SessionChoice::default(), &settings)
            .unwrap()
            .unwrap();
        assert_eq!(default.provider, "deepseek");
        assert_eq!(default.model.as_deref(), Some("deepseek-flash[1m]"));
        assert_eq!(default.label(), "API · DeepSeek");
        // The subscription stays one pick away.
        assert_eq!(
            chosen(&picked(SUBSCRIPTION, Some("opus")), &settings),
            Ok(None)
        );
        let pro = chosen(&picked("deepseek", Some("deepseek-v4-pro[1m]")), &settings);
        assert_eq!(
            pro.unwrap().unwrap().model.as_deref(),
            Some("deepseek-v4-pro[1m]")
        );
        // A key that runs no session is no account.
        assert!(chosen(&picked("linear", None), &settings).is_err());
    }

    #[test]
    fn another_provider_gets_its_key_and_nothing_of_the_user() {
        for (id, url) in [
            ("deepseek", "https://api.deepseek.com/anthropic"),
            ("kimi", "https://api.moonshot.ai/anthropic"),
            ("meta", "https://api.meta.ai"),
            ("zai", "https://api.z.ai/api/anthropic"),
        ] {
            let account = chosen(&picked(id, None), &AppSettings::default())
                .unwrap()
                .unwrap();
            let mut spawn = spawn(&["--session-id", "0a1b", "--", "--model opus"]);
            account.pay(&mut spawn, KEY).unwrap();
            let model = account.model.clone().unwrap();
            assert_eq!(get(&spawn, "ANTHROPIC_BASE_URL"), Some(url));
            assert_eq!(get(&spawn, "ANTHROPIC_AUTH_TOKEN"), Some(KEY));
            assert_eq!(get(&spawn, "ANTHROPIC_DEFAULT_OPUS_MODEL"), Some(&*model));
            assert_eq!(
                get(&spawn, "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST"),
                Some("1")
            );
            for gone in [
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_MODEL",
                "CLAUDE_CODE_USE_BEDROCK",
            ] {
                assert_eq!(get(&spawn, gone), None, "{id}: {gone}");
            }
            assert_eq!(get(&spawn, "PATH"), Some("/usr/bin"));
            assert_eq!(
                spawn.args,
                [
                    "--model",
                    &model,
                    "--session-id",
                    "0a1b",
                    "--",
                    "--model opus"
                ]
            );
        }
        let zai = chosen(&picked("zai", None), &AppSettings::default());
        let mut slow = spawn(&[]);
        zai.unwrap().unwrap().pay(&mut slow, KEY).unwrap();
        assert_eq!(get(&slow, "API_TIMEOUT_MS"), Some("3000000"));
    }

    #[test]
    fn the_key_is_never_on_the_command_line() {
        for id in ["anthropic", "deepseek", "kimi", "meta", "zai"] {
            let account = chosen(&picked(id, None), &AppSettings::default());
            let mut spawn = spawn(&["--resume", "0a1b"]);
            account.unwrap().unwrap().pay(&mut spawn, KEY).unwrap();
            assert!(!spawn.args.iter().any(|arg| arg.contains(KEY)), "{id}");
            assert!(spawn.env.iter().any(|(_, value)| value == KEY), "{id}");
            assert!(spawn.args.ends_with(&["--resume".into(), "0a1b".into()]));
        }
    }

    #[test]
    fn anthropic_overrides_the_user_settings_and_keeps_the_aliases() {
        let account = chosen(
            &picked("anthropic", Some("sonnet")),
            &AppSettings::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(account.model.as_deref(), Some("sonnet"));
        let mut spawn = spawn(&["--session-id", "0a1b", "--model", "sonnet", "--", "Bonjour"]);
        account.pay(&mut spawn, KEY).unwrap();
        assert_eq!(get(&spawn, "ANTHROPIC_API_KEY"), None, "it would ask");
        assert_eq!(get(&spawn, KEY_VARIABLE), Some(KEY));
        assert_eq!(spawn.args[0], "--settings");
        let settings: serde_json::Value = serde_json::from_str(&spawn.args[1]).unwrap();
        assert!(
            settings["apiKeyHelper"]
                .as_str()
                .unwrap()
                .contains(KEY_VARIABLE)
        );
        assert_eq!(settings["env"]["ANTHROPIC_BASE_URL"], ANTHROPIC_URL);
        assert_eq!(settings["env"]["ANTHROPIC_AUTH_TOKEN"], "");
        assert_eq!(
            spawn.args[2..],
            ["--session-id", "0a1b", "--model", "sonnet", "--", "Bonjour"]
        );
    }

    /// What each account gives `claude`, as JSON, to try it against a local server:
    /// `cargo test -p mirador-core -- --ignored --nocapture print_what_claude_gets`.
    #[test]
    #[ignore]
    fn print_what_claude_gets() {
        let settings = AppSettings {
            openrouter_models: vec![OpenRouterModel {
                id: "x-ai/grok-4.7".into(),
                name: "Grok 4.7".into(),
                context: 256_000,
            }],
            ..AppSettings::default()
        };
        for id in ["anthropic", "deepseek", "kimi", "meta", "zai", "openrouter"] {
            let account = chosen(&picked(id, None), &settings).unwrap().unwrap();
            let mut spawn = spawn(&["--", "dis bonjour"]);
            account.pay(&mut spawn, KEY).unwrap();
            let env: std::collections::BTreeMap<_, _> = spawn.env.into_iter().collect();
            println!(
                "SPAWN {}",
                json!({"id": id, "args": spawn.args, "env": env})
            );
        }
    }

    #[test]
    fn openrouter_runs_the_models_the_user_picked() {
        let mut settings = AppSettings::default();
        assert!(
            chosen(&picked("openrouter", None), &settings)
                .unwrap_err()
                .contains("OpenRouter")
        );
        settings.openrouter_models = vec![
            OpenRouterModel {
                id: "mistralai/mistral-large-4-0".into(),
                name: "Mistral Large 4".into(),
                context: 262_144,
            },
            OpenRouterModel {
                id: "x-ai/grok-4.7".into(),
                name: "Grok 4.7".into(),
                context: 1_000_000,
            },
        ];
        let account = chosen(&picked("openrouter", None), &settings)
            .unwrap()
            .unwrap();
        assert_eq!(
            account.model.as_deref(),
            Some("mistralai/mistral-large-4-0")
        );
        let mut spawn = spawn(&["--model", "opus", "--resume", "0a1b"]);
        account.pay(&mut spawn, KEY).unwrap();
        assert_eq!(get(&spawn, "ANTHROPIC_API_KEY"), Some(""));
        assert_eq!(
            get(&spawn, "CLAUDE_CODE_MAX_CONTEXT_TOKENS"),
            Some("262144")
        );
        assert_eq!(
            get(&spawn, "CLAUDE_CODE_SUBAGENT_MODEL"),
            Some("mistralai/mistral-large-4-0"),
            "no other model is billed"
        );
        assert_eq!(
            spawn.args,
            ["--model", "mistralai/mistral-large-4-0", "--resume", "0a1b"]
        );
    }
}
