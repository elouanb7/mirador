import MiradorCore
import SwiftUI

/// « 1–10 sur 43 ‹ › » at the right of a section's header, for a list longer than a page: the
/// page stays put, the user moves through it. Nothing when everything fits on one page. The
/// core slices the list and words it (`pageSlice`), the same for the Windows and Linux app.
struct PageControl: View {
    let slice: PageSlice
    /// The page asked for, from 0.
    let onPage: (Int) -> Void

    var body: some View {
        if slice.pages > 1 {
            HStack(spacing: 2) {
                Text(slice.label)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize()
                    .padding(.trailing, Theme.Space.s1)
                Button { onPage(Int(slice.page) - 1) } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 11, weight: .semibold))
                        .frame(width: 14)
                }
                .disabled(!slice.hasPrevious)
                .help(tr("Page précédente"))
                .accessibilityLabel(tr("Page précédente"))
                Button { onPage(Int(slice.page) + 1) } label: {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .frame(width: 14)
                }
                .disabled(!slice.hasNext)
                .help(tr("Page suivante"))
                .accessibilityLabel(tr("Page suivante"))
            }
            .buttonStyle(.window(.quiet, size: .sm))
            .fixedSize()
            .accessibilityElement(children: .contain)
            .accessibilityLabel(slice.label)
        }
    }
}

/// The lists of a page and the page each one shows, by list; kept while the window lives (a
/// refresh of the data keeps it, a shorter list brings it back to its last page).
struct ListPages {
    private var pages: [String: Int] = [:]

    /// The page of `items` to show, `size` a page, and the items on it.
    func slice<Item>(_ items: [Item], list: String, size: UInt32) -> (slice: PageSlice, items: [Item]) {
        let asked = UInt32(max(pages[list] ?? 0, 0))
        let slice = pageSlice(total: UInt32(items.count), pageSize: size, page: asked)
        return (slice, Array(items[Int(slice.start)..<Int(slice.end)]))
    }

    mutating func show(_ page: Int, of list: String) {
        pages[list] = max(page, 0)
    }

    /// Back to the first page (the filters changed).
    mutating func reset(_ list: String) {
        pages[list] = nil
    }
}
