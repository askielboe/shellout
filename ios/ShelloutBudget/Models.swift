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
    let notes: String?

    enum CodingKeys: String, CodingKey {
        case id, date, description, amount, balance, currency, cleared, notes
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
        notes = try container.decodeIfPresent(String.self, forKey: .notes)
    }

    init(
        id: String, accountName: String, date: String, description: String,
        categoryName: String, userCategory: String?, amount: Decimal,
        balance: Decimal, currency: String, cleared: Bool, nextMonth: Bool,
        notes: String? = nil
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
        self.notes = notes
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
            currency: currency, cleared: true, nextMonth: nextMonth,
            notes: notes
        )
    }

    /// Returns a copy with the cleared flag changed.
    func withCleared(_ cleared: Bool) -> Transaction {
        Transaction(
            id: id, accountName: accountName, date: date,
            description: description, categoryName: categoryName,
            userCategory: userCategory, amount: amount, balance: balance,
            currency: currency, cleared: cleared, nextMonth: nextMonth,
            notes: notes
        )
    }

    /// Returns a copy with the nextMonth flag changed.
    func withNextMonth(_ nextMonth: Bool) -> Transaction {
        Transaction(
            id: id, accountName: accountName, date: date,
            description: description, categoryName: categoryName,
            userCategory: userCategory, amount: amount, balance: balance,
            currency: currency, cleared: cleared, nextMonth: nextMonth,
            notes: notes
        )
    }

    /// Returns a copy with the notes changed.
    func withNotes(_ notes: String?) -> Transaction {
        Transaction(
            id: id, accountName: accountName, date: date,
            description: description, categoryName: categoryName,
            userCategory: userCategory, amount: amount, balance: balance,
            currency: currency, cleared: cleared, nextMonth: nextMonth,
            notes: notes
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
///
/// Codable implementation matches Rust serde's default enum serialization:
/// simple variants as strings (`"Once"`, `"Weekly"`), `Monthly` as `{"Monthly": day}`.
enum Recurrence: Equatable, Sendable {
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

extension Recurrence: Codable {
    private static let stringToVariant: [String: Recurrence] = [
        "Once": .once, "Weekly": .weekly, "Biweekly": .biweekly,
        "MonthlyLast": .monthlyLast, "Bimonthly": .bimonthly,
        "Quarterly": .quarterly, "Semiannual": .semiannual, "Yearly": .yearly,
    ]

    private static let variantToString: [String] = [
        "Once", "Weekly", "Biweekly", "MonthlyLast",
        "Bimonthly", "Quarterly", "Semiannual", "Yearly",
    ]

    init(from decoder: Decoder) throws {
        // Try keyed container first for {"Monthly": 15}
        if let dictContainer = try? decoder.container(keyedBy: MonthlyCodingKey.self),
           let day = try? dictContainer.decode(Int.self, forKey: .monthly) {
            self = .monthly(day: day)
            return
        }

        // Try simple string variant: "Once", "Weekly", etc.
        let container = try decoder.singleValueContainer()
        let str = try container.decode(String.self)
        if let value = Self.stringToVariant[str] {
            self = value
            return
        }

        throw DecodingError.dataCorrupted(
            DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Unknown Recurrence: \(str)")
        )
    }

    func encode(to encoder: Encoder) throws {
        switch self {
        case .monthly(let day):
            var container = encoder.container(keyedBy: MonthlyCodingKey.self)
            try container.encode(day, forKey: .monthly)
        default:
            var container = encoder.singleValueContainer()
            let label: String = {
                switch self {
                case .once: return "Once"
                case .weekly: return "Weekly"
                case .biweekly: return "Biweekly"
                case .monthlyLast: return "MonthlyLast"
                case .bimonthly: return "Bimonthly"
                case .quarterly: return "Quarterly"
                case .semiannual: return "Semiannual"
                case .yearly: return "Yearly"
                case .monthly: return "Monthly" // unreachable, handled above
                }
            }()
            try container.encode(label)
        }
    }

    private enum MonthlyCodingKey: String, CodingKey {
        case monthly = "Monthly"
    }
}

/// A recurring or one-time scheduled transaction, decoded from server JSON.
///
/// Decimal values arrive as strings from the Rust server (`rust_decimal` with `serde-with-str`).
struct ScheduledTransaction: Identifiable, Codable, Equatable, Sendable {
    let id: String
    let description: String
    let category: String
    let amount: Decimal
    let currency: String
    let recurrence: Recurrence
    let nextDate: String       // YYYY-MM-DD
    let createdAt: String

    enum CodingKeys: String, CodingKey {
        case id, description, category, amount, currency, recurrence
        case nextDate = "next_date"
        case createdAt = "created_at"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(String.self, forKey: .id)
        description = try container.decode(String.self, forKey: .description)
        category = try container.decode(String.self, forKey: .category)
        amount = Self.decimalFromString(try container.decode(String.self, forKey: .amount))
        currency = try container.decode(String.self, forKey: .currency)
        recurrence = try container.decode(Recurrence.self, forKey: .recurrence)
        nextDate = try container.decode(String.self, forKey: .nextDate)
        createdAt = try container.decode(String.self, forKey: .createdAt)
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(id, forKey: .id)
        try container.encode(description, forKey: .description)
        try container.encode(category, forKey: .category)
        try container.encode("\(amount)", forKey: .amount)
        try container.encode(currency, forKey: .currency)
        try container.encode(recurrence, forKey: .recurrence)
        try container.encode(nextDate, forKey: .nextDate)
        try container.encode(createdAt, forKey: .createdAt)
    }

    init(
        id: String, description: String, category: String,
        amount: Decimal, currency: String, recurrence: Recurrence,
        nextDate: String, createdAt: String
    ) {
        self.id = id
        self.description = description
        self.category = category
        self.amount = amount
        self.currency = currency
        self.recurrence = recurrence
        self.nextDate = nextDate
        self.createdAt = createdAt
    }

    private static func decimalFromString(_ s: String) -> Decimal {
        Decimal(string: s) ?? 0
    }
}

/// A detected recurring transaction pattern that can become a schedule, decoded from server JSON.
struct RecurringSuggestion: Identifiable, Codable, Equatable, Sendable {
    let id: String
    let description: String
    let category: String
    let meanAmount: Decimal
    let amountVariancePct: Double
    let recurrence: Recurrence
    let nextDate: String       // YYYY-MM-DD
    let confidence: Int

    enum CodingKeys: String, CodingKey {
        case id, description, category, recurrence, confidence
        case meanAmount = "mean_amount"
        case amountVariancePct = "amount_variance_pct"
        case nextDate = "next_date"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(String.self, forKey: .id)
        description = try container.decode(String.self, forKey: .description)
        category = try container.decode(String.self, forKey: .category)
        meanAmount = Self.decimalFromString(try container.decode(String.self, forKey: .meanAmount))
        amountVariancePct = try container.decode(Double.self, forKey: .amountVariancePct)
        recurrence = try container.decode(Recurrence.self, forKey: .recurrence)
        nextDate = try container.decode(String.self, forKey: .nextDate)
        confidence = try container.decode(Int.self, forKey: .confidence)
    }

    init(
        id: String, description: String, category: String,
        meanAmount: Decimal, amountVariancePct: Double,
        recurrence: Recurrence, nextDate: String, confidence: Int
    ) {
        self.id = id
        self.description = description
        self.category = category
        self.meanAmount = meanAmount
        self.amountVariancePct = amountVariancePct
        self.recurrence = recurrence
        self.nextDate = nextDate
        self.confidence = confidence
    }

    private static func decimalFromString(_ s: String) -> Decimal {
        Decimal(string: s) ?? 0
    }
}

/// Response from the suggestions endpoint containing active and ignored suggestions.
struct SuggestionsResponse: Codable, Sendable {
    let suggestions: [RecurringSuggestion]
    let ignored: [RecurringSuggestion]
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
