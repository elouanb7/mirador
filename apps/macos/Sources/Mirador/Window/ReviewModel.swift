import Foundation
import MiradorCore
import Observation
import SwiftUI

/// What the user noted on a file of « À relire », or on one of its lines. Kept here until it
/// becomes a message the user sends.
struct ReviewNote: Identifiable, Equatable {
    let id: UUID
    /// The file as the sheet names it.
    let file: String
    /// nil: the whole file.
    var anchor: Anchor?
    var text: String

    /// A line of a diff, found again by its number and its words when the sheet is read again.
    struct Anchor: Equatable {
        let number: UInt64?
        let kind: DiffKind
        let code: String

        init(_ line: DiffLineView) {
            number = line.number
            kind = line.kind
            code = line.text
        }
    }

    init(id: UUID = UUID(), file: String, anchor: Anchor? = nil, text: String) {
        self.id = id
        self.file = file
        self.anchor = anchor
        self.text = text
    }

    var comment: ReviewCommentView {
        ReviewCommentView(file: file, line: anchor?.number, code: anchor?.code, text: text)
    }
}

/// « Ouvrir dans Cursor » on a file of the work and on its lines, handed down to the diffs.
struct FileOpener {
    /// « Cursor ».
    let editor: String
    let open: (ReviewFileView, DiffLineView?) -> Void

    /// The file on its first change.
    func open(_ file: ReviewFileView) {
        open(file, file.lines.first { $0.kind == .added || $0.kind == .removed })
    }
}

extension EnvironmentValues {
    /// nil: the files do not open from here.
    @Entry var fileOpener: FileOpener?
}

/// « À relire »'s state, owned by `AppModel`: the comments stay while the page is closed.
@MainActor
@Observable
final class ReviewState {
    /// The task shown; nil: the first of the list.
    var selected: String?
    /// The part of the work picked; nil: a copy's whole work, else the last request's.
    var scope: ReviewScope?
    /// The comments not sent yet, by session.
    var notes: [String: [ReviewNote]] = [:]
    /// The line of each task in the list, by session.
    var summaries: [String: ReviewSummaryView] = [:]
    /// The sheet shown, and what it was read for.
    var sheet: ReviewSheetView?
    var shown: ReviewKey?
    /// Why the sheet could not be read, in the core's words.
    var error: String?
    /// « Publier », by session working in a copy (Window/PublishModel.swift).
    var publishing: [String: CopyPublishing] = [:]

    func scope(of session: SessionView) -> ReviewScope {
        guard session.inCopy else { return scope == .conversation ? .conversation : .lastRequest }
        return scope ?? .copy
    }
}

/// What a sheet is read for: it is read again when the session goes on.
struct ReviewKey: Hashable {
    let sessionId: String
    let scope: ReviewScope
    let lastActivityAt: Int64
}

/// What « À relire » reads and calls. `AppModel` provides it; the previews draw `ReviewPage`
/// with sample values.
@MainActor
protocol ReviewModel: AnyObject {
    var snapshot: CoreSnapshot { get }
    var review: ReviewState { get }
    /// Reads the transcript off the main thread.
    func readReview(_ key: ReviewKey) async
    /// The line of each task, one after the other, off the main thread.
    func readReviewSummaries(_ sessions: [SessionView]) async
    /// « Marquer comme relu » : « À relire » becomes « Au repos » (core `review`).
    func markSessionRead(_ sessionId: String)
    /// A file of the work in its editor, on `line` of its diff when given.
    func openFile(_ path: String, at line: DiffLineView?, of sessionId: String)
}

extension ReviewModel {
    /// What is to review, and what the user started there: a comment never disappears with its
    /// task, nor a publication under way.
    var sessionsToReview: [SessionView] {
        snapshot.sessions.filter {
            $0.state == .review || review.notes[$0.sessionId]?.isEmpty == false
                || review.publishing[$0.sessionId]?.holdsTask == true
        }
    }
}

extension AppModel: ReviewModel {
    func readReview(_ key: ReviewKey) async {
        guard let core else { return }
        if review.shown?.sessionId != key.sessionId { review.error = nil }
        let (sheet, error): (ReviewSheetView?, String?) = await Task.detached {
            do {
                return (try core.reviewSheet(sessionId: key.sessionId, scope: key.scope), nil)
            } catch {
                return (nil, coreErrorMessage(error))
            }
        }.value
        // Another task was chosen meanwhile.
        guard !Task.isCancelled else { return }
        review.shown = key
        review.error = error
        if review.sheet != sheet { review.sheet = sheet }
    }

    func openFile(_ path: String, at line: DiffLineView?, of sessionId: String) {
        // A removed line is no longer in the file: only its place is.
        let text = line.flatMap { $0.kind == .removed ? nil : $0.text }
        Task {
            await background {
                try $0.openSessionFile(sessionId: sessionId, path: path, position: line?.position, text: text)
            }
        }
    }

    func readReviewSummaries(_ sessions: [SessionView]) async {
        guard let core else { return }
        for id in sessions.map(\.sessionId) {
            let summary = await Task.detached { try? core.reviewSummary(sessionId: id) }.value
            guard !Task.isCancelled else { return }
            if review.summaries[id] != summary { review.summaries[id] = summary }
        }
    }
}
