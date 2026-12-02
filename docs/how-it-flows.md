# How it flows

Concrete traces through Vigil: from start-up to bytes arriving on a
WebSocket client, a change made in Settings, and shutdown.

- For the structural map, see [ARCHITECTURE.md](./ARCHITECTURE.md).
- For the runtime model, see [runtime-semantics.md](./runtime-semantics.md).
- For the sampler internals, see [the-sampler.md](./the-sampler.md).
- For the web dashboard's side of these flows, see
  [the-dashboard.md](./the-dashboard.md).

## Boot

```
$ vigil-collector --port 4500
```

1. `#[tokio::main(flavor = "current_thread")]` builds a single-threaded
   runtime and enters [`async fn main`](../src/main.rs).
2. [`Cli::parse()`](../src/cli.rs) reads the flags: `--address` and
   `--port`, each overriding settings.json for this run, and
   `--foreground`, which only has an effect on Windows.
3. **Windows: the launcher hand-off.** [`tray::mode`](../src/tray.rs)
   picks one of three modes:
   - `Tray` when `VIGIL_TRAY_CHILD=1`: this is the background copy.
   - `Foreground` for `--foreground`, in session 0 (a service or a
     `SYSTEM` task), or when stdout is not a console. The run then stays
     where it was started, as on Linux and macOS.
   - `Launcher` otherwise, which is the case for the command above run
     from a terminal, or a double-click. [`tray::launch`](../src/tray.rs)
     never returns. Double-clicked, it hides the console it was given.
     If another copy holds the instance mutex, a double-clicked launcher
     asks that copy to open its window and exits 0; otherwise it prints
     that Vigil is already running (`Vigil is already running at <url>…`
     when that copy has a tray window to read the address from), in a
     message box too when double-clicked, and exits 1. If no copy is
     running, it starts the same executable with the same arguments and
     `VIGIL_TRAY_CHILD=1`, detached (`DETACHED_PROCESS |
     CREATE_NEW_PROCESS_GROUP`: no console, and no Ctrl-C from the
     terminal). It adds `VIGIL_FORCE_COLOR=1` when its own console shows
     colour and `VIGIL_FIND_FREE_PORT=1` when double-clicked. It relays
     the copy's stdout line by line and exits 0 when it reads
     `vigil-collector:listening` (step 17). If the copy stops first, the
     launcher shows what it printed (in a message box when
     double-clicked) and exits 1.

   The rest of this trace is the tray copy's, or a foreground run's.
4. **Windows: one copy per computer.** Every copy past the hand-off
   calls [`tray::Instance::claim`](../src/tray.rs), which creates the
   `Global\VigilCollector` mutex. If another copy holds it, this one
   prints the already-running message to stderr and exits 1. This
   happens before settings and logging, so a refused copy never clears
   the running copy's log. The `_instance` guard holds the mutex until
   `main` returns.
5. [`config::load_settings()`](../src/config.rs) loads
   `~/.vigil-collector/settings.json`. A legacy `~/.psmonitor/` folder is
   renamed forward first, when the new one doesn't exist yet. On first
   run it writes the file with defaults; on a read or parse failure it
   falls back to defaults so the server still starts. A UTF-8 byte order
   mark is stripped. Anything worth reporting comes back as a list of
   notes, because logging isn't set up yet.
6. [`log::init`](../src/log.rs) captures the local UTC offset (while the
   process is still single-threaded) and installs the `tracing`
   subscriber:
   - The filter is `RUST_LOG` when that is set and valid. Otherwise it
     is `vigil_collector=<log_level>`, or `off` when `logging_enabled` is
     false. It sits in a `reload` layer, so
     [`log::apply`](../src/log.rs) can change it later.
   - It writes to three places: stdout; `~/.vigil-collector-logs/app.log`;
     and an in-memory buffer of the last 2000 lines, which Settings
     shows. The file is written only while `logging_enabled` is true,
     even when `RUST_LOG` is set. It is opened, and emptied, at start-up
     when logging is on, else the first time `log::apply` turns logging
     on, so a run that starts with logging off leaves the last run's log
     as it was. It is emptied again whenever a write would take it past
     4 MiB.
   - stdout gets colour when `NO_COLOR` is unset and either stdout is a
     terminal (on Windows this also turns on virtual-terminal processing
     for the console) or, on Windows, `VIGIL_FORCE_COLOR` is set (the
     tray copy, whose stdout is a pipe to the launcher).

   The settings notes from step 5 are logged now.
7. The ring crypto provider is installed for rustls (reqwest is built
   without one, see Cargo.toml).
8. `search` is worked out: true on Windows when there is no `--port` and
   `VIGIL_FIND_FREE_PORT=1`, that is, in a double-clicked tray copy. It
   lets a bind move past a port that is taken.
9. [`Supervisor::new`](../src/supervisor.rs) takes the settings, the CLI
   overrides, `search` and the `active_ws` counter that the tray and
   Settings also read. It builds the [`Sampler`](../src/sampler.rs)
   without starting it (the tick is `ws_push_interval`, clamped to
   between 0.1 s and one day), the `push_interval_ms` and `max_ws`
   atomics that Settings changes live, and the `watch<Status>` that the
   tray and Settings show.
10. [`supervisor.bind()`](../src/supervisor.rs) opens the public socket.
    `Supervisor::endpoint` picks the address and port: the CLI value
    where given, else the settings file's. The override holds for the
    whole run, across Restart, until Settings saves an address or port
    of its own. [`server::resolve_addr`](../src/server/mod.rs) turns the
    address into a socket address: `localhost` (in any case) means
    127.0.0.1, an IP literal is used as it is, and any other name is
    looked up with `tokio::net::lookup_host`, which waits for the answer
    on the blocking pool, and its first address is used (a failure reads
    `could not resolve <host>: …`). Start, Restart and a move in Settings
    resolve the same way. [`server::bind`](../src/server/mod.rs) opens it.
    With `search`, a port in use (or reserved, which Windows reports as
    access denied) moves it on to the next, up to `PORT_SEARCH` = 100
    ports. An error here returns from `main`, which exits 1.
11. [`supervisor.start_sampler()`](../src/supervisor.rs) runs
    [`Sampler::start`](../src/sampler.rs). It builds the `SamplerState`
    and takes one reading **synchronously** on the runtime thread,
    publishes it to the JSON cache and the readings channel, then spawns
    the tick task. The seed is what makes the first read non-empty
    instead of the `{}` placeholder. Its rate fields (`network`,
    `disk_io`, each disk's `io`) still read 0 until the first real tick,
    because a rate needs two readings, and on Windows `gpu` is null until
    the GPU thread has two samples. Start fails only if sysinfo can't
    initialise at all on this platform; that too exits 1.
12. An unbounded `mpsc` channel of [`Command`](../src/supervisor.rs)s is
    made, and a [`Panel`](../src/server/control.rs) that holds a sender,
    the status receiver, the connection count and cap, and the start
    time. The `Panel` is what Settings works through.
13. [`private_listener`](../src/main.rs) opens the full dashboard
    window's own listener on 127.0.0.1, if this run has one:
    - in tray mode on a build with the window (MSVC, or MinGW with
      `window-on-mingw`), on the port remembered in window.json if it is
      free, else one the OS picks, with a fresh 256-bit token;
    - on any platform when both `VIGIL_CONTROL_PORT` and
      `VIGIL_CONTROL_TOKEN` are set, for working on the Settings page
      (see [Development](../README.md#development) in the README).

    It is served on a task of its own with the control API, its own
    connection count, a cap of `WINDOW_MAX_WS` = 8, and a shutdown
    future that waits on the `window_stop` `Notify`. It shares the
    sampler's JSON and tick rate with the public server. See
    [ARCHITECTURE.md](./ARCHITECTURE.md#the-window-and-the-control-api).
14. With a tray or a private listener, `supervisor.stay_up()` is called:
    a server that stops by itself is then logged and shown as stopped,
    and the menu or Settings can start it again. Without either, a
    server that stops by itself ends the run with an error and the
    process exits 1, so systemd's `Restart=on-failure` or launchd's
    `KeepAlive` can start it again (see [Shutdown](#shutdown)).
15. **Windows tray mode.** `compact::Feed::new` takes a receiver of the
    sampler's readings and keeps it with the runtime's handle and a new
    reqwest client, for the compact window.
    [`Tray::start`](../src/tray.rs) spawns the OS thread
    `tray` and blocks until it reports ready. The thread turns on
    per-monitor DPI awareness and COM, creates the hidden
    `VigilCollectorTray` window titled `Vigil <url>` (a second copy reads
    the address from it), lets Explorer's `TaskbarCreated` message
    through to it even when Vigil runs as administrator, adds the
    notification-area icon, reports ready and runs the Win32 message
    loop. If the taskbar can't take the icon yet (Explorer still
    starting just after sign-in, or too busy), the tray logs
    `The taskbar couldn't take the tray icon yet, so trying again until it can`
    and tries again at each `TaskbarCreated` and every 5 s, logging
    `The tray icon is in the notification area now` when one of those
    tries gets it in. If the thread or its hidden window can't be
    made, `Tray::start` returns the error
    (`couldn't start the tray's thread: …`,
    `couldn't create the tray window: …` or
    `the tray thread stopped during startup`) and `main` exits 1 before
    the ready line of step 17, so the launcher reports it. Without the
    window nothing could show this copy, quit it or hear that Windows is
    signing out.
16. `main` drops its own `Panel` and command sender. The senders left
    belong to the tray (its menu and the Settings window) and the private
    listener's control API. With neither, the channel closes and `run`
    waits for a signal, or for the server to stop by itself.
17. [`supervisor.serve_on(listener)`](../src/supervisor.rs) spawns
    [`server::serve`](../src/server/mod.rs) on its own task, with a
    shutdown future over a `Notify` made for this run
    (`Running.shutdown`). It logs `Listening on http://<addr>` and calls
    `tray::notify_listening`, which in the tray copy prints
    `vigil-collector:listening` so the launcher can exit. As this comes
    after step 15, the launcher exits only once the tray's window is up
    and the server is listening. The icon may still be on its way if
    the taskbar couldn't take it yet.
18. On Windows with a tray, a task forwards each change of `Status.url`
    to the tray thread, which updates the tooltip, the menu and the
    hidden window's title.
19. [`supervisor.run(&mut requests, wait_for_signal())`](../src/supervisor.rs)
    is the run loop. It `select!`s over three things: the signal future,
    the next `Command`, and the running server's `JoinHandle`. Commands
    are handled one at a time on the main task, so Start, Stop, Restart
    and Apply never overlap. `wait_for_signal` is an `async fn`, and its
    handlers are registered only when `run` first polls it: a Ctrl-C or
    SIGTERM earlier in start-up gets the platform's default action,
    which ends the process at once.

## Each sampler tick

In outline (simplified from `Sampler::start` in
[sampler.rs](../src/sampler.rs)):

```
let mut clock = Clock::new(period);     // first tick one period from now;
let mut state = Some(state);            // the seed covered now
loop {
    select! { stop.notified() => break, ticked = clock.tick() => if !ticked { break } }
    let kept = state.take();
    (snapshot, s) = spawn_blocking(move || {
        let mut s = kept, or SamplerState::new()? after a failed tick;
        (s.refresh(), s)
    }).await
    state = Some(s)
    json.publish(&snapshot)
    readings.send_replace(Arc::new(snapshot))
}
```

Walked in detail:

1. [`tokio::select!`](../src/sampler.rs) races the sampler's own `stop`
   `Notify` against the `Clock`; on `stop` the loop ends.
   `Sampler::stop` fires it (`notify_waiters`, then it aborts the task)
   at shutdown. The loop also ends when the `Sampler` is dropped, as
   `Clock::tick` then returns false. The `Clock` wraps a
   `tokio::time::Interval` (rather than a fresh `sleep` per tick), which
   keeps the cadence steady: the refresh time doesn't add to the period.
   `MissedTickBehavior::Delay` means a stalled tick (a suspended
   machine, heavy load) resumes the cadence instead of firing a burst to
   catch up. The `Clock` also watches the period that
   `Sampler::set_interval` sends over a `watch` channel. A new period
   applies from the next tick, which comes one new period after the
   last tick, or at once if that time has already passed.
2. The boxed `SamplerState` is taken out of its `Option` and moved into
   [`spawn_blocking`](../src/sampler.rs), whose closure returns the new
   `Snapshot` together with the state; the loop puts the state back.
   Moving it in and back out through the join keeps a single owner
   without a lock. The `Box` makes that move a pointer copy — see
   [runtime-semantics.md](./runtime-semantics.md#why-state-is-boxed-and-shuttled).
   The state lives as long as the loop, through changes of tick rate:
   only a failed tick loses it.
3. [`refresh()`](../src/sampler.rs) does the tiered sysinfo work on the
   blocking pool (full per-metric breakdown in
   [the-sampler.md](./the-sampler.md)) and returns a `Snapshot`.
4. [`CachedJson::publish`](../src/sampler.rs) projects the snapshot into
   `HttpSystemView` / `WsSystemView` / `NetworkView` (views that borrow
   from it — see [snapshot.rs](../src/snapshot.rs)), serialises each,
   and stores it as `Bytes` in the matching `ArcSwap`. A serialisation
   error logs a warning and keeps the old buffer.
5. `readings.send_replace(Arc::new(snapshot))` puts the newest
   `Snapshot` in a `watch` channel. On Windows the compact window reads
   it from there, without JSON: while the window is open, a task turns
   each change into a `WM_READINGS` post to it. `send_replace` runs on
   every platform, whether or not anything reads it.

If a tick errors (the only path is a `spawn_blocking` join failure, that
is, a panic in `refresh`; release builds set `panic = "abort"`, so this
happens only in debug and test builds), the sampler logs
`sampler tick failed, rebuilding state: …` and leaves the state empty.
The next tick builds a new one with `SamplerState::new()` inside its own
`spawn_blocking` job, so what that takes (a full process scan, the
firmware read, new reader threads) stays off the runtime thread. If that build
fails, it logs `sampler state rebuild failed: …` and the tick after
tries again ([sampler.rs](../src/sampler.rs)). The previous snapshot
stays visible to readers until the next successful tick. This is
deliberate: the sampler must never go silent.

## A `GET /system` request

```
TCP accept -> axum router -> http::system handler -> response
```

1. axum picks the route from the [router](../src/server/mod.rs) and
   extracts `State<AppState>`. On the private listener the request
   passes `control::guard` (`Host` and token) first. `server::serve`
   builds a fresh `AppState` each time a listener starts: the shared
   `Arc<CachedJson>`, a new `WorkerRegistry`, the `max_ws` and
   `push_interval_ms` atomics, a new `reqwest::Client` for `/probes`,
   the `active_ws` counter and a new `closing` watch receiver. Only
   `sampler_json`, `push_interval_ms`, `max_ws` and `active_ws` come in
   through `Serve` and outlive the run; a Stop, Restart or move drops
   the rest. The state is cheap to clone per request: `Arc`s (the
   atomics included), a `reqwest::Client` (an `Arc` inside) and a
   `watch::Receiver`.
2. [`http::system`](../src/server/http.rs) calls
   `state.sampler_json.http_system.load()`, a lock-free read that
   returns a guard over the current `Arc<Bytes>`.
3. It clones the `Bytes` (a refcount bump, no copy of the JSON), and
   `raw_json` wraps it in a `Body`, sets `Content-Type:
   application/json`, and returns.

`/network` is identical against the `network` slot.

On the public listener a `CorsLayer` adds `Access-Control-Allow-Origin:
*` to every answer and answers any `OPTIONS` request itself, before
any handler runs, with an empty 200 that allows any method and header. The
`preflight` handlers on `/worker`, `/system`, `/network` and `/probes`
(204) are reached only on the private listener, which has no CORS layer,
and only after `control::guard`.

## A `GET /probes` request

Unlike `/system`, this handler does its work when asked: nothing is
cached.

1. [`probes::run`](../src/server/probes.rs) calls
   `config::peek_settings_off_thread()`, which reads the settings file
   with [`config::peek_settings`](../src/config.rs) on the blocking
   pool, so the runtime thread never waits on the disk. The file is read
   on every call, so an edit to the probe list or `probe_timeout`
   applies from the next call without a restart. The read never writes:
   a missing file means the default checks and is not created again. A
   file that can't be read or parsed means the defaults too, and
   `Failed to read <path>: …` or `Failed to parse <path>: …` (each
   ending `— falling back to defaults`) is logged at ERROR the first
   time, then again only once the problem changes or the file has read
   cleanly in between.
2. It uses `AppState::probes_client`, one `reqwest::Client` per run of
   the listener (its connection pool included), which follows up to 10
   redirects. The timeout, `probe_timeout` held to 0.1–120 s (NaN or
   infinity means the default 5 s, as a hand edit can put anything
   there), is set on each request.
3. Each probe runs [`probe_one`](../src/server/probes.rs), all at once
   through `futures_util::future::join_all`:
   - Try `HEAD url`.
   - If the status is `405`, try again with `GET`. Each request gets the
     full timeout.
   - Return `{ name, url, ok, status_code, latency_ms, error }`.
     `latency_ms` covers everything, redirects and a `GET` retry
     included.

The answer is `{ "probes": [...] }`. `ok` means the final status is in
`200..400`. Redirects are followed, so an HTTP-to-HTTPS redirect is
judged by the page it leads to; a 3xx is seen only when it can't be
followed, and too many redirects is an error (`ok: false`).

The compact window runs the same `probes::run`, on the collector's
runtime with a client of its own. `GET /control/settings` and the
native Settings window, as it opens, read the file the same
look-only way.

## A WebSocket session

```
client                               server
  |                                    |
  |-- POST /worker ------------------->|  http::create_worker
  |<- {id, url, message} --------------|  workers.issue() + 5 s expiry task
  |                                    |
  |-- GET /connect?id=... ------------>|  ws::connect
  |                                    |    no WebSocket handshake   -> 405/400/426
  |                                    |    empty id                 -> 400
  |                                    |    Slot::try_reserve fails  -> 503
  |                                    |    workers.claim(&id) false -> 403
  |<= 101 Switching Protocols =========|    ws.on_upgrade(run_session)
  |                                    |
  |<- text frame (ws_system json) -----|  push_loop, at once
  |<- text frame (ws_system json) -----|  push_loop, one interval later
  |                ...                 |
  |-- close -------------------------->|
  |                                    |    socket.recv() returns Close
  |<- close ---------------------------|    socket.close() completes handshake
  |                                    |    Slot dropped -> active_ws - 1
```

The web dashboard does this in live mode, after reading `/system`, and
does it all again by itself when the feed ends: the socket closes
(including the Close 1001 that a Stop, Restart or move sends) or fails
(a 503 or 403 here, the collector gone). Meanwhile it shows the latest
`/system` snapshot. The first retry waits 1 s, each failed one doubles
the wait up to 30 s, and the first frame that arrives brings it back to
1 s. Each try reads `/system`, asks for a new id and connects again. A
watchdog takes a quiet feed as lost too: no frame for three times the
longest of the last three gaps between frames, and never less than
10 s (also how long a new socket may take to send its first frame).
The page then closes the socket itself and tries again the same way.
It retries the address it was loaded from, so after a move to another
port it doesn't find the server until it is opened at the new address.
More in [the-dashboard.md](./the-dashboard.md).

### `POST /worker` ([http.rs](../src/server/http.rs))

[`WorkerRegistry::issue`](../src/server/worker.rs) takes 32 bytes from
the OS CSPRNG (`getrandom`), base64url-encodes them without padding (43
characters), inserts the id into a `Mutex<HashSet>`, and spawns a
5-second expiry task that removes it. The handler also reads the `Host`
header to build the `ws://<host>/connect?id=...` URL so the client
doesn't have to; without a `Host` header `url` is null. Each run of a
listener has its own registry, so an id works only on the listener and
run that issued it, and a Stop, Restart or move drops the ids not yet
claimed.

### `GET /connect` ([ws.rs](../src/server/ws.rs))

Before the handler runs, two things can turn the request away:

- On the private listener, `control::guard` runs first: `403` for a
  wrong `Host`, `401` without the token.
- axum's `WebSocketUpgrade` extractor rejects a request that isn't a
  WebSocket handshake: `405` for a method other than GET, `400` when
  `Connection: upgrade`, `Upgrade: websocket`, `Sec-WebSocket-Key` or
  `Sec-WebSocket-Version: 13` is missing, `426` when the connection
  can't be upgraded.

Then the handler's own checks, in order:

- Empty `id` query param → `400` "missing worker id".
- No free slot (`active_ws >= max_ws`) → `503` "Server is at full
  capacity. Please try again later." Checked before the claim, so a
  client turned away for capacity keeps its id and can retry within the
  5-second window.
- `workers.claim(&id)` returns false → `403` "Invalid worker id". That
  covers an id that is unknown, expired, already used, or issued by the
  other listener or an earlier run.

The cap, `AppState::max_ws`, is `max_ws_connections` on the public
listener and `WINDOW_MAX_WS` = 8 on the private one. It is read at each
connect, so Settings can change the public cap live; lowering it doesn't
close sessions already open.

The slot is reserved with an explicit compare-and-swap loop
(`compare_exchange_weak` in `Slot::try_reserve`), so concurrent connects
can't overshoot the cap, and it's released by `Slot`'s `Drop` whether
the session ends normally, errors, or the upgrade never completes.
`claim` removes the id under the registry's lock, so an id works once.
Otherwise the connection is upgraded and `on_upgrade` runs
`run_session` on a task of its own, holding the slot.

### Push loop ([ws.rs](../src/server/ws.rs))

With most comments trimmed:

```rust
async fn push_loop(socket: &mut WebSocket, state: &AppState) -> anyhow::Result<()> {
    let mut closing = state.closing.clone();
    loop {
        if *closing.borrow_and_update() {
            return going_away(socket).await;
        }
        let started = Instant::now();
        // Read each time round: the tick rate can change while connected.
        let interval = Duration::from_millis(state.push_interval_ms.load(Ordering::Acquire));
        let bytes = Bytes::clone(&state.sampler_json.ws_system.load());
        let text = Utf8Bytes::try_from(bytes)?;
        socket.send(Message::Text(text)).await?;

        let wait = interval.saturating_sub(started.elapsed());
        let mut sleep = std::pin::pin!(tokio::time::sleep(wait));
        loop {
            tokio::select! {
                biased;
                _ = sleep.as_mut() => break,
                _ = closing.changed() => return going_away(socket).await,
                msg = socket.recv() => match msg {
                    Some(Ok(Message::Close(_))) | None => return Ok(()),
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(e.into()),
                }
            }
        }
    }
}
```

The first frame goes out at once. `Utf8Bytes::try_from` checks the
cached JSON is valid UTF-8 without copying it. Three subtle bits:

- `biased;` — without it, `select!` picks a branch at random when more
  than one is ready. With it the branches are polled in order, so the
  sleep always wins when due and a chatty client can't starve the push
  cadence.
- `started.elapsed()` is subtracted from the interval before sleeping,
  so a slow `send` doesn't cause cumulative drift in cadence.
- `push_interval_ms` is read before every frame, so a new tick rate
  from Settings reaches open sessions at their next frame. Each session
  runs its own timer, so frames are not locked to sampler ticks.

When the loop ends, `run_session` calls `socket.close()`, which flushes
the Close reply queued when the client's Close arrived (or sends Vigil's
own), so the client sees a clean close rather than 1006.
`going_away` sends Close `1001` with the reason "server shutting down".
`run_session` holds the `Slot` until it returns, so the connection count
drops once the close handshake is done.

## A change made in Settings

There are two ways in and one path. The native Settings window (Windows)
calls [`Panel::change`](../src/server/control.rs) directly. The Settings
page of the web dashboard sends `PUT /control/settings` to a private
listener, whose handler calls the same `Panel::change`. So both check
and save alike. The full dashboard's window has no use for the page: its
gear opens the native Settings window. So the page is reached only in
development, on a private listener opened with `VIGIL_CONTROL_PORT` and
`VIGIL_CONTROL_TOKEN`: in a browser through
`/control/session?token=…&next=settings`, or through `npm run dev`,
whose dev server sends the token as a Bearer header.

1. **The request.**
   - In the native window, saving the Server, Connections or Checks
     section, or changing the log switch or level, builds a JSON object
     of only the keys that differ, such as `{"port_number": 4501}`, and
     queues a `Job` with `Work::Change`. The section is marked busy, and
     a press in a busy section is ignored until the first job comes
     back. The press arrives in the middle of a Slint event, so the
     window posts itself `WM_ASKED` and starts
     the job from its window procedure. `Open::start` hands
     `panel.change(&changes)` to the collector's runtime with
     `runtime.spawn`, so the tray thread doesn't wait on it.
   - In the web page, the control store's `save(changes)` sends
     `PUT /control/settings` with the changed keys. `control::guard`
     checks the `Host` header, the token (the `vigil_session` cookie or
     a Bearer header) and, for a write that comes with the cookie, the
     `Origin`. `change_settings` calls `panel.change(&changes)`.
2. **[`Panel::change`](../src/server/control.rs)**, on the collector's
   runtime thread:
   - `config::read_settings()` reads the file afresh, and
     `merged(changes)` lays the changed keys over it. An unknown key or
     a value of the wrong type is refused with 400.
   - `validate()` checks what Settings allows: a non-empty address, port
     1–65535, at most 10000 connections, an interval of 0.1–3600 s, a
     check timeout of 0.1–120 s, a known log level, and at most 50
     checks, each named and starting `http://` or `https://` in any
     letter case (`config::is_web_address`). A failure is a 400.
   - It sends `Command::Apply { settings, address_set, port_set, reply }`
     over the command channel and awaits the `oneshot` reply.
     `address_set` and `port_set` are true when the change names
     `address` or `port_number`. Once Vigil is shutting down the send or
     the reply fails, and the answer is the refusal
     `Vigil is shutting down.` (409 through the API; see
     [Shutdown](#shutdown)).
3. **[`Supervisor::apply`](../src/supervisor.rs)**, from `run`'s loop:
   - `address_set` and `port_set` end the matching `--address` or
     `--port` override.
   - It picks the port: the one asked for when `port_set` is true or
     the port setting changed, else, while serving, the port in use.
     Free-port search may have moved a copy on from the port configured
     (4501 for 4500), so a new address alone keeps 4501.
   - If the address differs from the one in effect, or that port from
     the one in use (the configured one while stopped), `move_to`
     resolves the address (a host name on the blocking pool,
     as at boot) and moves the server, unless the result is the socket
     address already in use (`localhost` for `127.0.0.1`, say): then the
     server keeps running and open dashboards stay connected. While
     serving, a new port is bound before the old listener is stopped,
     so a port that can't be used leaves the server as it was. A new
     address on the same port has to close the old socket first; if the
     new one can't be opened, it binds the old one again (if that fails
     too, the server stays stopped, with the reason in `Status.error`).
     While stopped, it only checks that the address resolves, and a
     port that is taken shows at the next Start. On failure the
     overrides are put back, the search is left as it was, and the
     error comes back as a sentence, which `Panel::change` answers with
     409 without saving anything.
   - With `port_set`, the free-port `search` ends, whether the server
     moved or not. Choosing the port already in use (4501 on such a
     copy) keeps the server running there and saves it.
   - `adopt` takes on what applies without touching the listener. It
     stores `max_ws`, calls `Sampler::set_interval`, stores
     `push_interval_ms`, and calls `log::apply` for the level and the
     log-file switch (the level is left alone when `RUST_LOG` is set;
     the switch still decides whether `app.log` is written).
   - `publish()` sends the new `Status` to the tray and Settings.
     `Status.port` is the configured port, from `--port` or the
     settings; `Status.listen` shows the address and port in use.

   `Sampler::set_interval` clamps the interval as at start and does
   nothing when the result is unchanged. Otherwise it sends the new
   period to the running loop's `Clock` (see
   [Each sampler tick](#each-sampler-tick)) and returns: it can't fail.
   The loop keeps its `SamplerState`, so rates carry on from the last
   reading, the process scan and disk re-scan keep their count of
   ticks, and on Windows the GPU and CPU-temperature threads keep
   running. Nothing is rebuilt, read or published on the spot.
4. **Save.** With the reply `Ok`, `config::save_settings` writes
   `settings.json.tmp` and renames it over `settings.json`, so a crash
   can't leave a half-written file. If that fails, the change is in use
   but won't last past the next start, and a 500 says so. Otherwise it
   logs `Settings saved` and returns the new settings and status (to the
   web page as `200 {settings, status}`).
5. **The answer.** In the native window, the spawned task sends the
   result over a std channel and posts `WM_FINISHED`. The window clears
   the section's busy flag and shows the saved values and a note beside
   the button; a success note goes after 4 s, an error stays. After a
   change to the service checks, the compact window checks the new list
   at once. The web page stores the settings and status it gets back.

A move stops the old listener with the same `stop()` that shutdown
uses, so open dashboards get Close 1001. The probe list and timeout need
nothing from the supervisor: `Apply` has nothing to do for them, and
`/probes` reads the file again on its next call.

Start, Stop and Restart, from the tray menu or Settings
(`Panel::server`), are `Command`s on the same channel. Restart is
`stop`, then `adopt(config::read_settings())`, then `start`, so it also
picks up a hand edit of settings.json.

## Shutdown

Shutdown starts when `Supervisor::run` returns. That happens on:

- **A signal.** On Unix: Ctrl-C or `SIGTERM`. On Windows: Ctrl-C,
  Ctrl-Break or closing the console window. `wait_for_signal` also
  listens for the logoff and shutdown events, but Windows sends those
  only to services, and never to a process that has loaded `user32.dll`,
  as Vigil has, so a foreground run is ended at sign-out or shutdown
  without a clean stop. Console events reach only a foreground run that
  has a console; the
  tray copy is started detached, with none.
- **`Command::Quit`**, from the tray menu's Quit, from `WM_ENDSESSION`
  to the tray's hidden window when Windows signs out or shuts down (see
  below), from Quit Vigil in the Settings window (`Panel::quit`), or
  from `POST /control/quit` on the private listener (which answers 202).
- **The public server ending by itself**, in a run that doesn't stay up
  (no tray and no private listener: Linux, macOS and Windows
  `--foreground`, unless `VIGIL_CONTROL_PORT` and `VIGIL_CONTROL_TOKEN`
  open one). `run` returns an error: `the server stopped by itself`, the
  server's own error, or `the server task failed: …`. The shutdown below
  still runs, and the process then exits 1, so systemd's
  `Restart=on-failure` or launchd's `KeepAlive` can start it again.
  With `stay_up` the run goes on: the error is logged and shown in
  Settings (`Status.error`), the tray shows the server as stopped, and
  it can be started again.

Then, in order ([main.rs](../src/main.rs)):

1. `main` drops the command receiver. A request still queued, or sent
   from now on (a save in the Settings window, `PUT /control/settings`,
   `POST /control/server/{start,stop,restart}`), is answered at once
   with `Vigil is shutting down.` (a 409 through the API) instead of
   waiting.
2. **Windows tray mode:** `Tray::close` posts `WM_CLOSE` to the hidden
   window and goes on without waiting. On the tray thread the window is
   destroyed, `WM_DESTROY` removes the icon (`NIM_DELETE`) and ends the
   message loop, and the thread closes the Settings, compact and
   full-dashboard windows, each saving where it was to window.json.
   This comes before the server stops, so quitting looks immediate while
   connections close behind it.
3. [`Supervisor::shutdown`](../src/supervisor.rs) logs
   `Shutting down gracefully...` and calls `stop()`, which does nothing
   if the server is already stopped. Otherwise:
   - `notify_one()` on the run's `Running.shutdown` `Notify` resolves
     the future passed to axum's `with_graceful_shutdown`, which then
     sends `true` on the `closing` watch channel. axum stops accepting
     and waits for requests in flight.
   - Each WebSocket push loop sees `closing` change and sends Close
     `1001 Going Away`; `run_session` completes the close handshake.
   - Upgraded connections aren't tracked by axum's graceful shutdown,
     so [`server::serve`](../src/server/mod.rs) then waits up to 2 s
     (`WS_DRAIN_TIMEOUT`) for `active_ws` to reach 0.
   - `stop` waits up to `STOP_TIMEOUT` = 5 s for the whole server task,
     which includes waiting on a `/probes` call that is still waiting on
     its timeout. After that it aborts the server task. That ends only
     the wait: axum serves each connection on a task of its own, so the
     request runs on and still answers, after a Stop or Restart too; at
     exit, the runtime's drop cancels it. The listening socket closed
     when axum stopped accepting, so the port is already free. `stop`
     logs `Stopped listening on http://<addr>` and publishes the stopped
     status.
4. Still in `shutdown`, [`Sampler::stop`](../src/sampler.rs) wakes the
   tick loop through its `stop` `Notify` (`notify_waiters`) and aborts
   its task.
5. If there is a private listener, `main` fires `window_stop` with
   `notify_one()`, waits up to 3 s for it to finish (the same graceful
   path and 2 s WebSocket drain), and aborts it after that.
6. **Windows tray mode:** `drop(tray)`. `Tray::drop` tells the tray
   thread that shutdown is done, which lets a sign-out it is holding
   open go on (see below), and joins the thread.
7. `main` returns `run`'s result and the runtime is dropped, which cancels
   any task still left and waits for the blocking pool's threads. `Ok`
   exits 0. An `Err` is printed to stderr as `Error: …` and exits 1. The
   `_instance` guard drops at the end of `main` and closes the mutex
   handle.

Stop, Restart and moves go through the same `stop()` (step 3), so
dashboards get Close 1001 then too.

Steps 3 to 5 are bounded by those timeouts: 2 s for the WebSocket
drain, 5 s for the public server's stop and 3 s for the private
listener, each aborted after that. Two waits have no limit: the tray
thread's join in step 6, and the runtime's drop in step 7, which waits
for any blocking-pool job still running (a tick's refresh, a settings
read, or a host-name lookup for the listen address or a service check),
since such a job can't be cancelled. The 2 s drain was chosen to stay
inside the roughly 5 s Windows gives a console process after its window
is closed; the public stop as a whole can take all 5 s when a request is
still in flight.

**Signing out or shutting down Windows** sends `WM_ENDSESSION` to the
tray's hidden window, and Windows may end the process as soon as it is
answered. So the tray thread logs
`Windows is signing out or shutting down`, closes the Settings, compact
and full-dashboard windows (saving their places), removes the icon and
sends `Command::Quit`. It then holds its answer until step 6 says
shutdown is done, for `END_SESSION_WAIT` = 4.5 s at most; if that runs
out it logs `Windows is going on before Vigil has finished stopping` and
answers anyway. From then on the tray window ignores clicks and menu
choices on the icon, a second copy asking for the window, the icon's
retry timer and `TaskbarCreated`, so nothing reopens while Vigil stops.
Closing a window that is already closed does nothing, so the closes in
step 2 do no harm.

Quitting while the full dashboard's window is still making its WebView2
control works too. wry waits for WebView2 in a message loop of its own,
which takes the tray loop's quit message for itself and gives up with
`TaskCanceled`. [window.rs](../src/window.rs) destroys the half-made
window, as for any failure, then recognises that error: it posts the
quit again, or the tray's loop would wait for it forever, and doesn't
fall back to opening the dashboard in the browser, as it does when the
window can't be made for any other reason.

Vigil doesn't handle a second signal. On Unix, tokio keeps its handler
installed, so a second Ctrl-C or `SIGTERM` is swallowed and shutdown
carries on. In a Windows foreground run the listeners are gone once
`run` returns, so a second Ctrl-C or Ctrl-Break reaches the default
handler, which ends the process.

Exit codes:

- 2 for a command line clap can't parse: `Cli::parse`, the first thing
  `main` does (before the Windows launcher), prints the error and usage
  and exits. `--help` and `--version` print and exit 0.
- 1 for a first bind or sampler start that fails, a tray that can't
  start, a copy refused by the mutex, a run without `stay_up` whose
  server stopped by itself, or a launcher that couldn't start its copy,
  whose copy stopped during start-up, or which found a copy already
  running and didn't hand over to it.
- 0 for a Quit or a signal, a launcher whose copy printed the ready
  line, or a double-clicked launcher that handed over to a running tray
  copy.
