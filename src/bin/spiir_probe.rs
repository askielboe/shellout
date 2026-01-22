use reqwest::blocking::Client;
use scraper::{Html, Selector};
use std::collections::HashMap;
use std::env;
use std::fs;

const BASE_URL: &str = "https://mine.spiir.dk";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let username = env::var("SPIIR_USERNAME").ok();
    let password = env::var("SPIIR_PASSWORD").ok();

    println!("=== Spiir API Probe ===\n");

    let client = Client::builder()
        .cookie_store(true)
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()?;

    println!("Step 1: Fetching login page...");
    let login_resp = client.get(format!("{}/log-ind", BASE_URL)).send()?;
    println!("  Status: {}", login_resp.status());
    println!("  URL: {}", login_resp.url());

    println!("\n  Cookies set:");
    for (name, value) in login_resp.headers() {
        if name.as_str().to_lowercase() == "set-cookie" {
            println!("    {}", value.to_str().unwrap_or("(invalid)"));
        }
    }

    let html = login_resp.text()?;

    let document = Html::parse_document(&html);
    let input_selector = Selector::parse("input").unwrap();

    let mut csrf_token = String::new();
    println!("\n  Form fields:");
    for input in document.select(&input_selector) {
        let name = input.value().attr("name").unwrap_or("");
        let _input_type = input.value().attr("type").unwrap_or("text");
        let value = input.value().attr("value").unwrap_or("");

        if !name.is_empty() {
            let display_value = if name == "__RequestVerificationToken" {
                csrf_token = value.to_string();
                format!(
                    "{}... ({} chars)",
                    &value[..30.min(value.len())],
                    value.len()
                )
            } else {
                value.to_string()
            };
            println!("    {} = {}", name, display_value);
        }
    }

    if csrf_token.is_empty() {
        println!("\n  ERROR: No CSRF token found!");
        return Ok(());
    }
    println!("\n  CSRF token captured: {} chars", csrf_token.len());

    if let (Some(user), Some(pass)) = (&username, &password) {
        println!("\n\nStep 2: Attempting login to /log-ind...");

        let mut form_data: HashMap<&str, &str> = HashMap::new();
        form_data.insert("Email", user);
        form_data.insert("Password", pass);
        form_data.insert("RememberEmail", "false");
        form_data.insert("__RequestVerificationToken", &csrf_token);

        println!(
            "  Form data: Email={}, Password=***, RememberEmail=false, __RequestVerificationToken={}...",
            user,
            &csrf_token[..30.min(csrf_token.len())]
        );

        let login_result = client
            .post(format!("{}/log-ind", BASE_URL))
            .form(&form_data)
            .send();

        match login_result {
            Ok(resp) => {
                let status = resp.status();
                let final_url = resp.url().to_string();
                println!("  Status: {}", status);
                println!("  Final URL: {}", final_url);

                println!("\n  New cookies:");
                for (name, value) in resp.headers() {
                    if name.as_str().to_lowercase() == "set-cookie" {
                        let cookie_str = value.to_str().unwrap_or("");
                        let cookie_name = cookie_str.split('=').next().unwrap_or("");
                        println!("    {}", cookie_name);
                    }
                }

                let body = resp.text()?;

                if body.contains("Forkert") || body.contains("ugyldig") {
                    println!("\n  ❌ Login FAILED (found error message)");
                    let error_selector =
                        Selector::parse(".validation-summary-errors li, .field-validation-error")
                            .unwrap();
                    let doc = Html::parse_document(&body);
                    for err in doc.select(&error_selector) {
                        println!("    Error: {}", err.text().collect::<String>().trim());
                    }
                } else if final_url.contains("overblik")
                    || body.contains("Log ud")
                    || body.contains("Overblik")
                {
                    println!("\n  ✓ Login SUCCESSFUL!");

                    println!("\n\nStep 3: Trying export endpoint...");
                    let export_resp = client
                        .get(format!("{}/Profile/ExportAllPostingsToJson", BASE_URL))
                        .send()?;

                    println!("  Status: {}", export_resp.status());
                    println!(
                        "  Content-Type: {:?}",
                        export_resp.headers().get("content-type")
                    );
                    println!(
                        "  Content-Length: {:?}",
                        export_resp.headers().get("content-length")
                    );

                    if export_resp.status().is_success() {
                        let content_type = export_resp
                            .headers()
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string();

                        let json_text = export_resp.text()?;

                        if content_type.contains("json") || json_text.starts_with('[') {
                            println!("\n  ✓ SUCCESS! Got JSON ({} bytes)", json_text.len());
                            println!(
                                "  Preview: {}...",
                                json_text.chars().take(300).collect::<String>()
                            );

                            fs::write("spiir_export.json", &json_text)?;
                            println!("\n  Saved to spiir_export.json");
                        } else {
                            println!("\n  Got non-JSON response (might be redirect to login):");
                            println!("  {}", json_text.chars().take(500).collect::<String>());
                        }
                    } else {
                        println!("  Export request failed");
                        let body = export_resp.text()?;
                        println!("  Body: {}", body.chars().take(500).collect::<String>());
                    }
                } else {
                    println!("\n  Login result unclear.");
                    println!("  URL path: {}", final_url);
                    println!("  Body contains 'log-ind': {}", body.contains("log-ind"));
                    println!("  Body contains 'Overblik': {}", body.contains("Overblik"));

                    fs::write("login_response.html", &body)?;
                    println!("  Saved response to login_response.html for inspection");
                }
            }
            Err(e) => {
                println!("  Login request failed: {}", e);
            }
        }
    } else {
        println!("\n\n╔════════════════════════════════════════════════════════════╗");
        println!("║  To test login, set environment variables:                  ║");
        println!("║                                                             ║");
        println!("║  export SPIIR_USERNAME=your@email.com                       ║");
        println!("║  export SPIIR_PASSWORD=yourpassword                         ║");
        println!("║  cargo run --bin spiir-probe                                ║");
        println!("╚════════════════════════════════════════════════════════════╝");
    }

    Ok(())
}
