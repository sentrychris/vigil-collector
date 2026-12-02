<p align="center">
  <img src="./logo.svg" alt="Vigil" width="120" />
</p>

<h1 align="center">Vigil dashboard</h1>

The full web dashboard for [Vigil](../README.md). It's a Vue 3 + TypeScript
app built with Vite, and Vigil embeds the built files in its binary and
serves them at `/`, to its full dashboard window on Windows and to any
browser. You don't deploy it separately.

In a browser the page always shows the full layout. In Vigil's full
dashboard window the navbar is also the window's title bar, and below 900
pixels wide the page switches to a compact, one-column layout.

`cargo build` in the repository root builds it for you (see
[build.rs](../build.rs)), so you only need these commands while working on
the dashboard itself. How the app works inside (stores, live data, layouts,
charts, the Settings page and the window's messages) is in
[docs/the-dashboard.md](../docs/the-dashboard.md).

## Working on it

Requirements: Node.js 20.19 or newer with npm, and Vigil running.

```sh
npm ci
npm run dev          # http://localhost:8888, hot reload
```

The dev server forwards the API (`/system`, `/network`, `/probes`,
`/worker` and the `/connect` WebSocket) to Vigil on `127.0.0.1:4500`.
Start one with `cargo run -- --foreground` in the repository root. On
Windows a plain `cargo run` moves Vigil to the tray, where it keeps running
until you quit it from there, holding the exe so the next build can't
replace it. Only one Vigil runs per computer there, so a copy that is
already running, an installed one included, stops another from starting.
The flag does nothing on Linux and macOS. Or point the dev server at
another Vigil with `VIGIL_COLLECTOR_URL`, in `.env` or in the shell (the
shell wins):

```sh
VIGIL_COLLECTOR_URL="http://192.168.1.20:4500"
```

The Settings page (`/settings`) talks to `/control`, which only Vigil's
private listener answers. To work on it, start Vigil with
`VIGIL_CONTROL_PORT` and `VIGIL_CONTROL_TOKEN` set and give `npm run dev`
the same two, in `.env` or in the shell. The dev server then also forwards
`/control` to `127.0.0.1:<VIGIL_CONTROL_PORT>` and adds the token, and the
gear in the navbar opens <http://localhost:8888/settings>. Without them the
page has no gear, and `/settings` lands on the dashboard.

```sh
VIGIL_CONTROL_PORT=4501 VIGIL_CONTROL_TOKEN=dev cargo run -- --foreground   # repository root
VIGIL_CONTROL_PORT=4501 VIGIL_CONTROL_TOKEN=dev npm run dev                 # here
```

A debug build of Vigil (`cargo run`) reads the dashboard from `dist/` on
each request, so after `npm run build-only` a reload of the page it serves
shows the new build without restarting Vigil. Only a release build embeds
the files. Set `VIGIL_SKIP_WEB_BUILD` (to any value) and `cargo build` uses
the `dist/` that is already there instead of building it again.

Checks (CI runs these):

```sh
npm run type-check                               # vue-tsc
npx vitest run --environment jsdom --root src/   # unit tests
npm run build-only                               # what build.rs runs; output in dist/
```

The unit tests sit next to the code, in `__tests__` folders under
`src/components`, `src/composables`, `src/stores` and `src/utilities`.
`npm run test:unit` runs them in watch mode.

`npm run test:e2e` is a smoke test in a real browser
([e2e/dashboard.spec.ts](e2e/dashboard.spec.ts)): it loads the dashboard
live and static, and checks that it reconnects after the live feed is
lost or goes quiet. It answers every call to Vigil itself, so it needs
no Vigil running. Playwright starts the dev server on port 8888 for it,
or uses one already running there. Run `npx playwright install chromium`
once first. CI doesn't run it. Where Playwright's own Chromium won't
install (seen with very new Node.js versions), run it in an installed
Google Chrome instead, with a config of your own that extends
`playwright.config.ts` and sets `use.channel` to `"chrome"`.

## Build-time settings

All optional. Vite reads them from `.env` (see
[.env.example](.env.example), which also lists the dev server's
`VIGIL_*` variables) or from the shell, which wins, and builds them into the
page, for `npm run dev` as well as for a build:

| Variable | Default | What |
|---|---|---|
| `VITE_APP_NAME` | `Vigil` | The small heading above the title in the navbar, the "Powered by" link in the footer, and the end of the tab title (`Host Overview \| Vigil`) |
| `VITE_APP_TITLE` | `System Monitor` | Navbar title |
| `VITE_APP_VERSION` | `APP_VERSION` in `src/version.ts` (`1.0.0`) | The version in the footer. `cargo build` sets it to Vigil's own version, so the default shows only under `npm run dev` or a build you run yourself. `npm run build` rewrites `src/version.ts` from `package.json` first |
| `VITE_DEPLOY_REGION`, `VITE_DEPLOY_INSTANCE` | empty | Labels for the machine: together as one chip in the navbar (`REGION · INSTANCE`), and each as its own pill in the footer |
| `VITE_CONNECTION_TYPE` | `websocket` | The mode a browser starts in: `websocket` for live data, `http` for a snapshot read again every 30 s. Only a browser's first visit uses it; after that the page keeps the mode it is in (see below) |

In Vigil's full dashboard window the navbar shows the mark alone, without
the name and title.

The dashboard always talks to the Vigil instance that served it, so there are
no API URL settings.

Under `cargo build` Vite still sees the shell's values, but changing one
doesn't make Cargo build the dashboard again. Cargo does that when a file
that [build.rs](../build.rs) watches changes, `.env` among them, and on
every build while `.env` doesn't exist (a watched file that is missing
always counts as changed). So for `cargo build`, put them in `.env`.

## Live and static modes

In live mode the page reads `/system`, then asks `/worker` for an id and
opens the `/connect` WebSocket. It updates with every reading Vigil sends:
every `ws_push_interval` seconds, once a second by default (see
[Configuration](../README.md#configuration)). In static mode (`http`) it
reads `/system` at once and again every 30 seconds. Static mode leaves out
the row of live charts, and the compact layout's sparklines don't move.

The switch is the bolt/pause toggle on the right of the navbar (inside the
menu in a narrow browser window). It isn't on the Settings page. The page
keeps the mode in the browser's `localStorage`, per origin, under the key
`system`, next to the theme under `theme`. Clear the `system` key to see a
new `VITE_CONNECTION_TYPE` take effect. This switch is the page's own: the
live switch in Vigil's Settings window changes only the compact window
that Vigil draws itself.

The chip in the navbar shows where the data stands: LIVE while readings
arrive, CONNECTING before the first one, RECONNECTING after the live feed
failed or was lost, STATIC in static mode, and OFFLINE when the last
static read failed.

The page reconnects by itself. When the WebSocket closes or can't open,
for example while you restart Vigil, or no reading has come for a while
(10 seconds at the default rate), it tries again after 1 second, then 2,
4 and so on, up to 30 seconds between tries, each time reading `/system`
again and asking for a new id. Meanwhile it shows the latest `/system`
reading without the live charts. The loading overlay shows only until the
page first has data; if Vigil can't be reached then, it says "Unable to
reach the system monitor. Trying again..." and goes on trying.
