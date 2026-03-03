import Foundation

/// A financial transaction record, mirroring the Rust `Transaction` struct.
struct Transaction: Identifiable {
    let id: String
    let accountName: String
    let date: String          // YYYY-MM-DD
    let description: String   // displayed as "Payee"
    let categoryName: String
    let userCategory: String?
    let amount: Decimal
    let balance: Decimal
    let currency: String
    let cleared: Bool
    let nextMonth: Bool

    /// Returns the effective category, preferring user override if set.
    var displayCategory: String {
        userCategory ?? categoryName
    }

    /// Returns the month (YYYY-MM) this transaction counts toward.
    /// If `nextMonth` is set, returns the following month.
    var effectiveMonth: String {
        let baseMonth = String(date.prefix(7))
        guard nextMonth else { return baseMonth }
        let parts = baseMonth.split(separator: "-")
        guard parts.count >= 2,
              let year = Int(parts[0]),
              let month = Int(parts[1])
        else { return baseMonth }

        if month >= 12 {
            return String(format: "%d-01", year + 1)
        } else {
            return String(format: "%d-%02d", year, month + 1)
        }
    }

    /// Returns true if this transaction is on or after the budget start date.
    func isOnOrAfter(budgetStartDate: String?) -> Bool {
        guard let start = budgetStartDate else { return true }
        if nextMonth {
            let startMonth = String(start.prefix(7))
            return effectiveMonth >= startMonth
        } else {
            return date >= start
        }
    }
}

/// Defines how often a scheduled transaction repeats.
enum Recurrence: Equatable {
    case once
    case weekly
    case biweekly
    case monthly(day: Int)
    case monthlyLast
    case bimonthly
    case quarterly
    case semiannual
    case yearly

    /// Parses from database string representation.
    static func fromDBString(_ s: String) -> Recurrence? {
        switch s {
        case "once": return .once
        case "weekly": return .weekly
        case "biweekly": return .biweekly
        case "monthly_last": return .monthlyLast
        case "bimonthly": return .bimonthly
        case "quarterly": return .quarterly
        case "semiannual": return .semiannual
        case "yearly": return .yearly
        default:
            if s.hasPrefix("monthly_"), let day = Int(s.dropFirst(8)) {
                return .monthly(day: day)
            }
            return nil
        }
    }

    /// Returns average monthly frequency for budget calculations.
    var occurrencesPerMonth: Decimal {
        switch self {
        case .once: return 0
        case .weekly: return Decimal(52) / Decimal(12)
        case .biweekly: return Decimal(26) / Decimal(12)
        case .monthly, .monthlyLast: return 1
        case .bimonthly: return Decimal(1) / Decimal(2)
        case .quarterly: return Decimal(1) / Decimal(3)
        case .semiannual: return Decimal(1) / Decimal(6)
        case .yearly: return Decimal(1) / Decimal(12)
        }
    }

    /// Returns a human-readable description.
    var displayText: String {
        switch self {
        case .once: return "Once"
        case .weekly: return "Weekly"
        case .biweekly: return "Every 2 weeks"
        case .monthly: return "Monthly"
        case .monthlyLast: return "Monthly (last)"
        case .bimonthly: return "Every 2 months"
        case .quarterly: return "Every 3 months"
        case .semiannual: return "Every 6 months"
        case .yearly: return "Yearly"
        }
    }
}

/// A recurring or one-time scheduled transaction.
struct ScheduledTransaction {
    let id: String
    let description: String
    let category: String
    let amount: Decimal
    let currency: String
    let recurrence: Recurrence
    let nextDate: String       // YYYY-MM-DD
    let createdAt: String
}

/// A savings target for a budget category.
struct CategoryTarget {
    let id: String
    let categoryName: String
    let targetAmount: Decimal
    let targetDate: String     // YYYY-MM format
    let savedAmount: Decimal
    let createdAt: String
    let recurrence: Recurrence?
}

/// Aggregated budget data for a single category in a given month.
struct CategorySum {
    let category: String
    let rollover: Decimal
    let inflow: Decimal
    let outflow: Decimal
    let budget: Decimal?
    let scheduledDue: Decimal
    let scheduledSavingsNeeded: Decimal
    /// Accumulated savings already reserved for future scheduled payments.
    let scheduledSavingsAccumulated: Decimal
    let targetNeeded: Decimal
    let allCleared: Bool
    let avg12mSpending: Decimal?

    var net: Decimal {
        inflow - outflow
    }

    var balance: Decimal {
        rollover + net + (budget ?? 0)
    }

    var obligations: Decimal {
        scheduledDue + scheduledSavingsNeeded + scheduledSavingsAccumulated + targetNeeded
    }

    /// How much should be budgeted this month to stay on track.
    /// Mirrors shellout-core `CategorySum::needed`.
    var needed: Decimal {
        let availableForDue = rollover + net
        let uncoveredDue = max(scheduledDue - availableForDue, Decimal.zero)

        let savingsNeed = scheduledSavingsNeeded + targetNeeded
        let neededForSavings = max(savingsNeed - net, Decimal.zero)

        return max(uncoveredDue, neededForSavings)
    }

    var available: Decimal {
        let bal = balance
        if bal < 0 {
            return bal
        }
        return max(bal - obligations, 0)
    }
}
