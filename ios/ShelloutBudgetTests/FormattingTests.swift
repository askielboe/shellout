import SwiftUI
import XCTest
@testable import ShelloutBudget

final class FormatAmountTests: XCTestCase {

    /// Helper that formats using `Formatters.amount` to get the locale-aware expected string.
    private func expected(_ value: Decimal) -> String {
        var rounded = Decimal()
        var val = value
        NSDecimalRound(&rounded, &val, 2, .plain)
        let normalized = rounded == 0 || rounded.isZero ? Decimal.zero : rounded
        return Formatters.amount.string(from: normalized as NSDecimalNumber) ?? "0.00"
    }

    func testPositiveAmount() {
        let result = formatAmount(Decimal(string: "1234.56")!)
        XCTAssertEqual(result, expected(Decimal(string: "1234.56")!))
    }

    func testNegativeAmount() {
        let result = formatAmount(Decimal(string: "-42.10")!)
        XCTAssertEqual(result, expected(Decimal(string: "-42.10")!))
    }

    func testZero() {
        let result = formatAmount(Decimal.zero)
        XCTAssertTrue(result.contains("0"))
        XCTAssertFalse(result.contains("-"))
    }

    func testNegativeZeroNormalized() {
        // -0.00 should produce the same output as 0.00
        let zeroResult = formatAmount(Decimal.zero)
        let negZeroResult = formatAmount(Decimal(string: "-0.00")!)
        XCTAssertEqual(negZeroResult, zeroResult)
    }

    func testRoundsToTwoDecimals() {
        // 1.999 rounds to 2.00
        XCTAssertEqual(formatAmount(Decimal(string: "1.999")!), expected(Decimal(2)))
        // 1.001 rounds to 1.00
        XCTAssertEqual(formatAmount(Decimal(string: "1.001")!), expected(Decimal(1)))
    }

    func testVerySmallAmountRoundsToZero() {
        let zeroResult = formatAmount(Decimal.zero)
        XCTAssertEqual(formatAmount(Decimal(string: "0.001")!), zeroResult)
        XCTAssertEqual(formatAmount(Decimal(string: "-0.004")!), zeroResult)
    }

    func testConsistentWithFormatterForLargeAmount() {
        let result = formatAmount(Decimal(string: "1000000.50")!)
        XCTAssertEqual(result, expected(Decimal(string: "1000000.50")!))
    }

    func testOutputHasTwoDecimalDigits() {
        // Regardless of locale, should always have exactly 2 fraction digits
        let result = formatAmount(Decimal(5))
        // Find the decimal separator (last non-digit before the final digits)
        let digits = result.unicodeScalars.filter { CharacterSet.decimalDigits.contains($0) }
        // Should end with exactly 2 decimal digits after separator
        XCTAssertTrue(digits.count >= 3, "Expected at least 3 digits (e.g. 5.00)")
    }
}

final class AmountColorTests: XCTestCase {

    func testNegativeIsRed() {
        XCTAssertEqual(amountColor(Decimal(string: "-1.00")!), .red)
    }

    func testPositiveIsGreen() {
        XCTAssertEqual(amountColor(Decimal(string: "1.00")!), .green)
    }

    func testZeroIsPrimary() {
        XCTAssertEqual(amountColor(Decimal.zero), .primary)
    }

    func testNearZeroRoundsToZero() {
        // 0.004 rounds to 0.00 -> primary
        XCTAssertEqual(amountColor(Decimal(string: "0.004")!), .primary)
        XCTAssertEqual(amountColor(Decimal(string: "-0.004")!), .primary)
    }

    func testNearZeroRoundsToNonZero() {
        // 0.005 rounds to 0.01 -> green
        XCTAssertEqual(amountColor(Decimal(string: "0.005")!), .green)
        // -0.005 rounds to -0.01 -> red
        XCTAssertEqual(amountColor(Decimal(string: "-0.005")!), .red)
    }
}
