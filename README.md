# Jade

English | [日本語](README.ja.md)

Jade is a notes app for Windows that works directly on local Markdown files. It’s written in Rust with [GPUI](https://www.gpui.rs/). See [jade-md.app](https://jade-md.app/en/) for a quick look.

![A note in Jade’s light theme. The sidebar with search, status, tags, and folders is on the left. The note has a callout, a checklist, a code block, and a table](docs/screenshots/memo-light-en.png)

![A note in Jade’s dark theme with a Mermaid diagram and math. The info panel on the right shows the outline, backlinks, and tags](docs/screenshots/diagram-dark-en.png)

## Features

- **One file, one note** — Jade treats the `.md` files in the folder you open as notes. It has no database of its own, so Git, VS Code, and sync tools can work with them as plain files.
- **Markdown takes shape as you write** — Headings, tables, code blocks, math, and Mermaid diagrams show as you edit (live preview).
- **Find and connect** — Full-text search (`tag:`, `title:`, `code:`, `status:`, and regex), `[[links to notes]]`, backlinks, tags, and statuses.
- **Tools for engineers** — Table editing, copy with variables (such as `{{host}}`), masked passwords and other secrets, multiple cursors, and split view.
- **Always within reach** — Jade runs in the system tray. `Ctrl+Shift+Space` brings it up over other apps, and “Quick note” in the tray menu opens a small window to jot something down on the spot.
- **Export** — Export to HTML or PDF, or print. Images, Mermaid diagrams, and math are included.
- **Built to stay light** — The note list and search are designed to stay fast in large folders. Measurements with a folder of 20,000 files are in [docs/PERF.md](docs/PERF.md) (in Japanese).

The app is in English and Japanese. On a new install, it’s in Japanese if Windows is, and in English otherwise. You can change it in Settings.

## Install

Get one of these from the [Releases page](https://github.com/s-orita-dev/jade-md/releases).

- `Jade-Setup-<version>.exe`: The installer. It adds Jade to the Start menu and the desktop.
- `Jade-<version>-win.zip`: Extract it and run `Jade.exe`.

Neither is signed yet, so Windows may show “Windows protected your PC” the first time you run it. For the plan to sign releases, see the [Code signing policy](CODE_SIGNING_POLICY.md) (in Japanese).

## Get started

1. On the first screen, select “**Open folder**” and choose the folder for your notes (for example, `D:\Vault`). To open more folders, right-click an empty area of the sidebar and select “**Open folder…**”.
2. Press `Ctrl+N` to write, and `Ctrl+S` to save.

The built-in **help (`F1`)** covers every feature. You can also read it here: [apps/jade-gpui/assets/help.en.md](apps/jade-gpui/assets/help.en.md).

## Requirements

- Windows 11. Jade is tested only on Windows 11.
- Mermaid diagrams, math, PDF export, and printing use the WebView2 Runtime, which comes with Windows 11.
- Jade doesn’t run on macOS or Linux.

## Build from source

You need:

- Rust (stable, MSVC toolchain. Tested with 1.100.0)
- Visual Studio Build Tools (“Desktop development with C++” and the Windows SDK)
- Node.js (only for the test tools. Tested with 24)

```powershell
cargo run --release -p jade-gpui               # Run Jade
cargo run --release -p jade-gpui -- D:\Vault   # Run Jade with a folder (Jade doesn't remember this folder)
cargo build --release -p jade-gpui             # Build target\release\jade-gpui.exe
```

Jade doesn’t put app data in your note folders. For where it keeps settings and other data, see “App data location” in the help.

## Test

`tools\gate.ps1` runs the tests in stages.

```powershell
git config core.hooksPath .githooks                           # Turn on the pre-commit hook (once)
powershell -NoProfile -File tools\gate.ps1 -Stage commit      # Formatting, clippy, unit tests, and tool tests
powershell -NoProfile -File tools\gate.ps1 -Stage review      # The above, plus a release build, E2E tests, and more
```

- The E2E tests run the release build without showing a window. See [tools/e2e/README.md](tools/e2e/README.md) (in Japanese).
- Comparisons with the Electron version are skipped on PCs that don’t have its repository.

## Project layout

```
apps/jade-gpui/         The app
crates/jade-core/       Reading the vault, tags, links, search, and saving (a library with no UI dependency)
crates/jade-linebreak/  Japanese line-breaking rules
crates/jade-napi/       N-API module for calling jade-core from Node / Electron
vendor/gpui/            A copy of GPUI 0.2.2 (changes are listed in vendor/gpui/JADE.md)
vendor/resvg/           A copy of resvg 0.45.1 (changes are listed in vendor/resvg/JADE.md)
tools/                  Test stages, E2E tests, and tools for comparing with the Electron version
docs/                   Feature status, known gaps, performance records, and design notes
spikes/                 Experiments made before building
```

Code comments, commit messages, and the documents in `docs/` are in Japanese.

## Relation to the Electron version

Jade started as an Electron app (1.x). This repository (jade-rs) is its port to Rust and GPUI. The plan is to bring over every feature of the Electron version, with the same wording and behavior.

These documents are in Japanese.

| Document | Contents |
|---|---|
| [docs/PARITY.md](docs/PARITY.md) | Status of each feature (done or partial) |
| [docs/regressions.md](docs/regressions.md) | Where this version still falls short of the Electron version |
| [docs/cm-parity.md](docs/cm-parity.md) | How the editor differs from CodeMirror 6 |
| [docs/PERF.md](docs/PERF.md) | Speed and memory records |

## License

[MIT License](LICENSE).

These are included under their own licenses.

| Included | License |
|---|---|
| `vendor/gpui` (GPUI 0.2.2) | Apache-2.0 ([LICENSE-APACHE](vendor/gpui/LICENSE-APACHE)) |
| `vendor/resvg` (resvg 0.45.1) | Apache-2.0 OR MIT ([LICENSE-APACHE](vendor/resvg/LICENSE-APACHE), [LICENSE-MIT](vendor/resvg/LICENSE-MIT)) |
| Mermaid 11.17.2 | MIT ([LICENSE-mermaid](apps/jade-gpui/assets/webview/LICENSE-mermaid)) |
| KaTeX 0.16.47 | MIT ([LICENSE-katex](apps/jade-gpui/assets/webview/LICENSE-katex)). Fonts are under SIL OFL 1.1 |
| Icons (`apps/jade-gpui/assets/icons`). Some are based on [Tabler Icons](https://tabler.io/icons) | MIT ([LICENSE-tabler-icons](apps/jade-gpui/assets/LICENSE-tabler-icons)) |

The crates Jade depends on are listed in [Cargo.lock](Cargo.lock). The npm packages bundled in Mermaid and KaTeX are listed in [NOTICE-bundled.txt](apps/jade-gpui/assets/webview/NOTICE-bundled.txt).

The installer and the zip include Jade’s own license (`LICENSE.txt`) and a list of licenses for the software in `Jade.exe` (`THIRD-PARTY-LICENSES.txt`). You can create the same list with this command:

```powershell
node tools\third-party-licenses.mjs write target\THIRD-PARTY-LICENSES.txt
```
