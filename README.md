<div align="center">

<img src="assets/icon-256.png" width="112" height="112" alt="Chit icon" />

# Chit

**Simple, free invoices that stay on your computer. A small desktop app written in Rust.**

Fill in your details once, set up a job with its charges, and make a PDF invoice whenever it's due. Chit adds it up, does the tax, fills in the dates and keeps the history.

<br>

<img src="docs/screenshots/jobs.png" width="420" alt="A job with its charges and a preview of the invoice" /> &nbsp; <img src="docs/screenshots/invoices.png" width="420" alt="The list of invoices made, with paid and late ones" />

</div>

## Features

- Your details, your clients and the jobs you bill for, each set up once
- Charges with quantity and price, summed for you, with GST or VAT added on top or included
- Dates fill themselves in: the invoice date, the due date, and `{month}` or `{last month}` in a description
- Repeating jobs (weekly to yearly) that show up as ready, or make themselves when you open Chit
- Numbering that counts up on its own, with your own prefix and padding
- PDFs named the way you like, saved to the folder you pick, with a live preview while you type
- History of every invoice: paid, unpaid, late, a search, totals for the year, and a CSV export
- One plain JSON file you can keep in OneDrive or Dropbox; nothing is sent anywhere
- Native menu bar on macOS, menus with Ctrl shortcuts on Windows and Linux, and updates itself

## Installation

Download the latest build from the [Releases](https://github.com/Antoinenz/chit/releases/latest) page.

| Platform | Installer | Portable |
|----------|-----------|----------|
| macOS (Apple silicon and Intel) | `Chit-macos-universal.dmg` | `Chit-macos-universal.zip` |
| Windows | `chit-setup-windows-x86_64.exe` | `chit-windows-x86_64.zip` |
| Linux | `chit_<version>_amd64.deb` / `_arm64.deb` | `chit-linux-x86_64.tar.gz` / `-aarch64` |

The macOS app isn't notarized. The first time, right-click it and choose Open, or run `xattr -dr com.apple.quarantine /Applications/Chit.app`.

Chit checks for a new version once a day and installs it in one click (Chit menu on macOS, Help menu elsewhere, or `chit --update`). Each download is checked against a signed list of checksums first.

To build it yourself: `cargo run --release`.

## Usage

1. Under You, fill in your name, address and bank account.
2. Under Clients, add who you bill.
3. Under Jobs, make a job, add the charges and pick the tax. Set it to repeat if it does.
4. Press Make invoice (⌘↩ or Ctrl+Enter). The PDF is saved and the invoice goes into Invoices.

More in the [guide](docs/guide/using-chit.md).

## License

[MIT](LICENSE) © Antoine Rossi. The invoice font is [IBM Plex Sans](https://github.com/IBM/plex), under the [SIL Open Font License](assets/fonts/OFL.txt).
