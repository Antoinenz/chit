# Building and releasing

## Building

```
cargo run              # debug build
cargo test             # unit tests, including the PDF writer
cargo clippy --all-targets -- -D warnings
scripts/check-writing.sh
```

Linux needs `libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev`.

`CHIT_DATA_DIR=/some/folder` makes Chit use that folder instead of the real data folder, and `CHIT_VIEW=invoices` (or `clients`, `you`) opens on that section. Both are for testing and screenshots.

To look at sample PDFs: `CHIT_SAMPLE_DIR=/tmp cargo test write_samples -- --ignored`.

## Code

| File | What's in it |
|---|---|
| `src/model.rs` | the data, money, tax, dates, tokens, numbering, making an invoice from a job |
| `src/store.rs` | loading and saving `chit.json`, the data folder, PDF paths |
| `src/layout.rs` | lays an invoice out on A4 pages as text runs and rules |
| `src/pdf.rs` | writes those pages to a PDF with krilla |
| `src/preview.rs` | draws the same pages in the window |
| `src/app.rs` | the window |
| `src/menu.rs` | the native macOS menu bar, and the in-window menus elsewhere |
| `src/update.rs` | the updater |

## Icon

`assets/AppIcon.icon` is the Icon Composer source. After changing it, run `scripts/build-icon.sh` (needs Xcode) and commit what it writes to `assets/`.

## Releasing

1. Bump `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, and add a section to `CHANGELOG.md`.
2. Commit, then tag: `git tag v0.2.0 && git push && git push --tags`.
3. The Release workflow builds macOS (universal `.app` in a zip and a dmg), Windows (installer and zip) and Linux (tarballs and `.deb` for x86_64 and aarch64), writes `SHA256SUMS`, signs it and publishes the release with the changelog section as notes.

The signing key is an Ed25519 key. The private half is in the repo secret `CHIT_SIGNING_KEY` and in `~/.config/chit-release/signing-key.pem` on the maintainer's Mac; the public half is built into `src/update.rs`. Losing the private key means existing copies can't update themselves any more, so keep the copy.
