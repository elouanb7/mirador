//! Terminal output. The words come from the core (`present`), shared with the apps.

use mirador_core::answer::questions;
use mirador_core::model::{Request, RequestKind, Session, Snapshot, TerminalDialog, Workspace};
use mirador_core::picker::cascade::Step;
use mirador_core::present::{self, ago, pending_count, request_words, rule_label, tilde};
use mirador_core::settings::{AllowButtonStyle, AppSettings, Appearance, NotchAppearance};
use mirador_core::tr;
use mirador_core::util::truncate;
use std::fmt::Write;

/// `tokens`: each session's tokens, worded by the running core (empty without it).
pub fn status(
    snapshot: &Snapshot,
    now: i64,
    live: bool,
    tokens: &std::collections::BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    if live {
        let _ = writeln!(
            out,
            "Mirador · {}\n",
            pending_count(snapshot.waiting_count())
        );
    }
    if snapshot.waiting_count() > 0 {
        let _ = writeln!(out, "{}", tr!("En attente"));
        for request in &snapshot.pending {
            out.push_str(&pending(snapshot, request, now));
        }
        for dialog in &snapshot.terminal_dialogs {
            out.push_str(&terminal_dialog(snapshot, dialog, now));
        }
        out.push('\n');
    }
    if snapshot.sessions.is_empty() {
        let _ = writeln!(out, "{}", tr!("Aucune session cette semaine."));
        return out;
    }
    let _ = writeln!(out, "Sessions");
    for session in &snapshot.sessions {
        let place = match session.entrypoint.as_deref() {
            Some("claude-vscode") => tr!("éditeur"),
            Some("cli") => "terminal",
            _ => "",
        };
        let _ = writeln!(
            out,
            "  {}  {}  {:<13} {}",
            pad(session.state.label(), 9),
            pad(&truncate(&label(snapshot, session), 56), 56),
            ago(now, session.last_activity_at),
            place
        );
        if let Some(summary) = &session.summary {
            for line in summary.lines().take(3) {
                let _ = writeln!(out, "             {}", truncate(line, 90));
            }
        }
        if let Some(tokens) = tokens.get(&session.session_id) {
            let _ = writeln!(out, "             {tokens}");
        }
    }
    out
}

fn label(snapshot: &Snapshot, session: &Session) -> String {
    present::session_label(
        Some(present::project_name(snapshot, session)),
        session.title.as_deref(),
    )
}

fn pending(snapshot: &Snapshot, request: &Request, now: i64) -> String {
    let mut out = String::new();
    let session = snapshot
        .session(&request.session_id)
        .map(|s| label(snapshot, s))
        .unwrap_or_else(|| present::unsorted().to_string());
    let agent = if request.agent_id.is_some() {
        format!(" · {}", tr!("sous-agent"))
    } else {
        String::new()
    };
    let id = request.id;
    let _ = writeln!(
        out,
        "  #{id:<4} {session}{agent} · {}",
        ago(now, request.received_at)
    );
    let words = request_words(request);
    let _ = writeln!(out, "        {}", words.sentence);
    if let Some(detail) = &words.detail {
        let _ = writeln!(out, "        {}", truncate(detail, 300));
    }
    match request.kind {
        RequestKind::Permission => {
            for (n, rule) in request.suggestions.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "        {}",
                    tr!("règle {0} : {1}", n + 1, rule_label(rule))
                );
            }
            let always = if request.suggestions.is_empty() {
                String::new()
            } else {
                format!(" · always {id}")
            };
            let _ = writeln!(
                out,
                "        → mirador allow {id}{always} · deny {id} · release {id}"
            );
        }
        RequestKind::Question => {
            for (qn, question) in questions(&request.tool_input).iter().enumerate() {
                let _ = writeln!(out, "        {}. {}", qn + 1, question.question);
                let options: Vec<String> = question
                    .options
                    .iter()
                    .enumerate()
                    .map(|(n, option)| format!("[{}] {}", n + 1, option.label))
                    .collect();
                let several = if question.multi_select {
                    format!(" {}", tr!("(plusieurs choix)"))
                } else {
                    String::new()
                };
                let _ = writeln!(out, "           {}{several}", options.join("   "));
            }
            let _ = writeln!(
                out,
                "        {}",
                tr!("→ mirador answer {0} <choix> · release {0}", id)
            );
        }
        RequestKind::Notice if request.in_editor => {
            let _ = writeln!(
                out,
                "        → {}",
                present::editor_prompt_label("").to_lowercase()
            );
        }
        RequestKind::Notice => {
            let _ = writeln!(out, "        {}", tr!("→ à voir dans l'éditeur"));
        }
    }
    out
}

/// A session Mirador runs, stopped on a screen of Claude Code: answered from the app only.
fn terminal_dialog(snapshot: &Snapshot, dialog: &TerminalDialog, now: i64) -> String {
    let mut out = String::new();
    let session = snapshot
        .session(&dialog.session_id)
        .map(|s| label(snapshot, s))
        .unwrap_or_else(|| present::unsorted().to_string());
    let _ = writeln!(out, "  terminal {session} · {}", ago(now, dialog.since));
    let _ = writeln!(out, "        {}", dialog.kind.title());
    for line in &dialog.prompt {
        let _ = writeln!(out, "        {}", truncate(line, 300));
    }
    let _ = writeln!(out, "        {}", tr!("→ à régler dans Mirador"));
    out
}

pub fn workspaces(list: &[Workspace], now: i64) -> String {
    if list.is_empty() {
        return format!(
            "{}\n",
            tr!("Aucun workspace. Pour en détecter : mirador workspaces detect")
        );
    }
    let mut out = String::new();
    for w in list {
        let mut status = present::workspace_status_label(w.status).to_lowercase();
        if w.pinned {
            status = tr!("{0}, épinglé", status);
        }
        let when = w.last_opened_at.map(|t| ago(now, t)).unwrap_or_default();
        let _ = writeln!(
            out,
            "  #{:<4} {}  {}  {}  {:<13} {}",
            w.id,
            pad(&truncate(&w.name, 28), 28),
            pad(&truncate(w.client.as_deref().unwrap_or("—"), 14), 14),
            pad(&status, 17),
            when,
            w.sources.join(", ")
        );
        if let Some(place) = w.code_workspace.as_ref().or(w.folders.first()) {
            let _ = writeln!(out, "        {}", tilde(&place.to_string_lossy()));
        }
        if w.folders.len() > 1 {
            let names = mirador_core::present::folder_names(w);
            let _ = writeln!(out, "        {}", tr!("dossiers : {0}", names.join(", ")));
        }
        if !w.tags.is_empty() {
            let _ = writeln!(out, "        {}", tr!("tags : {0}", w.tags.join(", ")));
        }
        if let Some(description) = &w.description {
            let _ = writeln!(out, "        {}", truncate(description, 90));
        }
    }
    let _ = writeln!(
        out,
        "\n{}",
        tr!(
            "Épingler : mirador workspaces pin <n°>… · masquer : mirador workspaces hide <n°>… · afficher : mirador workspaces show <n°>… · tags : mirador workspaces tag <n°> <tag>…"
        )
    );
    out
}

fn pad(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(width - len))
    }
}

/// `mirador settings`.
pub fn settings(s: &AppSettings) -> String {
    let yes_no = |on: bool| if on { tr!("oui") } else { tr!("non") };
    let appearance = match s.appearance {
        Appearance::Auto => tr!("Auto"),
        Appearance::Light => tr!("Clair"),
        Appearance::Dark => tr!("Sombre"),
    };
    let notch_appearance = match s.notch_appearance {
        NotchAppearance::Dark => tr!("Sombre"),
        NotchAppearance::Light => tr!("Clair"),
        NotchAppearance::App => tr!("Comme l'app"),
    };
    let signal = match &s.signal_color {
        _ if s.follow_system_accent => tr!("Couleur d'accent du système").to_string(),
        None => tr!("Orange (par défaut)").to_string(),
        Some(hex) => mirador_core::palette::SWATCHES
            .iter()
            .find(|swatch| swatch.hex == hex)
            .map_or_else(
                || hex.clone(),
                |swatch| format!("{} ({hex})", mirador_core::i18n::translate(swatch.name)),
            ),
    };
    let button = match s.allow_button {
        AllowButtonStyle::Color => tr!("Couleur"),
        AllowButtonStyle::Ink => tr!("Encre"),
    };
    // The cascade's steps switched on, in order (Jev and the Haiku API also need a key,
    // read from the keychain by the app only).
    let steps: Vec<String> = [
        (Step::Apple, s.picker_apple),
        (Step::Jev, s.picker_jev),
        (Step::Haiku, s.picker_haiku),
        (Step::Ollama, s.picker_ollama),
    ]
    .into_iter()
    .filter(|(_, on)| *on)
    .map(|(step, _)| match step {
        Step::Ollama => format!("{} ({})", step.label(), s.ollama_model),
        _ => step.label().to_string(),
    })
    .collect();
    let picker = if steps.is_empty() {
        tr!("mots-clés seuls").to_string()
    } else {
        tr!("mots-clés, puis {0}", steps.join(", "))
    };
    let shortcut = if s.global_shortcut.is_empty() {
        tr!("aucun")
    } else {
        &s.global_shortcut
    };
    let rows = [
        (
            tr!("Monnaie"),
            s.currency
                .clone()
                .unwrap_or_else(|| tr!("Système ({0})", mirador_core::currency::system().code)),
        ),
        (tr!("Apparence"), appearance.to_string()),
        (tr!("Thème de l'encoche"), notch_appearance.to_string()),
        (tr!("Couleur du signal"), signal),
        (tr!("Bouton Autoriser"), button.to_string()),
        (
            tr!("Ouvrir l'encoche au survol"),
            tr!(
                "{0} (après {1} ms)",
                yes_no(s.notch_open_on_hover),
                s.notch_hover_delay_ms
            ),
        ),
        (
            tr!("Refermer l'encoche après une réponse"),
            tr!(
                "{0} (après {1} ms)",
                yes_no(s.notch_close_after_answer),
                s.notch_close_delay_ms
            ),
        ),
        (tr!("Son à l'arrivée"), yes_no(s.notch_sound).to_string()),
        (tr!("Demandes affichées"), s.notch_cards.to_string()),
        (tr!("Raccourci global"), shortcut.to_string()),
        (
            tr!("Éditeur"),
            mirador_core::editors::known(&s.editor).map_or_else(|| s.editor.clone(), |e| e.name),
        ),
        (tr!("Historique"), tr!("{0} jours", s.history_days)),
        (
            tr!("Ouvrir à la connexion"),
            yes_no(s.launch_at_login).to_string(),
        ),
        (
            tr!("Icône dans le Dock"),
            yes_no(s.show_in_dock).to_string(),
        ),
        (
            tr!("Icône dans la barre des menus"),
            yes_no(s.show_in_menu_bar).to_string(),
        ),
        (
            tr!("Mises à jour automatiques"),
            yes_no(s.check_for_updates).to_string(),
        ),
        (tr!("Choix du projet"), picker),
        (
            tr!("Dictée"),
            if s.dictation_review {
                tr!(
                    "{0}, relecture par Haiku (avec une clé Anthropic)",
                    s.dictation_engine.name()
                )
            } else {
                s.dictation_engine.name().to_string()
            },
        ),
    ];
    let mut out = String::new();
    for (label, value) in rows {
        let _ = writeln!(out, "{}  {value}", pad(label, 30));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_list_the_project_picker_steps_in_order() {
        let line = |s: &AppSettings| {
            settings(s)
                .lines()
                .find(|l| l.starts_with("Choix du projet"))
                .unwrap()
                .split_whitespace()
                .skip(3)
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            line(&AppSettings::default()),
            "mots-clés, puis Jev (TypeSafe), Claude Haiku"
        );
        let all = AppSettings {
            picker_apple: true,
            picker_ollama: true,
            ..AppSettings::default()
        };
        assert_eq!(
            line(&all),
            "mots-clés, puis Modèle d'Apple, Jev (TypeSafe), Claude Haiku, Ollama (llama3.2:3b)"
        );
        let none = AppSettings {
            picker_jev: false,
            picker_haiku: false,
            ..AppSettings::default()
        };
        assert_eq!(line(&none), "mots-clés seuls");
    }
}
