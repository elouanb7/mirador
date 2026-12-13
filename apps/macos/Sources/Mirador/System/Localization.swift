import Foundation
import MiradorCore
import Observation

// « Langue » : the interface's texts in its language. Mirador is written in French: a text is its
// French version, which is also its key in the catalogs the core keeps (core/locales/<code>.json),
// shared with the core and the Windows and Linux app. The core writes its own texts (labels, dates,
// the sentences of the requests) already translated.
//
//     Text(tr("Autoriser"))
//     Text(tr("Autorisation à donner dans \(app)."))           key « Autorisation à donner dans {0}. »
//     Text(tr(count, one: "\(count) demande", other: "\(count) demandes"))
//     let titles = [trKey("Général"), …]   then   Text(tr(key: title))
//     tr("Annuler", context: "menu Édition")                    one French word, two meanings
//
// A view that calls `tr` draws again by itself when the language changes: Observation follows the
// catalog it read. Compute the text where it is shown: one kept in a `@State` or a `let` stays in
// the old language. core/tests/i18n_catalog.rs reads every `tr(…)` and `trKey(…)` literal and fails
// when one has no English translation.

/// The interface's language and its catalog. Read from any thread; changed on the main one.
@Observable
final class Localizer: @unchecked Sendable {
    static let shared = Localizer()

    @ObservationIgnored private let lock = NSLock()
    @ObservationIgnored private var storedLanguage = "fr"
    @ObservationIgnored private var storedCatalog: [String: String] = [:]

    private init() {
        let code = interfaceLanguage()
        storedLanguage = code
        storedCatalog = interfaceCatalog(code: code)
    }

    /// `fr`, `en`: the one chosen in Réglages › Général, else the system's.
    var language: String {
        access(keyPath: \.language)
        return lock.withLock { storedLanguage }
    }

    /// For what the app formats itself (dates, sorting).
    var locale: Locale { Locale(identifier: language) }

    /// The Mac's languages, the most preferred first, for « Système ». Read from the global
    /// domain: the app's own `AppleLanguages`, where `update` writes the language chosen in
    /// Mirador, comes first in `Locale.preferredLanguages` and in the system's call the core makes.
    static var systemLanguages: [String] {
        UserDefaults.standard.persistentDomain(forName: UserDefaults.globalDomain)?["AppleLanguages"] as? [String]
            ?? Locale.preferredLanguages
    }

    /// Gives the core the Mac's languages again when they change (Réglages Système › Langue et
    /// région); `onChange` when Mirador's language follows (« Système »).
    @MainActor
    static func watchSystemLanguages(_ onChange: @escaping @MainActor () -> Void) {
        let changed: @Sendable (Notification) -> Void = { _ in
            Task { @MainActor in
                if setSystemLanguages(codes: systemLanguages) { onChange() }
            }
        }
        NotificationCenter.default.addObserver(
            forName: NSLocale.currentLocaleDidChangeNotification, object: nil, queue: .main, using: changed)
        DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name("AppleLanguagePreferencesChangedNotification"), object: nil, queue: .main,
            using: changed)
    }

    /// Takes the core's language when it changed: at start, after a change of the settings.
    /// `choice` is the setting (`nil`: « Système »): what macOS draws for the app (menus of a
    /// text field, panels) follows it from the next launch.
    func update(choice: String?) {
        let defaults = UserDefaults.standard
        if let choice {
            if defaults.stringArray(forKey: "AppleLanguages") != [choice] {
                defaults.set([choice], forKey: "AppleLanguages")
            }
        } else if defaults.persistentDomain(forName: Bundle.main.bundleIdentifier ?? "")?["AppleLanguages"] != nil {
            defaults.removeObject(forKey: "AppleLanguages")
        }
        adopt(interfaceLanguage())
    }

    /// Makes `code` the interface's language: every view that shows a text draws again. The
    /// checks switch it this way, without a core.
    func adopt(_ code: String) {
        guard code != lock.withLock({ storedLanguage }) else { return }
        let catalog = interfaceCatalog(code: code)
        withMutation(keyPath: \.language) {
            lock.withLock {
                storedLanguage = code
                storedCatalog = catalog
            }
        }
    }

    /// `key` (a French text) in the interface's language; itself when the catalog misses it.
    func text(_ key: String) -> String {
        access(keyPath: \.language)
        return lock.withLock { storedCatalog[key] } ?? key
    }

    /// French: 0 and 1 take the singular; English: 1 alone.
    func isSingular<N: BinaryInteger>(_ count: N) -> Bool {
        let magnitude = count.magnitude
        return language == "fr" ? magnitude < 2 : magnitude == 1
    }
}

/// A French text of the interface with its values: `"Autorisation à donner dans \(app)."` is the
/// key « Autorisation à donner dans {0}. » and the value `app`.
struct TrText: ExpressibleByStringInterpolation, Sendable {
    let key: String
    let args: [String]

    init(stringLiteral value: String) {
        key = value
        args = []
    }

    init(stringInterpolation: Interpolation) {
        key = stringInterpolation.key
        args = stringInterpolation.args
    }

    struct Interpolation: StringInterpolationProtocol {
        var key = ""
        var args: [String] = []

        init(literalCapacity: Int, interpolationCount: Int) {
            key.reserveCapacity(literalCapacity + 3 * interpolationCount)
        }

        mutating func appendLiteral(_ literal: String) { key += literal }

        mutating func appendInterpolation<T>(_ value: T) {
            key += "{\(args.count)}"
            args.append(String(describing: value))
        }
    }
}

/// A text of the interface in its language; its values, interpolated, go in `{0}`, `{1}`….
func tr(_ text: TrText) -> String {
    fillPlaceholders(Localizer.shared.text(text.key), text.args)
}

/// The form of `count` among `one` and `other` (French texts) for the interface's language.
func tr<N: BinaryInteger>(_ count: N, one: TrText, other: TrText) -> String {
    tr(Localizer.shared.isSingular(count) ? one : other)
}

/// A text whose French has two meanings in the interface (« Annuler » : Cancel, and Undo in the
/// Edit menu): `context` tells them apart in the catalog, whose key is the text, `\u{4}`, then the
/// context. French shows the text alone.
func tr(_ text: TrText, context: String) -> String {
    let key = text.key + "\u{4}" + context
    let found = Localizer.shared.text(key)
    return fillPlaceholders(found == key ? text.key : found, text.args)
}

/// A French text known only at run time (kept in a list, received from elsewhere), in the
/// interface's language. Mark its literal with `trKey` where it is written.
func tr(key: String) -> String {
    Localizer.shared.text(key)
}

/// Marks a French text kept as it is (in a list, a constant) and translated later with
/// `tr(key:)`: the catalog check then knows it. Gives the text unchanged.
func trKey(_ key: String) -> String { key }

/// Replaces `{0}`, `{1}`… in `template` by `args`; a placeholder without a value stays.
func fillPlaceholders(_ template: String, _ args: [String]) -> String {
    guard !args.isEmpty, template.contains("{") else { return template }
    var out = ""
    var rest = Substring(template)
    while let open = rest.firstIndex(of: "{") {
        out += rest[..<open]
        let after = rest[rest.index(after: open)...]
        let digits = after.prefix(while: \.isASCII).prefix(while: \.isNumber)
        if !digits.isEmpty, let index = Int(digits), index < args.count,
           after[digits.endIndex...].first == "}" {
            out += args[index]
            rest = after[after.index(after: digits.endIndex)...]
        } else {
            out += "{"
            rest = after
        }
    }
    out += rest
    return out
}
