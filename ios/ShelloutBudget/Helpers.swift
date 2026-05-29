import Foundation

/// Returns the current month as "YYYY-MM".
func initialMonth() -> String {
    let now = Date()
    let cal = Calendar.current
    let y = cal.component(.year, from: now)
    let m = cal.component(.month, from: now)
    return String(format: "%d-%02d", y, m)
}

/// Parse a month string "YYYY-MM" into (year, month) components.
func parseMonth(_ m: String) -> (Int, Int)? {
    let parts = m.split(separator: "-")
    guard parts.count >= 2,
          let year = Int(parts[0]),
          let month = Int(parts[1])
    else { return nil }
    return (year, month)
}

/// Returns the month before the given month string.
func monthBefore(_ month: String) -> String? {
    guard let (year, monthNumber) = parseMonth(month) else { return nil }
    if monthNumber <= 1 {
        return String(format: "%d-12", year - 1)
    }
    return String(format: "%d-%02d", year, monthNumber - 1)
}

/// Returns the month after the given month string.
func monthAfter(_ month: String) -> String? {
    guard let (year, monthNumber) = parseMonth(month) else { return nil }
    if monthNumber >= 12 {
        return String(format: "%d-01", year + 1)
    }
    return String(format: "%d-%02d", year, monthNumber + 1)
}

/// Returns the 3-month window `[previous, month, next]` around the given month.
///
/// Used to drive swipe-based month paging. When a neighbour can't be parsed,
/// the month itself is substituted so the window always has three entries.
func monthWindow(_ month: String) -> [String] {
    let prev = monthBefore(month) ?? month
    let next = monthAfter(month) ?? month
    return [prev, month, next]
}

/// Resolves a budget amount input string, supporting relative +/- adjustments.
///
/// - `"500"` → absolute value 500
/// - `"+100"` → currentBudget + 100
/// - `"-50"` → currentBudget - 50
/// - `""` or invalid → nil
func resolveManualAmount(_ input: String, currentBudget: Decimal) -> Decimal? {
    let text = input.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !text.isEmpty else { return nil }

    if text.hasPrefix("+") {
        let deltaText = String(text.dropFirst())
        guard let delta = Decimal(string: deltaText) else { return nil }
        return currentBudget + delta
    }
    if text.hasPrefix("-"), text.count > 1 {
        let deltaText = String(text.dropFirst())
        guard let delta = Decimal(string: deltaText) else { return nil }
        return currentBudget - delta
    }
    return Decimal(string: text)
}
