import AppKit
import Carbon.HIToolbox
import MiradorCore
import SwiftUI

/// Applies one change to the settings, and sends them only when something changed.
private func change(_ settings: SettingsView, _ onChange: (SettingsView) -> Void, _ edit: (inout SettingsView) -> Void) {
    var next = settings
    edit(&next)
    if next != settings { onChange(next) }
}

// MARK: - Général

/// Général: « Mises à jour » first, the language and the currency, the look (theme, glass,
/// « Couleur », Autoriser's style, and what they change), then how Mirador lives on the Mac (Dock,
/// menu bar, login, global shortcut), and last « Désinstaller Mirador ».
struct GeneralTab: View {
    let settings: SettingsView
    let swatches: [Swatch]
    let currency: CurrencyMenu
    let onChange: (SettingsView) -> Void
    /// What Mirador left in Claude Code's files, in the core's words.
    var uninstall: UninstallView?
    var uninstallError: String?
    /// Asks before taking it out (`SettingsConfirmation.uninstall`).
    var onUninstall: (SettingsConfirmation) -> Void = { _ in }
    /// Sparkle, when Mirador runs from its bundle; the releases page otherwise.
    var updater: AppUpdater = .shared

    @State private var loginIsOn = LaunchAtLogin.isEnabled || LaunchAtLogin.needsApproval
    @State private var loginNeedsApproval = LaunchAtLogin.needsApproval
    @State private var loginError: String?

    @State private var isEditingShortcut = false
    @State private var shortcutText = ""
    @State private var shortcutError: String?
    @FocusState private var isShortcutFocused: Bool

    var body: some View {
        updatesSection
        ControlSection(title: tr("Langue et monnaie")) {
            SettingsPanel {
                SettingsRow {
                    SettingText(SettingsIndex.language)
                    LanguagePicker(selection: settings.language) { code in edit { $0.language = code } }
                }
                .settingsAnchor(.language)
                SettingsRow {
                    SettingText(
                        SettingsIndex.currency,
                        subtitle: [SettingsIndex.currency.subtitle, currency.status].compactMap { $0 }.joined(separator: " "))
                    CurrencyPicker(menu: currency, selection: settings.currency) { code in edit { $0.currency = code } }
                }
                .settingsAnchor(.currency)
            }
        }
        ControlSection(title: tr("Apparence")) {
            SettingsPanel {
                SettingsRow {
                    SettingText(SettingsIndex.appearance)
                    SegmentedControl(
                        label: SettingsIndex.appearance.title,
                        options: [(.auto, tr("Auto")), (.light, tr("Clair")), (.dark, tr("Sombre"))],
                        selection: settings.appearance
                    ) { value in edit { $0.appearance = value } }
                }
                .settingsAnchor(.appearance)
                SettingsRow {
                    SettingText(SettingsIndex.glass)
                    SegmentedControl(
                        label: SettingsIndex.glass.title,
                        options: [(false, tr("Barres seulement")), (true, tr("Aussi le contenu"))],
                        selection: settings.glassContent
                    ) { value in edit { $0.glassContent = value } }
                }
                .settingsAnchor(.glass)
                SettingsRow {
                    SettingText(SettingsIndex.signalColor)
                    SwatchPicker(
                        swatches: swatches,
                        selectedHex: selectedSwatchHex,
                        onSelectSystem: { edit { $0.followSystemAccent = true } }
                    ) { swatch in
                        // The first swatch is the charter's orange: choosing it stores no color.
                        edit {
                            $0.signalColor = swatch == swatches.first ? nil : swatch.hex
                            $0.followSystemAccent = false
                        }
                    }
                }
                .settingsAnchor(.signalColor)
                SettingsRow {
                    SettingText(SettingsIndex.allowButtonStyle)
                    SegmentedControl(
                        label: SettingsIndex.allowButtonStyle.title,
                        options: [(.color, tr("Couleur")), (.ink, tr("Encre"))],
                        selection: settings.allowButtonStyle
                    ) { value in edit { $0.allowButtonStyle = value } }
                }
                .settingsAnchor(.allowButtonStyle)
                VStack(alignment: .leading, spacing: 10) {
                    Text(tr("Aperçu"))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                    ColorIllustration()
                        // Redrawn with the chosen color and button style, and with the Mac's
                        // accent when « Couleur » follows it (the accent the core derived).
                        .id("\(settings.signalColor ?? "")-\(settings.followSystemAccent)-\(settings.allowButtonStyle)-\(ThemeState.shared.accent?.light.signal ?? "")")
                }
                .padding(.top, 14)
                .padding(.horizontal, Theme.Space.s4)
                .padding(.bottom, Theme.Space.s4)
            }
        }
        ControlSection(title: tr("Fenêtre")) {
            SettingsPanel {
                SettingsRow {
                    SettingText(SettingsIndex.sidebarHideIdle)
                    SettingsSwitch(label: SettingsIndex.sidebarHideIdle.title, isOn: settings.sidebarHideIdle) { value in
                        edit { $0.sidebarHideIdle = value }
                    }
                }
                .settingsAnchor(.sidebarHideIdle)
            }
        }
        ControlSection(title: tr("Sur le Mac")) {
            SettingsPanel {
                SettingsRow {
                    SettingText(SettingsIndex.dockIcon)
                    SettingsSwitch(label: SettingsIndex.dockIcon.title, isOn: settings.showInDock) { value in
                        edit { $0.showInDock = value }
                    }
                }
                .settingsAnchor(.dockIcon)
                SettingsRow {
                    SettingText(SettingsIndex.menuBarIcon)
                    SettingsSwitch(label: SettingsIndex.menuBarIcon.title, isOn: settings.showInMenuBar) { value in
                        edit { $0.showInMenuBar = value }
                    }
                }
                .settingsAnchor(.menuBarIcon)
                loginRow
                    .settingsAnchor(.launchAtLogin)
                shortcutRow
                    .settingsAnchor(.globalShortcut)
            }
        }
        .onAppear(perform: readLoginState)
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            readLoginState()
        }
        uninstallSection
    }

    // MARK: Updates

    /// « Mises à jour », first: the version, the button that looks (or installs the version
    /// downloaded), and the automatic updates. A check runs in the row, without a window: the
    /// button turns while it looks or downloads, the line under the version gives the answer.
    private var updatesSection: some View {
        ControlSection(title: tr("Mises à jour")) {
            SettingsPanel {
                SettingsRow {
                    SettingText(
                        title: DevBuild.isRunning ? "Mirador Dev \(updater.version)" : tr("Mirador \(updater.version)"), subtitle: updateSubtitle,
                        error: updater.phase == .failed ? tr("La mise à jour a échoué. Réessayer dans un moment.") : nil)
                        .help(updater.failure ?? "")
                    UpdateButton(updater: updater)
                }
                .settingsAnchor(.updateCheck)
                SettingsRow {
                    SettingText(SettingsIndex.checkForUpdates)
                    SettingsSwitch(label: SettingsIndex.checkForUpdates.title, isOn: settings.checkForUpdates) { value in
                        edit { $0.checkForUpdates = value }
                    }
                }
                .settingsAnchor(.checkForUpdates)
            }
        }
    }

    private var updateSubtitle: String? {
        // Mirador Dev: the build running, then the one that replaced it on disk.
        if DevBuild.isRunning {
            if let build = updater.ready { return tr("Une version plus récente est construite : \(build)") }
            return AppBuild.label
        }
        return switch updater.phase {
        case .idle, .failed:
            SettingsIndex.updateCheck.subtitle
        case .checking:
            tr("Recherche d’une nouvelle version…")
        case .upToDate:
            tr("Mirador est à jour.")
        case .needsNewerSystem(let version):
            tr("La version \(version) demande une version plus récente de macOS")
        case .available(let version):
            tr("La version \(version) est disponible")
        case .downloading(let version, _):
            tr("Téléchargement de la version \(version)…")
        case .ready(let version):
            tr("La version \(version) est téléchargée : elle s’installe en quittant Mirador, ou tout de suite")
        case .installing:
            tr("Installation…")
        }
    }

    // MARK: Uninstall

    /// « Désinstaller Mirador » : one row, its button asks first (the list of what goes).
    private var uninstallSection: some View {
        ControlSection(title: tr("Désinstaller")) {
            SettingsPanel {
                SettingsRow(alignment: .top) {
                    VStack(alignment: .leading, spacing: 6) {
                        SettingText(SettingsIndex.uninstall, subtitle: uninstallSubtitle, error: uninstallError)
                        ForEach(uninstall?.unreadable ?? [], id: \.self) { line in
                            InlineError(text: line)
                        }
                    }
                    if let uninstall {
                        Button(tr("Désinstaller…")) { onUninstall(.uninstall(uninstall)) }
                            .buttonStyle(.window(.deny, size: .sm))
                            .fixedSize()
                    }
                }
                .settingsAnchor(.uninstall)
            }
        }
    }

    private var uninstallSubtitle: String? {
        guard let uninstall, uninstall.items.isEmpty else { return SettingsIndex.uninstall.subtitle }
        return tr("Rien de Mirador ne reste dans les fichiers de Claude Code.")
    }

    /// nil: the Mac's accent (« Couleur d’accent du Mac »).
    private var selectedSwatchHex: String? {
        if settings.followSystemAccent { return nil }
        return (settings.signalColor ?? swatches.first?.hex)?.lowercased()
    }

    // MARK: Login

    private var loginRow: some View {
        SettingsRow {
            SettingText(
                SettingsIndex.launchAtLogin,
                subtitle: loginNeedsApproval ? tr("macOS attend une autorisation dans Réglages Système") : nil,
                error: loginError
            )
            if loginNeedsApproval {
                Button(tr("Autoriser dans Réglages Système")) { LaunchAtLogin.openSettings() }
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
            }
            SettingsSwitch(label: SettingsIndex.launchAtLogin.title, isOn: loginIsOn, onChange: setLaunchAtLogin)
        }
    }

    private func readLoginState() {
        loginIsOn = LaunchAtLogin.isEnabled || LaunchAtLogin.needsApproval
        loginNeedsApproval = LaunchAtLogin.needsApproval
    }

    private func setLaunchAtLogin(_ enabled: Bool) {
        do {
            try LaunchAtLogin.set(enabled)
            loginError = nil
        } catch {
            loginError = error.localizedDescription
        }
        readLoginState()
        let isOn = loginIsOn
        edit { $0.launchAtLogin = isOn }
    }

    // MARK: Global shortcut

    private var shortcutRow: some View {
        SettingsRow {
            SettingText(SettingsIndex.globalShortcut, error: shortcutError)
            if isEditingShortcut {
                HStack(spacing: Theme.Space.s2) {
                    TextField(tr("Raccourci global"), text: $shortcutText, prompt: Text(tr("⌃⌥Espace")))
                        .textFieldStyle(.plain)
                        .font(.system(size: 12, design: .monospaced))
                        .focused($isShortcutFocused)
                        .onAppear { isShortcutFocused = true }
                        .onSubmit(saveShortcut)
                        .onExitCommand(perform: cancelShortcut)
                        .padding(.horizontal, 8)
                        .frame(width: 120, height: Theme.Size.controlMd)
                        .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.card))
                        .overlay(
                            RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                                .strokeBorder(Palette.fieldBorder, lineWidth: 0.5)
                        )
                    Button(tr("Annuler"), action: cancelShortcut)
                        .buttonStyle(.window(.quiet, size: .sm))
                    Button(tr("Enregistrer"), action: saveShortcut)
                        .buttonStyle(.window(.secondary, size: .sm))
                }
                .fixedSize()
            } else {
                HStack(spacing: Theme.Space.s2) {
                    Button(action: editShortcut) {
                        ShortcutKeyCaps(shortcut: settings.globalShortcut)
                    }
                    .buttonStyle(.plain)
                    .help(tr("Modifier le raccourci"))
                    Button(tr("Modifier"), action: editShortcut)
                        .buttonStyle(.window(.quiet, size: .sm))
                }
                .fixedSize()
            }
        }
    }

    private func editShortcut() {
        shortcutText = settings.globalShortcut
        shortcutError = nil
        isEditingShortcut = true
    }

    private func cancelShortcut() {
        shortcutError = nil
        isEditingShortcut = false
    }

    private func saveShortcut() {
        let text = shortcutText.trimmingCharacters(in: .whitespaces)
        // macOS refuses hot keys whose only modifiers are ⌥ or ⌥⇧ (see `GlobalShortcut`).
        guard let keys = GlobalShortcut.parse(text), keys.modifiers & UInt32(controlKey | cmdKey) != 0 else {
            shortcutError = tr("Raccourci non reconnu. Exemples : ⌃⌥Espace, ⌘⇧K.")
            isShortcutFocused = true
            return
        }
        shortcutError = nil
        isEditingShortcut = false
        edit { $0.globalShortcut = text }
    }

    /// « ⌃⌥Space » as « ⌃⌥ Espace », the way the charter shows it.
    static func displayed(_ shortcut: String) -> String {
        if shortcut.isEmpty { return tr("Aucun") }
        let key = shortcut.drop { "⌃⌥⇧⌘".contains($0) }
        guard key.trimmingCharacters(in: .whitespaces).lowercased() == "space" else { return shortcut }
        return shortcut.dropLast(key.count) + " " + tr("Espace")
    }

    private func edit(_ body: (inout SettingsView) -> Void) {
        change(settings, onChange, body)
    }
}

/// « Langue » : « Système » (`language` nil: the Mac's language, English when Mirador does not
/// speak it), then the languages Mirador speaks, each in its own name. A menu past four.
private struct LanguagePicker: View {
    let selection: String?
    let onSelect: (String?) -> Void

    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    /// The core's list, the names as they are (« Français », « English »).
    private static let languages = interfaceLanguages()

    var body: some View {
        let options: [(value: String?, title: String)] =
            [(nil, tr("Système"))] + Self.languages.map { (value: $0.code as String?, title: $0.name) }
        if options.count <= 4 || drawsFieldsAsText {
            SegmentedControl(label: SettingsIndex.language.title, options: options, selection: selection, onSelect: onSelect)
        } else {
            Picker(SettingsIndex.language.title, selection: Binding(get: { selection }, set: { onSelect($0) })) {
                ForEach(options.indices, id: \.self) { index in
                    Text(options[index].title).tag(options[index].value)
                }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .fixedSize()
        }
    }
}

/// « Monnaie » : « Système (EUR) » (`currency` nil: the Mac's region), then the currencies the
/// core converts to, by name.
private struct CurrencyPicker: View {
    let menu: CurrencyMenu
    let selection: String?
    let onSelect: (String?) -> Void

    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    var body: some View {
        if drawsFieldsAsText {
            // Previews: the menu control cannot be drawn there.
            Text(menu.options.first { $0.code == selection }?.label ?? menu.systemLabel)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink)
                .padding(.horizontal, 10)
                .frame(height: 26)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.controlFill))
        } else {
            Picker(SettingsIndex.currency.title, selection: Binding(get: { selection }, set: { onSelect($0) })) {
                Text(menu.systemLabel).tag(String?.none)
                Divider()
                ForEach(menu.options, id: \.code) { option in
                    Text(option.label).tag(Optional(option.code))
                }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .fixedSize()
        }
    }
}

// MARK: - Encoche

/// Encoche: its theme, open on hover and after how long, closed after an answer, the sound, the cards shown; a picture
/// of the open notch follows them.
struct NotchTab: View {
    let settings: SettingsView
    let onChange: (SettingsView) -> Void
    /// Plays the sound just chosen; the previews leave it silent.
    var playSound: (String) -> Void = { NSSound(named: $0)?.play() }

    @Environment(\.drawsFieldsAsText) private var isPreview

    private static let delayRange = 200...1000
    private static let closeDelayRange = 500...5000
    private static let cardRange = 1...5
    /// The core's sounds, « Tink » first.
    private static let sounds = notchSounds()

    var body: some View {
        ControlSection(title: tr("Encoche")) {
            SettingsPanel {
                SettingsRow {
                    SettingText(SettingsIndex.notchAppearance)
                    SegmentedControl(
                        label: SettingsIndex.notchAppearance.title,
                        options: [(.dark, tr("Sombre")), (.light, tr("Clair")), (.app, tr("Comme l’app"))],
                        selection: settings.notchAppearance
                    ) { value in edit { $0.notchAppearance = value } }
                }
                .settingsAnchor(.notchAppearance)
                SettingsRow {
                    SettingText(SettingsIndex.notchHover)
                    SettingsSwitch(label: SettingsIndex.notchHover.title, isOn: settings.notchOpenOnHover) { isOn in
                        edit { $0.notchOpenOnHover = isOn }
                    }
                }
                .settingsAnchor(.notchHover)
                SettingsRow {
                    SettingText(SettingsIndex.notchDelay)
                    SettingsSlider(
                        label: SettingsIndex.notchDelay.title,
                        value: delay,
                        range: Self.delayRange,
                        step: 100,
                        format: Self.seconds
                    ) { value in edit { $0.notchHoverDelayMs = UInt32(value) } }
                }
                .opacity(settings.notchOpenOnHover ? 1 : 0.5)
                .disabled(!settings.notchOpenOnHover)
                .settingsAnchor(.notchDelay)
                SettingsRow {
                    SettingText(SettingsIndex.notchClose)
                    SettingsSwitch(label: SettingsIndex.notchClose.title, isOn: settings.notchCloseAfterAnswer) { isOn in
                        edit { $0.notchCloseAfterAnswer = isOn }
                    }
                }
                .settingsAnchor(.notchClose)
                SettingsRow {
                    SettingText(SettingsIndex.notchCloseDelay)
                    SettingsSlider(
                        label: SettingsIndex.notchCloseDelay.title,
                        value: closeDelay,
                        range: Self.closeDelayRange,
                        step: 500,
                        format: Self.seconds
                    ) { value in edit { $0.notchCloseDelayMs = UInt32(value) } }
                }
                .opacity(settings.notchCloseAfterAnswer ? 1 : 0.5)
                .disabled(!settings.notchCloseAfterAnswer)
                .settingsAnchor(.notchCloseDelay)
                SettingsRow {
                    SettingText(SettingsIndex.notchSound)
                    SegmentedControl(
                        label: SettingsIndex.notchSound.title,
                        options: [("", tr("Aucun"))] + Self.sounds.map { ($0, $0) },
                        selection: settings.notchSound ? settings.notchSoundName : ""
                    ) { name in
                        if !name.isEmpty, !isPreview { playSound(name) }
                        edit {
                            $0.notchSound = !name.isEmpty
                            if !name.isEmpty { $0.notchSoundName = name }
                        }
                    }
                }
                .settingsAnchor(.notchSound)
                SettingsRow {
                    SettingText(SettingsIndex.notchCards)
                    ValueStepper(
                        label: SettingsIndex.notchCards.title,
                        value: cards,
                        range: Self.cardRange
                    ) { value in edit { $0.notchCards = UInt32(value) } }
                }
                .settingsAnchor(.notchCards)
                SettingsRow {
                    SettingText(SettingsIndex.notchWindow)
                    // Kept by the Mac, not the core: it is about its screens.
                    SettingsSwitch(label: SettingsIndex.notchWindow.title, isOn: NotchWindowSetting.shared.isOpen) { isOn in
                        NotchWindowSetting.shared.isOpen = isOn
                    }
                }
                .settingsAnchor(.notchWindow)
                NotchIllustration(
                    cards: cards,
                    appearance: settings.notchAppearance,
                    opening: settings.notchOpenOnHover ? tr("S’ouvre après \(Self.seconds(delay)) de survol") : tr("S’ouvre d’un clic"),
                    sound: settings.notchSound ? tr("son \(settings.notchSoundName)") : tr("sans son")
                )
                .padding(.top, 14)
                .padding(.horizontal, Theme.Space.s4)
                .padding(.bottom, 20)
            }
        }
        ControlSection(title: tr("Autorisations dans l’éditeur")) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    SettingsRow {
                        SettingText(SettingsIndex.notchRaiseEditor)
                        SettingsSwitch(label: SettingsIndex.notchRaiseEditor.title, isOn: settings.raiseEditorForPrompts) { isOn in
                            edit { $0.raiseEditorForPrompts = isOn }
                        }
                    }
                    .settingsAnchor(.notchRaiseEditor)
                }
                HelpText(tr("En mode auto, Claude Code reprend parfois une autorisation et l’affiche dans l’éditeur : Mirador ne peut plus la donner. Sa carte montre alors la commande et « Ouvrir dans Cursor », sans Autoriser ni Refuser. Activé, ce réglage fait aussi passer devant la fenêtre de l’éditeur de la session dès que la carte arrive ; il ne répond jamais à sa place."))
            }
        }
    }

    private var delay: Int { Int(settings.notchHoverDelayMs).clamped(to: Self.delayRange) }
    private var closeDelay: Int { Int(settings.notchCloseDelayMs).clamped(to: Self.closeDelayRange) }
    private var cards: Int { Int(settings.notchCards).clamped(to: Self.cardRange) }

    /// 400 → « 0,4 s » (« 0.4 s » in English).
    static func seconds(_ milliseconds: Int) -> String {
        let tenths = (milliseconds + 50) / 100
        let value = (Double(tenths) / 10).formatted(.number.precision(.fractionLength(1)).locale(Localizer.shared.locale))
        return "\(value) s"
    }

    private func edit(_ body: (inout SettingsView) -> Void) {
        change(settings, onChange, body)
    }
}

// MARK: - Éditeurs

/// Éditeurs: the editors Mirador follows and where new sessions start, then what Mirador does
/// with their windows: live thumbnails (screen recording, asked when the switch is turned on,
/// never at launch) and follow-up messages typed from Mirador (fragile, off by default).
struct CursorTab: View {
    let settings: SettingsView
    let onChange: (SettingsView) -> Void
    /// The editors Mirador knows; nil while read.
    var editors: [EditorView]? = nil

    @State private var screenRecordingAllowed = ScreenRecording.isAllowed
    @State private var accessibilityAllowed = WindowRaiser.isTrusted

    var body: some View {
        ControlSection(title: tr("Éditeurs")) {
            Button(tr("Relancer la configuration")) {
                change(settings, onChange) { $0.setupDone = false }
            }
            .buttonStyle(.window(.quiet, size: .sm))
            .fixedSize()
            .settingsAnchor(.setupAgain)
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                EditorChoice(
                    editors: editors,
                    chosen: editors.map { EditorChoice.preselection($0, settings: settings) } ?? settings.editors,
                    defaultEditor: settings.editor
                ) { ids, main in
                    change(settings, onChange) {
                        $0.editors = ids
                        $0.editor = main
                    }
                }
                HelpText(tr("Les fenêtres des éditeurs cochés ont leur vignette et passent devant sur « Ouvrir ». Un workspace s’ouvre dans l’éditeur de sa dernière session."))
            }
        }
        ControlSection(title: tr("Fenêtres")) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    SettingsRow {
                        SettingText(SettingsIndex.liveThumbnails)
                        SettingsSwitch(label: SettingsIndex.liveThumbnails.title, isOn: settings.liveThumbnails, onChange: setLiveThumbnails)
                    }
                    .settingsAnchor(.liveThumbnails)
                    SettingsRow {
                        SettingText(SettingsIndex.followUp)
                        SettingsSwitch(label: SettingsIndex.followUp.title, isOn: settings.followUpMessages, onChange: setFollowUp)
                    }
                    .settingsAnchor(.followUp)
                }
                if let thumbnailsError {
                    PermissionWarning(text: thumbnailsError, action: ScreenRecording.openSystemSettings)
                }
                if let followUpError {
                    PermissionWarning(text: followUpError, action: WindowRaiser.openSystemSettings)
                }
                HelpText(tr("Les vignettes se rafraîchissent toutes les 2 s tant que Mirador est à l’écran, jamais sinon ; elles demandent l’autorisation d’enregistrer l’écran. Le message de suivi ajoute un champ « Message à Claude » sous chaque session lancée dans un éditeur de la famille VS Code : le texte est collé dans la conversation, puis envoyé, seulement sur un clic sur « Envoyer ». Il demande l’autorisation « \(WindowRaiser.permissionName) »."))
            }
        }
        ControlSection(title: tr("Sans éditeur")) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    SettingsRow {
                        SettingText(SettingsIndex.hostedSessions)
                        SettingsSwitch(label: SettingsIndex.hostedSessions.title, isOn: settings.hostedSessions) { isOn in
                            change(settings, onChange) { $0.hostedSessions = isOn }
                        }
                    }
                    .settingsAnchor(.hostedSessions)
                }
                HelpText(tr("Le chat propose « Lancer dans Mirador » à côté de l’éditeur : Claude Code, celui installé sur ce Mac, démarre dans le projet, dans un terminal que Mirador garde pour lui ; la conversation se suit et se poursuit dans le chat. Mirador n’écrit dans ce terminal que les messages envoyés depuis le chat, et les touches des boutons cliqués. Ces sessions s’arrêtent quand Mirador quitte ; « Reprendre dans Cursor » arrête la session puis rouvre sa conversation dans l’éditeur."))
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            screenRecordingAllowed = ScreenRecording.isAllowed
            accessibilityAllowed = WindowRaiser.isTrusted
        }
    }

    private var thumbnailsError: String? {
        settings.liveThumbnails && !screenRecordingAllowed ? ScreenRecording.missingMessage : nil
    }

    private var followUpError: String? {
        settings.followUpMessages && !accessibilityAllowed ? WindowRaiser.missingMessage : nil
    }

    /// Turning it on asks for the screen recording permission, on this click only.
    private func setLiveThumbnails(_ isOn: Bool) {
        if isOn { screenRecordingAllowed = ScreenRecording.request() }
        change(settings, onChange) { $0.liveThumbnails = isOn }
    }

    /// Typing into the editor needs the Accessibility permission: asked on this click when missing.
    private func setFollowUp(_ isOn: Bool) {
        if isOn, !WindowRaiser.isTrusted { WindowRaiser.requestTrust() }
        accessibilityAllowed = WindowRaiser.isTrusted
        change(settings, onChange) { $0.followUpMessages = isOn }
    }
}

// MARK: - Workspaces

/// The workspaces shown (pin, hide) and the hidden ones (show again), each with its callsign in
/// a sunken column, like the tables of « Vue d’ensemble »; then the tags (WorkspaceTagsSection.swift).
/// Both lists go by pages of `pageSize`, « 1–10 sur 43 ‹ › » in their header: a long list no
/// longer pushes « Masqués » and the tags out of reach.
struct WorkspacesTab: View {
    let workspaces: [WorkspaceView]
    let setAside: [WorkspaceView]
    let isDetecting: Bool
    let onIgnore: (Int64) -> Void
    let onRestore: (Int64) -> Void
    let onDetect: () -> Void
    let onSetPinned: (Int64, Bool) -> Void
    /// « Dossiers ponctuels »; nil before the core answers (the group is not shown).
    var oneOff: OneOffSettingsView?
    /// Why the last folder for « Sans workspace » was refused.
    var scratchError: String?
    var oneOffActions = OneOffSettingsActions()
    /// The row a search result is bringing into view, and that search (a new one for the same
    /// row turns the page again): a workspace's page is shown first.
    var revealing: SettingsRowID?
    var revealID: UUID?

    /// Rows a page: ten fit a laptop's window with the header.
    static let pageSize: UInt32 = 10
    @State private var pages = ListPages()

    var body: some View {
        let shown = pages.slice(sortedWorkspaces, list: Self.shownList, size: Self.pageSize)
        let hidden = pages.slice(setAside, list: Self.hiddenList, size: Self.pageSize)
        ControlSection(title: tr("Affichés"), count: workspaces.isEmpty ? nil : workspaces.count) {
            HStack(spacing: Theme.Space.s3) {
                pageControl(shown.slice, list: Self.shownList)
                SettingsDetectButton(isDetecting: isDetecting, action: onDetect)
            }
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if workspaces.isEmpty {
                        SettingsPanelNote(text: tr("Aucun workspace détecté. Une nouvelle détection peut en trouver."))
                    } else {
                        ForEach(shown.items, id: \.id) { workspace in
                            workspaceRow(workspace)
                                .settingsAnchor(.workspace(workspace.id))
                        }
                    }
                }
                .settingsAnchor(.workspacesShown, isList: true)
                HelpText(tr("Mirador lit les dossiers récents de Cursor et de Claude Code, et les fichiers .code-workspace. Un workspace épinglé reste en tête de la barre latérale ; un workspace masqué disparaît des listes et ses sessions vont au workspace qui le contient."))
            }
        }
        .onAppear { showPage(of: revealing) }
        .onChange(of: revealID) { showPage(of: revealing) }
        ControlSection(title: tr("Masqués"), count: setAside.isEmpty ? nil : setAside.count) {
            pageControl(hidden.slice, list: Self.hiddenList)
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if setAside.isEmpty {
                        SettingsPanelNote(text: tr("Aucun workspace masqué."))
                    } else {
                        ForEach(hidden.items, id: \.id) { workspace in
                            WorkspaceSettingsRow(workspace: workspace) {
                                Button(tr("Afficher")) { onRestore(workspace.id) }
                                    .buttonStyle(.window(.secondary, size: .sm))
                                    .fixedSize()
                            }
                            .settingsAnchor(.workspace(workspace.id))
                        }
                    }
                }
                .settingsAnchor(.workspacesHidden, isList: true)
                HelpText(SettingsIndex.hiddenWorkspaces.subtitle.map { $0 + "." } ?? "")
            }
        }
        WorkspaceTagsSection(workspaces: workspaces)
        if let oneOff {
            OneOffFoldersSection(settings: oneOff, scratchError: scratchError, actions: oneOffActions)
        }
    }

    private static let shownList = "shown"
    private static let hiddenList = "hidden"

    private func pageControl(_ slice: PageSlice, list: String) -> some View {
        PageControl(slice: slice) { page in
            withAnimation(.easeOut(duration: 0.15)) { pages.show(page, of: list) }
        }
    }

    /// The page that holds the workspace a search result points at.
    private func showPage(of anchor: SettingsRowID?) {
        guard case .workspace(let id) = anchor else { return }
        let size = Int(Self.pageSize)
        if let index = sortedWorkspaces.firstIndex(where: { $0.id == id }) {
            pages.show(index / size, of: Self.shownList)
        } else if let index = setAside.firstIndex(where: { $0.id == id }) {
            pages.show(index / size, of: Self.hiddenList)
        }
    }

    /// Pinned first, then by name.
    private var sortedWorkspaces: [WorkspaceView] {
        workspaces.sorted { lhs, rhs in
            if lhs.pinned != rhs.pinned { return lhs.pinned }
            return lhs.name.compare(rhs.name, options: [.caseInsensitive, .numeric], locale: Localizer.shared.locale) == .orderedAscending
        }
    }

    private func workspaceRow(_ workspace: WorkspaceView) -> some View {
        WorkspaceSettingsRow(workspace: workspace) {
            HStack(spacing: Theme.Space.s2) {
                Button {
                    onSetPinned(workspace.id, !workspace.pinned)
                } label: {
                    Label(workspace.pinned ? tr("Désépingler") : tr("Épingler"), systemImage: workspace.pinned ? "pin.fill" : "pin")
                        .labelStyle(.iconOnly)
                }
                .buttonStyle(.window(.secondary, size: .sm))
                .help(workspace.pinned ? tr("Désépingler") : tr("Épingler en tête de la barre latérale"))
                .accessibilityLabel(workspace.pinned ? tr("Désépingler") : tr("Épingler"))
                Button(tr("Masquer")) { onIgnore(workspace.id) }
                    .buttonStyle(.window(.secondary, size: .sm))
            }
            .fixedSize()
        }
    }
}

/// A workspace in Réglages: its callsign in the sunken column, its name and folders, its
/// buttons at the right.
private struct WorkspaceSettingsRow<Actions: View>: View {
    let workspace: WorkspaceView
    @ViewBuilder var actions: Actions

    var body: some View {
        HStack(spacing: 0) {
            CallsignCell(text: workspace.callsign.isEmpty ? "—" : workspace.callsign, width: 168)
            HStack(spacing: Theme.Space.s4) {
                SettingsRowText(title: workspace.name, subtitle: workspace.reposLabel, subtitleLines: 1)
                actions
            }
            .padding(.vertical, 10)
            .padding(.horizontal, Theme.Space.s4)
        }
        .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// What « Dossiers ponctuels » does (core `one_off`).
struct OneOffSettingsActions {
    /// « Retirer » (the folder's full path).
    var remove: (String) -> Void = { _ in }
    /// The folder of « Sans workspace »; nil for the default one.
    var setScratch: (String?) -> Void = { _ in }
}

/// « Dossiers ponctuels » : where « Sans workspace » starts a conversation, then the folders
/// whose sessions are always one-off, each with « Retirer ».
private struct OneOffFoldersSection: View {
    let settings: OneOffSettingsView
    let scratchError: String?
    let actions: OneOffSettingsActions

    var body: some View {
        ControlSection(title: tr("Dossiers ponctuels"), count: settings.folders.isEmpty ? nil : settings.folders.count) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    scratchRow
                        .settingsAnchor(.scratchFolder)
                    if settings.folders.isEmpty {
                        SettingsPanelNote(text: tr("Aucun dossier. « Toujours ponctuel dans ce dossier », sur une session de « Non classé », en ajoute un."))
                    } else {
                        ForEach(settings.folders, id: \.path) { folder in
                            folderRow(folder)
                                .settingsAnchor(.oneOffFolder(folder.path))
                        }
                    }
                }
                .settingsAnchor(.oneOffFolders, isList: true)
                if let scratchError {
                    Text(scratchError)
                        .font(.calloutText)
                        .foregroundStyle(Palette.danger)
                        .padding(.horizontal, 4)
                }
                HelpText(tr("Une session lancée dans un de ces dossiers, pas dans ses sous-dossiers, est ponctuelle : elle quitte « Non classé » sans workspace, et ses demandes arrivent toujours dans l’encoche. Un workspace qui couvre le dossier l’emporte."))
            }
        }
    }

    private var scratchRow: some View {
        SettingsRow {
            SettingsRowText(
                title: SettingsIndex.scratchFolder.title,
                subtitle: settings.scratchIsDefault ? tr("\(settings.scratchFolder) · par défaut") : settings.scratchFolder,
                subtitleLines: 1)
            HStack(spacing: Theme.Space.s2) {
                if !settings.scratchIsDefault {
                    Button(tr("Par défaut")) { actions.setScratch(nil) }
                        .buttonStyle(.window(.quiet, size: .sm))
                        .help(tr("Revenir à \(settings.defaultScratchFolder)"))
                }
                Button(tr("Choisir…"), action: chooseScratch)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .help(tr("Le dossier où « Sans workspace » lance une conversation"))
            }
            .fixedSize()
        }
    }

    private func folderRow(_ folder: OneOffFolderView) -> some View {
        SettingsRow {
            Image(systemName: "folder")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            Text(folder.label)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button(tr("Retirer")) { actions.remove(folder.path) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
                .help(tr("Ses sessions reviennent dans « Non classé »"))
                .accessibilityLabel(tr("Retirer \(folder.label)"))
        }
    }

    /// The folder picker, as a sheet on the window.
    private func chooseScratch() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = tr("Choisir")
        panel.message = tr("Le dossier où « Sans workspace » lance une conversation")
        let choose = actions.setScratch
        let handle: (NSApplication.ModalResponse) -> Void = { response in
            if response == .OK, let url = panel.url { choose(url.path) }
        }
        if let window = NSApp.keyWindow {
            panel.beginSheetModal(for: window, completionHandler: handle)
        } else {
            handle(panel.runModal())
        }
    }
}

/// « Détecter les workspaces », at the right of « Affichés ».
private struct SettingsDetectButton: View {
    let isDetecting: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            if isDetecting {
                HStack(spacing: 6) {
                    BusyIndicator()
                    Text(tr("Lecture…"))
                }
            } else {
                Label(tr("Détecter les workspaces"), systemImage: "arrow.clockwise")
            }
        }
        .buttonStyle(.window(.secondary, size: .sm))
        .disabled(isDetecting)
        .fixedSize()
    }
}

// MARK: - Intégrations

/// Claude Code's hooks (written only after a confirmation), and Linear's connection (its key
/// lives in Clés API).
struct IntegrationsTab: View {
    let status: IntegrationStatus?
    /// Where the plan's usage comes from, in the core's words.
    var usageLabel: String?
    @Binding var removeOtherApps: Bool
    @Binding var replaceNotifications: Bool
    let onConnect: (SettingsConfirmation) -> Void
    let onDisconnect: (SettingsConfirmation) -> Void
    let linear: LinearKeyStatus?
    let onOpenLinearKey: () -> Void
    /// For « Quotas demandés à Claude Code ».
    var settings: SettingsView?
    var onChange: (SettingsView) -> Void = { _ in }
    /// « Suivi des tâches dans STATUS.md » (StatusRuleViews.swift).
    var statusRule: StatusRuleView?
    var statusRuleError: String?
    var showsRuleText = false
    var onStatusRule: (SettingsConfirmation) -> Void = { _ in }

    var body: some View {
        ControlSection(title: "Claude Code") {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let status {
                        claudeCodeRow(status)
                            .settingsAnchor(.claudeCode)
                        if canConnect(status), !status.otherApps.isEmpty {
                            CheckboxRow(
                                title: tr("Retirer les hooks de : \(status.otherApps.joined(separator: ", "))"),
                                subtitle: tr("Ces apps reçoivent aussi les demandes de Claude Code"),
                                isOn: $removeOtherApps
                            )
                        }
                        if canConnect(status), !status.foreignNotifications.isEmpty {
                            CheckboxRow(
                                title: tr("Remplacer le hook de notification actuel"),
                                subtitle: tr("Mirador prévient déjà quand Claude attend une réponse"),
                                commands: status.foreignNotifications,
                                isOn: $replaceNotifications
                            )
                        }
                        if let settings {
                            SettingsRow {
                                SettingText(SettingsIndex.usageFromClaudeCode)
                                SettingsSwitch(
                                    label: SettingsIndex.usageFromClaudeCode.title,
                                    isOn: settings.usageFromClaudeCode,
                                    onChange: { isOn in change(settings, onChange) { $0.usageFromClaudeCode = isOn } })
                            }
                            .settingsAnchor(.usageFromClaudeCode)
                        }
                    } else {
                        SettingsRow {
                            SettingText(title: "Claude Code", subtitle: tr("Mirador ne peut pas lire les réglages de Claude Code pour l’instant"))
                        }
                        .settingsAnchor(.claudeCode)
                    }
                }
                HelpText(tr("Mirador ne modifie les réglages de Claude Code qu’après un clic, et toujours après une copie settings.json.bak. Pour les quotas, Mirador lance Claude Code sans message, sans hook ni serveur MCP, et lit sa réponse à « get_usage » : toutes les 2 min pendant le travail, toutes les 20 min sinon. Aucun identifiant du compte n’est lu."))
            }
        }
        StatusRuleSection(rule: statusRule, error: statusRuleError, showsText: showsRuleText, onAction: onStatusRule)
        ControlSection(title: "Linear") {
            SettingsPanel {
                LinearConnectionRow(status: linear, onOpenKey: onOpenLinearKey)
                    .settingsAnchor(.linearConnection)
            }
        }
    }

    private func claudeCodeRow(_ status: IntegrationStatus) -> some View {
        SettingsRow(alignment: .top) {
            VStack(alignment: .leading, spacing: 6) {
                Text("Claude Code")
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                if status.readable {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        StateGlyph(state: connectionState(status), size: 11)
                            .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 4 }
                        Text(status.label)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if let usageLabel, !usageLabel.isEmpty {
                        Text(usageLabel)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                } else {
                    InlineError(text: status.label)
                }
                Text(status.settingsPath)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous)))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Theme.Space.s2) {
                if status.installed {
                    Button(tr("Déconnecter")) { onDisconnect(.disconnect(settingsPath: status.settingsPath)) }
                        .buttonStyle(.window(.secondary, size: .sm))
                        .disabled(!status.readable)
                }
                if canConnect(status) {
                    Button(status.installed ? tr("Mettre à jour") : tr("Connecter Claude Code")) {
                        onConnect(.connect(options(status)))
                    }
                    .buttonStyle(.window(.ink, size: .sm))
                    .disabled(!connectChangesSomething(status))
                }
            }
            .fixedSize()
        }
    }

    /// Connected and up to date: done; to connect or to update: waits (the user's move).
    private func connectionState(_ status: IntegrationStatus) -> SessionState {
        if status.installed && status.upToDate { return .review }
        return status.installed ? .error : .idle
    }

    /// Not plugged, plugged with old hooks, or other hooks the user may want gone.
    private func canConnect(_ status: IntegrationStatus) -> Bool {
        status.readable
            && (!status.installed || !status.upToDate
                || !status.otherApps.isEmpty || !status.foreignNotifications.isEmpty)
    }

    /// Up to date already: only the checked removals would change the file.
    private func connectChangesSomething(_ status: IntegrationStatus) -> Bool {
        if !status.installed || !status.upToDate { return true }
        return (removeOtherApps && !status.otherApps.isEmpty)
            || (replaceNotifications && !status.foreignNotifications.isEmpty)
    }

    private func options(_ status: IntegrationStatus) -> SettingsConfirmation.ConnectOptions {
        let removeOthers = removeOtherApps && !status.otherApps.isEmpty
        return SettingsConfirmation.ConnectOptions(
            isUpdate: status.installed,
            settingsPath: status.settingsPath,
            removing: removeOthers ? status.otherApps : [],
            replaceNotifications: replaceNotifications && !status.foreignNotifications.isEmpty,
            removeOtherApps: removeOthers
        )
    }
}

// MARK: - Règles

/// « Toujours autorisé » : the rules Claude Code no longer asks about, and « Ajouter » to write
/// some, one or twenty at once (`AddRulesForm`). Hundreds of them (every
/// « Toujours autoriser » clicked adds one), so each file is a folded card with its count, a
/// filter opens the cards on what matches, and an open card draws its rows lazily, the first
/// `pageSize` first.
struct AllowRulesTab: View {
    /// nil while the files are being read.
    let rules: [AllowRuleView]?
    let onRemove: (AllowRuleView) -> Void
    /// nil without a core: « Ajouter » is not offered.
    var adding: AddRulesActions?
    var onAdded: () -> Void = {}
    /// Previews: the form open.
    var addPreview: AddRulesPreview?

    @State private var isAdding = false
    /// « 3 règles ajoutées · Portail client », until the next opening of the form.
    @State private var addedMessage: String?
    @State private var filter = ""
    @State private var expanded: Set<String> = []
    /// Group title → rows shown, for « Afficher les … autres ».
    @State private var shown: [String: Int] = [:]
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private static let pageSize = 60

    var body: some View {
        ControlSection(title: SettingsIndex.allowRules.title, count: rules.flatMap { $0.isEmpty ? nil : $0.count }) {
            HStack(spacing: Theme.Space.s3) {
                if let rules, !rules.isEmpty {
                    let files = Set(rules.map(\.file)).count
                    Text(tr(files, one: "\(files) fichier", other: "\(files) fichiers"))
                }
                if adding != nil, !showsForm {
                    Button {
                        addedMessage = nil
                        isAdding = true
                    } label: {
                        Label(tr("Ajouter"), systemImage: "plus")
                    }
                    .buttonStyle(.window(.secondary, size: .sm))
                    .help(tr("Ajouter des règles"))
                }
            }
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                if let adding, showsForm {
                    AddRulesForm(
                        actions: adding,
                        preview: addPreview,
                        onAdded: { message, isDone in
                            addedMessage = message
                            if isDone { isAdding = false }
                            onAdded()
                        },
                        onCancel: { isAdding = false }
                    )
                }
                if let addedMessage {
                    HStack(spacing: 6) {
                        StateGlyph(state: .review, size: 11)
                        Text(addedMessage)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink2)
                    }
                    .padding(.horizontal, 4)
                    .accessibilityElement(children: .combine)
                }
                if let rules {
                    if rules.isEmpty {
                        SettingsPanel {
                            SettingsPanelNote(text: tr("Aucune règle."))
                        }
                        .settingsAnchor(.allowRules, isList: true)
                    } else {
                        filterField
                        let groups = Self.groups(of: rules, filter: filter)
                        if groups.isEmpty {
                            SettingsPanel {
                                SettingsPanelNote(text: tr("Aucune règle ne correspond."))
                            }
                        } else {
                            ForEach(Array(groups.enumerated()), id: \.element.title) { index, group in
                                groupCard(group)
                                    .settingsAnchor(index == 0 ? .allowRules : .allowRulesGroup(group.title), isList: true)
                            }
                        }
                    }
                } else {
                    SettingsPanel {
                        SettingsPanelNote(text: tr("Lecture des règles…"), isBusy: true)
                    }
                }
                HelpText(tr("Claude Code ne demande plus d’autorisation pour ces commandes.\nTous les projets : ~/.claude/settings.json ; un projet : son .claude/settings.local.json."))
            }
        }
    }

    private var showsForm: Bool { isAdding || addPreview != nil }

    // MARK: Filter

    private static var filterPrompt: String { tr("Filtrer les règles") }

    private var filterField: some View {
        HStack(spacing: 6) {
            Image(systemName: "line.3.horizontal.decrease")
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink3)
            if drawsFieldsAsText {
                Text(filter.isEmpty ? Self.filterPrompt : filter)
                    .font(.system(size: 13))
                    .foregroundStyle(filter.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(Self.filterPrompt, text: $filter, prompt: Text(Self.filterPrompt).foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(.bodyText)
                    .foregroundStyle(Palette.ink)
                    .onExitCommand { filter = "" }
                    .accessibilityLabel(tr("Filtrer les règles"))
            }
            if !filter.isEmpty {
                Button {
                    filter = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Effacer"))
                .accessibilityLabel(tr("Effacer le filtre"))
            }
        }
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity, minHeight: 30)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.controlFill))
    }

    // MARK: Groups

    struct RuleGroup {
        var title: String
        var rules: [AllowRuleView]
        /// Before the filter.
        var total: Int
        var files: [String]
    }

    private func groupCard(_ group: RuleGroup) -> some View {
        // A filter opens every card it leaves.
        let isOpen = !filter.isEmpty || expanded.contains(group.title)
        let limit = filter.isEmpty ? (shown[group.title] ?? Self.pageSize) : Int.max
        let visible = group.rules.prefix(limit)
        return VStack(alignment: .leading, spacing: 0) {
            Button {
                // The card grows with its rows, the chevron turns: short, at once with « Réduire
                // les animations ».
                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) {
                    if expanded.contains(group.title) {
                        expanded.remove(group.title)
                    } else {
                        expanded.insert(group.title)
                    }
                }
            } label: {
                HStack(spacing: Theme.Space.s3) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Palette.ink3)
                        .rotationEffect(.degrees(isOpen ? 90 : 0))
                        .frame(width: 12)
                    SettingsRowText(title: group.title, subtitle: Self.filesLabel(group.files), subtitleLines: 1)
                    Text(filter.isEmpty || group.rules.count == group.total
                         ? "\(group.total)" : "\(group.rules.count) / \(group.total)")
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Palette.ink2)
                }
                .padding(.vertical, 10)
                .padding(.horizontal, Theme.Space.s4)
                .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(tr(group.total, one: "\(group.title), \(group.total) règle", other: "\(group.title), \(group.total) règles"))
            .accessibilityHint(isOpen ? tr("Replie la liste") : tr("Déplie la liste"))

            if isOpen {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(visible, id: \.self) { rule in
                        Rectangle()
                            .fill(Palette.line)
                            .frame(height: 1)
                        ruleRow(rule)
                    }
                    if group.rules.count > visible.count {
                        Rectangle()
                            .fill(Palette.line)
                            .frame(height: 1)
                        let rest = group.rules.count - visible.count
                        Button {
                            shown[group.title] = limit + Self.pageSize * 4
                        } label: {
                            Text(tr(rest, one: "Afficher la dernière règle", other: "Afficher les \(rest) autres règles"))
                                .font(.system(size: 12))
                                .foregroundStyle(Palette.ink2)
                                .frame(maxWidth: .infinity, minHeight: 36)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlPanel(isFlat: true)
    }

    /// Every project first, then each project by name; the core's order inside a group. Only
    /// the rules (and groups) the filter matches, when there is one.
    static func groups(of rules: [AllowRuleView], filter: String) -> [RuleGroup] {
        let words = filter.split(separator: " ").map { Self.fold(String($0)) }
        var groups: [RuleGroup] = []
        var index: [String: Int] = [:]
        for rule in rules {
            let title = rule.project ?? Self.capitalizedFirst(rule.scopeLabel)
            if let at = index[title] {
                groups[at].rules.append(rule)
                groups[at].total += 1
                if !groups[at].files.contains(rule.file) { groups[at].files.append(rule.file) }
            } else {
                index[title] = groups.count
                groups.append(RuleGroup(title: title, rules: [rule], total: 1, files: [rule.file]))
            }
        }
        if !words.isEmpty {
            groups = groups.compactMap { group in
                let title = Self.fold(group.title)
                var group = group
                group.rules = group.rules.filter { rule in
                    let text = Self.fold(rule.rule)
                    return words.allSatisfy { text.contains($0) || title.contains($0) }
                }
                return group.rules.isEmpty ? nil : group
            }
        }
        return groups.sorted { lhs, rhs in
            let left = lhs.rules.first?.project == nil ? 0 : 1
            let right = rhs.rules.first?.project == nil ? 0 : 1
            if left != right { return left < right }
            return lhs.title.compare(rhs.title, options: [.caseInsensitive, .numeric], locale: Localizer.shared.locale) == .orderedAscending
        }
    }

    private static func fold(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    }

    /// `~/.claude/settings.json`, or « 2 fichiers ».
    private static func filesLabel(_ files: [String]) -> String {
        if files.count == 1, let file = files.first {
            let home = NSHomeDirectory()
            return file.hasPrefix(home) ? "~" + file.dropFirst(home.count) : file
        }
        return tr(files.count, one: "\(files.count) fichier", other: "\(files.count) fichiers")
    }

    /// « tous les projets » → « Tous les projets ».
    private static func capitalizedFirst(_ text: String) -> String {
        guard let first = text.first else { return text }
        return first.uppercased() + text.dropFirst()
    }

    private func ruleRow(_ rule: AllowRuleView) -> some View {
        HStack(spacing: Theme.Space.s3) {
            Text(rule.rule)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .leading)
                .help(rule.rule)
            Button {
                onRemove(rule)
            } label: {
                Image(systemName: "trash")
            }
            .buttonStyle(.window(.quiet, size: .sm))
            .help(tr("Retirer la règle"))
            .accessibilityLabel(tr("Retirer \(rule.rule)"))
        }
        .padding(.vertical, 4)
        .padding(.leading, 44)
        .padding(.trailing, 10)
        .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
        .contextMenu {
            Button(tr("Copier la règle")) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(rule.rule, forType: .string)
            }
            Button(tr("Retirer la règle…"), role: .destructive) { onRemove(rule) }
        }
    }
}
