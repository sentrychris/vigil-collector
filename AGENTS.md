# AGENTS.md

Notes for coding agents working on Vigil.

Vigil is a lightweight system monitor written in Rust. It watches CPU
temperature, usage and frequency; GPU temperature, usage and memory; RAM;
disks; network; online service checks; and the top 10 processes by CPU, GPU
or memory. On Windows it lives in the system tray, draws its own compact
window and Settings window with Slint (software-rendered, no browser), and
opens a fuller Vue dashboard in a WebView2 window. On Linux and macOS it
runs headless. Everywhere, it serves that dashboard and an HTTP/WebSocket
API to any browser, which is how it monitors remotely.

Vigil is only a system monitor. An earlier "Vigil Hub" / "Vigil Pro"
platform was removed completely: don't bring it back or describe Vigil in
those terms, and remove any leftover you find in code, comments or docs.

## Read first

The docs describe the code as it is. Start with the architecture, then go
to whichever doc covers the part you're changing:

| Doc | What it covers |
|---|---|
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Every file and what it does, which platforms build what, threads, the supervisor, the windows and the control API, config files, and the invariants a change must keep |
| [docs/how-it-flows.md](docs/how-it-flows.md) | Step-by-step traces: start-up, a sampler tick, a request, a WebSocket session, a change made in Settings, shutdown |
| [docs/runtime-semantics.md](docs/runtime-semantics.md) | The Tokio runtime and each channel, lock and thread Vigil uses |
| [docs/the-sampler.md](docs/the-sampler.md) | The sampler and each metric's collector, per platform |
| [docs/the-dashboard.md](docs/the-dashboard.md) | The Vue dashboard in `web/`: stores, transport, charts, layouts, the window bridge |
| [web/BRANDING.md](web/BRANDING.md) | Colours, type, spacing and motion for every Vigil surface |
| [README.md](README.md) | Building, running, configuration, and the HTTP/WebSocket API |

## Checks

CI runs these, and a change should pass them all. From the repo root:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

From `web/` (Node.js 20.19 or newer):

```sh
npm ci
npm run type-check
npx vitest run --environment jsdom --root src/
npm run build-only
```

`npm run test:e2e` is a Playwright smoke test of the dashboard against a
mocked API. It isn't in CI. Run `npx playwright install chromium` once
before it.

Things worth knowing:

- `build.rs` builds the dashboard (`npm ci` if `web/node_modules` is
  missing, then `npm run build-only`) whenever Cargo reruns it: when the
  dashboard's sources under `web/` change, but also when the layouts in
  `ui/` or their fonts change and, for Windows targets, `Cargo.toml`.
  Set `VIGIL_SKIP_WEB_BUILD=1` to reuse the `web/dist` you have, which
  keeps Rust-only work fast; the build stops if `web/dist/index.html` is
  missing.
- On Windows, run Vigil with `cargo run -- --foreground`. A plain
  `cargo run` hands over to a tray copy that keeps running and holds the
  exe. Only one Vigil runs per computer, so a copy already running stops
  a new one.
- Platform code sits behind `#[cfg(...)]`. Code for Linux or macOS only
  compiles there (CI has jobs for both). For Windows code, also check the
  MinGW target if you can (see the README's Development section).
- The compact and Settings windows' tests draw them headless on every
  platform. Set `VIGIL_PREVIEW_DIR` to a folder that exists to save what
  they draw as PNGs.

## Conventions

- Keep the runtime thread free. The Tokio runtime has a single thread, so
  work that can block (sysinfo refreshes, file reads, name lookups) goes
  to `spawn_blocking` or a thread of its own; the few places that still
  block it are listed under
  [Critical invariants](docs/ARCHITECTURE.md#critical-invariants). HTTP
  and WebSocket handlers never call sysinfo: they read what the sampler
  has already cached.
- Release builds abort on panic, so a panic anywhere ends Vigil. Don't
  panic on anything from outside: settings files, sensor readings,
  requests.
- Comments are plain English, with code names in double backticks
  (``` ``name`` ```); items and modules get `///` and `//!` doc comments.
  Comments and UI text use British spelling (colour, behaviour,
  minimised).
- Fix the root cause, keep changes small, and add a test for changed
  behaviour where the code can be tested: a `#[cfg(test)]` module in
  Rust, or a vitest spec in the nearby `__tests__` folder in `web/`.
- Update the docs in the same change as the behaviour they describe.
  Docs say what the code does now, and never cite line numbers.
