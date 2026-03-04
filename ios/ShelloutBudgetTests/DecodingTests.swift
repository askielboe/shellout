import XCTest
@testable import ShelloutBudget

// MARK: - Transaction Decoding

final class TransactionDecodingTests: XCTestCase {

    func testDecodeFullTransaction() throws {
        let json = """
        {
            "id": "tx-123",
            "account_name": "Checking",
            "date": "2025-06-15",
            "description": "Grocery Store",
            "category_name": "Food",
            "user_category": "Groceries",
            "amount": "-42.50",
            "balance": "1234.00",
            "currency": "DKK",
            "cleared": true,
            "next_month": false
        }
        """
        let tx = try JSONDecoder().decode(Transaction.self, from: Data(json.utf8))
        XCTAssertEqual(tx.id, "tx-123")
        XCTAssertEqual(tx.accountName, "Checking")
        XCTAssertEqual(tx.date, "2025-06-15")
        XCTAssertEqual(tx.description, "Grocery Store")
        XCTAssertEqual(tx.categoryName, "Food")
        XCTAssertEqual(tx.userCategory, "Groceries")
        XCTAssertEqual(tx.amount, Decimal(string: "-42.50"))
        XCTAssertEqual(tx.balance, Decimal(string: "1234.00"))
        XCTAssertEqual(tx.currency, "DKK")
        XCTAssertTrue(tx.cleared)
        XCTAssertFalse(tx.nextMonth)
    }

    func testDecodeNullUserCategory() throws {
        let json = """
        {
            "id": "tx-1",
            "account_name": "Acc",
            "date": "2025-01-01",
            "description": "Test",
            "category_name": "Cat",
            "user_category": null,
            "amount": "0",
            "balance": "0",
            "currency": "USD",
            "cleared": false,
            "next_month": false
        }
        """
        let tx = try JSONDecoder().decode(Transaction.self, from: Data(json.utf8))
        XCTAssertNil(tx.userCategory)
    }

    func testDecodeMissingUserCategory() throws {
        let json = """
        {
            "id": "tx-1",
            "account_name": "Acc",
            "date": "2025-01-01",
            "description": "Test",
            "category_name": "Cat",
            "amount": "0",
            "balance": "0",
            "currency": "USD",
            "cleared": false,
            "next_month": false
        }
        """
        let tx = try JSONDecoder().decode(Transaction.self, from: Data(json.utf8))
        XCTAssertNil(tx.userCategory)
    }

    func testDecodeStringAmountsToDecimal() throws {
        let json = """
        {
            "id": "tx-1",
            "account_name": "Acc",
            "date": "2025-01-01",
            "description": "Test",
            "category_name": "Cat",
            "amount": "99999.99",
            "balance": "-0.01",
            "currency": "DKK",
            "cleared": false,
            "next_month": false
        }
        """
        let tx = try JSONDecoder().decode(Transaction.self, from: Data(json.utf8))
        XCTAssertEqual(tx.amount, Decimal(string: "99999.99"))
        XCTAssertEqual(tx.balance, Decimal(string: "-0.01"))
    }

    func testDecodeInvalidAmountDefaultsToZero() throws {
        let json = """
        {
            "id": "tx-1",
            "account_name": "Acc",
            "date": "2025-01-01",
            "description": "Test",
            "category_name": "Cat",
            "amount": "not-a-number",
            "balance": "also-bad",
            "currency": "DKK",
            "cleared": false,
            "next_month": false
        }
        """
        let tx = try JSONDecoder().decode(Transaction.self, from: Data(json.utf8))
        XCTAssertEqual(tx.amount, 0)
        XCTAssertEqual(tx.balance, 0)
    }
}

// MARK: - CategorySum Decoding

final class CategorySumDecodingTests: XCTestCase {

    func testDecodeFullCategorySum() throws {
        let json = """
        {
            "category": "Food",
            "rollover": "100.00",
            "inflow": "50.00",
            "outflow": "30.00",
            "budget": "200.00",
            "scheduled_due": "10.00",
            "scheduled_savings_needed": "20.00",
            "scheduled_savings_accumulated": "5.00",
            "target_needed": "15.00",
            "all_cleared": true,
            "avg_12m_spending": "45.00"
        }
        """
        let sum = try JSONDecoder().decode(CategorySum.self, from: Data(json.utf8))
        XCTAssertEqual(sum.category, "Food")
        XCTAssertEqual(sum.rollover, Decimal(string: "100.00"))
        XCTAssertEqual(sum.inflow, Decimal(string: "50.00"))
        XCTAssertEqual(sum.outflow, Decimal(string: "30.00"))
        XCTAssertEqual(sum.budget, Decimal(string: "200.00"))
        XCTAssertEqual(sum.scheduledDue, Decimal(string: "10.00"))
        XCTAssertEqual(sum.scheduledSavingsNeeded, Decimal(string: "20.00"))
        XCTAssertEqual(sum.scheduledSavingsAccumulated, Decimal(string: "5.00"))
        XCTAssertEqual(sum.targetNeeded, Decimal(string: "15.00"))
        XCTAssertTrue(sum.allCleared)
        XCTAssertEqual(sum.avg12mSpending, Decimal(string: "45.00"))
    }

    func testDecodeNullOptionals() throws {
        let json = """
        {
            "category": "Misc",
            "rollover": "0",
            "inflow": "0",
            "outflow": "0",
            "budget": null,
            "scheduled_due": "0",
            "scheduled_savings_needed": "0",
            "scheduled_savings_accumulated": "0",
            "target_needed": "0",
            "all_cleared": false,
            "avg_12m_spending": null
        }
        """
        let sum = try JSONDecoder().decode(CategorySum.self, from: Data(json.utf8))
        XCTAssertNil(sum.budget)
        XCTAssertNil(sum.avg12mSpending)
        XCTAssertFalse(sum.allCleared)
    }

    func testDecodeInvalidAmountDefaultsToZero() throws {
        let json = """
        {
            "category": "X",
            "rollover": "invalid",
            "inflow": "0",
            "outflow": "0",
            "scheduled_due": "0",
            "scheduled_savings_needed": "0",
            "scheduled_savings_accumulated": "0",
            "target_needed": "0",
            "all_cleared": true
        }
        """
        let sum = try JSONDecoder().decode(CategorySum.self, from: Data(json.utf8))
        XCTAssertEqual(sum.rollover, 0)
    }
}

// MARK: - BudgetViewData Decoding

final class BudgetViewDataDecodingTests: XCTestCase {

    func testDecodeFullResponse() throws {
        let json = """
        {
            "category_sums": [{
                "category": "Food",
                "rollover": "0",
                "inflow": "100",
                "outflow": "50",
                "budget": null,
                "scheduled_due": "0",
                "scheduled_savings_needed": "0",
                "scheduled_savings_accumulated": "0",
                "target_needed": "0",
                "all_cleared": true,
                "avg_12m_spending": null
            }],
            "category_order": ["Food", "Rent"],
            "hidden_categories": ["Hidden"],
            "ignored_categories": ["Ignored"],
            "inflow_categories": ["Salary"],
            "transactions": [{
                "id": "tx-1",
                "account_name": "Checking",
                "date": "2025-06-15",
                "description": "Store",
                "category_name": "Food",
                "amount": "-25.00",
                "balance": "500.00",
                "currency": "DKK",
                "cleared": false,
                "next_month": false
            }],
            "budget_start_date": "2025-01-01"
        }
        """
        let data = try JSONDecoder().decode(BudgetViewData.self, from: Data(json.utf8))
        XCTAssertEqual(data.categorySums.count, 1)
        XCTAssertEqual(data.categorySums[0].category, "Food")
        XCTAssertEqual(data.categoryOrder, ["Food", "Rent"])
        XCTAssertEqual(data.hiddenCategories, ["Hidden"])
        XCTAssertEqual(data.ignoredCategories, ["Ignored"])
        XCTAssertEqual(data.inflowCategories, ["Salary"])
        XCTAssertEqual(data.transactions.count, 1)
        XCTAssertEqual(data.transactions[0].id, "tx-1")
        XCTAssertEqual(data.budgetStartDate, "2025-01-01")
    }

    func testDecodeNullBudgetStartDate() throws {
        let json = """
        {
            "category_sums": [],
            "category_order": [],
            "hidden_categories": [],
            "ignored_categories": [],
            "inflow_categories": [],
            "transactions": [],
            "budget_start_date": null
        }
        """
        let data = try JSONDecoder().decode(BudgetViewData.self, from: Data(json.utf8))
        XCTAssertNil(data.budgetStartDate)
        XCTAssertTrue(data.categorySums.isEmpty)
        XCTAssertTrue(data.transactions.isEmpty)
    }
}
