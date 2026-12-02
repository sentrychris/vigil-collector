# Architecture

This document is the canonical map of the Vigil codebase (the `vigil-collector` repository). It
complements the user-facing summary in [README.md](../README.md#architecture)
with the contributor-level detail an agent or new maintainer needs to make
non-trivial changes safely.

For deeper dives, see:

- [how-it-flows.md](./how-it-flows.md) — end-to-end trace from process start
  to bytes-on-the-wire.
- [runtime-semantics.md](./runtime-semantics.md) — Tokio runtime model,
  concurrency primitives, ownership patterns, shutdown propagation.
- [the-sampler.md](./the-sampler.md) — sampler internals plus per-metric
  collector behaviour.
- [the-dashboard.md](./the-dashboard.md) — the Vue dashboard in `web/`: its
  stores, transport, layouts, charts and Settings page.

## One-line description

A single-process Tokio service that ticks every `ws_push_interval` (1 s by
default), builds a `Snapshot`, and publishes it four ways: three
pre-serialised JSON buffers that HTTP and WebSocket handlers read without
further work, and the `Snapshot` itself, on a watch channel, for the native
compact window. On Windows that process normally lives in the tray and draws
its own windows; on Linux and macOS it runs headless.

## Component map

```
src/
├── main.rs              entry point: Windows mode (launcher, tray, foreground), the
│                        single-instance claim, settings, logging, the Supervisor, the
│                        private listener and the tray; waits in Supervisor::run, then
│                        shuts everything down
├── supervisor.rs        owns the sampler, the settings in use and the public listener;
│                        Start/Stop/Restart/Apply/Quit over one channel; moves the
│                        listener (apply, move_to); publishes Status; run returns an
│                        error when the server stops by itself and nothing can restart it
├── cli.rs               clap flags: --address, --port, --foreground
├── config.rs            settings.json: load (first-run defaults, ~/.psmonitor migration,
│                        BOM), peek_settings (a read that never writes), validate,
│                        is_web_address, merged, atomic save; MIN_/MAX_PROBE_TIMEOUT;
│                        window.json (private port, window places, theme, live)
├── log.rs               tracing: stdout, app.log (4 MiB cap; written only while logging
│                        is on) and the last 2000 lines in memory; level and on/off
│                        changed at run time; colour decisions
├── tray.rs              Windows: the launcher hand-off, the single-instance mutex, the
│                        `tray` thread (icon, menu, message loop) that opens and owns
│                        every window, and what each opener falls back to; retries an
│                        icon the taskbar can't take; holds a sign-out until Vigil stops
├── frame.rs             Windows: what all the windows share (no title bar, remembered
│                        place, smallest size, DPI changes, taskbar icons)
├── window.rs            Windows: the full dashboard's window, a WebView2 control;
│                        a quit while it is being made is no failure (not_made)
├── window_none.rs       its stand-in where it isn't built (MinGW without the feature)
├── ico.rs               picks the right-sized image out of favicon.ico for the tray
│                        icon, its menu and the windows' taskbar icons
├── native/              what Vigil's own windows are drawn with (Slint, no browser)
│   ├── mod.rs           includes what Slint makes of ui/vigil.slint; hands the page
│   │                    picture to a layout; saves test previews
│   ├── surface.rs       Slint's platform and window adapter: where Slint paints, a
│   │                    block of pixels in memory
│   ├── backdrop.rs      the page behind a window's cards, painted per size, scaling
│   │                    and theme
│   ├── bar.rs           which part of a window's top drags it or resizes it
│   ├── keys.rs          Windows' key presses as Slint's
│   ├── clipboard.rs     what Copy and Paste in a text field use
│   └── shell.rs         Windows: the Win32 window those pixels are shown in (painting,
│                        mouse, keyboard, hit testing, Slint's clock)
├── compact/             the Vigil window: a compact dashboard
│   ├── mod.rs           which parts build where; what the tray calls
│   ├── view.rs          words the readings; keeps the sparklines' last 60 readings
│   ├── spark.rs         the sparklines' curves and the tint under them
│   ├── host.rs          Windows: the window, fed from the sampler (Feed); which
│   │                    service links open (link_to_open)
│   └── tests.rs         draws the window into a picture on every platform
├── settings/            the Settings window
│   ├── mod.rs           which parts build where; what the tray calls
│   ├── form.rs          what each form comes to: what changed, what is wrong
│   ├── log.rs           the log folded to the width of its box
│   ├── view.rs          fills the layout in; turns its buttons into requests
│   ├── host.rs          Windows: the window; does what is asked through Panel
│   └── tests.rs         draws, presses and types on it on every platform
├── snapshot.rs          shared data model + per-endpoint projections (views)
├── sampler.rs           the tick loop and its Clock (the period on a watch channel, so
│                        set_interval retimes the running loop), refresh tiers,
│                        SamplerState, the ArcSwap JSON cache and the readings watch
│                        channel
├── metrics/             per-domain collectors, called from SamplerState::refresh
│   ├── mod.rs           which collectors each platform compiles; bytes_to_gib, round1,
│   │                    round2, without_marks (trademark signs out of CPU/GPU names)
│   ├── cpu.rs           model, usage, freq, package temp, load average (Unix)
│   ├── temp_windows.rs  Windows: the `cpu-temp` reader thread (shared memory, WMI, PDH)
│   ├── temp_parse.rs    parsers for those sources (tested on every platform)
│   ├── gpu.rs           the graphics card: which reader this platform has
│   ├── gpu_windows.rs   Windows: the `gpu` reader thread (PDH counters, D3DKMT)
│   ├── gpu_counters.rs  adds those counters up (tested on every platform)
│   ├── gpu_linux.rs     Linux: what amdgpu publishes under /sys/class/drm (the card
│   │                    with the most memory, the lowest number on a tie; the first
│   │                    hwmon temperature that is plausible, first_plausible)
│   ├── pdh.rs           Windows: one performance counter over all its instances
│   ├── smbios.rs        kind and maker of the memory fitted, from the firmware
│   ├── mem.rs           total/used/free/percent (psutil-compatible)
│   ├── disk.rs          root + all mounts (statvfs / GetDiskFreeSpaceExW)
│   │                    + I/O deltas (/proc/diskstats / IOCTL_DISK_PERFORMANCE)
│   ├── net.rs           throughput: each interface's own byte delta, added up (no
│   │                    loopback; Windows NDIS filters hidden via GetIfTable2) +
│   │                    per-iface stats + /proc/net/dev drops
│   ├── platform.rs      distro, kernel, uptime string, current user
│   └── process.rs       top-N by memory, by CPU and by GPU share; PSS-or-RSS detection
└── server/              axum HTTP + WS layer
    ├── mod.rs           routes() both listeners serve, the public and private routers,
    │                    AppState, serve(), bind (port search), resolve_addr (host
    │                    names looked up on the blocking pool), browsable, the probes
    │                    client
    ├── control.rs       Panel (what Settings changes), guard, and the /control API
    ├── http.rs          POST /worker, GET /system, /network, /probes; the dashboard's
    │                    files; the public /control 404
    ├── ws.rs            WebSocket upgrade, connection cap and per-client push loop
    ├── worker.rs        single-use 5-second ids for the WS handshake; generate_id
    │                    (also the control API's token)
    └── probes.rs        service checks (parallel reqwest: HEAD, then GET on 405); the
                         timeout held to 0.1–120 s

ui/                      the native windows' layouts, in Slint's language
├── vigil.slint          the one file build.rs compiles; re-exports the others
├── compact.slint        the compact window
├── settings.slint       the Settings window
├── common.slint         font imports, the Theme/Type/Page globals, parts both use
├── icons.slint          icon outlines: Font Awesome Free, and Vigil's own graphics card
├── logo.slint           the Vigil mark
└── fonts/               the embedded TTFs, their licence (OFL.txt) and README.md

web/                     the Vue dashboard (Vite + TypeScript), embedded from web/dist and
                         served at /; its Playwright smoke test is in web/e2e; see
                         docs/the-dashboard.md
build.rs                 compiles ui/vigil.slint; runs npm ci / vite build (Node.js 20.19
                         or newer) so the binary can embed web/dist (skipped with
                         VIGIL_SKIP_WEB_BUILD); for Windows targets, gives the .exe its
                         icon and version details
Cargo.toml               dependencies per platform, the window-on-mingw feature, the
                         release profile (opt-level 3, thin LTO, strip, panic = "abort")
.cargo/config.toml       static C runtime for the Windows MSVC targets
.github/workflows/ci.yml dashboard checks; fmt, clippy, test and a release build on
                         Linux, Windows and macOS; a smoke test of that binary
systemd/                 vigil-collector.service, a unit for running it headless on Linux
docs/                    these documents
```

How the dashboard itself is built (stores, transport, layouts, charts, its
Settings page) is in [the-dashboard.md](./the-dashboard.md). This document
covers only what the native side needs from it.

## Platform support

Linux, Windows and macOS build from the same tree. Platform-specific reads
are behind `#[cfg]` in `metrics/` and `log.rs`, each with a fallback, so a
field is present with a neutral value (`0`, `""`, `null`) where it can't be
read, except the few marked "left out" below, which are omitted from the
payload (`skip_serializing_if`):

| Metric | Linux | Windows | macOS |
|---|---|---|---|
| Disk usage | `statvfs` (psutil/df arithmetic) | `GetDiskFreeSpaceExW` | `statvfs` |
| Disk I/O + IOPS | `/proc/diskstats`, every `/sys/block` device but `loop*` and `ram*` (whole disks, and stacked `dm-N` / `mdN` counted again on top of them) | `IOCTL_DISK_PERFORMANCE` on `\\.\PhysicalDriveN` | zeros |
| Disk I/O per partition (`disks[].io`) | `/proc/diskstats`, the partition's row | `IOCTL_DISK_PERFORMANCE` on `\\.\C:` (drive letters only) | left out |
| CPU temperature | sysinfo components, then `/sys/class/thermal` | HWiNFO / Afterburner shared memory, LibreHardwareMonitor or OpenHardwareMonitor WMI, live ACPI thermal zone, else `0` | sysinfo components |
| GPU | `/sys/class/drm` (`amdgpu`), else `null` | "GPU Engine" / "GPU Adapter Memory" PDH counters, `D3DKMT` for name, memory size and temperature | `null` |
| GPU per process (`gpu`, `processes_by_gpu`) | left out | the same counters, by pid | left out |
| Memory type and maker | SMBIOS table, root only, else `""` | SMBIOS table (`GetSystemFirmwareTable`) | `""` |
| Load average | `getloadavg(3)` | `null` | `getloadavg(3)` |
| Process memory | PSS when readable, else RSS | working set (`"rss"`) | RSS |
| Network throughput | every interface but loopback | sysinfo's adapters (connected, with a hardware address), NDIS filter interfaces hidden | every interface but loopback |
| `/network` interfaces | all, loopback included | the same as throughput | all, loopback included |
| Net drop counters | `/proc/net/dev` | `0` | `0` |
| Tray and own windows | none (headless) | tray icon, compact window, Settings, full dashboard's window | none (headless) |
| Shutdown | Ctrl-C, SIGTERM | Tray copy: Quit (tray menu or Settings), sign-out or shutdown (`WM_ENDSESSION`). `--foreground`: Ctrl-C, Ctrl-Break, console close (sign-out and shutdown end it without a clean stop) | Ctrl-C, SIGTERM |

Wherever a private listener runs, `POST /control/quit` also stops Vigil.
With no tray and no private listener, a public server that stops by itself
also ends the process, with exit status 1 (see [Shutdown](#shutdown)).
Restart is not a shutdown: it runs in the same process.

Modules are gated in `main.rs`: `compact`, `native`, `settings` and `ico`
compile on Windows and, on every platform, into test builds; `frame` and
`tray` are Windows-only; `window` is `window.rs` on MSVC (or MinGW with the
`window-on-mingw` feature) and `window_none.rs` in other Windows builds. Inside those,
`compact/host.rs`, `settings/host.rs` and `native/shell.rs` are
Windows-only. In `metrics/`, `temp_parse` and `gpu_counters` build on
Windows and in tests everywhere, `gpu_linux` on Linux only, and
`temp_windows`, `gpu_windows` and `pdh` on Windows only.

## Data flow

The producer/consumer split is the single most important shape of this
service. **One producer, many consumers, zero per-request work.**

```
     sysinfo, /proc, /sys, Win32 (disk IOCTLs,          Windows only, own threads:
     GetDiskFreeSpaceExW, GetIfTable2, SMBIOS)          `cpu-temp`, `gpu` (1 s polls)
                    |                                              |
                    v   spawn_blocking                             | newest reading,
                +---+------------------+                           | read each tick
  tick every -->|     SamplerState     |<--------------------------+
  ws_push_      | (System, Disks, ...) |
  interval      +----------+-----------+
                           | build
                           v
                +----------+-----------+
                |       Snapshot       |
                +----------+-----------+
                           | project + serde_json (x3), and Arc::new
         +-----------------+-----------------+-------------------+
         v                 v                 v                   v
    http_system        ws_system          network       watch<Arc<Snapshot>>
   ArcSwap<Bytes>    ArcSwap<Bytes>    ArcSwap<Bytes>            |
         |                 |                 |                   v
    GET /system       WS /connect       GET /network      compact window
         v                 v                 v           (Windows; reads the
     load ->           load ->           load ->          Snapshot itself)
   send bytes        send frame        send bytes
```

Every read path — HTTP handler or WebSocket push — is one atomic pointer load
and one refcount bump on the shared `Bytes` buffer. No serialisation, no
copies, no metric reads, no locks. The WebSocket path also checks the bytes
are UTF-8 as it wraps them in a text frame, a scan without a copy. The public
listener and the window's private one read the same `Arc<CachedJson>`.

The three buffers exist because the wire formats differ:

- `http_system` — full payload for `GET /system` ([HttpSystemView](../src/snapshot.rs)).
- `ws_system` — slimmer WebSocket frame; `uptime` is top-level, no
  `user` / `platform` ([WsSystemView](../src/snapshot.rs)).
- `network` — interface list + per-iface stats for `GET /network`
  ([NetworkView](../src/snapshot.rs)).

The fourth output, the watch channel, keeps the newest `Snapshot` on every
platform, though only the compact window on Windows subscribes to it.

WebSocket frames are not tied to sampler ticks: each session runs its own
timer and re-reads `AppState::push_interval_ms` before every frame, so a
frame carries whatever buffer is newest when it goes out.

On the public API, `/probes` is the only handler that does real work per
request: it reads the probe list from `settings.json` on the blocking pool
and issues live HTTP HEAD/GET checks against those URLs. `POST /worker`
makes a random id, stores it and starts a 5-second expiry task. On the
private listener, the `/control` handlers read and write the settings file,
wait on the supervisor and start programs.

## Process model

```
            Tokio current-thread runtime (the main thread)
            |
            +-- main task ------------ Supervisor::run: one select! over the
            |                          command channel, the public server's
            |                          task and wait_for_signal(); commands
            |                          are handled one at a time. Returns on
            |                          a signal or Quit, or with an error
            |                          when the server stops by itself and
            |                          nothing can start it again; then main
            |                          shuts down
            |
            +-- sampler task --------- a tick every ws_push_interval; each
            |                          tick spawn_blocking(refresh). Owned by
            |                          the Supervisor's Sampler, which retimes
            |                          it in place when the interval changes;
            |                          ends when the Sampler stops or is
            |                          dropped
            |
            +-- public server task --- server::serve, one per run of the
            |       |                  listener: ended and started again by
            |       |                  the Supervisor; absent while stopped
            |       +-- connection tasks -- one per TCP connection (axum)
            |       +-- WS session tasks -- one per client: push loop
            |       +-- worker expiry ----- one per POST /worker, sleeps 5 s
            |
            +-- private server task -- the window's own listener (see below),
            |                          with the same kinds of task under it;
            |                          lives for the whole run
            |
            +-- status forwarder ----- Windows tray only: each Status
            |                          change -> TrayHandle::set_url(url)
            |
            +-- tray-thread work ----- spawned from the tray thread through
                                       compact::Feed's runtime Handle: the
                                       readings forwarder (WM_READINGS),
                                       service checks, and Settings'
                                       Panel::change / Panel::server calls
```

The OS threads:

| Thread | Where | Does |
|---|---|---|
| main | every platform | runs the runtime and every task above |
| blocking pool | every platform | each tick's `SamplerState::refresh` (and a new `SamplerState` after a failed tick); name lookups of the listen address (`resolve_addr`) and, through reqwest, of the service checks' hosts; the look-only reads of `settings.json` (`config::peek_settings_off_thread`). Tokio makes these threads as they are needed |
| `tray` | Windows tray copy | the hidden tray window, the icon and menu, the compact window, Settings and the full dashboard's window, and the Win32 message loop they all share |
| `cpu-temp` | Windows | the CPU temperature (shared memory, WMI, thermal zones) |
| `gpu` | Windows | the GPU reading and each process's GPU share |

`cpu-temp` and `gpu` are owned by `SamplerState`, so every Windows process
that samples has them, the tray copy and a `--foreground` one alike. Each
polls, publishes its newest reading for the tick to pick up (an `AtomicU64`,
a `Mutex<Latest>`), and sleeps 1 s, whatever `ws_push_interval` is. Each
holds only a `Weak` and returns at the top of its next loop once the state
has been dropped, so a new `SamplerState` (at start, or after a failed
tick) brings new threads and the old ones end after their current poll. If
a thread can't be started, a warning is logged and that reading stays
missing (temperature `0`, `gpu` null).

Single runtime thread for everything async. Each tick's refresh goes to the
blocking pool so the runtime thread stays free; see invariant 2 for what
still runs on it.

### Windows: the launcher and the tray copy

On Windows, `tray::mode` decides what the process that was started is.
`VIGIL_TRAY_CHILD=1` makes it the tray copy. `--foreground`, session 0 (a
`SYSTEM` task) or a stdout that isn't a console makes it run in its console,
as on other platforms. Anything else makes it a launcher, which never starts
the runtime's work:

- It counts as double-clicked when the console has only this process in it
  (`GetConsoleProcessList`), and then hides that console.
- It probes the named mutex `Global\VigilCollector` without claiming it. If
  it is taken and the launcher was double-clicked, it posts to the running
  copy's hidden window (class `VigilCollectorTray`) to open the compact
  window, and exits 0. Otherwise it prints `Vigil is already running at
  <url>. …`, with the URL read from that window's title (`Vigil <url>`), and
  exits 1 (with a message box when double-clicked). When the running copy
  has no tray window (a `--foreground` copy or a `SYSTEM` task), or its
  server is stopped, the message is `Vigil is already running on this
  computer.` instead.
- It starts the same program with the same arguments, `VIGIL_TRAY_CHILD=1`,
  stdin set to null and `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`, so the copy
  has no console and Ctrl-C in the terminal can't reach it. It adds
  `VIGIL_FORCE_COLOR=1` when its own console shows colour, and
  `VIGIL_FIND_FREE_PORT=1` when double-clicked. stdout and stderr are piped.
- It relays the copy's stdout line by line until the line
  `vigil-collector:listening`, which the copy prints once the public
  listener is up (and so after the tray has started), then exits 0. If
  stdout closes first, the copy has stopped during startup: the launcher
  prints the copy's stderr (read to the end on a thread of its own) and
  exits 1, and when double-clicked it also shows the relayed lines (colour
  codes removed) and stderr in a message box.

Every Windows copy except the launcher claims `Global\VigilCollector` before
reading settings or opening the log, so only one runs per computer and a
second can't clear the running copy's log.

With `VIGIL_FIND_FREE_PORT=1` and no `--port`, `server::bind` moves past a
taken or reserved port (`AddrInUse`, or `PermissionDenied`, which is how
Windows reports the ports Hyper-V and WSL reserve), trying up to
`PORT_SEARCH` = 100 ports. The Supervisor keeps searching on every Start and
Restart until a port is chosen in Settings. The search never rewrites the
settings file's port: `Status.port`, which Settings' port field shows, stays
the configured one, while the tooltip and Settings' listen line
(`Status.listen`) show the one in use. A move made by `Apply` never searches
(`Supervisor::move_to` binds with the search off). In a copy that has moved
on (configured 4500, listening on 4501), a change that names `port_number`
is listened on as asked and ends the search, even when the server doesn't
move: 4501 keeps the server running where it is, and 4500 moves it back,
opening 4500 before closing 4501 (if 4500 is still taken the change is
refused with 409 and nothing changes, the search included). The Settings
forms send `port_number` only when it differs from `Status.port`, so only
the API can ask for 4500 there. A change of address alone moves the server
to the new address on the port in use, and the search goes on. `main` binds
before starting the tray so the tooltip, the menu's address, Open in browser
and the hidden window's title show the port actually used; later changes
reach the tray through the status forwarder.

The tray copy runs the model above plus the `tray` thread. `Tray::start`
spawns it and waits until its hidden window is made. If the thread or that
window can't be made, `main` returns the error ("couldn't start the tray's
thread: …", "couldn't create the tray window: …" or "the tray thread
stopped during startup"). This copy has no console, so without that window
nothing could show it, quit it or tell it Windows is signing out; it exits
1 before its ready line, and the launcher reports why. The thread sets
per-monitor-v2 DPI awareness (so the icon and menu are drawn at the
display's real size) and single-threaded COM (WebView2 and `ShellExecuteW`
need it), creates a hidden top-level window, adds the icon and runs the
message loop. The window is top-level rather than message-only because
only top-level windows get `WM_ENDSESSION` (see [Shutdown](#shutdown))
and the `TaskbarCreated` broadcast (which adds the icon when Explorer
starts or restarts); `ChangeWindowMessageFilterEx` lets `TaskbarCreated`
through even when Vigil runs as administrator. Each window it opens is a
thread-local of that thread.

An icon the taskbar can't take (Explorer not started yet, or too busy to
answer, typically just after signing in) is not an error. The tray logs
"The taskbar couldn't take the tray icon yet, so trying again until it
can" and tries again every 5 s (`ICON_RETRY_MS`) and on each
`TaskbarCreated`; whichever retry gets it in logs "The tray icon is in the
notification area now". The same happens when Explorer restarts and the
first add fails.

Menu choices reach the supervisor as `supervisor::Command`s over one
unbounded channel, the same one `Panel` (Settings and the control API) sends
on. The menu's connection count is the public server's `active_ws` counter,
which `main` creates and shares with both. The hidden window also takes
`WM_COMMAND` with a menu id in the low word of `wParam`, which `tray.rs`
offers to scripts: 1 Restart, 2 Quit, 5 Open Vigil, 7 Open in browser,
8 Settings, 9 Stop or Start serving, 10 Full dashboard.

What each opener shows, and what it falls back to (each fallback is logged
as a warning once per run):

| Asked for by | Opens | If that can't be opened |
|---|---|---|
| Open Vigil, a double-click on the icon, a second copy | the compact window | the full dashboard |
| Full dashboard (menu, the compact window's expand button) | the WebView2 window | the browser; nothing while the server is stopped |
| Settings (menu, the gears) | the Settings window | `settings.json` in its usual program |

The compact window and Settings both need `compact::Feed` (the readings and
a runtime `Handle`). If it can't be made (its probe client fails), `main`
logs "No compact window" and both fall back.

Restart does not start a new process: the supervisor stops the listener,
re-reads the settings file and binds again.

### Shutdown

`Supervisor::run` returns on Quit or a signal, or with an error when the
public server stops by itself and nothing can start it again (below).
Then `main`, in this order:

1. drops the command receiver, so a `Panel` request still queued or sent
   from then on (a Settings window job, `PUT /control/settings`,
   `POST /control/server/…`) fails at once with "Vigil is shutting down."
   (409 from the API);
2. in the tray copy, posts `WM_CLOSE` to the tray's hidden window
   (`Tray::close`) without waiting for it: the icon goes, the message loop
   ends, and the tray thread closes Settings, the compact window and the
   full dashboard's window (each saving its place);
3. stops the public server and the sampler (`Supervisor::shutdown`: open
   WebSockets get Close 1001, `serve` waits up to 2 s for them, and the
   whole stop is cut off after 5 s);
4. tells the private listener to stop, and aborts it after 3 s;
5. drops the `Tray`, which lets a sign-out the tray thread is holding go
   on, and joins that thread.

`main` then returns `run`'s result. The mutex is released when the process
exits.

**When the server stops by itself.** A run that stays up
(`Supervisor::stay_up`: the tray copy, or any run with a private listener,
since the tray menu or Settings can start the server again) logs the
error, shows it in `Status.error` and keeps running. Any other run (Linux,
macOS or Windows `--foreground`, with no private listener) gets the error
back from `run` and exits with status 1, stderr showing `Error:` and then
`the server stopped by itself`, the server's own error or
`the server task failed: …`, so systemd's `Restart=on-failure` or launchd's
`KeepAlive` can start it again.

**Sign-out or shutdown.** The tray thread handles `WM_ENDSESSION` (with
`wParam` TRUE) in `session_ending`: it logs "Windows is signing out or
shutting down", closes Settings, the compact window and the full
dashboard's window (saving their places), removes the icon and sends Quit.
It doesn't answer until `main` reaches step 5, waiting `END_SESSION_WAIT`
(4.5 s) at most; if that runs out it logs "Windows is going on before Vigil
has finished stopping" and lets the session end. From then on (`ending` in
the tray's `State`) the window procedure lets go of whatever arrives behind
it (a click or menu choice on the icon, a second copy asking for the
window, the icon's retry timer, `TaskbarCreated`), so nothing reopens and
the icon stays away. Nothing `main` does meanwhile waits on the tray
thread; it only posts to it. The three windows' `close` functions do
nothing the second time, so closing them again on the way out is harmless.

## Critical invariants

These are the load-bearing properties of the system. Breaking any of them is
a regression even if tests still pass.

1. **The sampler must never die.** Loss of the tick task means stale buffers
   forever and no log signal. `refresh` itself can't fail. A tick that
   panics (debug and test builds; release builds abort on panic) drops the
   state, and the next tick builds a new one inside its `spawn_blocking`;
   if that fails it logs "sampler state rebuild failed: …" and the tick
   after tries again ([sampler.rs](../src/sampler.rs)). A new interval
   doesn't restart the loop: `Sampler::set_interval` can't fail, and only
   retimes it. The loop ends only when the `Sampler` is stopped or dropped.

2. **Read paths never call sysinfo.** HTTP/WS handlers only `load` from
   `ArcSwap`; every metric is read by the sampler. If you find yourself
   adding a metric read in a handler, stop and add it to the sampler
   instead. Each tick's refresh runs in `spawn_blocking`, and so does a new
   `SamplerState` after a failed tick; only `Sampler::start`, once at
   start-up, builds the state and takes the seed refresh synchronously on
   the runtime thread. A source that is slow or can hang gets a thread of
   its own, as the Windows GPU and CPU-temperature readers have. Other
   waits stay off the runtime thread too: `/probes`, the compact window's
   checks and `GET /control/settings` read `settings.json` on the blocking
   pool, and `resolve_addr` looks host names up there. A Restart
   (`read_settings`) and `Panel::change` (`read_settings`, then
   `save_settings`) read and write the settings file on the runtime
   thread itself.

3. **Per-tick allocation is bounded.** Each tick builds one `Snapshot`
   (cloning the cached process lists into it), three JSON buffers and one
   `Arc<Snapshot>` for the watch channel, regardless of client count. Old
   buffers free as readers drop their `Bytes` clones. Steady-state heap does
   not scale with concurrent clients.

4. **CLI flags override the settings file until the user chooses
   otherwise.** `address` and `port` come from CLI if provided, else from
   `~/.vigil-collector/settings.json`, and a Restart keeps them. Saving
   an address or port in Settings is the one thing that drops
   the matching flag for the rest of the run
   ([Supervisor::apply](../src/supervisor.rs)); a save the running server
   can't take leaves the flags as they were. The probe list and timeout
   are read again, without writing the file, on every `/probes` request
   and every compact-window check, so operators can edit them without a
   restart ([probes.rs](../src/server/probes.rs)).

5. **The control API is never on the public listener.** `/control` is
   mounted only by `server::private_router`; `server::router` answers 404
   for `/control` and `/control/{*rest}` explicitly, so a later fallback
   change can't expose it (`/control/` with a trailing slash falls through
   to the dashboard page, which exposes nothing). The private listener binds
   `127.0.0.1` only, and `control::guard` checks every request to it, the
   dashboard's files included: first the `Host` header (`127.0.0.1:P`,
   `localhost:P` or `[::1]:P`), then the token (an `Authorization: Bearer`
   header or the session cookie; `/control/session` checks it itself), and,
   for a request that changes something and carries only the cookie, that
   any `Origin` is one of those same addresses
   ([control.rs](../src/server/control.rs)).

6. **A change that can't be applied changes nothing.** Moving the
   listener opens the new port before closing the old one (or goes back
   to the old address when only the address changed), and the settings
   file is written only after the running server has taken the change. A
   move that fails also leaves the `--address`/`--port` overrides and the
   free-port search as they were. A change that comes to the socket
   already in use (`localhost` for `127.0.0.1`, or the port a search
   found) is saved without restarting the server. The exceptions: while
   the server is stopped, only the address is checked, so a taken port is
   saved and shows up at the next Start; and when only the address changes
   and neither it nor the old one can be bound again, the server is left
   stopped with the reason in `Status.error` (nothing is saved).

7. **Vigil's own windows live on the tray thread.** Slint's platform,
   timers and animation state are per thread: `surface::open` installs the
   platform once per thread and picks up the window adapter Slint has
   made. So the compact window and Settings must be made and used on the
   tray thread (each test draws on its own thread), and they share one
   Slint clock. The full dashboard's window lives there too, because
   WebView2 needs that thread's message loop and COM.

## The window and the control API

This is about the window for the full dashboard, which is a web page in
a WebView2 control, and the private listener it loads from. (The window the
tray icon opens and Settings are different ones; see
[The compact window](#the-compact-window) and
[The Settings window](#the-settings-window).) The page knows it is in this
window because the window gives it `window.ipc`. Whether it has Settings at
all it learns by asking for `/control/status`, which only a private listener
answers: the window's own, or one started with `VIGIL_CONTROL_PORT` and
`VIGIL_CONTROL_TOKEN`. In the window the gear asks the collector for the
Settings window (`settings` over `window.ipc`). Anywhere else a private
listener answers, the gear is a link to the dashboard's own Settings page
(`/settings`, lazily loaded), which is how that page is worked on (see the
README's Development section). The page's side of all this is in
[the-dashboard.md](./the-dashboard.md).

```
 tray thread (Win32)                           tokio runtime
 ┌──────────────────────────────┐              ┌──────────────────────────────────┐
 │ icon + menu ─────────────────┼── Command ──▶│ Supervisor                       │
 │ Settings window ─▶ Panel ────┼── Command ──▶│   owns the sampler and the       │
 │                              │              │   public listener (address:port) │
 │ tooltip, menu ◀──────────────┼── Status ────┤   publishes Status (watch)       │
 │                              │              │                                  │
 │ full dashboard (WebView2)    │              │ private listener 127.0.0.1:P     │
 │   └ loads 127.0.0.1:P ───────┼── HTTP ─────▶│   dashboard + API + /control     │
 │                              │              │   /control ─▶ Panel ─▶ Command   │
 └──────────────────────────────┘              └──────────────────────────────────┘
```

- **Supervisor** ([supervisor.rs](../src/supervisor.rs)). One owner for
  the sampler, the settings in use and the public listener. `Start`,
  `Stop`, `Restart`, `Apply` and `Quit` arrive on one channel from the
  tray menu and from `Panel` (the Settings window directly, the web
  Settings page through the control API), so there is no second path that
  could disagree about whether the server is up. Only `Panel::change` sends
  `Apply`. `Restart` and `Apply` go through `Supervisor::adopt`, which takes on
  what applies without moving the listener: the connection cap and push
  interval are atomics that `ws.rs` reads per connection and per frame, the
  tick rate goes to `Sampler::set_interval`, which retimes the running
  loop, and the log level and switch go through `log::apply`
  (`tracing_subscriber::reload`, and the file's on/off).
- **Private listener** ([server::private_router](../src/server/mod.rs),
  opened by `private_listener` in [main.rs](../src/main.rs)). It exists in
  two cases. The tray copy opens it in a build with the full dashboard's
  window (`HAS_WINDOW`: MSVC, or MinGW with `window-on-mingw`): on the port
  remembered in `window.json` if that is still free, else on one the OS
  picks, which is then remembered. And on any platform, in any mode, when
  `VIGIL_CONTROL_PORT` (a valid port) and `VIGIL_CONTROL_TOKEN` (not empty)
  are both set, it uses that port and token instead, even in the tray copy;
  if that port can't be bound there is no private listener at all. It binds
  `127.0.0.1` only. It serves the same routes as the public one plus
  `/control`, with no CORS layer, all behind `control::guard`. It has its own
  connection counter and a fixed cap of 8 (`WINDOW_MAX_WS`: one for the
  window, the rest for reloads that overlap), independent of
  `max_ws_connections`, so the window can't be locked out by the public
  limit and isn't counted in it. It shares the sampler's buffers and
  `push_interval_ms` with the public listener. It keeps running while the
  public server is stopped, which is what lets "Stop" mean "stop serving
  others" rather than "stop monitoring". Keeping the same port keeps what
  the page stores in the WebView2 profile, which is kept per origin (its
  live/static choice, say); the theme doesn't depend on it, as
  `start_in_theme` sets that each time the window opens. If the listener
  can't be opened, the full dashboard opens in the browser.
- **Session.** The window is navigated to
  `/control/session?token=...`, which sets the cookie
  `vigil_session=<token>; Path=/; HttpOnly; SameSite=Strict` (a session
  cookie: no expiry) and answers 303 to `/` (or to `/settings`
  with `next=settings`), so the token isn't left in the address or the
  page's scripts. A wrong token gets 401. The token is 32 bytes from the
  OS's random source, base64url-encoded (`worker::generate_id`), made once
  per run, unless `VIGIL_CONTROL_TOKEN` gives one. It is compared in
  constant time. Tools can send `Authorization: Bearer` instead.
- **Window** ([window.rs](../src/window.rs)). A plain Win32 window
  (class `VigilWindow`, title "Vigil") on the tray thread hosting a `wry`
  WebView2 control, created when opened and destroyed when closed, so an
  unopened window costs nothing (the control's browser processes exist only
  while it is open). It opens at 1180×760 (pixels at 100% scaling) and can't
  be made smaller than 360×300; after that it opens where `window.json`'s
  `full` says, maximised again if it was. The background is the dashboard's
  dark page colour (`#0a0e17`) until the page draws. The profile lives in
  `%LOCALAPPDATA%\Vigil\WebView2`, because WebView2's default, beside the
  program, can't be written under Program Files. Devtools are on only in
  debug builds. It has no title bar: `WM_NCCALCSIZE` gives that strip to the
  page, and `SiteNavbar.vue` draws the buttons and reports presses with
  `window.ipc.postMessage` (the words are in the table below). The side and
  bottom resize borders, the shadow and snapping stay Windows' own. The
  listener's own pages and any address that isn't http(s) stay in the
  window; other http(s) links go to the default browser, and new-window
  requests are always refused (http(s) ones open in the browser). While the
  control is being made (which runs the message loop), a second open, a
  close and the page's title-bar requests are ignored. If WebView2 isn't
  installed the tray falls back to the browser. If Vigil is told to quit
  while the control is being made, wry's wait for WebView2 (webview2-com's
  own message loop) keeps the `WM_QUIT` and gives up with `TaskCanceled`;
  `not_made` posts the quit again for the tray's loop and opens nothing in
  the browser. Either way the half-made window and its icons are
  destroyed. `window::close` can be called again, and from a message that
  arrives while the window's own code holds its state (a `WM_ENDSESSION`
  during `evaluate_script`, say), when it leaves the window open for the
  next call. While the window is minimised the control is hidden
  (`show_page`), because WebView2 doesn't otherwise tell the page it can't
  be seen and the charts would go on drawing.
- **The page's layouts.** The window opens with room for the full
  dashboard. Narrower than 900 CSS pixels (`FULL_FROM_PX` in
  [useCompactLayout.ts](../web/src/composables/useCompactLayout.ts); more
  window pixels on a scaled display), the page in this window shows its
  compact layout instead; a browser always gets the full one. That layout
  is the one the native compact window (below) was copied from. A monitor
  shouldn't be the busiest thing it monitors, and a page that redraws on
  every display frame is: it measured about one whole core. So everything
  that moves on the page's charts draws on one shared frame clock, which
  stops while the page is hidden; how, and the rules for a new chart, are in
  [the-dashboard.md](./the-dashboard.md).

What the page and the window say to each other:

| Page → window (`window.ipc.postMessage`) | The window |
|---|---|
| `drag`, `resize:top`, `resize:top-left`, `resize:top-right` | lets go of the mouse (`ReleaseCapture`) and posts itself the `WM_NCLBUTTONDOWN` a real title bar or top border would (`HTCAPTION`, `HTTOP`, `HTTOPLEFT`, `HTTOPRIGHT`), so moving, snapping and resizing are Windows' own |
| `minimize`, `maximize`, `close` | `ShowWindow` (`maximize` restores a maximised window), or posts `WM_CLOSE` |
| `state` | answers with `vigil:window` |
| `settings` | opens the Settings window (`tray::open_settings`) |
| `theme:dark`, `theme:light` | `compact::theme_changed`: the compact window and Settings follow, and `window.json` keeps it |

| Window → page | When |
|---|---|
| `window.ipc` exists | always: it is how the page knows it is framed |
| an initialisation script, `start_in_theme` | before the page's scripts, the first load of each window (sessionStorage `vigil:themed`): writes the compact window's theme into localStorage `theme` as `{theme, active}` |
| `vigil:window` event, `{ maximized }` | on `state`, and on every `WM_SIZE` that is maximised or restored |
| `vigil:theme` event, `'dark'` or `'light'` | when the compact window's theme is changed; the page applies it without posting back |

`start_in_theme` writes the theme store's saved entry directly, so it
depends on that store's id being `theme`, on it being persisted to
localStorage under its id as JSON, and on the two fields being `theme` and
`active`. The Rust test checks only the script's text; renaming the store or
changing its persist options breaks the window's starting theme without a
failing test.

| Route | Does |
|---|---|
| `GET /control/session?token=&next=` | Starts the window's session (303 + cookie; 401 for a wrong token) |
| `GET /control/status` | `version`; the supervisor's `Status` (`serving`, `listen`, `url`, `address`, `port`, `address_from_cli`, `port_from_cli`, `error`); the public server's `connections {active, max}`; `uptime_secs`; `paths {settings, log}`; `log_level_locked` |
| `GET /control/settings` | The settings file, read on the blocking pool with `config::peek_settings`, which never writes it: the defaults if it is missing, can't be read or doesn't parse |
| `PUT /control/settings` | A JSON object of the keys to change, laid over the file (not the settings in use): validated, applied to the running server, then saved. 200 `{settings, status}` |
| `POST /control/server/{start,stop,restart}` | Same as the tray menu; 200 with the status body |
| `GET /control/logs?after=N` | `{lines: [{seq, text}], newest}`: lines numbered above `N` from the in-memory buffer (the last 2000) |
| `POST /control/open/{logs,settings,browser}` | Opens the log folder, the settings file, or the public dashboard in the default browser (with `explorer.exe`, `open` or `xdg-open`); 204 |
| `POST /control/quit` | 202, then Vigil stops |

Errors are `{"error": "..."}`, a sentence fit to show:

- 400 — not valid: an unknown key, a wrong type, or a value `validate` refuses.
- 401 — no token, or a wrong one ("This page belongs to Vigil's full
  dashboard window…"), or a wrong token at `/control/session` ("That link
  has expired.").
- 403 — a `Host` that isn't this listener, or a change from another site's page.
- 404 — no such server action or open target.
- 409 — couldn't be applied (for example a port in use, or "Vigil is
  shutting down." once `Supervisor::run` has returned), or `open/browser`
  while the server is stopped.
- 500 — applied but not saved, or the system couldn't open the path.

axum's own rejections are plain text, not JSON: a body that isn't
`application/json` gets 415, malformed JSON or a bad query (`token`
missing, `after` not a number) gets 400, and a wrong method gets 405.

For development, `VIGIL_CONTROL_PORT` and `VIGIL_CONTROL_TOKEN` start the
private listener on any platform (see the README's Development section).

## The compact window

The window the tray icon opens ([src/compact/](../src/compact/mod.rs)) is
not a web page. It is the same picture as the page's compact layout,
laid out by [Slint](https://slint.dev) from
[ui/compact.slint](../ui/compact.slint) and painted by Slint's software
renderer, with no WebView2, no GPU and no windowing library.

```
 runtime thread:  sampler tick ─▶ watch<Arc<Snapshot>> ─▶ forward task
                                                              │ posts WM_READINGS
                                                              ▼
 tray thread:     host.rs takes the readings while live
                  (static: PAUSED_TIMER, every 30 s)
                     │ view.rs sets the layout's properties
                     ▼
                  Slint marks what changed ─▶ on_stale ─▶ InvalidateRect
                     │ WM_PAINT
                     ▼
                  shell.rs: surface.rs's SoftwareRenderer paints the changed
                  part of a kept BGRX buffer; one SetDIBitsToDevice to screen
```

- **No windowing backend.** Slint is built with only `renderer-software`
  (see Cargo.toml), so winit and the GPU renderers are not compiled in.
  `surface.rs` gives Slint a `Platform` with a clock and the clipboard,
  installed once per thread, and a `WindowAdapter` that is only a size, a
  scale and a dirty flag. The renderer paints into pixels laid out as a
  Windows 32-bit bitmap, so `shell.rs` hands the buffer to GDI unconverted.
- **Paints on change.** Slint tracks which properties a frame read. The
  window is invalidated when one of them changes, which while it sits
  there is once per reading when live, and about once every 30 seconds
  when static (plus when service checks come back); the renderer then
  repaints only the changed regions. `Shell::keep_time` runs Slint's clock
  only while something moves (every 16 ms) or Slint has a timer due. The
  compact layout has no animations or timers of its own, but Slint's are
  per thread, so a switch sliding or a text cursor blinking in Settings
  keeps this window's clock running too.
- **Minimised**, readings still go into the sparklines' history (every
  reading when live, one every 30 seconds when static), service checks
  pause, and nothing is laid out or painted. Restored, it shows the newest
  readings and checks the services at once.
- **Readings without JSON.** The sampler keeps its newest `Snapshot` in a
  `watch` channel beside the JSON cache. A task on the runtime thread,
  spawned through `compact::Feed` and aborted when the window closes, posts
  the window `WM_READINGS` per reading, and the window reads the snapshot
  itself. Service checks run on the runtime thread (`probes::run`, with the
  `Feed`'s own client, one run at a time, reading the settings file on the
  blocking pool), at once on opening and then every 30 seconds, and come
  back over a channel and `WM_SERVICES`. The layout's buttons post
  `WM_ASKED` with an `Ask` (minimise, full dashboard, Settings, a link, the
  theme) rather than acting at once, because a press arrives while Slint is
  handling the mouse. A pressed service link opens in the default browser
  only if it starts with `http://` or `https://` in any letter case
  (`link_to_open`, with `config::is_web_address`, the check
  `Settings::validate` makes).
- **A card per disk.** The Disk cards are a list (`DiskRow` in the
  layout), one for each disk `view.rs` picks from the snapshot's `disks`:
  everything listed except what has no size, Linux's loop devices and a
  device already shown under another mount point. Each has a sparkline of
  its own reads and writes, kept by mount point so it stays with its disk
  when another is unplugged. A disk without its own `io` gets no rate and no
  sparkline, unless it is the only one shown, when the machine's `disk_io`
  stands in. A snapshot that lists no disks gets one card for the primary
  `disk`. Rows are changed where they stand; only a different number of
  disks builds the cards again.
- **Top processes** are sorted by CPU, GPU or memory from the column
  headings. The GPU column shows whenever a process in `processes` or
  `processes_by_cpu` carries a GPU share, but its heading is a sort
  heading only while the snapshot's `processes_by_gpu` is not empty;
  without that list it is plain text (`SortHeading`'s `enabled`) that
  doesn't light up or take a press, as on the web page. A GPU order
  chosen earlier falls back to CPU while the list is missing.
- **Sparklines.** `view.rs` keeps the last 60 values of each series. The
  layout draws a sparkline through two `pure` callbacks, `Charts.line` (an
  SVG path from `spark::line`) and `Charts.tint` (the picture under it from
  `spark::tint`), which run again when `view.rs` bumps `Charts.revision`
  after a reading is shown. The layout knows each series by a number that
  `Series::index` in view.rs gives it: 0 CPU, 1 memory, 2 all disks' I/O,
  3 sent, 4 received, 5 GPU, 100 + n for the n-th Disk card, and -1 for
  none. A new series needs a number on both sides.
- **Size.** The first time, it opens at 420×580 (pixels at 100% scaling),
  52 taller with a GPU and 61 taller for each disk card after the first
  (counting up to four), scaled for the display and centred on the primary
  display's work area; after that, where `window.json`'s `place` says. It
  can't be made smaller than 360×300 and has no maximise box: where other
  windows have Maximise, its button opens the full dashboard. The wheel
  scrolls 48 layout pixels a notch.
- **The frame** is shared with the other windows
  ([frame.rs](../src/frame.rs)): `WM_NCCALCSIZE` removes the title bar.
  `WM_NCHITTEST` is answered in `Shell::handle`: Windows answers first, so
  the side and bottom borders stay its own, and where it says client area,
  [bar.rs](../src/native/bar.rs) decides: the top 4 layout pixels resize
  (the corners within 10 of either side), and the bare bar left of the
  controls drags.
- **Shared with Settings.** Everything above that isn't about readings is
  in [src/native/](../src/native/mod.rs) and frame.rs: `surface.rs`,
  `backdrop.rs`, `bar.rs`, `keys.rs`, `clipboard.rs`, and `shell.rs`, the
  Win32 window with its painting, mouse, keyboard, hit testing and clock.
  `host.rs` here keeps a `Shell` and answers only the messages that are
  the compact window's own.
- **What Slint's software renderer doesn't do**, and how the layout gets
  by: no gradients inside paths (the tint under a sparkline is a small
  picture painted in `spark.rs`; the logo's gradient faces come out flat,
  in each one's first colour), no drop shadows and no clipping to rounded
  corners (the glows around the web version's icons are left out).
  Gradients on rectangles do work.
- **The page behind the cards** is a picture too
  ([backdrop.rs](../src/native/backdrop.rs)), painted when the window's
  size, scaling or theme changes. As five overlapping round gradients in the
  layout, it was worked out again for every repainted pixel and was
  nearly all of the cost of a reading: about 18 ms at 150% scaling on a
  2.1 GHz cloud processor, against about 2.5 ms with the picture.
- **Fonts and icons** are built in: Montserrat, IBM Plex Mono and Lato
  ([ui/fonts](../ui/fonts/README.md), Open Font License), imported once in
  [ui/common.slint](../ui/common.slint), and outlines from Font Awesome
  Free 7.2.0 ([ui/icons.slint](../ui/icons.slint), CC BY 4.0), apart from
  the graphics card, which is Vigil's own (the same outline is in the web
  dashboard). The Windows mark and the Vigil logo are Vigil's own paths.
- **Theme and live.** The moon in the bar switches the theme
  (`Host.set-dark`): it is saved at once, then `Ask::Theme` repaints the
  page picture and tells the full dashboard's page (`window::set_theme`, a
  `vigil:theme` event) and Settings (`settings::theme_changed`). When the
  page's own switch is used, `compact::theme_changed` makes this window and
  Settings follow, and saves it even while this window is closed. Whether
  the window follows the readings live or is static is set from Settings'
  Connections tab (`compact::set_live`, which catches up at once when
  switched to live); the LIVE/STATIC badge in the bar shows it. Both are
  kept in `window.json` (`light`, `paused`).
- **Kept in step with the page.** `view.rs` words every figure as
  `web/src/components/compact/` does (units, uptime, the 800 ms "slow"
  threshold, the temperature colours), `spark.rs` draws `SparkLine.vue`'s
  curve (a port of d3's `curveMonotoneX`), `backdrop.rs` uses the
  stylesheets' `body::before` glows, and `common.slint`'s `Theme` is
  `CompactDashboard.vue`'s palette. A change to one side belongs on the
  other.
- **Tests.** `tests.rs` draws the window headlessly on every platform and
  checks pixels (`VIGIL_PREVIEW_DIR` saves the pictures). On Windows,
  `host.rs` also has a test that opens the real window with made-up
  readings, paints it, sends it the mouse and closes it. See
  [Tests](#tests) for the rest.
- **Licence.** Slint is used under its royalty-free licence, whose
  condition is the "Made with Slint" badge on the project's public page
  (it is in the README). Vigil's own code stays MIT.

## The Settings window

Settings ([src/settings/](../src/settings/mod.rs),
[ui/settings.slint](../ui/settings.slint)) is the second window drawn
this way: the web Settings page's sections as tabs (Server, Connections,
Logs, Checks, About), as wide as the compact window and in its style. The
first time, it opens at 420×480 (pixels at 100% scaling), centred on the
primary display's work area as the compact window is, then moved 40 pixels
right and down so it doesn't sit squarely over it; it can't be made smaller
than 360×320 or maximised. It needs no WebView2 and no private
listener, but it does need `compact::Feed`, whose runtime `Handle` runs its
jobs; without one the tray opens the settings file instead.

```
 tray thread                                         tokio runtime
 ┌────────────────────────────────────────┐          ┌──────────────────────┐
 │ settings.slint ── press ─▶ view.rs     │          │                      │
 │      ▲                      │ Request  │          │                      │
 │      │ properties           ▼          │  spawn   │ Panel::change/server │
 │   view.rs ◀─ WM_FINISHED ─ host.rs ────┼─────────▶│   └─▶ Supervisor     │
 │      ▲                      │          │◀─ result ┤                      │
 │      └── once a second: Panel::status, │ (channel │                      │
 │          log::lines_after              │ + post)  │                      │
 └────────────────────────────────────────┘          └──────────────────────┘
```

- **One way in.** `Panel` ([control.rs](../src/server/control.rs)) is what
  Settings shows and changes: status, `change`, `server`, `open`, `quit`.
  The window calls it directly; the `/control` routes are thin wrappers
  around the same calls. So a change is validated, applied and saved the
  same way whichever asked for it. As it opens, the window reads
  `settings.json` with `config::peek_settings`, which never creates, moves
  or rewrites the file (a missing one shows the defaults); a save goes
  through `Panel::change`, which reads it with `read_settings` and writes
  it. Two things skip `Panel`: the "Live readings" switch on the
  Connections tab goes straight to the compact window
  (`compact::set_live`, kept in `window.json`), and the About tab's links
  open in the browser, and only if they start with `https://`.
- **The rules are the page's.** `form.rs` works out, for each form, what
  differs, what is wrong, and the JSON to send, with the page's wording; a
  check's address must pass `config::is_web_address`, as in
  `Settings::validate`. The server form is compared with the address and
  port a start would use (the supervisor's `Status`, so a `--address` or
  `--port` counts); the others with the saved settings. An untouched
  server form follows changes made elsewhere, from the tray or a Restart.
  The layout asks for those verdicts through `pure` callbacks, so they are
  worked out again exactly when a field or the saved state changes.
- **Nothing blocks the tray thread.** A press becomes a `Request`, which
  the window is posted (a press arrives in the middle of Slint handling
  the mouse). Changes and server actions wait on the supervisor on the
  runtime thread and come back over a channel and a posted message
  (`WM_FINISHED`); opening a file or folder is done at once. Each section
  does one job at a time and its buttons are disabled while it is busy. A
  success note goes after 4 seconds; an error stays. Quit asks first, and
  leaves About busy, as the window goes with Vigil. Saving the checks has
  the compact window run them again at once (`compact::services_changed`).
- **Once a second** the window shows the supervisor's status and the new
  log lines. That is skipped while it is minimised and done at once when it
  is restored.
- **Theme.** Settings has no theme control of its own. It opens in the
  compact window's theme and follows changes from the compact window and
  from the full dashboard (`settings::theme_changed`).
- **The log** is drawn a row at a time. `log.rs` folds the kept lines to
  the number of characters that fit (the font is fixed-width) and the
  layout asks only for the rows in view, so two thousand lines cost the
  same to draw as twenty. Scrolling up stops it following. The Logs tab's
  "Open log folder" button opens the folder that holds `app.log`
  (`log::log_dir`), not the file.
- **Typing.** The fields are Slint's own `TextInput` in a box
  ([settings.slint](../ui/settings.slint)). `shell.rs` passes on
  `WM_KEYDOWN` for the keys that type nothing and for Ctrl with a letter,
  and `WM_CHAR` for everything typed ([keys.rs](../src/native/keys.rs));
  with AltGr held it tells Slint that Ctrl and Alt are up for the length
  of the character, or Slint would take it for a shortcut. Copy and Paste
  reach the Windows clipboard through the `Platform`
  ([clipboard.rs](../src/native/clipboard.rs)). Slint has no way for a
  custom platform to set the pointer, so the layout counts the fields and
  links under it and the window shows the I-beam or the hand on
  `WM_SETCURSOR`.
- **Tests.** `tests.rs` draws every tab headlessly, types into fields,
  presses buttons and checks what was asked for and what is shown
  afterwards. On Windows, `host.rs` opens the real window with a stand-in
  supervisor, checks which parts drag and resize it, edits a field with
  `WM_KEYDOWN` and `WM_CHAR`, has the server stopped from the other thread,
  and minimises it. Neither touches the settings file.

## Configuration

Everything Vigil keeps is under the user's home folder (`C:\Users\<you>` on
Windows; under systemd, the `HOME` of the unit's `User=`):

| File | Holds |
|---|---|
| `~/.vigil-collector/settings.json` | the settings below |
| `~/.vigil-collector/window.json` | Windows: where the windows were, the private listener's port, the compact window's theme and live mode |
| `~/.vigil-collector-logs/app.log` | the log |
| `%LOCALAPPDATA%\Vigil\WebView2` | Windows, builds with the full dashboard's window, once it has been opened: that window's WebView2 profile (its cache, and the page's `localStorage`, kept per origin: the theme and the live/static mode) |

### settings.json

| Key | Default | Settings and `PUT /control/settings` accept | Applies |
|---|---|---|---|
| `address` | `"localhost"` | not empty | at once: the listener moves (while stopped, at the next Start) |
| `port_number` | `4500` | 1–65535 | at once: the listener moves (while stopped, at the next Start) |
| `max_ws_connections` | `20` | 0–10000 (0 turns every live dashboard away) | to new connections |
| `ws_push_interval` | `1.0` | 0.1–3600 seconds | from the next tick: the running sampler is retimed |
| `probes` | two `{name, url}` checks, `edcs.app` and `api.edcs.app` | at most 50; each needs a name and an `http://` or `https://` URL, in any letter case (saved as typed) | at the next check |
| `probe_timeout` | `5.0` | 0.1–120 seconds | at the next check |
| `logging_enabled` | `true` | `true` / `false` | at once (with `RUST_LOG` set, to `app.log` only) |
| `log_level` | `"INFO"` | `DEBUG`, `INFO`, `WARNING`, `WARN` or `ERROR`, any case | at once, unless `RUST_LOG` is set |

How it is read ([config.rs](../src/config.rs)):

- At start, `load_settings` moves an old `~/.psmonitor` folder to
  `~/.vigil-collector` if there is none yet, writes the defaults on first
  run, and tolerates a UTF-8 byte-order mark (Notepad, PowerShell 5). Every
  key is optional. A file that can't be read or parsed is ignored as a whole
  and the defaults are used, so a typo never stops Vigil starting. Messages
  about it are returned as notes and logged once the tracing subscriber is
  up, since settings are read before logging can be configured.
- Later reads take one of two paths. `read_settings` is `load_settings`
  for callers that run after logging is up: it can make the same move and
  create the file, and logs a problem with the file on every call. A
  Restart (`Supervisor::restart`) uses it, and so does `Panel::change`,
  which lays the change over the file rather than over the settings in
  use. `peek_settings` only looks: it never creates, moves or rewrites
  anything, reads a missing file as the defaults, and logs a file it can't
  read or parse ("Failed to parse <path>: … — falling back to defaults")
  once, and again only when the problem changes or after a clean read.
  `/probes` (both listeners), the compact window's checks and
  `GET /control/settings` use it on the blocking pool
  (`peek_settings_off_thread`), and the Settings window as it opens.
- A hand-edited file is not validated. Unknown keys are ignored (`PUT`
  refuses them), the sampler clamps the interval to 0.1 s–1 day, the
  service checks hold the timeout to 0.1–120 s (`MIN_PROBE_TIMEOUT`,
  `MAX_PROBE_TIMEOUT`; a value that isn't a finite number means the
  default 5 s), and an unknown log level means `INFO`; anything else is
  used as written.
- A change from Settings or the control API is merged, validated
  (`Settings::validate`), applied by the supervisor, and only then saved.
  `save_settings` writes `settings.json.tmp` beside the file and renames it
  over `settings.json`, so a crash can't leave a half-written file. If the
  save fails the change stays in use and the answer is a 500 ("…won't last
  past the next start").

Changing `ws_push_interval` (from Settings, or a Restart after editing the
file) retimes the running sampler: `Sampler::set_interval` sends the new
period on a `watch` channel the tick loop listens on. Nothing is rebuilt or
read again. The `SamplerState` (sysinfo handles, the Windows reader
threads, the SMBIOS and CPU-model reads) and the tick count carry on, so
the next rates are real and the process scan and disk re-scan keep their
place. The first tick at the new rate comes one new period after the last
tick, or at once if that time has already passed, never as a burst of
catch-up ticks. `PROCESS_SCAN_EVERY` (5) and `DISK_LIST_REFRESH_EVERY` (60)
count ticks, so they scale with the interval.

### window.json

Windows only, written by the tray copy and its windows; a file this version
can't read counts as empty.

| Key | Holds |
|---|---|
| `port` | the private listener's port, used again if it is free |
| `place` | the compact window's place (the name it had when it was the only window) |
| `full` | the full dashboard's window's place |
| `settings` | the Settings window's place |
| `light` | `true` once the theme is light (written only while true) |
| `paused` | `true` while the compact window is static (written only while true) |

A place is `{x, y, width, height, maximized}`: the window's restored
rectangle in the pixels of Win32's `WINDOWPLACEMENT`, given back with
`SetWindowPlacement`, which also brings a window home from a display that
has gone. A place is ignored unless its width and height are both within
1–16384. The compact and Settings windows always save `maximized: false`;
only the full dashboard's window is maximised again.

### Logs

Logs go to stdout, to `app.log`, and to an in-memory buffer of the last
2000 lines, numbered, which is what Settings' Logs tab and
`GET /control/logs` read ([log.rs](../src/log.rs)). `app.log` is opened,
and emptied, only when logging is on: at start if `logging_enabled` is
true, else the first time logging is turned on, so a run that starts with
logging off leaves the last run's `app.log` as it was. After that, turning
logging off stops the writes but keeps the file open, and turning it on
again carries on in the same file without emptying it. It is emptied again
before a write would take it past 4 MiB.

With `logging_enabled: false` nothing is written to `app.log`, whatever
`RUST_LOG` says, and without `RUST_LOG` stdout and the buffer get nothing
either. `RUST_LOG`, when it is set and parses, is the filter for all three
in place of the settings' level, and the switch then decides only whether
`app.log` is written. Settings shows the level as locked
(`log_level_locked`).

### Environment variables

| Variable | Read by | Effect |
|---|---|---|
| `VIGIL_CONTROL_PORT`, `VIGIL_CONTROL_TOKEN` | `private_listener` in main.rs | Both set (a valid port, a token that isn't empty): the private listener, with the control API, runs on `127.0.0.1:<port>` with that token, on any platform and in any mode, in place of the window's own. `npm run dev` reads the same two to forward `/control` with the token (web/vite.config.ts) |
| `VIGIL_TRAY_CHILD` | `tray::mode` (Windows) | `1`: this process is the tray copy. Set by the launcher |
| `VIGIL_FIND_FREE_PORT` | `tray::find_free_port` (Windows) | `1`, with no `--port`: a taken or reserved port moves on to the next free one. Set by a double-clicked launcher |
| `VIGIL_FORCE_COLOR` | `log::init` (Windows) | Set to anything: the stdout log is coloured although stdout is a pipe. Set by the launcher when its console shows colour |
| `NO_COLOR` | `log` | Set to anything: no colour on stdout, and the Windows launcher doesn't set `VIGIL_FORCE_COLOR` |
| `RUST_LOG` | `log::init` | A valid `EnvFilter` directive replaces the settings' level; the switch then decides only whether `app.log` is written (see above) |
| `SystemDrive` | `metrics::disk` (Windows) | Which volume is the primary disk; `C:` if unset |
| `VIGIL_SKIP_WEB_BUILD` | build.rs | Set to anything: no npm; the existing `web/dist` is embedded, and the build fails if `web/dist/index.html` is missing |
| `SOURCE_DATE_EPOCH` | build.rs (Windows targets) | The year in the .exe's copyright line, for reproducible builds |
| `VIGIL_PREVIEW_DIR` | the compact and Settings tests | A folder, which must already exist, where they save what they draw as PNGs |
| `VIGIL_COLLECTOR_URL` | web/vite.config.ts | Where `npm run dev` forwards the API; `http://127.0.0.1:4500` if unset |

The dashboard's own build-time `VITE_*` values (build.rs sets
`VITE_APP_VERSION` to the crate version) are in
[the-dashboard.md](./the-dashboard.md).

## Tests

`cargo test` runs what the platform compiles; CI
([ci.yml](../.github/workflows/ci.yml)) runs it on Linux, Windows and
macOS, with `cargo fmt --check` and clippy (warnings are errors), then
starts the release binary with `--foreground --port 4599` and checks that
`/system`, `/network`, `POST /worker`, the page and one asset answer and that
`/control/status` is 404. The dashboard's tests are in
[the-dashboard.md](./the-dashboard.md): CI runs its Vitest unit tests, but
not its Playwright smoke test (`npm run test:e2e`, in `web/e2e`, Chromium
only), which answers every API call in the browser and so needs no
collector.

| Where | Runs on | Covers |
|---|---|---|
| `compact/tests.rs`, `settings/tests.rs` | every platform | draw the windows without a screen and check pixels; Settings' also type and press. `VIGIL_PREVIEW_DIR` saves the pictures |
| `compact/view.rs`, `compact/spark.rs`, `settings/form.rs`, `settings/log.rs`, `native/{surface,backdrop,bar,keys}.rs`, `ico.rs` | every platform | the wording, disk and history rules, sparkline curves, form verdicts, log folding, pixel blending, the page picture, hit-test parts, key mapping, icon picking (including the real favicon.ico) |
| `compact/host.rs`, `settings/host.rs` | Windows | the real windows: open, paint, mouse, keys (Settings, with a stand-in supervisor), close, and close again; which service links open (`link_to_open`) |
| `tray.rs`, `window.rs`, `frame.rs`, `native/shell.rs` | Windows | the menu's status words, tooltip, colour-code stripping, the menu's dot, the sign-out wait (`ShutDown`); the page's words and theme script, coordinate packing, which links leave, closing again or mid-borrow, a quit while the control is made (`not_made`); the place check; position decoding |
| `sampler.rs` | every platform | the tick's range; the `Clock` taking on a new period (from the last tick, no burst, ending with its `Sampler`); `set_interval` passing on only real changes; the real sampler starting at an interval set while stopped, and retimed without starting again |
| `supervisor.rs` | every platform | binds real `127.0.0.1` ports: stop and start, moving ports, a taken port leaving the server as it was, a live cap change, a CLI port holding until one is chosen, `run` answering commands; a server that stops by itself ending a run nothing else can end, and not one that stays up; in a searching copy, choosing the configured port or the one in use, and a new address keeping the port found; the same address by another name. It never starts the sampler |
| `server/mod.rs` (`bind_tests`), `server/control.rs`, `server/probes.rs` | every platform | `resolve_addr`, `browsable`, the port search; the `Host` and `Origin` allow-lists, token matching, finding the session cookie; the service checks' timeout held to its range |
| `config.rs`, `log.rs` | every platform | `window.json` from older versions, partial settings, `validate` (web addresses in any case), `is_web_address`, `merged`, the BOM, `peek_settings` never writing, each settings problem logged once; the log file written only while logging is on, the log buffer's numbering, the level directive |
| `snapshot.rs` | every platform | the wire format: temperature 0, `gpu` null, `disks` and `io`, when `processes_by_gpu` and process `gpu` appear |
| `metrics/` | every platform, except as noted | `temp_parse`, `gpu_counters`, `smbios`, `disk` (one volume-counter test on Windows only), CPU brand tidying, uptime wording, `without_marks`, GPU memory, the GPU ordering of processes, network throughput from each interface's own delta (an adapter that appears, goes or resets); `gpu_linux` over a made-up `/sys/class/drm` (the card chosen on a tie, `first_plausible`), on Linux only; on Windows, a `gpu_windows` smoke test and its memory counters tried again, and `temp_windows` naming the WMI app it reads |

Nothing unit-tests `ws.rs`, `worker.rs`, `http.rs`, `mem.rs`, the process
collectors (`collect_top`, `collect_top_cpu`, `collect_top_gpu`,
`detect_pss`) or the guard as middleware.

## How to extend

**Adding a metric field:**

1. Add the field to the relevant struct in [snapshot.rs](../src/snapshot.rs),
   to the appropriate `*View` projection and to the `http_view()` /
   `ws_view()` constructors that fill them.
2. Decide what a platform that can't read it sends: a neutral value, `null`
   (`Option`), or nothing (`skip_serializing_if`). Add a serialisation test
   in snapshot.rs.
3. Compute it inside the matching `metrics/*.rs` collector. A value that
   never changes while the machine runs is read in `SamplerState::new`
   (at start, and again only after a failed tick); a source that is slow
   or can hang gets a reader thread of its own (as `gpu_windows.rs` and
   `temp_windows.rs` do).
4. Wire the call into [SamplerState::refresh](../src/sampler.rs).
   Decide whether it belongs in every-tick work or one of the slow tiers.
5. If it requires per-tick previous state (e.g., a counter delta), add a
   field to `SamplerState`.
6. Add it to the dashboard's types and store (`web/src/interfaces/`,
   `web/src/stores/system.ts`; see [the-dashboard.md](./the-dashboard.md)),
   to `compact/view.rs` if the native window shows it, and to the README's
   description of the payload.

**Adding an HTTP endpoint:**

1. Define the projection in [snapshot.rs](../src/snapshot.rs) if the response
   is a slice of the `Snapshot`.
2. If you want the cache-then-serve pattern, add an `ArcSwap<Bytes>` slot
   to [CachedJson](../src/sampler.rs) and publish it in
   [CachedJson::publish](../src/sampler.rs).
3. Add a handler in [server/http.rs](../src/server/http.rs) that does
   `load()` and returns `raw_json(...)`.
4. Register the route in `routes()` in [server/mod.rs](../src/server/mod.rs),
   so the public listener and the window's private one both serve it. Give
   it `.options(http::preflight)` like its neighbours: on the public
   listener the `CorsLayer` answers every `OPTIONS` itself, so the handler is
   reached only on the private listener, after `control::guard`. A route
   added to `server::router` alone would be missing from the window.
5. If the dashboard calls it, add the path to the `api` list in
   `web/vite.config.ts`, or `npm run dev` won't forward it.

**Changing the tick rate:**

`ws_push_interval` in `settings.json`, or the Connections tab in Settings.
The sampler clamps it to 100 ms – 1 day
([sampler.rs](../src/sampler.rs)); Settings accepts 0.1–3600 seconds. The
same value, as `AppState::push_interval_ms` (set by the Supervisor from the
sampler's interval), drives the WS push cadence and is re-read before each
frame ([ws.rs](../src/server/ws.rs)). A change applies from the next tick,
without a restart and without rebuilding the sampler's state (see
[Configuration](#configuration)).
