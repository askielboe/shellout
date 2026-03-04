import Foundation

/// URLProtocol subclass that intercepts HTTP requests for testing `SyncService`.
///
/// Set `requestHandler` before each test to provide mock responses.
/// The handler receives the full `URLRequest` so tests can assert on URL, method, headers, and body.
final class MockURLProtocol: URLProtocol, @unchecked Sendable {
    /// Handler invoked for each intercepted request. Return `(HTTPURLResponse, Data)`.
    nonisolated(unsafe) static var requestHandler: ((URLRequest) throws -> (HTTPURLResponse, Data))?

    override class func canInit(with request: URLRequest) -> Bool {
        true
    }

    override class func canonicalRequest(for request: URLRequest) -> URLRequest {
        request
    }

    override func startLoading() {
        guard let handler = MockURLProtocol.requestHandler else {
            let error = NSError(domain: "MockURLProtocol", code: 0, userInfo: [
                NSLocalizedDescriptionKey: "No requestHandler set",
            ])
            client?.urlProtocol(self, didFailWithError: error)
            return
        }

        do {
            let (response, data) = try handler(request)
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data)
            client?.urlProtocolDidFinishLoading(self)
        } catch {
            client?.urlProtocol(self, didFailWithError: error)
        }
    }

    override func stopLoading() {}
}
