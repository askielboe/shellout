#!/usr/bin/env python3
import json
import os
import sys

from playwright.sync_api import sync_playwright


def main():
    username = os.environ.get("SPIIR_USERNAME")
    password = os.environ.get("SPIIR_PASSWORD")
    output_path = sys.argv[1] if len(sys.argv) > 1 else None

    if not username or not password:
        print("Error: SPIIR_USERNAME and SPIIR_PASSWORD must be set", file=sys.stderr)
        sys.exit(1)

    if not output_path:
        print("Error: Output path must be provided as argument", file=sys.stderr)
        sys.exit(1)

    print("Starting Spiir sync...", file=sys.stderr)

    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        page = browser.new_page()

        print("Navigating to Spiir...", file=sys.stderr)
        page.goto("https://mine.spiir.dk")

        print("Logging in...", file=sys.stderr)
        page.fill("#Email", username)
        page.fill("#Password", password)
        page.click('button[type="submit"]')
        page.wait_for_load_state("networkidle")

        print("Navigating to export page...", file=sys.stderr)
        page.goto("https://mine.spiir.dk/profil/eksport")
        page.wait_for_load_state("networkidle")

        print("Downloading transactions...", file=sys.stderr)
        with page.expect_download() as download_info:
            page.click('a[href="/Profile/ExportAllPostingsToJson"]')

        download = download_info.value
        temp_path = download.path()

        with open(temp_path, "r", encoding="utf-8-sig") as f:
            data = json.load(f)

        with open(output_path, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False)

        print(f"Downloaded {len(data)} transactions", file=sys.stderr)
        browser.close()

    print("Sync complete!", file=sys.stderr)


if __name__ == "__main__":
    main()
