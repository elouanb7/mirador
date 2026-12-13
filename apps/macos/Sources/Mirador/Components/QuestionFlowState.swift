import Foundation
import MiradorCore

/// An answer to one question: the options chosen (the one clicked, or those ticked) and the free
/// answer typed in « Autre réponse ».
struct QuestionAnswer: Equatable {
    var options: [String] = []
    var other = ""

    /// The free answer, without its surrounding blanks.
    var trimmedOther: String { other.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// What the core receives for it: the options in the question's order (not the order of the
    /// clicks), then the free answer, joined with ", "; nil when there is nothing.
    func text(in question: QuestionView) -> String? {
        var labels = question.options.filter(options.contains)
        if !trimmedOther.isEmpty { labels.append(trimmedOther) }
        return labels.isEmpty ? nil : labels.joined(separator: ", ")
    }
}

/// Where the answers to a request's questions stand; the notch and the window share it.
///
/// With several questions, each one has a tab. An answer is recorded (a click on a single
/// choice, the confirm button or ↩ otherwise), then the next question without an answer shows.
/// Answers can be changed until « Envoyer les réponses », the only way they leave: the state
/// never sends anything. With one question, the view sends the answer as soon as it is
/// recorded, as before.
struct QuestionFlowState {
    let questions: [QuestionView]
    /// The question shown.
    private(set) var index = 0
    /// The answers recorded, by question.
    private var recorded: [Int: QuestionAnswer] = [:]
    /// What was ticked or typed on a question since, not recorded yet.
    private var edits: [Int: QuestionAnswer] = [:]

    init(questions: [QuestionView]) {
        self.questions = questions
    }

    var current: QuestionView? {
        questions.indices.contains(index) ? questions[index] : nil
    }

    /// Several questions: a tab each, and « Envoyer les réponses » to send them all.
    var hasTabs: Bool { questions.count > 1 }

    /// The words of a question's tab: its short title, else « Question 2 ».
    func title(of position: Int) -> String {
        if let header = questions[position].header, !header.isEmpty { return header }
        return tr("Question \(position + 1)")
    }

    /// What the current question shows: what was ticked or typed, else its recorded answer.
    var shown: QuestionAnswer { shown(at: index) }

    /// The option recorded for the current question (one answer), while it still holds.
    var chosenOption: String? {
        guard let question = current, !question.multiSelect, isAnswered(index),
              shown.trimmedOther.isEmpty
        else { return nil }
        return recorded[index]?.options.first
    }

    /// A question has an answer when one was recorded and what it shows still says the same.
    func isAnswered(_ position: Int) -> Bool {
        guard questions.indices.contains(position),
              let answer = recorded[position]?.text(in: questions[position])
        else { return false }
        return onScreen(at: position) == answer
    }

    /// Every question has an answer: « Envoyer les réponses » can send them.
    var isComplete: Bool {
        !questions.isEmpty && questions.indices.allSatisfy(isAnswered)
    }

    /// Another question than the current one still waits for an answer.
    var othersWait: Bool {
        questions.indices.contains { $0 != index && !isAnswered($0) }
    }

    /// Question text → answer, as the core takes it (`answer`): the recorded answers.
    var answers: [String: String] {
        var result: [String: String] = [:]
        for (position, answer) in recorded {
            guard questions.indices.contains(position), let text = answer.text(in: questions[position]) else { continue }
            result[questions[position].question] = text
        }
        return result
    }

    /// Shows a question; its answer, or what was ticked or typed on it, comes back with it.
    mutating func show(_ position: Int) {
        guard questions.indices.contains(position) else { return }
        index = position
    }

    /// Ticks or unticks an option of the current question (several answers).
    mutating func toggle(_ option: String) {
        var edit = shown
        if let position = edit.options.firstIndex(of: option) {
            edit.options.remove(at: position)
        } else {
            edit.options.append(option)
        }
        edits[index] = edit
    }

    /// The free answer of the current question, as typed.
    mutating func setOther(_ text: String) {
        guard let question = current else { return }
        // One answer: the text replaces the option; several: it joins the ticked ones.
        var edit = question.multiSelect ? shown : QuestionAnswer()
        edit.other = text
        edits[index] = edit
    }

    /// Drops what was typed in « Autre réponse » since the last recorded answer.
    mutating func cancelOther() {
        guard let question = current else { return }
        if question.multiSelect {
            var edit = shown
            edit.other = recorded[index]?.other ?? ""
            edits[index] = edit
        } else {
            edits[index] = nil
        }
    }

    /// Records an option of the current question (one answer).
    mutating func choose(_ option: String) {
        record(QuestionAnswer(options: [option]))
    }

    /// Records what the current question shows: the ticked options and the free answer (several
    /// answers), the free answer (one). False when there is nothing to record.
    @discardableResult
    mutating func confirm() -> Bool {
        guard let question = current else { return false }
        let answer = question.multiSelect
            ? QuestionAnswer(options: question.options.filter(shown.options.contains), other: shown.trimmedOther)
            : QuestionAnswer(other: shown.trimmedOther)
        guard answer.text(in: question) != nil else { return false }
        record(answer)
        return true
    }

    /// Keeps the answer, then shows the next question without one (after this one, then from
    /// the start); stays here once they all have one.
    private mutating func record(_ answer: QuestionAnswer) {
        recorded[index] = answer
        edits[index] = nil
        let after = Array(questions.indices.suffix(from: index + 1))
        let before = Array(questions.indices.prefix(upTo: index))
        if let next = (after + before).first(where: { !isAnswered($0) }) {
            index = next
        }
    }

    private func shown(at position: Int) -> QuestionAnswer {
        edits[position] ?? recorded[position] ?? QuestionAnswer()
    }

    /// The answer the question shows: the ticked options and the free answer (several); the
    /// free answer, else the recorded option (one).
    private func onScreen(at position: Int) -> String? {
        let question = questions[position]
        let answer = shown(at: position)
        if question.multiSelect { return answer.text(in: question) }
        return answer.trimmedOther.isEmpty ? recorded[position]?.options.first : answer.trimmedOther
    }
}
