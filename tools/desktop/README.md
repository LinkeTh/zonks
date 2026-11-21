# Zonks Desktop

Zonks Desktop edits Mermaid diagrams locally on Linux, Windows, and macOS. It uses the [playground editor](../playground/README.md) with native files, draft recovery, a supervised Rust renderer, and native webview PNG capture. Save writes to the current diagram file. Save As chooses another file. SVG and PNG export the full diagram with its current settings.

## Build and run

Install Rust, Bun, and the native Tauri prerequisites for your platform. Linux needs GTK 3 and WebKitGTK 4.1 (2.40 or later), Windows needs the MSVC build tools and WebView2, and macOS needs the Xcode command-line tools. On Debian or Ubuntu the packages are `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev patchelf libfuse2 fonts-liberation`, plus `xvfb` for the headless checks below. A universal macOS build needs both targets (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`) and `bun run bundle --target universal-apple-darwin --bundles app,dmg -- --locked`.

From this directory run:

```sh
bun install --cwd ../playground --frozen-lockfile
bun run dev                 # desktop window and editor hot reload on port 5174
bun run bundle -- --locked  # release installers under target/release/bundle
```

The frontend build runs the workspace font packager. The desktop crate has a separate Cargo lockfile and links the engine from this checkout. An installed app uses the system webview and ships its engine, fonts, icon packs and examples. The browser editor has its own WASM build and dev server.

## Verification

```sh
bun run frontend:build
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --example png_capture_check
node scripts/test-native-png.mjs
```

On headless Linux run the last command with `GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 xvfb-run -a`. The driver uses an isolated session and writes PNGs and its result under `target/native-png-check`. From `../playground`, run `bunx playwright install chromium` and `bun run test:desktop` for document lifecycle tests with delayed native writes.

To compare worker replies with the browser renderer, build the browser package with `cargo xtask wasm build` at the repository root, then run `cargo build --locked` and `node scripts/test-render-parity.mjs` from this directory.

## Sessions and rendering

The app stores its draft, saved file path, layout and renderer settings in `session.json` in the app's config directory (`dev.zonks.desktop` under the platform config directory). Set `ZONKS_DESKTOP_SESSION_FILE` to use a scratch session. A clean document follows changes on disk, and a dirty document restores its saved draft.

The executable's `--renderer-worker` mode serves the playground render protocol over bounded, length-prefixed frames. Each worker holds one Zonks renderer. The editor queues previews, formatting checks, exports and icon-pack updates. The work budget bounds each render; the supervisor kills a worker that answers no request within 60 s of starting it, and the editor restores fonts and registered packs on the replacement. A request the worker cannot decode fails as a configuration error.

## Webview access

The app's commands are under Tauri's ACL (the app manifest in `build.rs`) and granted to the `main` window only (`capabilities/default.json`). File dialogs run natively: `read_file`, `write_file` and `export` accept only paths a dialog chose in this session (an export destination serves one export) and the restored session's file, and writes replace files atomically. The main window stays on the app's origin; links in diagrams are not followed and open no window. PNG capture paints the exported SVG with embedded fonts on the preview background, at 2× within 8192 pixels per side and 16 million pixels.
