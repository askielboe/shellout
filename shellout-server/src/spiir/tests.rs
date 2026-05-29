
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
