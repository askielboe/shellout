import XCTest
@testable import ShelloutBudget

// MARK: - parseMonth Tests

final class ParseMonthTests: XCTestCase {

    func testValidMonth() {
        let result = parseMonth("2025-06")
        XCTAssertEqual(result?.0, 2025)
        XCTAssertEqual(result?.1, 6)
    }

    func testJanuary() {
        let result = parseMonth("2025-01")
        XCTAssertEqual(result?.0, 2025)
        XCTAssertEqual(result?.1, 1)
    }

    func testDecember() {
        let result = parseMonth("2025-12")
        XCTAssertEqual(result?.0, 2025)
        XCTAssertEqual(result?.1, 12)
    }

    func testEmptyString() {
        XCTAssertNil(parseMonth(""))
    }

    func testInvalidFormat() {
        XCTAssertNil(parseMonth("2025"))
        XCTAssertNil(parseMonth("abc-def"))
        XCTAssertNil(parseMonth("2025/06"))
    }

    func testExtraComponents() {
        // "2025-06-15" has 3 parts, should still parse the first two
        let result = parseMonth("2025-06-15")
        XCTAssertEqual(result?.0, 2025)
        XCTAssertEqual(result?.1, 6)
    }
}

// MARK: - monthBefore Tests

final class MonthBeforeTests: XCTestCase {

    func testNormalMonth() {
        XCTAssertEqual(monthBefore("2025-06"), "2025-05")
    }

    func testJanuaryRollsBackToDecember() {
        XCTAssertEqual(monthBefore("2025-01"), "2024-12")
    }

    func testDecember() {
        XCTAssertEqual(monthBefore("2025-12"), "2025-11")
    }

    func testFebruary() {
        XCTAssertEqual(monthBefore("2025-02"), "2025-01")
    }

    func testInvalidInput() {
        XCTAssertNil(monthBefore(""))
        XCTAssertNil(monthBefore("not-a-month"))
    }
}

// MARK: - currentMonth Tests

final class CurrentMonthTests: XCTestCase {

    func testFormatIsYYYYMM() {
        let result = currentMonth()
        // Should match "YYYY-MM" format
        let parts = result.split(separator: "-")
        XCTAssertEqual(parts.count, 2)
        XCTAssertNotNil(Int(parts[0]))
        XCTAssertNotNil(Int(parts[1]))

        let month = Int(parts[1])!
        XCTAssertGreaterThanOrEqual(month, 1)
        XCTAssertLessThanOrEqual(month, 12)
    }

    func testLeadingZero() {
        let result = currentMonth()
        let parts = result.split(separator: "-")
        // Month part should be exactly 2 characters
        XCTAssertEqual(parts[1].count, 2)
    }
}

// MARK: - resolveManualAmount Tests

final class ResolveManualAmountTests: XCTestCase {

    func testAbsoluteAmount() {
        XCTAssertEqual(resolveManualAmount("500", currentBudget: 100), 500)
    }

    func testRelativeIncrease() {
        XCTAssertEqual(resolveManualAmount("+200", currentBudget: 100), 300)
    }

    func testRelativeDecrease() {
        XCTAssertEqual(resolveManualAmount("-50", currentBudget: 100), 50)
    }

    func testEmptyReturnsNil() {
        XCTAssertNil(resolveManualAmount("", currentBudget: 100))
    }

    func testWhitespaceOnlyReturnsNil() {
        XCTAssertNil(resolveManualAmount("   ", currentBudget: 100))
    }

    func testInvalidNumberReturnsNil() {
        XCTAssertNil(resolveManualAmount("abc", currentBudget: 100))
    }

    func testInvalidPlusReturnsNil() {
        XCTAssertNil(resolveManualAmount("+abc", currentBudget: 100))
    }

    func testInvalidMinusReturnsNil() {
        XCTAssertNil(resolveManualAmount("-abc", currentBudget: 100))
    }

    func testBareMinus() {
        // A lone "-" has count == 1, so it falls through to absolute parse.
        // Decimal(string: "-") returns 0 in Swift.
        XCTAssertEqual(resolveManualAmount("-", currentBudget: 100), 0)
    }

    func testDecimalAmounts() {
        XCTAssertEqual(resolveManualAmount("99.50", currentBudget: 0), Decimal(string: "99.50"))
        XCTAssertEqual(resolveManualAmount("+10.25", currentBudget: 100), Decimal(string: "110.25"))
        XCTAssertEqual(resolveManualAmount("-0.50", currentBudget: 100), Decimal(string: "99.50"))
    }

    func testTrimsWhitespace() {
        XCTAssertEqual(resolveManualAmount("  500  ", currentBudget: 0), 500)
        XCTAssertEqual(resolveManualAmount("  +100  ", currentBudget: 50), 150)
    }

    func testNegativeAbsoluteAmount() {
        // "-100" with count > 1 → relative decrease: 50 - 100 = -50
        XCTAssertEqual(resolveManualAmount("-100", currentBudget: 50), -50)
    }
}
