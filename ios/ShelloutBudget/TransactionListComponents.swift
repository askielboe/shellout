import SwiftUI

/// A single transaction row: payee and amount on the first line, a caption
/// subtitle plus account name and status icons (cleared / next-month / notes)
/// on the second.
///
/// The subtitle and status symbols are configurable so the same layout can show
/// either the category (transactions list) or the date (category detail), each
/// with its own icon style.
struct TransactionRowView: View {
    let transaction: Transaction
    let subtitle: String
    var clearedSymbol: String = "checkmark.circle.fill"
    var nextMonthSymbol: String = "arrow.right.circle.fill"

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(transaction.description)
                    .lineLimit(1)
                Spacer()
                Text(formatAmount(transaction.amount))
                    .monospacedDigit()
                    .foregroundStyle(amountColor(transaction.amount))
            }

            HStack {
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                if !transaction.accountName.isEmpty {
                    Text("\u{00B7} \(transaction.accountName)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                if transaction.cleared {
                    Image(systemName: clearedSymbol)
                        .font(.caption)
                        .foregroundStyle(.green)
                }
                if transaction.nextMonth {
                    Image(systemName: nextMonthSymbol)
                        .font(.caption)
                        .foregroundStyle(.orange)
                }
                if transaction.notes != nil {
                    Image(systemName: "note.text")
                        .font(.caption)
                        .foregroundStyle(.cyan)
                }
            }
        }
    }
}

/// Bottom action bar shown in multi-select mode: bulk Categorize / Approve /
/// Unapprove buttons plus a selected-count caption.
struct BulkActionBar: View {
    let selectedCount: Int
    let onCategorize: () -> Void
    let onApprove: () -> Void
    let onUnapprove: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Divider()
            HStack {
                Button(action: onCategorize) {
                    Label("Categorize", systemImage: "tag")
                }

                Spacer()

                Button(action: onApprove) {
                    Label("Approve", systemImage: "checkmark.circle")
                }

                Spacer()

                Button(action: onUnapprove) {
                    Label("Unapprove", systemImage: "xmark.circle")
                }
            }
            .padding(.horizontal)
            .padding(.vertical, 10)

            Text("\(selectedCount) selected")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.bottom, 4)
        }
        .background(.bar)
    }
}
