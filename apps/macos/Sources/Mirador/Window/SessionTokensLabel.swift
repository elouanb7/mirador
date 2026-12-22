import MiradorCore
import SwiftUI

/// « 1,2 M tokens · contexte 84 k »: what a conversation used, subagents included, read live
/// from its transcripts by the core. A click shows its « équivalent API »: what those tokens
/// would cost billed by the API, model by model (what they cost, for a session paid with a key).
struct SessionTokensLabel: View {
    let tokens: SessionTokensView
    @State private var isShowingCost = false

    var body: some View {
        Button { isShowingCost.toggle() } label: {
            HStack(spacing: 4) {
                Text(text)
                Image(systemName: Self.currencySymbol(shownCurrency()))
                    .imageScale(.small)
            }
            .font(.captionText)
            .monospacedDigit()
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
        .help(tokens.costTitle)
        .accessibilityLabel("\(text). \(tokens.costTitle)")
        .popover(isPresented: $isShowingCost, arrowEdge: .bottom) {
            TokenCostDetail(tokens: tokens)
        }
    }

    /// The sign of the currency the amounts show in; a banknote for those without one.
    static func currencySymbol(_ code: String) -> String {
        switch code {
        case "USD", "CAD", "AUD", "NZD", "HKD", "SGD", "MXN": "dollarsign.circle"
        case "EUR": "eurosign.circle"
        case "GBP": "sterlingsign.circle"
        case "JPY", "CNY": "yensign.circle"
        case "INR": "indianrupeesign.circle"
        case "KRW": "wonsign.circle"
        case "BRL": "brazilianrealsign.circle"
        case "TRY": "turkishlirasign.circle"
        case "ILS": "shekelsign.circle"
        case "THB": "bahtsign.circle"
        default: "banknote"
        }
    }

    private var text: String {
        [tokens.totalLabel, tokens.contextLabel].compactMap { $0 }.joined(separator: " · ")
    }
}

/// The popover: the total, then each model and kind of token with its cost, then what the
/// figure means.
struct TokenCostDetail: View {
    let tokens: SessionTokensView

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            VStack(alignment: .leading, spacing: 2) {
                Text(tokens.costTitle)
                    .font(.captionText)
                    .foregroundStyle(Palette.ink3)
                Text(tokens.costLabel)
                    .font(.headline)
                    .foregroundStyle(Palette.ink)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if !tokens.costLines.isEmpty {
                Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 5) {
                    ForEach(Array(tokens.costLines.enumerated()), id: \.offset) { _, line in
                        GridRow {
                            Text(line.label)
                                .foregroundStyle(Palette.ink2)
                            Text(line.amount)
                                .foregroundStyle(Palette.ink3)
                                .gridColumnAlignment(.trailing)
                            Text(line.cost)
                                .foregroundStyle(Palette.ink)
                                .gridColumnAlignment(.trailing)
                        }
                        .font(.calloutText)
                        .monospacedDigit()
                    }
                }
            }
            Text(tokens.detail)
                .font(.captionText)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
            Text(tokens.costNote)
                .font(.captionText)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Theme.Space.s3)
        .frame(width: 340, alignment: .leading)
    }
}
