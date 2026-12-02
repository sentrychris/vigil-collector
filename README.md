# Vigil

Vigil is a lightweight system monitor. It watches a machine's CPU, GPU,
memory, disks, network, online services and busiest processes, and takes
very little from the machine while doing it. On Windows it is a desktop
application: it lives in the system tray and draws its own small window
and a Settings window, with no browser inside them. A fuller web
dashboard is built into the same binary. It opens in a window of its own
or in any browser, on the same machine or from another one on your
network, which is how Vigil monitors a machine remotely. On Linux and
macOS, Vigil runs headless, with no tray or windows, and serves the same
dashboard and its HTTP and WebSocket API.

![the desktop application](./docs/hero-windows.webp)

## Contents

- [Quick start](#quick-start)
- [What you get](#what-you-get)
- [Building](#building) - [Linux](#linux) · [Windows](#windows) · [macOS](#macos) · [Static and cross-compiled builds](#static-and-cross-compiled-builds)
- [Running](#running) - [The system tray on Windows](#the-system-tray-on-windows) · [The Vigil window](#the-vigil-window)
- [Running in the background](#running-in-the-background)
- [Configuration](#configuration)
- [HTTP endpoints](#http-endpoints) · [WebSocket](#websocket) · [Connecting from your own app](#connecting-from-your-own-app)
- [Platform notes](#platform-notes)
- [Development](#development)
- [Architecture](#architecture)
- [Credits](#credits)

## Quick start

```sh
git clone https://github.com/sentrychris/vigil-collector
cd vigil-collector
cargo run --release
```

Then open <http://localhost:4500> for the dashboard, or
<http://localhost:4500/system> for the raw JSON. On Windows, Vigil moves
to the system tray (see [The system tray on Windows](#the-system-tray-on-windows)).
Building needs Rust and Node.js; platform-specific setup is under
[Building](#building).

## What you get

What Vigil watches:

- **CPU**: the processor's model, usage, temperature, frequency, core
  count and (on Linux and macOS) load average.
- **GPU**: the graphics card's model, usage, temperature and video memory
  (any card on Windows, AMD cards on Linux; see [GPU](#gpu)).
- **Memory**: RAM in use, and the kind fitted and who made it.
- **Disks**: usage of every mounted partition (every fixed or removable
  drive on Windows), with reserved-block accounting that matches `df`,
  and (on Linux and Windows) reads, writes and IOPS for the whole machine
  and for each partition.
- **Network**: receive and send throughput, and each interface's
  counters.
- **Service checks**: whether each URL in a list you choose answers, and
  how fast (`/probes`).
- **Top 10 processes**, grouped by name, sortable by CPU, GPU (on Windows)
  or memory. Memory is PSS when Vigil can read it (Linux, as root), else
  RSS or the working set, and the payload says which.

How you see it:

- **On Windows, a desktop app**: a tray icon, the compact
  [Vigil window](#the-vigil-window) and a Settings window, which Vigil
  draws itself with no browser, and the full dashboard in a window of its
  own.
- **The web dashboard**, built into the binary: stat cards, gauges, live
  charts of network, disk I/O, CPU and memory, the service checks, the
  top processes and every disk. It opens in any browser, on the same
  machine or across your network.
- **An HTTP and WebSocket API** for your own clients
  ([HTTP endpoints](#http-endpoints), [WebSocket](#websocket)).

Readings are taken once a second by default (`ws_push_interval`). One
sampler serves every client, so extra dashboards don't multiply the
work: every `/system` read and WebSocket frame hands out JSON serialized
once per reading. Service checks are the exception: every `/probes`
request checks each address again, and each open dashboard asks every 30
seconds.

## Building

Vigil builds from the same source on Linux, Windows and macOS.
Every platform needs:

- **Rust 1.95 or newer.** Install it with [rustup](https://rustup.rs); if you
  already have it, run `rustup update`. Check with `rustc --version`.
- **A C compiler.** The TLS library (`ring`, used for `/probes`) compiles a
  small amount of C and assembly. There's no OpenSSL, CMake or NASM
  dependency.
- **Node.js 20.19 or newer, with npm.** The build script, [build.rs](build.rs),
  builds the dashboard in [web/](web/): `npm ci` if `web/node_modules` is
  missing, then `vite build`. `cargo check`, `clippy` and `test` run it
  too, so they need Node as well. Check with `node --version`.

The release binary is self-contained: the dashboard is embedded, and
nothing else needs to ship alongside it. It's about 15 MB on Windows,
which carries its own windows and their fonts, and smaller on Linux and
macOS, which leave them out. Node is only needed to build it, not to run
it. The web dashboard loads its fonts from Google Fonts when it opens; on
a machine with no internet access it falls back to the system's fonts.

### Linux

Install a C toolchain and Rust:

```sh
# Debian / Ubuntu
sudo apt install build-essential curl git
# Fedora / RHEL
sudo dnf install gcc make curl git
# Arch
sudo pacman -S base-devel curl git

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Install Node.js 20.19 or newer. Distro packages are often older, so check
`node --version`; [nodejs.org](https://nodejs.org/en/download) lists
up-to-date packages and installers (or use `nvm`).

Build and run:

```sh
git clone https://github.com/sentrychris/vigil-collector
cd vigil-collector
cargo build --release
./target/release/vigil-collector
```

The binary is `target/release/vigil-collector`. To install it system-wide:

```sh
sudo install -m 755 target/release/vigil-collector /usr/local/bin/
```

### Windows

1. Install the **Visual Studio C++ Build Tools**, which Rust's default
   Windows toolchain uses as its linker and C compiler. Either install
   [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
   with the **Desktop development with C++** workload, or let `rustup-init`
   offer to install it for you.
2. Install Rust with
   [rustup-init.exe](https://win.rustup.rs/x86_64) (or
   `winget install Rustlang.Rustup`), accepting the default
   `x86_64-pc-windows-msvc` toolchain.
3. Install Node.js LTS from [nodejs.org](https://nodejs.org) (or
   `winget install OpenJS.NodeJS.LTS`). Open a new terminal afterwards so
   `npm` is on `PATH`.
4. Build and run from PowerShell:

```powershell
git clone https://github.com/sentrychris/vigil-collector
cd vigil-collector
cargo build --release
.\target\release\vigil-collector.exe
```

The binary is `target\release\vigil-collector.exe`. Copy it anywhere, for
example `C:\Program Files\Vigil\` (writing there needs an elevated
PowerShell). It needs no installer, and the C runtime
is linked in statically (see [.cargo/config.toml](.cargo/config.toml)), so
it runs on machines without the Visual C++ Redistributable.

Tested on Windows 11; Windows 10 uses the same APIs. No administrator
rights are needed to run it.

### macOS

Install the Xcode command line tools, Rust and Node.js, then build as on
Linux:

```sh
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
brew install node                  # or the installer from nodejs.org

git clone https://github.com/sentrychris/vigil-collector
cd vigil-collector
cargo build --release
./target/release/vigil-collector
```

macOS is built and smoke-tested in CI but hasn't been tried on a real Mac
yet. It reports less than Linux and Windows (no disk I/O; see
[Platform notes](#platform-notes)).

### Static and cross-compiled builds

**Fully static Linux binary** (runs on any x86-64 distro, including Alpine
and minimal containers):

```sh
sudo apt install musl-tools        # provides musl-gcc for the C parts
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
# -> target/x86_64-unknown-linux-musl/release/vigil-collector
```

**Windows binary from Linux**, using the MinGW toolchain:

```sh
sudo apt install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/vigil-collector.exe
```

The dashboard is plain HTML/JS, so the Linux machine's Node builds it for
any target. The `x86_64-pc-windows-msvc` target can't be cross-compiled from Linux this
way (ring needs `clang-cl` for it). Build MSVC binaries on Windows, or use
the GNU target above.

The one difference is the window for the full dashboard (see
[The Vigil window](#the-vigil-window)). The MSVC build links the WebView2
loader into the exe. MinGW can't, and would need `WebView2Loader.dll`
beside the exe to start at all, so a MinGW build leaves that window out
and stays one file: the full dashboard opens in the browser instead. The
compact window and Settings, which need no WebView2, are in every Windows
build, and Settings opens from the tray menu or the compact window's
gear. To have the full dashboard's window in a MinGW build too, add
`--features window-on-mingw` and ship `WebView2Loader.dll` (from the
WebView2 SDK) next to the exe.

## Running

```sh
vigil-collector                                  # localhost:4500
vigil-collector --address 0.0.0.0 --port 4500    # listen on every interface
vigil-collector --help
```

By default Vigil listens on `localhost:4500`, so only the same
machine can reach it. Use `--address 0.0.0.0` (or set `address` in the
[settings file](#configuration)) to serve other machines on your network.
On Windows, the first time it listens on a non-local address, Windows
Defender Firewall asks whether to allow it. Allow it on private networks.

On first run it logs where the settings file was created, then the
address it's listening on:

```text
[2026-11-11 14:12:47]  INFO Created settings file at /home/you/.vigil-collector/settings.json
[2026-11-11 14:12:47]  INFO Listening on http://127.0.0.1:4500
```

**Stopping:** `Ctrl-C`, or `SIGTERM` on Linux and macOS. On Windows,
use **Quit** in the tray menu (below) or **Quit Vigil** in Settings, or
with `--foreground`, `Ctrl-C`, `Ctrl-Break` or closing the console
window. In the tray, signing out and shutting down stop it cleanly too:
Vigil holds them up for 4.5 seconds at most while it does. A
`--foreground` copy is ended by Windows then, without a clean stop.
Connected WebSocket clients get a `1001 Going Away` close frame when
Vigil stops cleanly (see [WebSocket](#websocket)).

### The system tray on Windows

On Windows, Vigil runs in the background with an icon in the
notification area. Double-click the icon to open the Vigil window, a
compact dashboard. Right-click it for a menu:

- **Open Vigil** shows the window. **Full dashboard** opens the dashboard
  with its charts in a window of its own, and **Open in browser** opens
  that in your browser instead.
- **Settings** opens the [Settings window](#the-vigil-window).
- How many dashboards are connected to the server (the full dashboard's
  own window isn't counted), and the address.
- **Stop serving** closes the server to browsers and other devices while
  Vigil keeps monitoring and the window keeps working. **Start serving**
  opens it again. While it's stopped the dot is grey, the line reads
  "Stopped · not serving", there is no address or browser to open, and
  the icon's tooltip says Stopped.
- **Restart** stops the server, re-reads the settings file and starts it
  again, in the same process.
- **Quit**, and the version.

A dashboard open in a browser picks its live feed up again by itself
once the server is back after **Stop serving** or **Restart**. Meanwhile
its badge reads **RECONNECTING** and it shows the last snapshot; it
tries again after a second, then twice as long after each failed try, up
to 30 seconds. A page left on an address Vigil no longer listens on
(after a move in Settings) keeps trying that one: open the new address.
(The full dashboard's own window doesn't go through the server, so these
leave it alone.) If the Vigil window can't be opened, **Open Vigil**
shows the full dashboard instead, and if Settings can't, the
settings file opens in its usual editor; the log says why, once.

The executable has the same icon, and its Properties > Details tab shows
the version.

- **Double-clicked**, it goes straight to the tray, with no console
  window. If its port (4500 unless the settings file says otherwise) is
  already in use, it takes the next free one, up to 99 ports further on;
  hover over the icon to see which. It does the same at every **Restart**
  and **Start serving**, until you choose a port in Settings; the
  settings file keeps its own port. If it can't start at all, a message
  box says why.
- **From a terminal**, it prints its startup log, including the
  `Listening on ...` line, then gives you the prompt back while it keeps
  running in the tray. Closing the terminal doesn't stop it. Here, and
  whenever `--port` is given, the port is used exactly as set: if it's
  taken, Vigil stops with an error.
- **`--foreground`** keeps it in the console instead, with no tray icon,
  as on Linux and macOS. It also stays in the console on its own when its
  output is redirected to a file or pipe, and when it runs as a service
  or a `SYSTEM` task, which have no desktop to show an icon on.

Only one copy runs per computer, whichever account started it. Started
again while it's running, it opens the running copy's window instead
(double-clicked), or prints where it's running and exits (from a
terminal, or with `--foreground`). If the running copy has no tray icon
(it was started with `--foreground` or as a `SYSTEM` task), a
double-clicked copy can't open anything, and a message box says Vigil is
already running.

In the tray, the log is written to the log file (see
[Configuration](#configuration)) and shown in Settings.

### The Vigil window

The window is a small monitor for a corner of the screen. It shows the
platform (kernel and uptime), then CPU, GPU (on a machine with a
graphics card Vigil can read), memory, every disk and network, each on
one line with a sparkline of its last 60 readings (a minute at the
default interval; a disk's is its own reads and writes, and the history
starts when the window opens). Then come the service checks: one line
while all is well, with any that are slow (800 ms or more) or down listed
under it. Press the line to list them all, or a check's name to open it
in the browser. They are checked when the window opens and every 30
seconds. Last are the busiest programs, five at first and up to ten with
**View all**. Press a heading to sort them by CPU, GPU or memory; the
GPU heading shows once Windows' counters say which programs use the
card.

Vigil draws this window itself. There is no browser in it: the layout is
written in [Slint](https://slint.dev) and painted on the processor, only
when a reading changes, into an ordinary window. Minimised, it draws
nothing. It has no separate title bar. Its top bar is the title bar: drag
it to move the window. In the bar, a badge reads **LIVE** (green) while
the window follows every reading, or **STATIC** (amber) while it is
brought up to date every 30 seconds; the switch for it is in Settings,
under **Connections**. The moon beside the gear changes between the dark
and light themes. Closing the window leaves Vigil running in the tray.
It reopens where it was last closed, at the size it was, in the theme it
was.

The button beside the close button opens the **full dashboard**, with its
charts and tables, in a second window. That one is the same page a
browser gets, drawn by the WebView2 runtime that comes with Windows 10
and 11, and it exists only while it is open. On a machine without
WebView2, the full dashboard opens in the browser instead.

The gear in either window's top bar, or **Settings** in the tray menu,
opens **Settings**: a small window of its own that Vigil draws itself,
like the compact one and in its style, with a tab for each of these (a
browser never sees any of it, on this computer or another):

- **Server**: where it's listening; stop, start and restart it, or open
  it in your browser; choose who can connect (this computer only, any
  device on the network, or one address) and the port. A change moves
  the running server straight away; if the new port can't be used, Vigil
  says why and stays where it was. If Vigil was started with `--address`
  or `--port`, the tab says so, and that value holds until you save
  another here.
- **Connections**: how many live viewers are connected (Vigil's own
  windows aren't counted), the limit, how often readings are taken, and
  whether the compact window is live or static.
- **Logs**: the newest 2000 lines Vigil has logged, live, with a filter,
  the level, the on/off switch and a button that opens the log folder.
  Scrolling up, or turning **Follow** off, holds it still; back at the
  end it follows again. While `RUST_LOG` is set, the level can't be
  changed here.
- **Checks**: the service checks (a name and an address each, up to 50)
  and how long each may take.
- **About**: the version, a link to the source, how long Vigil has been
  running, where the settings and log files are (with a button that opens
  the settings file), and **Quit Vigil**, which asks first.

Everything in it except the live/static switch is saved to the
[settings file](#configuration) and takes effect without a restart. The
switch, like where each window was and the theme, is kept in
`window.json` beside it. The text fields are ordinary ones: Tab
moves between them, Enter saves, and Ctrl+A, C, X, V and Z do what they do
everywhere. The window is part of Vigil itself and changes it directly.
The full dashboard's window talks to Vigil over its own listener on
`127.0.0.1`, on a port other than the server's, which needs a key made
afresh each time Vigil starts. The server other devices reach has no
settings API at all.

## Running in the background

Without the tray (on Linux and macOS, and on Windows when it stays in
the console), Vigil exits with status 1 when it can't start listening,
or when its server stops by itself, so a service manager can start it
again. The systemd unit and the launchd agent below both do.

### Linux (systemd)

A unit file is included at
[systemd/vigil-collector.service](systemd/vigil-collector.service).

```sh
sudo install -m 755 target/release/vigil-collector /usr/local/bin/
sudo cp systemd/vigil-collector.service /etc/systemd/system/
sudo nano /etc/systemd/system/vigil-collector.service   # set User= and Group=
sudo systemctl daemon-reload
sudo systemctl enable --now vigil-collector
journalctl -u vigil-collector -f                        # follow the logs
```

The unit listens on `0.0.0.0:4700`; change `ExecStart` to suit. The
settings file lives in the home folder of the `User=` you chose.

### Windows (Task Scheduler)

To have it running whenever you're signed in, with its tray icon, put a
shortcut to the exe in your Startup folder (`Win+R`, `shell:startup`).
If the taskbar can't take the icon yet when Vigil starts (right after
signing in, say), Vigil keeps trying every 5 seconds and adds it as soon
as it can.

To start it at boot, before anyone signs in, register a scheduled task
that runs it as `SYSTEM`. It isn't a Windows service, and a `SYSTEM` task
has no tray icon, so `--foreground` keeps it in its own (invisible)
console. From an **elevated** PowerShell:

```powershell
$exe = "C:\Program Files\Vigil\vigil-collector.exe"   # wherever you put it
$action = New-ScheduledTaskAction -Execute $exe -Argument "--foreground --address 0.0.0.0 --port 4500"
$trigger = New-ScheduledTaskTrigger -AtStartup
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName "Vigil" -Action $action -Trigger $trigger `
    -Settings $settings -User "SYSTEM" -RunLevel Highest
Start-ScheduledTask -TaskName "Vigil"
```

Running as `SYSTEM`, its home folder is
`C:\Windows\System32\config\systemprofile`, so its settings file and logs
are under that folder rather than yours.

The task and a tray copy can't run together, as only one Vigil runs per
computer: while the task runs, starting Vigil from your account (the
Startup folder shortcut, say) only says it is already running. So choose
one of the two.

A task running as `SYSTEM` has no desktop, so Windows Defender Firewall
can't ask whether to allow it, and other machines are blocked. If you
listen on `0.0.0.0`, add an inbound rule for the exe (same elevated
PowerShell):

```powershell
New-NetFirewallRule -DisplayName "Vigil" -Direction Inbound `
    -Program $exe -Action Allow -Profile Private
```

To remove the task and the rule:

```powershell
Unregister-ScheduledTask -TaskName "Vigil" -Confirm:$false
Remove-NetFirewallRule -DisplayName "Vigil"
```

### macOS (launchd)

Save this as `~/Library/LaunchAgents/app.vigil.collector.plist`, adjusting
the binary path, then run
`launchctl load ~/Library/LaunchAgents/app.vigil.collector.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>app.vigil.collector</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/local/bin/vigil-collector</string>
    <string>--address</string><string>0.0.0.0</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
</dict>
</plist>
```

## Configuration

A settings file is created with defaults on first run. All keys are
optional; a missing key takes its default, and a file that doesn't parse is
reported in the log and ignored, so a typo never stops Vigil starting.

| | Linux / macOS | Windows |
|---|---|---|
| Settings | `~/.vigil-collector/settings.json` | `%USERPROFILE%\.vigil-collector\settings.json` |
| Log file | `~/.vigil-collector-logs/app.log` | `%USERPROFILE%\.vigil-collector-logs\app.log` |
| Window state | - | `%USERPROFILE%\.vigil-collector\window.json` |

| Key | Default | Description |
|---|---|---|
| `address` | `"localhost"` | HTTP listen address. `localhost` means `127.0.0.1` only, not `::1`. An IP address is used as given (`0.0.0.0` for every IPv4 interface, `::` for IPv6); a host name is looked up each time the server starts |
| `port_number` | `4500` | HTTP listen port |
| `max_ws_connections` | `20` | Cap on concurrent WebSocket clients of the server. The full dashboard's own window has a separate cap of 8 |
| `ws_push_interval` | `1.0` | Seconds between readings, and between WebSocket frames |
| `probes` | `[ ... ]` | List of `{name, url}` entries checked by `/probes`. The defaults check `https://edcs.app` and `https://api.edcs.app` |
| `probe_timeout` | `5.0` | HTTP timeout for each request a check sends, seconds. A check whose `HEAD` is answered with 405 sends a `GET` with its own timeout, so it can take up to twice this |
| `logging_enabled` | `true` | Logging on or off: the console, the log file and the log in Settings |
| `log_level` | `"INFO"` | `DEBUG` / `INFO` / `WARNING` / `ERROR`, in any case (`WARN` works too). Anything else means `INFO` |

Settings checks what you enter: a port from 1 to 65535, a connection
limit up to 10,000, an interval of 0.1 to 3600 seconds, a check timeout
of 0.1 to 120 seconds, and up to 50 checks, each with a name and an
address starting `http://` or `https://`, in any letter case. A file
edited by hand isn't checked like that: Vigil keeps the interval between
0.1 seconds and a day, and the check timeout between 0.1 and 120
seconds, and uses everything else as written. But a save from Settings
checks the whole file with the change laid over it, so while the file
holds a value Settings wouldn't accept, every save there is refused with
that value's error, even a save of something else, until the value is
put right.

Example:

```json
{
  "address": "0.0.0.0",
  "port_number": 4500,
  "ws_push_interval": 1.0,
  "probes": [
    { "name": "my site", "url": "https://example.com" }
  ]
}
```

- `--address` and `--port` override the file at startup, until a different
  one is saved in [Settings](#the-vigil-window).
- `RUST_LOG` (e.g. `RUST_LOG=vigil_collector=debug`) takes the place of
  `log_level` and `logging_enabled` for the console and the log in
  Settings, and locks the level in Settings. The log file still follows
  `logging_enabled`: while it is off, nothing is written there.
- `NO_COLOR=1` turns off coloured console output. Colour is also off
  automatically when output isn't a terminal (a file, journald, a pipe).
- The log file is emptied when Vigil starts with logging on (or, if it
  started with logging off, the first time logging is turned on), and
  again whenever it reaches 4 MiB.
- On Windows, editing the file in Notepad is fine: the UTF-8 byte-order mark
  it adds is accepted.
- The probe list and `probe_timeout` are re-read on every `/probes`
  request (and by the Vigil window's own checks), so they can be changed
  without a restart. Other edits to the file take effect at the next
  start, or straight away with **Restart** in the tray menu or in
  Settings. Changes made in [Settings](#the-vigil-window) are written to
  the file and apply at once. A save there starts from the file as it is
  at that moment, so hand edits made since take effect with it, and a
  file that doesn't parse is replaced by the defaults plus the change.
- Vigil creates the file with the defaults, if it is missing, when it
  starts and at **Restart**, and writes it when you save in Settings.
  Everything else only reads it: `/probes`, the Vigil window's checks
  and Settings as it opens use the defaults while the file is missing or
  doesn't parse, and log each problem with it once, not on every read.
- `window.json`, on Windows only, remembers where each of Vigil's windows
  was left, the Vigil window's theme and live/static choice, and the port
  of the full dashboard's own listener. Deleting it resets them; a file
  Vigil can't read counts as empty.

## HTTP endpoints

The server speaks HTTP/1.1 and allows requests from any origin
(`Access-Control-Allow-Origin: *`). It asks for no credentials: a worker
id is a ticket for one WebSocket, not a login, and anything that can
reach the port can read every endpoint, including `/system`'s process
list and user name. Keep the default `localhost` address unless other
machines need to connect.

### `GET /`

The dashboard. Its files are baked into the binary, so there's no
extraction on startup and no static-files directory to manage. Any GET
path the API doesn't use serves the dashboard too, so its client-side
routes survive a reload, except `/control` (a 404: the settings API isn't
on this server) and a missing file under `/assets/` (also a 404). Files
under `/assets/` have the hash of their contents in their names and are
cached for a year; the page itself is checked again on every load, so a
new version of Vigil shows on the next load. The dashboard connects back
to whichever Vigil instance served it.

### `POST /worker`

Creates a worker for a WebSocket session. The request body is ignored.
An id is good for one connection and expires 5 seconds after it is
issued if it isn't used.

| Field | Type | Description |
|---|---|---|
| `id` | string | Worker ID, 43 URL-safe characters - pass to `/connect?id=...` |
| `url` | string / null | `ws://<Host header>/connect?id=…`, or `null` if the request had no `Host` header. Always `ws://` |
| `message` | string | Status text |

### `GET /system`

Current snapshot of the host. The WebSocket pushes the same readings with
two differences: its frames leave out `user` and `platform`, and carry
`uptime` (the same string as `platform.uptime`) at the top level instead.

| Field | Type | Description |
|---|---|---|
| `cpu.name` | string | Processor model, tidied: `"Intel Core i7-11700"` (`""` if it doesn't say) |
| `cpu.usage` | number | CPU utilization, % |
| `cpu.temp` | number | CPU temperature, °C: the package sensor where Vigil finds one, else the best other reading it has (see [Platform notes](#platform-notes)). The integer `0` if there is none |
| `cpu.freq` | number | Average current frequency of the logical cores, MHz (read every 5th tick) |
| `cpu.cores` | number | Logical core count |
| `cpu.load` | array / null | 1/5/15-minute load average (`null` on Windows) |
| `gpu` | object / null | The graphics card, or `null` where there is none Vigil can read (see [GPU](#gpu)). With several, the one with the most memory of its own |
| `gpu.name` | string | Its model, e.g. `"NVIDIA GeForce RTX 3070"` |
| `gpu.usage` | number | Utilization, %: on Windows its busiest engine (the figure Task Manager shows), on Linux the driver's `gpu_busy_percent` |
| `gpu.temp` | number | Temperature, °C (the integer `0` if the driver doesn't report one, or while a laptop's idle discrete card is left asleep) |
| `gpu.mem.total` / `used` / `free` / `percent` | number | Video memory, GiB and % |
| `mem.total` / `used` / `free` | number | RAM, GiB. `free` is memory available to programs (reclaimable cache included) and `used` is the rest. Each is rounded on its own, so `used + free` can differ from `total` by 0.01 |
| `mem.percent` | number | RAM utilization, % |
| `mem.type` | string | Kind of memory fitted, e.g. `"DDR4"`, or each kind in turn where they differ (`"DDR4 / DDR5"`). `""` if unknown; see [Memory type and manufacturer](#memory-type-and-manufacturer) |
| `mem.manufacturer` | string | Who made the modules, e.g. `"Corsair"`; each maker in turn if they differ (`""` if unknown) |
| `disk.total` / `used` / `free` | number | Primary partition (root or system drive), GiB |
| `disk.percent` | number | Primary partition utilization, % |
| `disks[]` | array | Every mounted filesystem, one entry per mount point, the primary one first: `device` (the drive root on Windows), `mountpoint`, `label` (the volume's name on Windows, `""` elsewhere), `fstype`, plus the same usage fields. Pseudo, temporary and network filesystems are left out. The list is re-read every 60 ticks, so a drive plugged in or removed shows within about a minute at the default interval |
| `disks[].io` | object | That partition's own reads and writes, with the same four fields as `disk_io`. Left out where its counters can't be read (see [Platform notes](#platform-notes)) |
| `disk_io.read_bytes_per_sec` / `write_bytes_per_sec` | number | Whole-machine disk throughput, bytes/sec |
| `disk_io.read_iops` / `write_iops` | number | Whole-machine disk operations/sec |
| `network.rx_bytes_per_sec` | number | Receive throughput, bytes/sec (loopback excluded) |
| `network.tx_bytes_per_sec` | number | Send throughput, bytes/sec |
| `processes[]` | array | Top 10 by memory, grouped by process name. Each has `pid` (the group's lowest), `name`, `username` (the group's owners, comma-separated; `""` if unknown), `mem` (MiB, by `processes_metric`), `cpu` (percent of one core, so it can pass 100) and, where Vigil knows it, `gpu` (see [GPU](#gpu)) |
| `processes_metric` | string | `"pss"` or `"rss"` - the accounting behind every `mem` figure in the process lists (`"rss"` = working set on Windows). Vigil's own dashboards don't read it; it is there for your own clients |
| `processes_by_cpu[]` | array | Top 10 by CPU, grouped by process name, with the same fields. Here `pid` is the group's busiest member |
| `processes_by_gpu[]` | array | Top 10 by `gpu`, grouped by process name, with the same fields; after those using the card come the busiest on the CPU. Left out wherever per-process GPU use isn't known: everywhere but Windows, and on Windows for the first few seconds after start (see [GPU](#gpu)) |
| `platform.distro` / `kernel` / `uptime` | string | OS name (os-release's `PRETTY_NAME` on Linux, the product name such as `"Windows 11 Home"` on Windows), kernel release (the build number, such as `"26100"`, on Windows) and the machine's uptime (not Vigil's), e.g. `"2 days, 3 hrs, 14 mins"` |
| `user` | string | The account Vigil runs as (`"SYSTEM"` for a `SYSTEM` task) |

Percentages and temperatures are rounded to 0.1 (`cpu.usage` to 0.01,
and `gpu.usage` on Linux to whole numbers); GiB, MiB, MHz and the process
figures to 0.01; rates are whole numbers. The process lists are ranked
every 5th tick (every 5 seconds by default) and repeated in between, and
their `cpu` is measured over that span on Windows and macOS. On Linux it
reads about 5 times too high: sysinfo divides a process's CPU time over
the 5 ticks by the machine's over the last tick only. In the first
snapshot after Vigil starts, every rate is `0`, as there is no earlier
reading to measure against.

### `GET /network`

| Field | Type | Description |
|---|---|---|
| `interfaces[]` | array | Interface names, sorted (`eth0`, `lo`, `wlan0` on Linux; adapter names such as `Ethernet` and `WiFi` on Windows). On Linux and macOS, loopback is listed here, though `network` throughput leaves it out |
| `statistics.<iface>` | object | Per-interface counters (see below) |

Per-interface counters under `statistics.<iface>`:

| Field | Type | Description |
|---|---|---|
| `mb_sent` / `mb_received` | number | Bytes sent / received on this interface as the OS counts them (since boot, or since the interface appeared), divided by 1024², not rounded |
| `pk_sent` / `pk_received` | number | Packet counts |
| `error_in` / `error_out` | number | Error counts |
| `dropin` / `dropout` | number | Dropped packet counts (Linux only; `0` elsewhere) |

### `GET /probes`

Checks every URL in the configured list, all at once, every time it is
asked: nothing is cached. Each check sends `HEAD`, and `GET` if the
server answers `HEAD` with 405, follows up to 10 redirects, and doesn't
read the body. Returns `{ "probes": [<entry>, ...] }` where each entry is:

| Field | Type | Description |
|---|---|---|
| `name` | string | Probe label |
| `url` | string | Probed URL |
| `ok` | boolean | `true` if the final response was 2xx or 3xx within the timeout |
| `status_code` | number / null | HTTP status of the final response (null on transport failure) |
| `latency_ms` | number | Time for the whole check in milliseconds, including redirects and the `GET` retry |
| `error` | string / null | Error message on failure |

The list and `probe_timeout` are read from the
[settings file](#configuration) on every request, without writing to
it: while the file is missing or doesn't parse, the default checks and
timeout are used.

## WebSocket

### `GET /connect?id=<worker_id>`

Requires a worker ID from `POST /worker`. Once connected, the server
sends a frame at once and then one every `ws_push_interval` seconds (1 s
by default) until either side closes. Each session keeps its own timer,
not in step with the readings, so two frames can carry the same reading.
A frame is the [`/system`](#get-system) payload without `user` and
`platform`, with `uptime` at the top level. Anything the client sends is
ignored.

| Answer | When |
|---|---|
| `400 missing worker id` | There is no `id` |
| `503 Server is at full capacity...` | `max_ws_connections` clients are already connected. The id isn't used up, so it can be tried again within its 5 seconds |
| `403 Invalid worker id` | The id is unknown, expired or already used |

When the server stops (Quit, a signal, **Stop serving**, **Restart**, or
a move to another address or port from Settings), each client gets a
`1001 Going Away` close frame. Worker ids belong to one run of the
server, so ids issued before a Stop, a Restart or a move no longer
work. Lowering `max_ws_connections` turns away new clients only.

## Connecting from your own app

```js
// 1. Get a worker id from the HTTP endpoint
const worker = await fetch("http://localhost:4500/worker", { method: "POST" })
  .then((r) => r.json());

// 2. Open the websocket using that id
const ws = new WebSocket(`ws://localhost:4500/connect?id=${worker.id}`);
ws.onmessage = (event) => {
  const snapshot = JSON.parse(event.data);
  // { cpu, gpu, mem, disk, disks, disk_io, network, uptime, processes, processes_metric,
  //   processes_by_cpu, processes_by_gpu (Windows) }
};
```

Fetch a new worker id for every connection, each try at reconnecting
included (see [`POST /worker`](#post-worker)). Closing the WebSocket
frees its place under `max_ws_connections`. The client has to reconnect
by itself after a `1001` close or a refused connection, and should wait
between tries: Vigil's own dashboard waits 1 second, then twice as long
after each failed try, up to 30 seconds. A connection can also be lost
without a close (the machine sleeps, or the network drops), and a
browser may not notice for minutes. Frames come every
`ws_push_interval`, so a long silence means the same: the dashboard
takes the feed as lost when no frame has come for three times the
longest of the last three gaps between frames, and never sooner than 10
seconds, then closes it and reconnects.

## Platform notes

| Metric | Linux | Windows | macOS |
|---|---|---|---|
| Disk usage | `statvfs`, `df`-exact | `GetDiskFreeSpaceExW` | `statvfs` |
| Disk I/O + IOPS | `/proc/diskstats` | `IOCTL_DISK_PERFORMANCE` per physical drive | not reported (`0`) |
| Disk I/O per partition | `/proc/diskstats`, the partition's own row | `IOCTL_DISK_PERFORMANCE` per drive letter; not for a volume mounted in a folder | not reported |
| CPU temperature | hwmon / thermal zones (see below) | from a monitoring app or a live ACPI thermal zone, else `0` (see below) | sysinfo's sensors (SMC on Intel Macs, IOHID on Apple silicon) |
| GPU | AMD cards (`amdgpu`), else `null` | any card, from Windows' own counters | `null` |
| GPU use per process | not reported | yes | not reported |
| Memory type and maker | as root only, else `""` | yes | `""` |
| Load average | yes | `null` | yes |
| Process memory | PSS when Vigil runs as root, else RSS | working set | RSS |
| Dropped packets | yes | `0` | `0` |

Nothing needs admin/root to run on any platform. Running as root on
Linux adds two things: process memory as PSS (run as any other user,
every process is measured by RSS and `processes_metric` is `"rss"`), and
the memory's type and maker.

On Linux and macOS, `cpu.temp` comes from the first sensor whose name
mentions the package or the CPU (`package`, `tctl`, `tdie` or `cpu`, in
any case). Where none does, it is the first sensor that reports any
temperature, which may not be the CPU's. Only where no sensor reports anything at all does
Linux fall back to the CPU's thermal zone.

On Windows, network throughput and `/network` leave out NDIS filter
interfaces (such as "WiFi-VirtualBox NDIS Light-Weight Filter-0000"),
which mirror the adapter underneath them and would otherwise count its
traffic twice. Hyper-V / WSL virtual switches are kept, like `docker0` on
Linux. Windows lists only connected adapters, so an unplugged or
disconnected one is absent rather than at zero. An adapter that comes
back (Wi-Fi reconnecting, say) counts towards `network` from its second
reading, so its running total never shows up as one tick's traffic.

### GPU

On **Windows** Vigil reads the counters Windows' own graphics scheduler
keeps, the ones behind Task Manager's GPU figures ("GPU Engine" and "GPU
Adapter Memory", Windows 10 1709 and later). They cover every make of
card, with no vendor library, driver or admin rights:

- `gpu.usage` is the busiest engine (3D, video decode, compute, ...), each
  added up over the processes using it. A card decoding video flat out
  reads as busy even while its 3D engine idles.
- `gpu` in the process lists comes from the same counters, by process:
  each process's busiest engine, on any card, added up over the group and
  held to 100.
- `gpu.mem` is the card's own video memory. Integrated graphics have only
  a token amount of their own (under 512 MiB), so for those it is the
  system memory they share instead.
- `gpu.temp` is what the card's driver reports to Windows (WDDM 2.4 and
  later). Most integrated graphics report none, and it reads `0`.

With more than one card (integrated graphics and a card, say) the one with
the most memory of its own is shown. Windows' software renderer and the
display-only adapters that remote desktops add are never chosen as the
card shown. The per-process figures count every card's engines,
integrated graphics included. A laptop's discrete card is left asleep
while nothing uses it: its temperature is only asked for once something
does.

The counters are read once a second on a thread of their own. Right after
Vigil starts, `gpu` is `null` for about a second, and the per-process
`gpu` figures and `processes_by_gpu` appear at the next process scan
after that (the 5th tick). A counter that can't be opened is tried again
every 30 seconds, so a "GPU Adapter Memory" counter that fails at first
doesn't leave `gpu.mem.used` at `0` for good. On a PC whose "GPU Engine"
counters can't be opened at all, `gpu` stays `null` and the per-process
figures never appear.

On **Linux** Vigil reads what the kernel's graphics drivers publish under
`/sys/class/drm`, which today means AMD cards on the `amdgpu` driver.
Intel's drivers publish no usage figure there, and NVIDIA's own driver
publishes nothing there at all, so on those machines, on macOS, and on any
machine with no graphics card, `gpu` is `null` and the dashboards leave
the GPU card and gauge out. With more than one card, the one with the
most video memory is shown, and of two alike the lower-numbered
(`card2` before `card10`). Its temperature is the first of its sensors
to read between 5 and 125 °C, else `0`.

### Memory type and manufacturer

`mem.type` and `mem.manufacturer` come from the machine's firmware (the
SMBIOS "Memory Device" record of each fitted module), read when Vigil
starts. Windows hands that table to any program. Linux only lets root
read it (`/sys/firmware/dmi/tables/DMI`), so there both are `""` unless
Vigil runs as root. Empty slots are skipped. Each kind and each maker is
listed once, in slot order; the kinds recognised are DDR to DDR5 and
LPDDR to LPDDR5. Some modules give their maker as a JEDEC number
instead of a name; the common ones are turned back into names, and the
rest are shown as they come. Firmware that says nothing useful ("Unknown",
"To Be Filled By O.E.M.") leaves them `""`.

### CPU temperature on Windows

Windows has no built-in way for a program to read the CPU's own
temperature sensor without a kernel driver, which is why Task Manager
doesn't show it. Vigil doesn't ship a driver. Instead it checks
these once a second and uses the first that has a reading:

1. **HWiNFO**, with *Shared Memory Support* turned on in its settings. The
   free version switches this off again after 12 hours.
2. **MSI Afterburner**. It has to run in the same Windows session as
   Vigil, so this doesn't work when Vigil runs as a `SYSTEM` task.
3. **LibreHardwareMonitor** (or OpenHardwareMonitor), through its WMI
   sensors.
4. **The ACPI thermal zone** Windows exposes itself. Many desktops report a
   fixed placeholder there (often 27.85 °C), so a zone is only used once
   its value has moved (by 0.05 °C or more) since Vigil began reading it.
   A zone named for the CPU is preferred, else the hottest. On laptops it
   is often real, but it may be a board or chassis sensor rather than the
   CPU package.

A reading counts only between 5 and 125 °C, from any source (HWiNFO's and
Afterburner's are converted if they are set to °F). While neither
LibreHardwareMonitor nor OpenHardwareMonitor is found, Vigil looks for
them only every 30 seconds, so one started after Vigil can take up to
half a minute to be used.

If none of these is available, `cpu.temp` is `0`. The log names the
source in use, and says when it changes.

## Development

```sh
cargo fmt                                   # format
cargo clippy --all-targets -- -D warnings   # lint (warnings are errors in CI)
cargo test                                  # unit tests
RUST_LOG=vigil_collector=debug cargo run -- --foreground   # run with debug logging
```

On Windows, keep `--foreground`: a plain `cargo run` hands over to a tray
copy and returns, and that copy keeps running until you quit it from the
tray, holding the exe so the next build can't replace it. Only one Vigil
runs per computer, so a running copy, an installed one included, also
stops `cargo run`. (`--foreground` is ignored on Linux and macOS.)

A debug build reads the dashboard from `web/dist` on disk at each
request, so a fresh `npm run build-only` in `web/` shows without
rebuilding the Rust. Only release builds carry it inside the binary.

The dashboard has its own tools in [web/](web/):

```sh
cd web
npm run dev          # dashboard on :8888 with hot reload
npm run type-check   # vue-tsc
npx vitest run --environment jsdom --root src/   # unit tests
npm run test:e2e     # the dashboard in a real browser
```

`npm run test:e2e` is a Playwright smoke test in Chromium (run
`npx playwright install chromium` once first). It starts the dev server
on :8888, or uses one already running there, and answers every API call
itself, so no collector is needed. CI doesn't run it.

`npm run dev` forwards `/system`, `/worker`, `/connect` and the other API
paths to Vigil on `127.0.0.1:4500`, so run it alongside
(`cargo run -- --foreground`), or point it elsewhere with
`VIGIL_COLLECTOR_URL` in `web/.env` (see
[web/.env.example](web/.env.example)). Set
`VIGIL_SKIP_WEB_BUILD` (to any value, even `0`) to make cargo reuse an
existing `web/dist` instead of rebuilding it; the build stops if
`web/dist/index.html` isn't there.

The same settings also exist as a page of the web dashboard, over an API
(`/control/...`, see
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#the-window-and-the-control-api))
that normally exists only for the full dashboard's window on Windows. To
work on them on any platform, give the collector a port and a key for that
listener, and give `npm run dev` the same two:

```sh
VIGIL_CONTROL_PORT=4501 VIGIL_CONTROL_TOKEN=dev cargo run -- --foreground
# then either open http://127.0.0.1:4501/control/session?token=dev&next=settings
# or, for hot reload:
cd web && VIGIL_CONTROL_PORT=4501 VIGIL_CONTROL_TOKEN=dev npm run dev   # :8888/settings
```

CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs the
dashboard's checks and, on Linux, Windows and macOS, `cargo fmt --check`,
clippy, the tests and a release build, then smoke-tests that binary; what
it checks is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#tests).

Platform-specific code is picked with `#[cfg(...)]`; which modules build
where is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#platform-support),
and `grep -rnE 'cfg.*(windows|unix|target_os)' src` finds every block.
If you change Windows code, cross-check the MinGW target too. It needs
`rustup target add x86_64-pc-windows-gnu` and the MinGW gcc (see
[Static and cross-compiled builds](#static-and-cross-compiled-builds)):

```sh
cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings
# the same again with the window compiled in:
cargo clippy --all-targets --target x86_64-pc-windows-gnu --features window-on-mingw -- -D warnings
```

Code for Linux and macOS only is checked by plain `cargo clippy` there,
and by CI's Linux and macOS jobs.

The compact window's layout is [ui/compact.slint](ui/compact.slint) and
Settings' is [ui/settings.slint](ui/settings.slint); the rest of `ui/` and
the Rust behind them are mapped in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#component-map). Only Windows
opens the windows, but their tests draw them on every platform, without a
screen, and press and type on them. To see
what a change looks like, have them save what they draw into a folder
that already exists:

```sh
mkdir -p /tmp/vigil
VIGIL_PREVIEW_DIR=/tmp/vigil cargo test compact    # writes /tmp/vigil/compact-*.png
VIGIL_PREVIEW_DIR=/tmp/vigil cargo test settings   # writes /tmp/vigil/settings-*.png
```

How Vigil fits together is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
with step-by-step traces in [docs/how-it-flows.md](docs/how-it-flows.md),
the async runtime in [docs/runtime-semantics.md](docs/runtime-semantics.md)
and each metric's collector in [docs/the-sampler.md](docs/the-sampler.md).
The web dashboard's design is in [docs/the-dashboard.md](docs/the-dashboard.md),
and [web/README.md](web/README.md) is its quick start.

## Architecture

A single tokio task ticks every `ws_push_interval` seconds and runs the
metric collection on the blocking pool, so sysinfo's `/proc` reads, or
Win32 calls on Windows, don't hold up the runtime's one thread. The
sampler then serializes the reading once into three JSON buffers (HTTP
`/system`, the WebSocket frame, `/network`) and publishes them through
`arc_swap::ArcSwap`. The `/system`, `/network` and WebSocket handlers
only load those buffers and send them; they never serialize a reading or
touch sysinfo. On
Windows the reading itself also goes, over a `watch` channel, to the
Vigil window, which draws it without a trip through JSON.

Each WebSocket session sends on its own timer of `ws_push_interval`. Per
client per frame that is an atomic load, a refcount bump, a UTF-8 check
that copies nothing, and `socket.send()`: no per-client serialization or
copying.

### Runtime layout

The memory and CPU footprints come from three deliberate choices:

- **`#[tokio::main(flavor = "current_thread")]`** - the workload is one
  sampler (ticking once a second by default) plus a low double-digit
  number of cooperative tasks. Default
  multi-threaded tokio would spawn one worker thread per CPU core (each with
  a 2 MB virtual stack), which on a 16-core box accounts for ~30 MB of idle
  virtual memory we'd never touch.
- **`sysinfo` with `default-features = false`** (drops the `multithread`
  feature) - sysinfo's default build pulls in rayon and parallelizes process
  scanning across a global thread pool sized to `num_cpus`. For a
  once-a-second tick scanning a few hundred processes that's wasted: rayon's idle pool was the
  source of ~16 background threads in early builds.
- **Cached `Bytes` per endpoint** - one allocation per sampler tick for each
  of `/system`, the WS frame, and `/network`, shared by refcount with every
  reader. Old buffers are freed as readers release their clones, so
  steady-state heap is bounded by one tick's worth of buffers regardless of
  concurrent client count.

We tried `mimalloc` as the global allocator: it raised throughput slightly
(+5%) but increased steady-state RSS by ~1 MB and reserved a 1 GB virtual
region. Default ptmalloc fragments less for our small working set, so we
stayed on it.

### Idle CPU usage

For a monitoring agent the agent itself shouldn't be a top consumer in its
own output, so the per-tick budget got profiled and trimmed.

Profiling a baseline tick on Linux (sampler running, no clients) showed:

| Step | Time | % of tick |
|---|---|---|
| `processes_refresh` (sysinfo walks `/proc/*/{stat,status,statm}`) | ~7,000 µs | 63% |
| `cpu_all` (per-core frequency reads) | ~2,000 µs | 18% |
| `disks_refresh` (per-mount `statvfs` we then redo ourselves) | ~1,500 µs | 13% |
| Everything else (mem, network, components, json, ...) | ~500 µs | 5% |
| **Total** | **~11,000 µs** | |

Three rate-limit decisions cut that to ~3,000 µs/tick on average:

- **Top-N processes scanned every 5 sampler ticks**, not every tick. Memory
  rankings are stable second-to-second; the previous top-N is reused on the
  in-between ticks (see `PROCESS_SCAN_EVERY` in `sampler.rs`). This step
  alone was 63% of a tick.
- **CPU frequency rolls into the same slow cadence.** `refresh_cpu_usage()`
  reads only `/proc/stat` (cheap) and runs every tick; the per-core
  frequency files live behind `refresh_cpu_frequency()` and are read on the
  5-tick cycle. Frequency is a display value with no delta semantics, so
  freshness is irrelevant here.
- **Mount table re-scanned every 60 ticks** (`DISK_LIST_REFRESH_EVERY`),
  once a minute at the default interval, instead of every tick. Per-disk
  usage is read directly every tick (`statvfs` on Unix for the
  `df`-compatible `(f_blocks - f_bfree)` accounting, `GetDiskFreeSpaceExW`
  on Windows), so sysinfo only needs to re-list the disks to catch
  mount/unmount events.

Both cadences count ticks, so they follow `ws_push_interval`: at 0.1 s the
process scan runs every half second and the mount re-scan every 6
seconds. A new interval applies from the next tick, which comes one new
interval after the last (at once if that time has passed), and nothing
is rebuilt: the tick count and the readings the rates are measured from
carry on, so neither cadence starts over and no rate drops to `0`.

What stays at every-tick cadence, because each is a counter delta that
needs a fresh window every tick:

- CPU usage % (from `/proc/stat` global counters; PDH counters on Windows)
- Disk I/O bytes/sec and IOPS, for the machine and for each listed
  partition (from `/proc/diskstats` deltas; `IOCTL_DISK_PERFORMANCE` on
  Windows)
- Network rx/tx bytes/sec (each interface's change in sysinfo's running
  totals since the last tick, added up over the interfaces in both
  readings)

Memory used/free is a plain reading, not a delta, but cheap enough to
take every tick. The per-disk usage walk runs every tick too, but it's
only ~30 µs total - cheap enough that the dashboard always sees fresh
values.

End result: idle CPU usage settles around ~0.23% of a single core, and stays
there regardless of how many clients connect, because the per-tick work
doesn't scale with client count.

## Credits

Vigil is MIT licensed. It is built on, among others:

- [Slint](https://slint.dev), which lays out and paints the Vigil window
  and Settings on Windows, under its royalty-free licence.

  [![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

- [Montserrat](https://github.com/JulietaUla/Montserrat),
  [IBM Plex Mono](https://github.com/IBM/plex) and
  [Lato](https://www.latofonts.com), under the SIL Open Font License
  ([ui/fonts/](ui/fonts/README.md)).
- Icons from [Font Awesome Free](https://fontawesome.com) (CC BY 4.0),
  except the graphics card, which is Vigil's own.
