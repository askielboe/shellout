import XCTest
@testable import ShelloutBudget

/// Tests for `SyncService` HTTP request construction and response handling.
///
/// Uses `MockURLProtocol` to intercept all HTTP traffic without a real server.
final class SyncServiceTests: XCTestCase {
    private var session: URLSession!
    private var service: SyncService!

    override func setUp() {
        super.setUp()
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [MockURLProtocol.self]
        session = URLSession(configuration: config)
        service = SyncService(
            config: SyncConfig(serverURL: "https://example.com", apiKey: "test-key"),
            session: session
        )
    }

    override func tearDown() {
        MockURLProtocol.requestHandler = nil
        super.tearDown()
    }

    // MARK: - Helpers

    private func okResponse(url: URL, body: Data = Data()) -> (HTTPURLResponse, Data) {
        let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!
        return (response, body)
    }

    private func errorResponse(url: URL, statusCode: Int, body: String = "") -> (HTTPURLResponse, Data) {
        let response = HTTPURLResponse(url: url, statusCode: statusCode, httpVersion: nil, headerFields: nil)!
        return (response, Data(body.utf8))
    }

    // MARK: - saveBudget URL encoding

    func testSaveBudgetEncodesSlashInCategory() async throws {
        var capturedURL: URL?
        MockURLProtocol.requestHandler = { request in
            capturedURL = request.url
            return self.okResponse(url: request.url!)
        }

        try await service.saveBudget(category: "Food/Drink", month: "2025-01", amount: 100)

        XCTAssertNotNil(capturedURL)
        let urlString = capturedURL!.absoluteString
        // Slash must be encoded as %2F in the URL, not creating an extra path segment
        XCTAssertTrue(urlString.contains("Food%2FDrink"), "URL was: \(urlString)")
    }

    func testSaveBudgetEncodesUnicodeCategory() async throws {
        var capturedURL: URL?
        MockURLProtocol.requestHandler = { request in
            capturedURL = request.url
            return self.okResponse(url: request.url!)
        }

        try await service.saveBudget(category: "B\u{00F8}rn", month: "2025-01", amount: 50)

        XCTAssertNotNil(capturedURL)
        let urlString = capturedURL!.absoluteString
        // "ø" should be percent-encoded
        XCTAssertTrue(urlString.contains("%C3%B8") || urlString.contains("B%C3%B8rn"),
                       "Unicode should be encoded: \(urlString)")
    }

    func testSaveBudgetEncodesSpacesInCategory() async throws {
        var capturedURL: URL?
        MockURLProtocol.requestHandler = { request in
            capturedURL = request.url
            return self.okResponse(url: request.url!)
        }

        try await service.saveBudget(category: "Gas & Fuel", month: "2025-01", amount: 75)

        XCTAssertNotNil(capturedURL)
        let urlString = capturedURL!.absoluteString
        // Space should be encoded
        XCTAssertTrue(urlString.contains("Gas%20") || urlString.contains("Gas+"),
                       "Spaces should be encoded: \(urlString)")
    }

    func testSaveBudgetSendsCorrectMethod() async throws {
        var capturedMethod: String?
        MockURLProtocol.requestHandler = { request in
            capturedMethod = request.httpMethod
            return self.okResponse(url: request.url!)
        }

        try await service.saveBudget(category: "Food", month: "2025-01", amount: 100)

        XCTAssertEqual(capturedMethod, "PUT")
    }

    func testSaveBudgetSendsAuthHeader() async throws {
        var capturedAuth: String?
        MockURLProtocol.requestHandler = { request in
            capturedAuth = request.value(forHTTPHeaderField: "Authorization")
            return self.okResponse(url: request.url!)
        }

        try await service.saveBudget(category: "Food", month: "2025-01", amount: 100)

        XCTAssertEqual(capturedAuth, "Bearer test-key")
    }

    func testSaveBudgetSendsJSONBody() async throws {
        var capturedBody: [String: Any]?
        MockURLProtocol.requestHandler = { request in
            if let data = request.httpBody ?? request.httpBodyStream.flatMap({ stream in
                stream.open()
                let buffer = UnsafeMutablePointer<UInt8>.allocate(capacity: 4096)
                defer { buffer.deallocate() }
                let bytesRead = stream.read(buffer, maxLength: 4096)
                stream.close()
                return bytesRead > 0 ? Data(bytes: buffer, count: bytesRead) : nil
            }) {
                capturedBody = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            }
            return self.okResponse(url: request.url!)
        }

        try await service.saveBudget(category: "Food", month: "2025-01", amount: Decimal(string: "123.45")!)

        XCTAssertNotNil(capturedBody)
        XCTAssertEqual(capturedBody?["amount"] as? String, "123.45")
    }

    // MARK: - deleteBudget

    func testDeleteBudgetEncodesCategory() async throws {
        var capturedURL: URL?
        var capturedMethod: String?
        MockURLProtocol.requestHandler = { request in
            capturedURL = request.url
            capturedMethod = request.httpMethod
            return self.okResponse(url: request.url!)
        }

        try await service.deleteBudget(category: "Food/Drink", month: "2025-01")

        XCTAssertEqual(capturedMethod, "DELETE")
        XCTAssertTrue(capturedURL!.absoluteString.contains("Food%2FDrink"),
                       "URL was: \(capturedURL!.absoluteString)")
    }

    // MARK: - updateTransactionCategory

    func testUpdateCategoryEncodesTransactionId() async throws {
        var capturedURL: URL?
        var capturedMethod: String?
        MockURLProtocol.requestHandler = { request in
            capturedURL = request.url
            capturedMethod = request.httpMethod
            return self.okResponse(url: request.url!)
        }

        try await service.updateTransactionCategory(transactionId: "tx/123", category: "Food")

        XCTAssertEqual(capturedMethod, "PATCH")
        XCTAssertTrue(capturedURL!.absoluteString.contains("tx%2F123"),
                       "URL was: \(capturedURL!.absoluteString)")
    }

    // MARK: - fetchBudgetViewData

    func testFetchBudgetViewDecodesResponse() async throws {
        let json = """
        {
            "category_sums": [{
                "category": "Food",
                "rollover": "100",
                "inflow": "0",
                "outflow": "50",
                "budget": "200",
                "scheduled_due": "0",
                "scheduled_savings_needed": "0",
                "scheduled_savings_accumulated": "0",
                "target_needed": "0",
                "all_cleared": true,
                "avg_12m_spending": "75"
            }],
            "category_order": ["=Essentials", "Food"],
            "hidden_categories": [],
            "ignored_categories": [],
            "inflow_categories": [],
            "transactions": [],
            "budget_start_date": null
        }
        """

        MockURLProtocol.requestHandler = { request in
            let response = HTTPURLResponse(
                url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil
            )!
            return (response, Data(json.utf8))
        }

        let data = try await service.fetchBudgetViewData(month: "2025-01")

        XCTAssertEqual(data.categorySums.count, 1)
        XCTAssertEqual(data.categorySums[0].category, "Food")
        XCTAssertEqual(data.categorySums[0].budget, 200)
        XCTAssertEqual(data.categoryOrder, ["=Essentials", "Food"])
    }

    // MARK: - Error handling

    func testServerErrorThrowsSyncError() async {
        MockURLProtocol.requestHandler = { request in
            return self.errorResponse(url: request.url!, statusCode: 500, body: "Internal Error")
        }

        do {
            _ = try await service.fetchBudgetViewData(month: "2025-01")
            XCTFail("Expected error")
        } catch let error as SyncError {
            if case .serverError(let code, let body) = error {
                XCTAssertEqual(code, 500)
                XCTAssertEqual(body, "Internal Error")
            } else {
                XCTFail("Expected serverError, got \(error)")
            }
        } catch {
            XCTFail("Expected SyncError, got \(error)")
        }
    }

    func testSaveBudgetServerErrorThrows() async {
        MockURLProtocol.requestHandler = { request in
            return self.errorResponse(url: request.url!, statusCode: 404, body: "Not Found")
        }

        do {
            try await service.saveBudget(category: "Food", month: "2025-01", amount: 100)
            XCTFail("Expected error")
        } catch let error as SyncError {
            if case .serverError(let code, _) = error {
                XCTAssertEqual(code, 404)
            } else {
                XCTFail("Expected serverError, got \(error)")
            }
        } catch {
            XCTFail("Expected SyncError, got \(error)")
        }
    }
}
