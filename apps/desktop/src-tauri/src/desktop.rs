//! The shell around the core: starts it, pushes its state to both windows, and keeps the tray
//! icon, the floating window, the global shortcut and the login item in step with it. Nothing
//! here answers a request: the floating window only shows them.

use crate::shortcut;
use crate::tray_icon::{self, Look};
use crate::views::{self, AppState, Platform};
use mirador_core::i18n::{self, Language};
use mirador_core::{present, tr};
use mirador_ffi as ffi;
use std::collections::HashSet;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Runtime, Theme, WebviewWindow,
};

pub const MAIN: &str = "main";
pub const FLOAT: &str = "float";
pub const STATE_EVENT: &str = "state";
pub const ARRIVED_EVENT: &str = "requests-arrived";
pub const COMMAND_BAR_EVENT: &str = "focus-command-bar";
/// Sent to the main window with a session id: its chat opens on that conversation.
pub const OPEN_CONVERSATION_EVENT: &str = "open-conversation";
/// Passed by the login item: start in the tray, without the window.
pub const BACKGROUND_ARG: &str = "--background";

/// Width of the floating window: the open notch (520) and room for its shadow.
const FLOAT_WIDTH: f64 = 544.0;
/// Gap between the top of the screen's work area and the floating window.
const FLOAT_TOP: f64 = 8.0;
/// « il y a 5 min » moves on: the state is pushed again at least this often.
const TICK: Duration = Duration::from_secs(30);

/// The core, and what the shell last applied from its state.
pub struct Mirador {
    pub core: Option<Arc<ffi::MiradorCore>>,
    pub start_error: Option<String>,
    refresh: Mutex<Option<Sender<()>>>,
    applied: Mutex<Applied>,
    tray: Mutex<Option<TrayParts>>,
    /// The session whose conversation the chat shows in the focused main window.
    focused: Mutex<Option<String>>,
}

#[derive(Default)]
struct Applied {
    /// Requests already seen: a new id brings the floating window up (unless the chat shows
    /// its conversation).
    known: HashSet<i64>,
    /// The floating window has requests to show (those of the focused conversation left out).
    float_waits: bool,
    shortcut: Option<String>,
    shortcut_error: Option<String>,
    /// The language `shortcut_error` is written in: a new one writes it again.
    language: Option<Language>,
    launch_at_login: Option<bool>,
    look: Option<Look>,
    appearance: Option<views::Appearance>,
}

struct TrayParts {
    icon: TrayIcon,
    open: MenuItem<tauri::Wry>,
    pending: MenuItem<tauri::Wry>,
    /// « Rechercher une mise à jour… », or « Installer la version … et relancer » once one is
    /// downloaded.
    update: MenuItem<tauri::Wry>,
    /// The version downloaded (`updates`), kept to write the item again in a new language.
    update_ready: Option<String>,
    quit: MenuItem<tauri::Wry>,
}

/// Tells the shell the core changed; called by the core from any thread.
struct Listener(Mutex<Sender<()>>);

impl ffi::CoreListener for Listener {
    fn state_changed(&self) {
        if let Ok(sender) = self.0.lock() {
            let _ = sender.send(());
        }
    }
}

impl Mirador {
    /// Starts the core, or keeps the reason it could not (another Mirador owns the socket).
    pub fn start() -> (Self, mpsc::Receiver<()>) {
        let (sender, receiver) = mpsc::channel();
        let listener = Arc::new(Listener(Mutex::new(sender.clone())));
        let (core, start_error) = match ffi::MiradorCore::start(listener) {
            Ok(core) => {
                // The sessions Mirador runs go on when it quits (Linux); those kept meanwhile
                // come back.
                crate::hosted::keep_sessions(&core);
                (Some(core), None)
            }
            Err(error) => (None, Some(error.to_string())),
        };
        let mirador = Self {
            core,
            start_error,
            refresh: Mutex::new(Some(sender)),
            applied: Mutex::new(Applied::default()),
            tray: Mutex::new(None),
            focused: Mutex::new(None),
        };
        (mirador, receiver)
    }

    /// The chat shows this session's conversation in the focused main window (`None`: no
    /// longer). A change pushes a new state: the floating window takes its requests out, or
    /// back in.
    pub fn set_focused_conversation(&self, session_id: Option<String>) {
        let changed = {
            let mut focused = self.focused.lock().unwrap_or_else(|e| e.into_inner());
            let changed = *focused != session_id;
            *focused = session_id;
            changed
        };
        if changed {
            self.request_refresh();
        }
    }

    fn focused_conversation(&self) -> Option<String> {
        self.focused.lock().ok().and_then(|f| f.clone())
    }

    /// Asks for a new state now (after an action the core does not announce).
    pub fn request_refresh(&self) {
        if let Some(sender) = self.refresh.lock().ok().and_then(|s| s.clone()) {
            let _ = sender.send(());
        }
    }

    /// Everything both windows draw.
    pub fn state(&self) -> AppState {
        let now = ffi::current_time_ms();
        let shortcut_error = self
            .applied
            .lock()
            .ok()
            .and_then(|a| a.shortcut_error.clone());
        let Some(core) = &self.core else {
            return AppState {
                language: ffi::interface_language(),
                start_error: self.start_error.clone(),
                snapshot: views::empty_snapshot(),
                focused_conversation: None,
                notch_pending_label: present::pending_count(0),
                workspaces: Vec::new(),
                settings: None,
                palettes: views::default_palettes(),
                editor_label: views::editor_label(mirador_core::editors::DEFAULT_EDITOR),
                shortcut_label: String::new(),
                shortcut_error: None,
                platform: Platform::current(),
                day_label: ffi::day_label(now),
                usage: None,
            };
        };
        let settings = core.settings().ok().map(views::settings);
        let snapshot = core
            .snapshot()
            .map(|s| views::snapshot(s, now))
            .unwrap_or_else(|_| views::empty_snapshot());
        let focused_conversation = self.focused_conversation();
        let notch_pending_label = match &focused_conversation {
            None => snapshot.pending_label.clone(),
            Some(_) => present::pending_count(
                float_requests(&snapshot, focused_conversation.as_deref()).count(),
            ),
        };
        AppState {
            language: ffi::interface_language(),
            start_error: None,
            snapshot,
            focused_conversation,
            notch_pending_label,
            workspaces: core
                .workspaces()
                .unwrap_or_default()
                .into_iter()
                .map(|w| views::workspace(w, now))
                .collect(),
            palettes: views::Palettes {
                light: views::palette(core.signal_palette(false)),
                dark: views::palette(core.signal_palette(true)),
                accent: Some((
                    views::palette(core.accent_palette(false)),
                    views::palette(core.accent_palette(true)),
                )),
            },
            editor_label: views::editor_label(
                settings
                    .as_ref()
                    .map_or(mirador_core::editors::DEFAULT_EDITOR, |s| s.editor.as_str()),
            ),
            shortcut_label: settings
                .as_ref()
                .map(|s| shortcut::label(&s.global_shortcut))
                .unwrap_or_default(),
            shortcut_error,
            settings,
            platform: Platform::current(),
            day_label: ffi::day_label(now),
            usage: core.usage().and_then(|usage| {
                views::usage(
                    usage
                        .windows
                        .into_iter()
                        .map(|w| views::UsageWindowView {
                            name: w.name,
                            used_percent: w.used_percent,
                            percent_label: w.percent_label,
                            reset_label: w.reset_label,
                            detail: w.detail,
                        })
                        .collect(),
                    usage.page_url,
                )
            }),
        }
    }
}

/// Pushes the state whenever the core changes, and every 30 s for the relative times.
pub fn spawn_refresher(app: AppHandle, receiver: mpsc::Receiver<()>) {
    std::thread::Builder::new()
        .name("mirador-refresh".into())
        .spawn(move || {
            // A change, or 30 s without one; the channel only closes when the app quits.
            while let Ok(()) | Err(RecvTimeoutError::Timeout) = receiver.recv_timeout(TICK) {
                // Several changes in a row (a hook and its answer): one state for all of them.
                std::thread::sleep(Duration::from_millis(25));
                while receiver.try_recv().is_ok() {}
                refresh(&app);
            }
        })
        .expect("the refresh thread starts");
}

/// The requests the floating window shows: all of them, but those of the conversation the chat
/// shows in the focused main window (answered there).
fn float_requests<'a>(
    snapshot: &'a views::CoreSnapshot,
    focused: Option<&'a str>,
) -> impl Iterator<Item = &'a views::RequestView> + 'a {
    snapshot
        .pending
        .iter()
        .filter(move |r| focused != Some(r.session_id.as_str()))
}

/// Builds the state, sends it to both windows, and applies what it changes outside them.
pub fn refresh(app: &AppHandle) {
    let mirador = app.state::<Mirador>();
    let state = mirador.state();
    let _ = app.emit(STATE_EVENT, &state);

    let focused = state.focused_conversation.as_deref();
    let shown: Vec<i64> = float_requests(&state.snapshot, focused)
        .map(|r| r.id)
        .collect();
    // A request of the focused conversation counts as seen: it does not bring the floating
    // window up later, when the chat moves on (as the Mac's notch plays no sound for it).
    let arrived: Vec<i64> = {
        let mut applied = mirador.applied.lock().unwrap_or_else(|e| e.into_inner());
        let arrived = shown
            .iter()
            .copied()
            .filter(|id| !applied.known.contains(id))
            .collect();
        applied.known = state.snapshot.pending.iter().map(|r| r.id).collect();
        applied.float_waits = !shown.is_empty();
        arrived
    };
    if !arrived.is_empty() {
        show_float(app);
        let _ = app.emit(ARRIVED_EVENT, &arrived);
    } else if shown.is_empty() {
        hide_float(app);
    }

    update_tray(&mirador, &state);
    if let Some(settings) = &state.settings {
        apply_settings(app, &mirador, settings);
    }
    show_editors(&mirador);
}

/// « Ramener l'éditeur quand une autorisation l'attend » : the core chose these requests (a
/// permission Claude Code shows in the editor) as they arrived; their session's editor comes to
/// the front, on its workspace. Only the window: the request stays as it is, nothing is
/// answered. Off the refresh thread: the editor may take a moment.
fn show_editors(mirador: &Mirador) {
    let Some(core) = mirador.core.clone() else {
        return;
    };
    for id in core.take_editor_raises() {
        let core = Arc::clone(&core);
        std::thread::spawn(move || {
            if let Err(error) = core.show_request_editor(id) {
                eprintln!("mirador: cannot bring the editor up for request {id}: {error}");
            }
        });
    }
}

// MARK: - Settings applied by the shell

fn apply_settings(app: &AppHandle, mirador: &Mirador, settings: &views::SettingsView) {
    // Each lock is taken alone, never inside another: the tray's click handler reads `applied`.
    let (appearance_changed, shortcut_changed, login_changed, language_changed) = {
        let mut applied = mirador.applied.lock().unwrap_or_else(|e| e.into_inner());
        let appearance = applied.appearance != Some(settings.appearance);
        let shortcut = applied.shortcut.as_deref() != Some(settings.global_shortcut.as_str());
        let login = applied.launch_at_login != Some(settings.launch_at_login);
        let language = applied.language != Some(i18n::current());
        applied.appearance = Some(settings.appearance);
        applied.shortcut = Some(settings.global_shortcut.clone());
        applied.launch_at_login = Some(settings.launch_at_login);
        applied.language = Some(i18n::current());
        // An error is written again in the new language.
        let rewrite = language && applied.shortcut_error.is_some();
        (appearance, shortcut || rewrite, login, language)
    };

    if language_changed {
        // Its title is read by screen readers: in the language of the moment.
        if let Some(float) = app.get_webview_window(FLOAT) {
            let _ = float.set_title(tr!("Mirador · demandes"));
        }
    }

    if appearance_changed {
        let theme = match settings.appearance {
            views::Appearance::Auto => None,
            views::Appearance::Light => Some(Theme::Light),
            views::Appearance::Dark => Some(Theme::Dark),
        };
        if let Some(main) = app.get_webview_window(MAIN) {
            let _ = main.set_theme(theme);
        }
    }

    if shortcut_changed {
        let error = register_shortcut(app, &settings.global_shortcut).err();
        let changed = {
            let mut applied = mirador.applied.lock().unwrap_or_else(|e| e.into_inner());
            let changed = applied.shortcut_error != error;
            applied.shortcut_error = error;
            changed
        };
        // The error (or its end) shows in Réglages.
        if changed {
            mirador.request_refresh();
        }
    }

    if login_changed {
        apply_launch_at_login(app, settings.launch_at_login);
    }

    if let Some(tray) = mirador.tray.lock().ok().as_ref().and_then(|t| t.as_ref()) {
        // Without a taskbar icon, the tray stays: Mirador needs one way back in.
        let _ = tray
            .icon
            .set_visible(settings.show_in_menu_bar || !settings.show_in_dock);
    }
}

/// Registers the global shortcut that opens the command bar. On a Mac this shell only runs for
/// development, and the Mac app owns the same shortcut: nothing is registered there.
fn register_shortcut(app: &AppHandle, stored: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    if stored.trim().is_empty() {
        return Ok(());
    }
    let label = shortcut::label(stored);
    let hot_key = shortcut::parse(stored)
        .and_then(|keys| keys.shortcut())
        .ok_or_else(|| tr!("Le raccourci {0} n’est pas reconnu sur ce système.", label))?;
    manager.register(hot_key).map_err(|_| {
        tr!(
            "Le raccourci {0} est déjà utilisé par une autre app. Un autre peut être choisi dans Réglages.",
            label
        )
    })
}

/// The global shortcut was pressed: the window, its command bar focused.
pub fn on_shortcut(app: &AppHandle) {
    show_main(app);
    let _ = app.emit_to(MAIN, COMMAND_BAR_EVENT, ());
}

pub(crate) fn apply_launch_at_login(app: &AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    if launcher.is_enabled().unwrap_or(false) == enabled {
        return;
    }
    let result = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    if let Err(error) = result {
        eprintln!("mirador: login item: {error}");
    }
}

// MARK: - Main window

pub fn show_main(app: &AppHandle) {
    if let Some(main) = app.get_webview_window(MAIN) {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// « Ouvrir » on a session Mirador runs, or on one of its requests (from the floating window
/// too): the main window in front, its chat on the conversation (the Mac's
/// `MainWindowController.showConversation`).
pub fn show_conversation(app: &AppHandle, session_id: &str) {
    show_main(app);
    let _ = app.emit_to(MAIN, OPEN_CONVERSATION_EVENT, session_id);
}

/// Where « Ouvrir » takes a pending request: `Some(session)` when Mirador runs its session
/// (Sessions sans éditeur, the core's `hosted`), whose conversation the chat shows; `None` for
/// its editor, as before (and for a request no longer pending).
pub fn chat_session_of_request(pending: &[ffi::RequestView], id: i64) -> Option<String> {
    pending
        .iter()
        .find(|r| r.id == id)
        .filter(|r| r.hosted)
        .map(|r| r.session_id.clone())
}

/// Closing the window does not quit: Mirador keeps watching from the tray. With « Icône dans
/// la barre des tâches », the window goes to the taskbar instead of disappearing.
pub fn close_main(window: &tauri::Window) {
    let in_taskbar = window
        .app_handle()
        .state::<Mirador>()
        .core
        .as_ref()
        .and_then(|core| core.settings().ok())
        .is_some_and(|s| s.show_in_dock);
    if in_taskbar && !cfg!(target_os = "macos") {
        let _ = window.minimize();
    } else {
        let _ = window.hide();
    }
    crate::linear::window_open(window.app_handle(), false);
}

// MARK: - Floating window

/// Brings the floating window up at the top center of the primary screen, without taking the
/// focus from the app in front.
pub fn show_float(app: &AppHandle) {
    let Some(float) = app.get_webview_window(FLOAT) else {
        return;
    };
    place_float(&float);
    let _ = float.show();
}

pub fn hide_float(app: &AppHandle) {
    if let Some(float) = app.get_webview_window(FLOAT) {
        let _ = float.hide();
    }
}

/// The interface measured its content: the window takes that height (within the screen).
pub fn fit_float(app: &AppHandle, height: f64) {
    let Some(float) = app.get_webview_window(FLOAT) else {
        return;
    };
    let scale = float.scale_factor().unwrap_or(1.0);
    let max = float
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| float.primary_monitor().ok().flatten())
        .map_or(900.0, |m| {
            f64::from(m.work_area().size.height) / scale - 2.0 * FLOAT_TOP
        });
    let height = height.clamp(80.0, max);
    let _ = float.set_size(LogicalSize::new(FLOAT_WIDTH, height));
    place_float(&float);
}

fn place_float<R: Runtime>(float: &WebviewWindow<R>) {
    let Some(monitor) = float
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| float.current_monitor().ok().flatten())
    else {
        return;
    };
    let area = monitor.work_area();
    let width = float
        .outer_size()
        .map(|s| s.width)
        .unwrap_or((FLOAT_WIDTH * monitor.scale_factor()) as u32);
    let x = area.position.x + (area.size.width as i32 - width as i32) / 2;
    let y = area.position.y + (FLOAT_TOP * monitor.scale_factor()) as i32;
    let _ = float.set_position(PhysicalPosition::new(x, y));
}

// MARK: - Tray

const MENU_OPEN: &str = "open";
const MENU_PENDING: &str = "pending";
const MENU_UPDATE: &str = "update";
const MENU_QUIT: &str = "quit";
const MENU_QUIT_STOPPING: &str = "quit-stopping";

/// The icon in the notification area: the mark, a signal dot while something waits, the count
/// in its tooltip. Its menu: open the window, the pending requests, the updates, quit (and, where
/// the sessions outlive Mirador, quit and stop them).
pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let pending_label = views::empty_snapshot().pending_label;
    let open = MenuItem::with_id(app, MENU_OPEN, tr!("Ouvrir Mirador"), true, None::<&str>)?;
    let pending = MenuItem::with_id(app, MENU_PENDING, &pending_label, false, None::<&str>)?;
    let update = MenuItem::with_id(app, MENU_UPDATE, update_text(None), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, tr!("Quitter Mirador"), true, None::<&str>)?;
    let quit_stopping = MenuItem::with_id(
        app,
        MENU_QUIT_STOPPING,
        tr!("Quitter et arrêter les sessions"),
        true,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
        vec![&open, &pending, &separator, &update, &quit];
    if crate::hosted::sessions_outlive_mirador() {
        items.push(&quit_stopping);
    }
    let menu = Menu::with_items(app, &items)?;
    let icon = TrayIconBuilder::with_id("mirador")
        // A template image on a Mac (development only); the drawn icon as is elsewhere.
        .icon_templated(tray_image(Look::Rest))
        .tooltip(format!("Mirador · {pending_label}"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => show_main(app),
            MENU_PENDING => show_float(app),
            MENU_UPDATE => on_update_item(app),
            MENU_QUIT => crate::hosted::ask_to_quit(app, false),
            MENU_QUIT_STOPPING => crate::hosted::ask_to_quit(app, true),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // Windows (and macOS): a left click opens what waits, else the window. Linux tray
            // icons only have their menu.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let waits = app
                    .state::<Mirador>()
                    .applied
                    .lock()
                    .is_ok_and(|a| a.float_waits);
                if waits {
                    show_float(app);
                } else {
                    show_main(app);
                }
            }
        })
        .build(app)?;
    if let Ok(mut tray) = app.state::<Mirador>().tray.lock() {
        *tray = Some(TrayParts {
            icon,
            open,
            pending,
            update,
            update_ready: None,
            quit,
        });
    }
    Ok(())
}

fn update_text(ready: Option<&str>) -> String {
    match ready {
        Some(version) => tr!("Installer la version {0} et relancer", version),
        None => tr!("Rechercher une mise à jour…").to_string(),
    }
}

/// The version downloaded, in the tray's menu (none: « Rechercher une mise à jour… »).
pub fn show_update_in_tray(app: &AppHandle, ready: Option<&str>) {
    let mirador = app.state::<Mirador>();
    let Ok(mut tray) = mirador.tray.lock() else {
        return;
    };
    if let Some(tray) = tray.as_mut() {
        tray.update_ready = ready.map(str::to_string);
        let _ = tray.update.set_text(update_text(ready));
    }
}

/// The tray's update item: installs and relaunches the version downloaded; otherwise
/// Réglages › Général at « Mises à jour », and a check.
fn on_update_item(app: &AppHandle) {
    let ready = app.state::<Mirador>().tray.lock().is_ok_and(|tray| {
        tray.as_ref()
            .is_some_and(|tray| tray.update_ready.is_some())
    });
    let handle = app.clone();
    if ready {
        tauri::async_runtime::spawn(crate::updates::install_update(handle));
        return;
    }
    show_main(app);
    let _ = app.emit_to(MAIN, crate::updates::OPEN_UPDATES_EVENT, ());
    tauri::async_runtime::spawn(crate::updates::check_for_update(handle));
}

fn tray_image(look: Look) -> Image<'static> {
    let rgba = if cfg!(target_os = "macos") {
        tray_icon::draw_template(look)
    } else {
        tray_icon::draw(look)
    };
    Image::new_owned(rgba, tray_icon::SIZE, tray_icon::SIZE)
}

fn update_tray(mirador: &Mirador, state: &AppState) {
    let count = state.snapshot.pending.len();
    let look = if count == 0 {
        Look::Rest
    } else {
        Look::Signal {
            color: tray_icon::rgb(&state.palettes.dark.signal),
        }
    };
    let look_changed = {
        let mut applied = mirador.applied.lock().unwrap_or_else(|e| e.into_inner());
        let changed = applied.look != Some(look);
        applied.look = Some(look);
        changed
    };
    let Ok(tray) = mirador.tray.lock() else {
        return;
    };
    let Some(tray) = tray.as_ref() else {
        return;
    };
    let label = &state.snapshot.pending_label;
    let _ = tray.icon.set_tooltip(Some(format!("Mirador · {label}")));
    let _ = tray.pending.set_text(label);
    // The language may have changed in Réglages.
    let _ = tray.open.set_text(tr!("Ouvrir Mirador"));
    let _ = tray.quit.set_text(tr!("Quitter Mirador"));
    let _ = tray
        .update
        .set_text(update_text(tray.update_ready.as_deref()));
    let _ = tray.pending.set_enabled(count > 0);
    if cfg!(target_os = "macos") {
        let _ = tray.icon.set_title((count > 0).then(|| count.to_string()));
    }
    if look_changed {
        let _ = tray.icon.set_icon_templated(Some(tray_image(look)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: i64, session_id: &str) -> views::RequestView {
        views::RequestView {
            id,
            kind: views::RequestKind::Permission,
            label: "app · session".into(),
            workspace_id: Some(1),
            project: "app".into(),
            session: None,
            sentence: "Claude veut lancer une commande.".into(),
            detail: Some("npm test".into()),
            questions: Vec::new(),
            rules: Vec::new(),
            from_subagent: false,
            received_at: 0,
            received_label: "à l’instant".into(),
            opens_in: "Cursor".into(),
            session_id: session_id.into(),
            tool: Some("Bash".into()),
            callsign: "APP".into(),
            hosted: false,
            editor_prompt: None,
            terminal: None,
        }
    }

    #[test]
    fn the_floating_window_leaves_out_the_focused_conversation() {
        let mut snapshot = views::empty_snapshot();
        snapshot.pending = vec![request(1, "s1"), request(2, "s2"), request(3, "s1")];
        let ids = |focused: Option<&str>| -> Vec<i64> {
            float_requests(&snapshot, focused).map(|r| r.id).collect()
        };
        assert_eq!(ids(None), vec![1, 2, 3]);
        assert_eq!(ids(Some("s1")), vec![2]);
        assert_eq!(ids(Some("other")), vec![1, 2, 3]);
    }

    fn core_request(id: i64, session_id: &str, hosted: bool) -> ffi::RequestView {
        ffi::RequestView {
            id,
            kind: ffi::RequestKind::Permission,
            label: "app · session".into(),
            workspace_id: Some(1),
            project: "app".into(),
            session: None,
            sentence: "Claude veut lancer une commande.".into(),
            detail: Some("npm test".into()),
            questions: Vec::new(),
            rules: Vec::new(),
            from_subagent: false,
            received_at: 0,
            opens_in: if hosted { "Mirador" } else { "Cursor" }.into(),
            session_id: session_id.into(),
            tool: Some("Bash".into()),
            callsign: "APP".into(),
            hosted,
            editor_prompt: None,
            terminal: None,
            full_access: false,
        }
    }

    #[test]
    fn open_shows_the_chat_only_for_a_session_mirador_runs() {
        let pending = vec![
            core_request(1, "in-editor", false),
            core_request(2, "hosted", true),
        ];
        assert_eq!(chat_session_of_request(&pending, 1), None);
        assert_eq!(
            chat_session_of_request(&pending, 2).as_deref(),
            Some("hosted")
        );
        // No longer pending: the editor path (the core refuses it for a session Mirador runs).
        assert_eq!(chat_session_of_request(&pending, 3), None);
    }
}
