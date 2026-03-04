import SwiftUI

/// Cached formatters and shared formatting helpers used across views.
///
/// `NumberFormatter` and `DateFormatter` are expensive to allocate.
/// Caching them as static properties avoids per-call allocation in hot
/// render paths (list rows, scroll callbacks).
enum Formatters {
    /// Formats decimals with exactly 2 fraction digits and grouping separators.
    static let amount: NumberFormatter = {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.minimumFractionDigits = 2
        f.maximumFractionDigits = 2
        return f
    }()

    /// Formats a `Date` as "MMMM yyyy" (e.g. "March 2026").
    static let monthYear: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "MMMM yyyy"
        return f
    }()

    /// Parses "yyyy-MM-dd" date strings.
    static let dayParser: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()

    /// Formats a `Date` as "EEE d MMM" (e.g. "Tue 4 Mar").
    static let dayTitle: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "EEE d MMM"
        return f
    }()
}

/// Formats a `Decimal` as a 2-digit amount string using the cached formatter.
func formatAmount(_ value: Decimal) -> String {
    var rounded = Decimal()
    var val = value
    NSDecimalRound(&rounded, &val, 2, .plain)
    let normalized = rounded == 0 || rounded.isZero ? Decimal.zero : rounded
    return Formatters.amount.string(from: normalized as NSDecimalNumber) ?? "0.00"
}

/// Returns a color for a monetary amount: red for negative, green for positive, primary for zero.
func amountColor(_ value: Decimal) -> Color {
    var val = value
    var rounded = Decimal()
    NSDecimalRound(&rounded, &val, 2, .plain)
    if rounded < 0 { return .red }
    if rounded > 0 { return .green }
    return .primary
}
