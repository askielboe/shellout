use reqwest::Client;

const SPIIR_BASE_URL: &str = "https://mine.spiir.dk";

/// Downloads all transactions from Spiir as a JSON string.
pub async fn sync_spiir(username: &str, password: &str) -> Result<String, String> {
    let client = Client::builder()
        .cookie_store(true)
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36")
        .redirect(reqwest::redirect::Policy::limited(10))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    let login_page = client
        .get(format!("{}/log-ind", SPIIR_BASE_URL))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch login page: {}", e))?;

    if !login_page.status().is_success() {
        return Err(format!(
            "Login page returned status: {}",
            login_page.status()
        ));
    }

    let html = login_page
        .text()
        .await
        .map_err(|e| format!("Failed to read login page: {}", e))?;

    let csrf_token = extract_csrf_token(&html)?;

    let login_resp = client
        .post(format!("{}/log-ind", SPIIR_BASE_URL))
        .form(&[
            ("Email", username),
            ("Password", password),
            ("RememberEmail", "false"),
            ("__RequestVerificationToken", csrf_token.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("Login request failed: {}", e))?;

    let final_url = login_resp.url().to_string();
    let body = login_resp
        .text()
        .await
        .map_err(|e| format!("Failed to read login response: {}", e))?;

    if body.contains("Forkert") || body.contains("ugyldig") {
        return Err("Login failed: invalid credentials".to_string());
    }

    if !final_url.contains("overblik") && !body.contains("Log ud") && !body.contains("Overblik") {
        return Err("Login failed: unexpected response".to_string());
    }

    let export_resp = client
        .get(format!(
            "{}/Profile/ExportAllPostingsToJson",
            SPIIR_BASE_URL
        ))
        .send()
        .await
        .map_err(|e| format!("Export request failed: {}", e))?;

    if !export_resp.status().is_success() {
        return Err(format!("Export returned status: {}", export_resp.status()));
    }

    let json_data = export_resp
        .text()
        .await
        .map_err(|e| format!("Failed to read export data: {}", e))?;

    if !json_data.starts_with('[') {
        return Err("Export did not return valid JSON".to_string());
    }

    Ok(json_data)
}

/// Extracts the CSRF token from the Spiir login page HTML.
pub fn extract_csrf_token(html: &str) -> Result<String, String> {
    let document = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("input[name='__RequestVerificationToken']")
        .map_err(|_| "Invalid selector")?;

    document
        .select(&selector)
        .next()
        .and_then(|el| el.value().attr("value"))
        .map(|s| s.to_string())
        .ok_or_else(|| "CSRF token not found".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_csrf_token_valid() {
        let html = r#"
            <html>
            <form>
                <input name="Email" type="text" />
                <input name="__RequestVerificationToken" type="hidden" value="abc123token" />
            </form>
            </html>
        "#;
        assert_eq!(extract_csrf_token(html), Ok("abc123token".to_string()));
    }

    #[test]
    fn test_extract_csrf_token_missing() {
        let html = r#"<html><body>No form here</body></html>"#;
        assert!(extract_csrf_token(html).is_err());
    }

    #[test]
    fn test_extract_csrf_token_multiple_inputs() {
        let html = r#"
            <html>
            <form>
                <input name="other_token" type="hidden" value="wrong" />
                <input name="__RequestVerificationToken" type="hidden" value="correct" />
            </form>
            </html>
        "#;
        assert_eq!(extract_csrf_token(html), Ok("correct".to_string()));
    }
}
