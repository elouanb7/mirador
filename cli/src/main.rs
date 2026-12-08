//! `mirador`: runs the core and inspects it without the app.

mod render;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use mirador_core::answer::{Answer, questions};
use mirador_core::claude_settings;
use mirador_core::client::{self, ClientError};
use mirador_core::model::{Channel, WorkspaceStatus};
use mirador_core::protocol::{ClientMessage, ServerMessage};
use mirador_core::server::{Server, ServerConfig};
use mirador_core::settings::{self, AppSettings};
use mirador_core::store::Store;
use mirador_core::{paths, usage, util};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "mirador",
    version,
    about = "La tour de contrôle des sessions Claude Code, en ligne de commande."
)]
struct Cli {
    /// Adresse du socket de Mirador (par défaut celle de l'app, ou $MIRADOR_SOCKET).
    #[arg(long, global = true)]
    socket: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Fait tourner le cœur de Mirador : écoute les hooks de Claude Code.
    Serve,
    /// Les demandes en attente, et les sessions de la semaine.
    Status,
    /// Autorise une demande.
    Allow { id: i64 },
    /// Autorise et ajoute la règle proposée par Claude Code.
    Always {
        id: i64,
        /// Numéro de la règle proposée.
        #[arg(long, default_value_t = 1)]
        rule: usize,
    },
    /// Refuse une demande.
    Deny {
        id: i64,
        /// Ce que Claude lira.
        #[arg(long, short)]
        message: Option<String>,
    },
    /// Répond à une question de Claude : un choix par question, par numéro ou par libellé
    /// (« 1,3 » pour plusieurs choix).
    Answer { id: i64, choices: Vec<String> },
    /// Rend la demande à l'éditeur, sans décision.
    Release { id: i64 },
    /// Les workspaces détectés.
    Workspaces {
        #[command(subcommand)]
        action: Option<WorkspaceAction>,
    },
    /// Les dossiers de code où chercher des dépôts (par exemple ~/Code).
    ScanRoots {
        dirs: Vec<String>,
        /// Vide la liste.
        #[arg(long)]
        clear: bool,
    },
    /// Les hooks de Mirador dans un fichier de réglages de Claude Code.
    Hooks {
        #[command(subcommand)]
        action: HooksAction,
    },
    /// Les réglages de Mirador (ceux de l'app).
    Settings,
    /// L'usage du forfait, tel que la ligne d'état l'a relevé en dernier.
    Usage,
    /// Le projet que la barre ⌘K choisirait pour une demande (mots-clés, Jev, Haiku…), avec
    /// les clés de l'app lancée. Rien n'est lancé.
    Pick { text: Vec<String> },
}

#[derive(Subcommand)]
enum WorkspaceAction {
    /// Relit Cursor, VS Code, Claude Code et les dossiers de code.
    Detect,
    /// Valide des workspaces suggérés.
    Accept { ids: Vec<i64> },
    /// Masque des workspaces : leurs sessions vont au workspace qui les contient.
    #[command(alias = "ignore")]
    Hide { ids: Vec<i64> },
    /// Affiche de nouveau des workspaces masqués.
    Show { ids: Vec<i64> },
    /// Épingle des workspaces en tête de liste.
    Pin { ids: Vec<i64> },
    /// Désépingle des workspaces.
    Unpin { ids: Vec<i64> },
    /// Remplace les tags d'un workspace (« Freelance », « Perso ») ; sans tag, les retire.
    Tag { id: i64, tags: Vec<String> },
}

#[derive(Subcommand)]
enum HooksAction {
    /// Affiche le bloc `hooks` que Mirador ajoute.
    Print {
        #[arg(long)]
        hook: Option<PathBuf>,
    },
    /// Ajoute les hooks à un fichier de réglages, après une copie .bak.
    Install {
        /// Fichier visé, par exemple <projet>/.claude/settings.local.json.
        #[arg(long, conflicts_with = "user")]
        settings: Option<PathBuf>,
        /// Vise ~/.claude/settings.json : toutes les sessions.
        #[arg(long)]
        user: bool,
        /// Chemin de mirador-hook (par défaut, à côté de mirador).
        #[arg(long)]
        hook: Option<PathBuf>,
    },
    /// Retire les hooks de Mirador d'un fichier de réglages, après une copie .bak.
    Uninstall {
        #[arg(long, conflicts_with = "user")]
        settings: Option<PathBuf>,
        #[arg(long)]
        user: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    if let Err(error) = run(cli) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let address = cli.socket.clone().unwrap_or_else(paths::socket_address);
    match cli.command {
        Command::Serve => serve(address),
        Command::Status => status(&address),
        Command::Allow { id } => answer(&address, id, Answer::Allow),
        Command::Always { id, rule } => {
            let suggestion = rule
                .checked_sub(1)
                .ok_or_else(|| anyhow!("Les règles se comptent à partir de 1."))?;
            answer(&address, id, Answer::AllowAlways { suggestion })
        }
        Command::Deny { id, message } => answer(&address, id, Answer::Deny { message }),
        Command::Answer { id, choices } => answer_question(&address, id, &choices),
        Command::Release { id } => answer(&address, id, Answer::Release),
        Command::Workspaces { action } => workspaces(&address, action),
        Command::ScanRoots { dirs, clear } => scan_roots(&address, dirs, clear),
        Command::Hooks { action } => hooks(cli.socket.as_deref(), action),
        Command::Settings => show_settings(),
        Command::Usage => show_usage(),
        Command::Pick { text } => pick(&address, &text.join(" ")),
    }
}

/// Read from the base, Mirador running or not; defaults when there is no base yet.
fn show_settings() -> Result<()> {
    let db = paths::db_path();
    let current = if db.exists() {
        let store = Store::open_read_only(&db).context("lecture de la base")?;
        settings::load(&store)?
    } else {
        AppSettings::default()
    };
    print!("{}", render::settings(&current));
    Ok(())
}

/// Read from the base, Mirador running or not.
fn show_usage() -> Result<()> {
    let db = paths::db_path();
    let reading = if db.exists() {
        let store = Store::open_read_only(&db).context("lecture de la base")?;
        usage::load(&store)?
    } else {
        None
    };
    let now = util::now_ms();
    match reading.and_then(|r| usage::present(&r, now)) {
        Some(usage) => {
            for window in &usage.windows {
                println!("{} : {}", window.name, window.detail);
            }
            println!(
                "Relevé {}.",
                mirador_core::present::ago(now, usage.updated_at)
            );
        }
        None => println!(
            "Usage du forfait : rien de relevé. La ligne d'état de Mirador le reçoit des sessions du terminal (forfaits Pro, Max et Ultra)."
        ),
    }
    Ok(())
}

fn serve(address: String) -> Result<()> {
    let config = ServerConfig {
        address: address.clone(),
        ..ServerConfig::for_current_user()
    };
    let db = config.db_path.clone();
    let server = Server::bind(config)?;
    println!("Mirador écoute sur {address}");
    println!("Base : {}", db.display());
    println!("Ctrl-C pour arrêter.");
    server.run();
    Ok(())
}

fn pick(address: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        bail!("Une demande à classer : mirador pick \"corrige l'export PDF\"");
    }
    match request(
        address,
        &ClientMessage::PickProject {
            text: text.to_string(),
        },
    )? {
        ServerMessage::Text { text } => {
            print!("{text}");
            Ok(())
        }
        other => bail!("Réponse inattendue de Mirador : {other:?}"),
    }
}

fn request(address: &str, message: &ClientMessage) -> Result<ServerMessage> {
    match client::request(address, message) {
        Ok(ServerMessage::Error { message }) => bail!(message),
        Ok(reply) => Ok(reply),
        Err(ClientError::NotRunning(_)) => {
            bail!("Mirador n'est pas lancé. Pour le lancer : mirador serve")
        }
        Err(error) => Err(error.into()),
    }
}

fn status(address: &str) -> Result<()> {
    let now = util::now_ms();
    match client::request(address, &ClientMessage::Status) {
        Ok(ServerMessage::Status { snapshot }) => {
            let tokens = match client::request(address, &ClientMessage::Tokens) {
                Ok(ServerMessage::Tokens { sessions }) => sessions,
                _ => Default::default(),
            };
            print!("{}", render::status(&snapshot, now, true, &tokens));
            Ok(())
        }
        Ok(ServerMessage::Error { message }) => bail!(message),
        Ok(_) => bail!("Réponse inattendue de Mirador."),
        Err(ClientError::NotRunning(_)) => {
            println!("Mirador n'est pas lancé. Pour le lancer : mirador serve");
            let db = paths::db_path();
            if db.exists() {
                let store = Store::open_read_only(&db).context("lecture de la base")?;
                let mut snapshot = store.snapshot(now - 7 * 24 * 3600 * 1000)?;
                snapshot.pending.clear();
                // « Ponctuelle » rather than « Non classé », when the base knows it already.
                let _ = mirador_core::one_off::apply(&store, &mut snapshot, &paths::home());
                println!("\nDernier état connu :");
                print!(
                    "{}",
                    render::status(&snapshot, now, false, &Default::default())
                );
            }
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

fn answer(address: &str, id: i64, answer: Answer) -> Result<()> {
    let done = match &answer {
        Answer::Allow => "Autorisé.",
        Answer::AllowAlways { .. } => "Autorisé, et la règle est ajoutée.",
        Answer::Deny { .. } => "Refusé.",
        Answer::Answers { .. } => "Réponse envoyée.",
        Answer::Release => "Renvoyé à l'éditeur.",
    };
    request(
        address,
        &ClientMessage::Answer {
            request_id: id,
            answer,
            channel: Channel::Cli,
        },
    )?;
    println!("{done}");
    Ok(())
}

fn answer_question(address: &str, id: i64, choices: &[String]) -> Result<()> {
    let ServerMessage::Status { snapshot } = request(address, &ClientMessage::Status)? else {
        bail!("Réponse inattendue de Mirador.");
    };
    let pending = snapshot
        .pending
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| anyhow!("La demande n° {id} n'attend plus de réponse."))?;
    let asked = questions(&pending.tool_input);
    if asked.is_empty() {
        bail!("La demande n° {id} n'est pas une question.");
    }
    if choices.len() != asked.len() {
        bail!("Il faut un choix par question ({}).", asked.len());
    }
    let mut answers = BTreeMap::new();
    for (question, choice) in asked.iter().zip(choices) {
        let parts: Vec<&str> = if question.multi_select {
            choice
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect()
        } else {
            vec![choice.trim()]
        };
        let labels: Vec<String> = parts
            .iter()
            .map(|part| match part.parse::<usize>() {
                Ok(n) if n >= 1 && n <= question.options.len() => {
                    question.options[n - 1].label.clone()
                }
                _ => part.to_string(),
            })
            .collect();
        answers.insert(question.question.clone(), labels.join(", "));
    }
    answer(address, id, Answer::Answers { answers })
}

fn workspaces(address: &str, action: Option<WorkspaceAction>) -> Result<()> {
    let each = |ids: Vec<i64>, message: &dyn Fn(i64) -> ClientMessage| -> Result<()> {
        if ids.is_empty() {
            bail!("Il faut au moins un numéro de workspace.");
        }
        for id in ids {
            request(address, &message(id))?;
        }
        println!("Enregistré.");
        Ok(())
    };
    let status =
        |status: WorkspaceStatus| move |id| ClientMessage::SetWorkspaceStatus { id, status };
    let pinned = |pinned: bool| move |id| ClientMessage::SetWorkspacePinned { id, pinned };
    let reply = match action {
        Some(WorkspaceAction::Accept { ids }) | Some(WorkspaceAction::Show { ids }) => {
            return each(ids, &status(WorkspaceStatus::Validated));
        }
        Some(WorkspaceAction::Hide { ids }) => {
            return each(ids, &status(WorkspaceStatus::Ignored));
        }
        Some(WorkspaceAction::Pin { ids }) => return each(ids, &pinned(true)),
        Some(WorkspaceAction::Unpin { ids }) => return each(ids, &pinned(false)),
        Some(WorkspaceAction::Tag { id, tags }) => {
            request(address, &ClientMessage::SetWorkspaceTags { id, tags })?;
            println!("Enregistré.");
            return Ok(());
        }
        Some(WorkspaceAction::Detect) => request(address, &ClientMessage::Detect)?,
        None => {
            let ServerMessage::Status { snapshot } = request(address, &ClientMessage::Status)?
            else {
                bail!("Réponse inattendue de Mirador.");
            };
            ServerMessage::Workspaces {
                workspaces: snapshot.workspaces,
            }
        }
    };
    let ServerMessage::Workspaces { workspaces } = reply else {
        bail!("Réponse inattendue de Mirador.");
    };
    print!("{}", render::workspaces(&workspaces, util::now_ms()));
    Ok(())
}

fn scan_roots(address: &str, dirs: Vec<String>, clear: bool) -> Result<()> {
    let set = if clear {
        Some(Vec::new())
    } else if dirs.is_empty() {
        None
    } else {
        Some(dirs)
    };
    let ServerMessage::ScanRoots { roots } = request(address, &ClientMessage::ScanRoots { set })?
    else {
        bail!("Réponse inattendue de Mirador.");
    };
    if roots.is_empty() {
        println!("Aucun dossier de code. Exemple : mirador scan-roots ~/Code");
    } else {
        for root in roots {
            println!("{root}");
        }
    }
    Ok(())
}

fn hooks(socket: Option<&str>, action: HooksAction) -> Result<()> {
    let default_hook = || -> Result<PathBuf> {
        let exe = std::env::current_exe().context("chemin de mirador")?;
        Ok(exe.with_file_name(format!("mirador-hook{}", std::env::consts::EXE_SUFFIX)))
    };
    let target = |settings: Option<PathBuf>, user: bool| -> Result<PathBuf> {
        match (settings, user) {
            (Some(path), _) => Ok(path),
            (None, true) => Ok(paths::claude_user_settings()),
            (None, false) => bail!(
                "Fichier à préciser : --settings <fichier>, ou --user pour ~/.claude/settings.json."
            ),
        }
    };
    match action {
        HooksAction::Print { hook } => {
            let command =
                claude_settings::hook_command(&hook.map_or_else(default_hook, Ok)?, socket);
            let block = serde_json::json!({"hooks": claude_settings::hooks_block(&command)});
            println!("{}", serde_json::to_string_pretty(&block)?);
        }
        HooksAction::Install {
            settings,
            user,
            hook,
        } => {
            let path = target(settings, user)?;
            let hook = hook.map_or_else(default_hook, Ok)?;
            if !hook.exists() {
                bail!("mirador-hook introuvable : {}", hook.display());
            }
            let mut value = claude_settings::read(&path)
                .with_context(|| format!("lecture de {}", path.display()))?;
            claude_settings::install(&mut value, &claude_settings::hook_command(&hook, socket));
            let backup = claude_settings::write_with_backup(&path, &value)?;
            println!("Hooks de Mirador ajoutés à {}.", path.display());
            if let Some(backup) = backup {
                println!("Copie de l'ancien fichier : {}", backup.display());
            }
        }
        HooksAction::Uninstall { settings, user } => {
            let path = target(settings, user)?;
            let mut value = claude_settings::read(&path)
                .with_context(|| format!("lecture de {}", path.display()))?;
            let removed = claude_settings::uninstall(&mut value);
            if removed == 0 {
                println!("Aucun hook de Mirador dans {}.", path.display());
                return Ok(());
            }
            let backup = claude_settings::write_with_backup(&path, &value)?;
            println!("{removed} hooks de Mirador retirés de {}.", path.display());
            if let Some(backup) = backup {
                println!("Copie de l'ancien fichier : {}", backup.display());
            }
        }
    }
    Ok(())
}
