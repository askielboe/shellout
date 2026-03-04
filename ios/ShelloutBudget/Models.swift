import Foundation

/// A financial transaction record, decoded from the server's JSON response.
///
/// Decimal values arrive as strings from the Rust server (`rust_decimal` with `serde-with-str`).
struct Transaction: Identifiable, Codable, Equatable, Sendable {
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

    enum CodingKeys: String, CodingKey {
        case id, date, description, amount, balance, currency, cleared
        case accountName = "account_name"
        case categoryName = "category_name"
        case userCategory = "user_category"
        case nextMonth = "next_month"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(String.self, forKey: .id)
        accountName = try container.decode(String.self, forKey: .accountName)
        date = try container.decode(String.self, forKey: .date)
        description = try container.decode(String.self, forKey: .description)
        categoryName = try container.decode(String.self, forKey: .categoryName)
        userCategory = try container.decodeIfPresent(String.self, forKey: .userCategory)
        amount = Self.decimalFromString(try container.decode(String.self, forKey: .amount))
        balance = Self.decimalFromString(try container.decode(String.self, forKey: .balance))
        currency = try container.decode(String.self, forKey: .currency)
        cleared = try container.decode(Bool.self, forKey: .cleared)
        nextMonth = try container.decode(Bool.self, forKey: .nextMonth)
    }

    init(
        id: String, accountName: String, date: String, description: String,
        categoryName: String, userCategory: String?, amount: Decimal,
        balance: Decimal, currency: String, cleared: Bool, nextMonth: Bool
    ) {
        self.id = id
        self.accountName = accountName
        self.date = date
        self.description = description
        self.categoryName = categoryName
        self.userCategory = userCategory
        self.amount = amount
        self.balance = balance
        self.currency = currency
        self.cleared = cleared
        self.nextMonth = nextMonth
    }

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

    /// Returns a copy with the user category changed (also sets cleared to true).
    func withUserCategory(_ category: String) -> Transaction {
        Transaction(
            id: id, accountName: accountName, date: date,
            description: description, categoryName: categoryName,
            userCategory: category, amount: amount, balance: balance,
            currency: currency, cleared: true, nextMonth: nextMonth
        )
    }

    /// Returns a copy with the cleared flag changed.
    func withCleared(_ cleared: Bool) -> Transaction {
        Transaction(
            id: id, accountName: accountName, date: date,
            description: description, categoryName: categoryName,
            userCategory: userCategory, amount: amount, balance: balance,
            currency: currency, cleared: cleared, nextMonth: nextMonth
        )
    }

    /// Returns a copy with the nextMonth flag changed.
    func withNextMonth(_ nextMonth: Bool) -> Transaction {
        Transaction(
            id: id, accountName: accountName, date: date,
            description: description, categoryName: categoryName,
            userCategory: userCategory, amount: amount, balance: balance,
            currency: currency, cleared: cleared, nextMonth: nextMonth
        )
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

    private static func decimalFromString(_ s: String) -> Decimal {
        Decimal(string: s) ?? 0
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

/// Aggregated budget data for a single category in a given month, decoded from server JSON.
///
/// Decimal values arrive as strings from the Rust server.
struct CategorySum: Codable, Equatable, Sendable {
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

    enum CodingKeys: String, CodingKey {
        case category, rollover, inflow, outflow, budget
        case scheduledDue = "scheduled_due"
        case scheduledSavingsNeeded = "scheduled_savings_needed"
        case scheduledSavingsAccumulated = "scheduled_savings_accumulated"
        case targetNeeded = "target_needed"
        case allCleared = "all_cleared"
        case avg12mSpending = "avg_12m_spending"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        category = try container.decode(String.self, forKey: .category)
        rollover = Self.decimalFromString(try container.decode(String.self, forKey: .rollover))
        inflow = Self.decimalFromString(try container.decode(String.self, forKey: .inflow))
        outflow = Self.decimalFromString(try container.decode(String.self, forKey: .outflow))
        budget = try container.decodeIfPresent(String.self, forKey: .budget).flatMap { Decimal(string: $0) }
        scheduledDue = Self.decimalFromString(try container.decode(String.self, forKey: .scheduledDue))
        scheduledSavingsNeeded = Self.decimalFromString(try container.decode(String.self, forKey: .scheduledSavingsNeeded))
        scheduledSavingsAccumulated = Self.decimalFromString(try container.decode(String.self, forKey: .scheduledSavingsAccumulated))
        targetNeeded = Self.decimalFromString(try container.decode(String.self, forKey: .targetNeeded))
        allCleared = try container.decode(Bool.self, forKey: .allCleared)
        avg12mSpending = try container.decodeIfPresent(String.self, forKey: .avg12mSpending).flatMap { Decimal(string: $0) }
    }

    init(
        category: String, rollover: Decimal, inflow: Decimal, outflow: Decimal,
        budget: Decimal?, scheduledDue: Decimal, scheduledSavingsNeeded: Decimal,
        scheduledSavingsAccumulated: Decimal, targetNeeded: Decimal,
        allCleared: Bool, avg12mSpending: Decimal?
    ) {
        self.category = category
        self.rollover = rollover
        self.inflow = inflow
        self.outflow = outflow
        self.budget = budget
        self.scheduledDue = scheduledDue
        self.scheduledSavingsNeeded = scheduledSavingsNeeded
        self.scheduledSavingsAccumulated = scheduledSavingsAccumulated
        self.targetNeeded = targetNeeded
        self.allCleared = allCleared
        self.avg12mSpending = avg12mSpending
    }

    /// Returns a copy with the budget changed.
    func withBudget(_ budget: Decimal?) -> CategorySum {
        CategorySum(
            category: category, rollover: rollover, inflow: inflow,
            outflow: outflow, budget: budget, scheduledDue: scheduledDue,
            scheduledSavingsNeeded: scheduledSavingsNeeded,
            scheduledSavingsAccumulated: scheduledSavingsAccumulated,
            targetNeeded: targetNeeded, allCleared: allCleared,
            avg12mSpending: avg12mSpending
        )
    }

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

    private static func decimalFromString(_ s: String) -> Decimal {
        Decimal(string: s) ?? 0
    }
}

/// All data needed to render the budget view for a single month, decoded from server JSON.
struct BudgetViewData: Codable, Sendable {
    let categorySums: [CategorySum]
    let categoryOrder: [String]
    let hiddenCategories: [String]
    let ignoredCategories: [String]
    let inflowCategories: [String]
    let transactions: [Transaction]
    let budgetStartDate: String?

    enum CodingKeys: String, CodingKey {
        case categorySums = "category_sums"
        case categoryOrder = "category_order"
        case hiddenCategories = "hidden_categories"
        case ignoredCategories = "ignored_categories"
        case inflowCategories = "inflow_categories"
        case transactions
        case budgetStartDate = "budget_start_date"
    }

    /// Empty instance for use in tests.
    static let empty = BudgetViewData(
        categorySums: [],
        categoryOrder: [],
        hiddenCategories: [],
        ignoredCategories: [],
        inflowCategories: [],
        transactions: [],
        budgetStartDate: nil
    )
}
