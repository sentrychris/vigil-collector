# Runtime semantics

How concurrency, ownership, and lifecycle work in Vigil: which threads
exist, what runs on each, how they share data, and how everything stops.
If you come to Rust from Python, TypeScript, or C#, this is where the model
differs most.

For the structural map, see [ARCHITECTURE.md](./ARCHITECTURE.md). For the
trace-style lifecycle, see [how-it-flows.md](./how-it-flows.md). For sampler
internals, see [the-sampler.md](./the-sampler.md).

## Tokio runtime: `current_thread` flavor

```rust
#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> { ... }
```

[main.rs](../src/main.rs).

The runtime has **one** OS thread: the process's main thread, which
`#[tokio::main]` hands to the runtime. Code comments call it "the
collector's thread". Every task on it shares that thread cooperatively: a
task runs until it reaches an `.await` that isn't ready, and only then can
another task run.

The tasks on it:

- **The main task** — the body of `main`. After startup it runs
  `Supervisor::run` ([supervisor.rs](../src/supervisor.rs)), which waits
  for a signal, a `Command`, or the public server task ending. Once `run`
  returns, it runs the shutdown sequence. There is no separate signal
  task: the signal is one of the futures `run` waits on.
- **The sampler's tick task** — spawned once, by `Sampler::start`
  ([sampler.rs](../src/sampler.rs)). A new tick interval retimes it
  rather than starting another (see the `period` watch below). It ends on
  `Sampler::stop`, or when the `Sampler` is dropped.
- **The public server task** — one `server::serve` per start, spawned by
  `Supervisor::serve_on`. There is none while the server is stopped.
- **The private listener's server task** — spawned in `main` when there is
  a private listener (see
  [ARCHITECTURE.md](./ARCHITECTURE.md#the-window-and-the-control-api)). It
  lives for the whole run.
- **axum's tasks inside each server** — one that waits for the shutdown
  signal, one per connection, and one per WebSocket session
  (`ws::run_session`), which axum spawns when `ws::connect` accepts the
  upgrade.
- **Worker expiry tasks** — one per `POST /worker`; each sleeps 5 s and
  removes its id ([worker.rs](../src/server/worker.rs)).
- **The status forwarder** (Windows tray) — spawned in `main`. It waits on
  the supervisor's `Status` and passes each new address to the tray.
- **Work the tray thread hands over** (Windows tray) — spawned through the
  runtime `Handle` that `compact::Feed` carries: the compact window's
  readings forwarder and its service checks
  ([compact/host.rs](../src/compact/host.rs)), and the Settings window's
  jobs that wait on the supervisor
  ([settings/host.rs](../src/settings/host.rs)).

Why not the default multi-threaded runtime? The workload is one sampler
tick per `ws_push_interval` (a second by default) plus a low double-digit
number of WebSocket connections. A multi-thread scheduler would start one
worker thread per CPU core (each with a 2 MB virtual stack) and buy
nothing, because there is almost nothing to run in parallel. Cargo.toml
asks tokio for `rt` only, not `rt-multi-thread`. The README quantifies the
saving — see [Runtime layout](../README.md#runtime-layout).

**The blocking pool is separate.** `tokio::task::spawn_blocking` runs a
closure on a pool of OS threads kept for blocking work and returns a
`JoinHandle<T>` that the async side awaits. Vigil uses it for:

- every tick's `refresh`, so sysinfo's `/proc` reads, `statvfs` calls and
  their Win32 equivalents don't stall the runtime thread, and, after a
  failed tick, the `SamplerState::new` that replaces the lost state (see
  [Why state is boxed and shuttled](#why-state-is-boxed-and-shuttled));
- the settings.json reads that only look: `config::peek_settings_off_thread`
  runs `peek_settings` there for `/probes` on both listeners, the compact
  window's service checks (which call `probes::run`) and
  `GET /control/settings`;
- host name lookups: `server::resolve_addr` calls `tokio::net::lookup_host`
  for a listen address that isn't `localhost` (in any letter case) or an
  IP address, at startup, Start, Restart and a change of address or port
  from Settings. reqwest does the same for the service checks.

Pool threads start on demand and leave after 10 s idle (tokio's default),
so at the default 1 s tick one thread serves every tick.

Some slower work still runs on the runtime thread:

- `Sampler::start` builds `SamplerState` and runs one `refresh`
  synchronously, so the first client gets full payloads rather than the
  placeholders (`{}` for `/system`). Its rates (`network`, `disk_io`,
  `disks[].io`) read zero: a rate needs an earlier reading, which the
  first tick has. This happens once, at startup. A change of tick
  interval only retimes the running loop, which keeps its state.
- `CachedJson::publish` serialises the three JSON views on the runtime
  thread after each tick.
- `config::read_settings`, the settings read that may write (it can move
  a `~/.psmonitor` folder into place and create the file), is plain
  blocking file I/O, used by `Supervisor::restart` and by `Panel::change`
  before a save. `Panel::change` then writes the file with
  `save_settings`, on the runtime thread too.

### Implications for new code

- Anything CPU-bound or syscall-heavy, or that waits on the disk or the
  network, goes through `spawn_blocking` (as in `peek_settings_off_thread`,
  and inside `tokio::net::lookup_host`). A multi-millisecond stall on the
  runtime thread is a multi-millisecond stall for **every** WebSocket
  push, HTTP response and supervisor command in flight.
- The supervisor handles commands one at a time. `Supervisor::run` awaits
  each `Start`, `Stop`, `Restart` or `Apply` to the end before it looks at
  the next command or at the signal. A stop waits up to `STOP_TIMEOUT`
  (5 s) for requests in flight, so a slow stop delays the next command and
  a Ctrl-C. The signal is delayed, not lost.
- A panic in a spawned task comes back as a `JoinError` on `await`, not a
  process crash — in debug and test builds. The sampler handles this by
  rebuilding its state. Release builds set `panic = "abort"`, so there a
  panic ends the process.
- `Send` matters even with one runtime thread: `tokio::spawn`,
  `Handle::spawn` and `spawn_blocking` all require the future or closure
  to be `Send + 'static`. The tray thread's window state is built from
  `Rc` and `RefCell` and can't go into a task, so the window code hands a
  task only `Send` values: a window handle cast to `usize` (raw pointers
  aren't `Send`), a `std::sync::mpsc::Sender`, a clone of the `readings`
  receiver, a `Panel` or a `reqwest::Client`. See also
  [why state is boxed and shuttled](#why-state-is-boxed-and-shuttled).

## OS threads

| Thread | Platforms | Started by | Does | Ends |
|---|---|---|---|---|
| main | all | the OS | the tokio runtime and every task above | when `main` returns |
| tokio blocking pool | all | `spawn_blocking`, on demand | each tick's `SamplerState::refresh`, and the rebuild after a failed tick; the settings reads of `peek_settings_off_thread`; host name lookups (`lookup_host`, and reqwest's for the service checks) | after 10 s idle; the rest are joined when the runtime drops |
| `tray` | Windows, tray mode | `Tray::start` ([tray.rs](../src/tray.rs)) | the Win32 message loop, the hidden window, the notification-area icon and every window Vigil shows | after the `WM_CLOSE` that `Tray::close` posts; `Tray`'s `Drop` joins it |
| `cpu-temp` | Windows | `CpuTemp::start` ([temp_windows.rs](../src/metrics/temp_windows.rs)) | polls the CPU temperature sources once a second | at its next poll after its owner is dropped |
| `gpu` | Windows | `gpu::Reader::start` ([gpu_windows.rs](../src/metrics/gpu_windows.rs)) | reads the GPU counters once a second | the same |

`cpu-temp` and `gpu` belong to `SamplerState`: each `SamplerState::new`
starts a new pair. The state is built when the sampler starts and again
only after a failed tick, so only that rebuild replaces them; a change of
tick interval keeps them. Nothing joins them (see
[Threads that stop when their owner goes](#threads-that-stop-when-their-owner-goes)).

On Windows the process a user starts is often only the launcher, which
hands over to a background copy and exits (see
[ARCHITECTURE.md](./ARCHITECTURE.md)). While it waits for that copy to
start, the launcher reads the copy's stderr on a thread of its own.

### Every window lives on the tray thread

The compact window, the Settings window and the full dashboard's WebView2
window are all created on, and only touched from, the `tray` thread. Three
things tie them there:

- A Win32 window's messages go to the thread that created it, and the tray
  thread runs the process's only message loop.
- Slint keeps its platform and context per thread. `surface::open`
  ([native/surface.rs](../src/native/surface.rs)) installs Vigil's own
  platform (`Headless`) once per thread, and Slint components are built on
  `Rc` and are not `Send`.
- WebView2 needs COM set up single-threaded (STA) on its thread, and
  `tray::run` does that before it creates any window.

Each window keeps its state in a thread-local on that thread (see
[Thread-locals on the tray thread](#thread-locals-on-the-tray-thread)).

The tray thread must not block on the runtime. `Tray::start` blocks the
runtime thread until the tray thread reports that its window is up, and
at exit `main` drops the `Tray`, which joins the thread from the runtime
thread. A tray thread waiting on the runtime at either moment would
deadlock. So the tray thread reaches the runtime only in ways that return
at once:

- It sends `Command`s on the unbounded command channel (see the `mpsc`
  section below). The tray menu sends them without a reply.
- It spawns futures onto the runtime through the `Handle` in `Feed`. Each
  answers by posting the window a message: `WM_READINGS` for new readings
  (the window then reads the `readings` watch itself), `WM_SERVICES` for
  service check results and `WM_FINISHED` for a finished Settings job.
  The last two put their result on a `std::sync::mpsc` channel first,
  which the window drains with `try_recv`.
- It reads shared state directly: `Panel::status()` (a `watch` borrow and
  two atomic loads), `log::lines_after`, and `active_ws` when the tray menu
  opens.

The one wait is at sign-out. Windows may end the process as soon as
`WM_ENDSESSION` is answered, so the tray thread holds its answer until
`main` has shut down, waiting on `ShutDown` (a `Mutex<bool>` and a
`Condvar`) for `END_SESSION_WAIT` (4.5 s) at most. It can't deadlock:
`Tray`'s `Drop` calls `ShutDown::finish` before it joins the thread, and
nothing `main` does before that waits on the tray thread; it only posts
to it. See [Shutdown propagation](#shutdown-propagation).

The other way round, the runtime reaches the tray with
`TrayHandle::set_url`, which posts `WM_SERVER_CHANGED` (see
[Values handed across in a window message](#values-handed-across-in-a-window-message)).

## Concurrency primitives in use

| Primitive | Where |
|---|---|
| `Arc<T>` | wherever state is shared |
| `ArcSwap<Bytes>` | the three buffers in `CachedJson` |
| `tokio::sync::watch` | `closing` (per server run), the supervisor's `Status`, the sampler's `readings` and `period` |
| `tokio::sync::Notify` | `Running.shutdown` (per public-server run), `window_stop`, the sampler's `stop` |
| `tokio::sync::mpsc` (unbounded) and `oneshot` | `Command`s to the supervisor and their `Reply` |
| `std::sync::mpsc` | answers from runtime tasks to the windows; the tray thread's ready signal |
| `std::sync::Mutex` | `WorkerRegistry`, the log buffer and log file, the GPU reader's latest value, `PEEK_PROBLEM`, the tray's `ShutDown` |
| `std::sync::Condvar` | the tray's `ShutDown`, which holds a sign-out until `main` has shut down |
| atomics | `active_ws`, `max_ws`, `push_interval_ms`, the CPU temperature as `f64` bits |
| `thread_local!` | tray and window state on the tray thread, Slint's platform |
| `OnceLock` | the tracing reload handle, caches for the life of the process |

### `Arc<T>` and `ArcSwap<T>`

`Arc<T>` is reference-counted shared ownership — analogous to an object
reference in Python, TypeScript or C#. Cloning an `Arc` bumps a counter;
the inner value drops when the last `Arc` does.

`arc_swap::ArcSwap<T>` holds an `Arc<T>` behind an atomic pointer. Readers
call `.load()` (a cheap guard) to get the current value; a writer calls
`.store(Arc::new(new_value))` to replace it. No locks, and no change
notification: a reader sees the newest value whenever it next loads.

[`CachedJson`](../src/sampler.rs) is the one use: three `ArcSwap<Bytes>`
fields (`http_system`, `ws_system`, `network`) behind one
`Arc<CachedJson>` that both listeners share. The sampler is the only
writer (`Sampler::start` for the first reading, then the tick task);
`/system`, `/network` and every WebSocket push loop read. The
buffers are `bytes::Bytes`, itself a refcounted buffer, so a reader clones
the `Bytes` out of the guard and hands it to the HTTP body or WebSocket
frame without copying the JSON. After `store`, readers in flight keep their
old `Bytes` until they drop it; the buffer is freed when the last
reference goes.

In C# terms: an immutable object behind a reference that the writer swaps
with `Interlocked.Exchange`. Readers that took the old one keep using it.

### `tokio::sync::watch`

A `watch` channel holds one value. The sender replaces it; each receiver
can read the newest value (`borrow()`) or wait until it changes
(`changed().await`). Values in between are not queued, so a slow receiver
skips straight to the newest. In TS terms, a `BehaviorSubject`. Four are
in use:

- **`closing`** ([server/mod.rs](../src/server/mod.rs)) — a
  `watch::channel(false)` made fresh in each `server::serve` call and
  reachable only through that run's `AppState`. It flips to `true` when
  that run's shutdown future resolves: for the public server on Stop
  serving, Restart, a move to another port or address, and at exit; for
  the private listener at exit only. Each WebSocket push loop checks it
  before every frame and selects on `changed()` while it waits, then sends
  Close `1001` "server shutting down". Unlike `Notify`, the value is
  sticky: a session that wasn't waiting at the moment it flipped still sees
  it.
- **`Status`** ([supervisor.rs](../src/supervisor.rs)) — the supervisor's
  `watch::Sender<Status>`, replaced with `send_replace` by
  `Supervisor::publish` after every change. `Panel` holds a receiver and
  reads it with `borrow()`, for the control API and for the Settings
  window's 1 s timer. The status forwarder in `main` awaits `changed()`
  and passes the URL to the tray.
- **`readings`** ([sampler.rs](../src/sampler.rs)) — the sampler's
  `watch::Sender<Arc<Snapshot>>`, replaced every tick on every platform.
  It shares the newest `Snapshot` without copying it or turning it into
  JSON. Its only receiver is the compact window's `Feed` on Windows: a
  runtime task awaits `changed()` and posts `WM_READINGS`, and the window
  then clones the `Arc` out with `borrow()`.
- **`period`** ([sampler.rs](../src/sampler.rs)) — the sampler's
  `watch::Sender<Duration>`, the tick period. `Sampler::set_interval`
  changes it with `send_if_modified`, so only a real change wakes the
  loop, and it can't fail. The tick loop's `Clock` holds the receiver and
  waits in a `biased` `select!` on `period.changed()` and its
  `tokio::time::Interval`. On a change it makes a new `Interval` whose
  first tick is one new period after the last tick, or at once if that
  time has passed (`next_tick`): no burst of missed ticks, and no wait for
  the old period to run out. The loop and its `SamplerState`, tick count
  included, carry on as they are. A period set while the loop isn't
  running is the one `start` uses. When the `Sampler` is dropped the
  sender goes with it, `changed()` returns an error, and the loop ends.

### `tokio::sync::Notify`

[`Notify`](https://docs.rs/tokio/latest/tokio/sync/struct.Notify.html)
wakes tasks without carrying a value. `notify_one()` wakes one waiter or,
if none is waiting, stores a permit so the *next* `notified()` returns at
once. `notify_waiters()` wakes every task waiting right now and stores
nothing. Three are in use:

- **`Running.shutdown`** ([supervisor.rs](../src/supervisor.rs)) — one per
  public-server run, made in `Supervisor::serve_on`; the server's shutdown
  future is its single waiter. `Supervisor::stop` calls `notify_one()`.
  The stored permit means a stop that lands before the spawned server task
  first runs is not lost.
- **`window_stop`** ([main.rs](../src/main.rs)) — the private listener's,
  fired once with `notify_one()` at exit.
- **The sampler's `stop`** ([sampler.rs](../src/sampler.rs)) —
  `Sampler::stop` calls `notify_waiters()` and then aborts the tick task,
  so a missed wake-up doesn't matter. It must not store a permit: the
  `Notify` belongs to the `Sampler`, so a `start` after a `stop` would
  reuse it, and a leftover permit would end the new loop at once.

In Python: closer to `asyncio.Event`, except `Notify` re-arms
automatically.

### `tokio::sync::mpsc` and `oneshot` (commands)

The tray menu, the Settings window and the control API change the server
by sending a `supervisor::Command` ([supervisor.rs](../src/supervisor.rs))
— `Start`, `Stop`, `Restart`, `Apply` or `Quit` — over one
`tokio::sync::mpsc::unbounded_channel` made in `main`. Its only receiver is
`Supervisor::run`. The senders are `Panel` (cloned into the tray, the
Settings window and the private listener's `Control`) and the tray's own
state. Unbounded means `send` never waits, so the tray thread, which is not
async, can send without blocking.

A command that needs an answer carries a `Reply`, a
`oneshot::Sender<Result<(), String>>`: optional on `Start`, `Stop` and
`Restart`, required on `Apply`. `Panel::ask`
([control.rs](../src/server/control.rs)) makes the pair, sends, and awaits
the answer. It turns a closed channel or a dropped reply into "Vigil is
shutting down.", which the control API returns as 409. Once
`Supervisor::run` has returned, `main` drops the receiver at once, so a
command still queued (its `Reply` dropped with it) or sent during
shutdown gets that answer straight away.

`main` drops its own sender once it has handed out clones. When every
sender is gone — no tray and no private listener, the usual case on Linux
and macOS — `recv()` returns `None`. A closed channel's `recv()` returns
`None` again at once every time it is polled, so `Supervisor::run` turns
that `select!` branch off with a guard (`if commands_open`) and goes on
waiting for a signal or for the public server task to end. Such a run has
`stays_up` off, so a server that ends by itself makes `run` return an
error, and `main` exits with it (see
[Shutdown propagation](#shutdown-propagation)). With a tray or a private
listener, `main` calls `stay_up()` and such an end is only logged and
shown in `Status.error`, as Start can still be used.

### `std::sync::mpsc` (back to the tray thread)

The tray thread isn't async, so the channels it reads from are std ones:

- `Tray::start` waits on one for the tray thread to report that its hidden
  window is up. If the thread or the window can't be made, `Tray::start`
  returns the error and `main` exits with it, before the copy tells the
  launcher it is listening, so the launcher reports it. An icon the
  taskbar can't take yet is no error: the tray thread tries again on a
  5 s `WM_TIMER` and on `TaskbarCreated`.
- The compact window and the Settings window each keep one, for service
  check results and for finished jobs. A runtime task sends on it and then
  posts the window a message; the window drains it with `try_recv`. If the
  window has closed, the receiver is gone, `send` fails, and nothing is
  posted.

### `std::sync::Mutex`

In five places, none of them held across an `.await`:

- [`WorkerRegistry`](../src/server/worker.rs) wraps the `HashSet<String>`
  of unclaimed worker ids. The critical sections (insert, remove) are O(1)
  hash operations. A poisoned lock is recovered (`into_inner`) because an
  insert or remove can't leave the set half-updated.
- [log.rs](../src/log.rs) keeps the in-memory log (`BUFFER`) and the log
  file (`FILE`) in static mutexes, locked briefly per line by whichever
  thread logs. `FILE` also holds the `logging_enabled` switch
  (`LogFile.on`): while it is off nothing is written to app.log, even when
  `RUST_LOG` lets lines through to the console and the buffer. They also
  recover from poison (`log::lock`).
- The Windows GPU reader ([gpu_windows.rs](../src/metrics/gpu_windows.rs))
  shares an `Arc<Mutex<Latest>>` with the `gpu` thread. The thread replaces
  the value whenever it has a new reading; the sampler clones out the
  card's reading every tick and the per-process figures on every process
  scan. A poisoned lock makes reads return `None` and writes skip.
- `PEEK_PROBLEM` in [config.rs](../src/config.rs) is the last problem
  `peek_settings` logged, so a settings file that can't be read or parsed
  is logged once rather than on every `/probes` call or service check. It
  is logged again when the problem changes, or when it comes back after a
  clean read. It is locked on whichever thread runs `peek_settings`: a
  blocking-pool thread, or the tray thread as the Settings window opens.
- `ShutDown` in [tray.rs](../src/tray.rs) is a `Mutex<bool>` with a
  `Condvar`. At sign-out the tray thread waits on it with
  `wait_timeout_while`, for `END_SESSION_WAIT` at most; `Tray`'s `Drop`
  sets it and wakes the thread (`ShutDown::finish`). Both recover from
  poison.

Holding a std mutex across an `.await` would be a bug on the
`current_thread` runtime: every other task is on this thread too, so a
task blocked on the lock blocks the thread, and the task holding it can
never run to release it. Clippy's `await_holding_lock` flags it, and CI
runs clippy with `-D warnings`.

### Atomics

| Atomic | Type | Made in | Written by | Read by |
|---|---|---|---|---|
| `active_ws`, public server | `Arc<AtomicUsize>` | `main` | the WebSocket `Slot` | the tray menu, `Panel::status`, `serve`'s drain wait |
| `active_ws`, private listener | `Arc<AtomicUsize>` | `main` | the WebSocket `Slot` | `serve`'s drain wait |
| `max_ws`, public server | `Arc<AtomicUsize>` | `Supervisor::new` | `Supervisor::adopt` | `ws::connect`, `Panel::status` |
| `max_ws`, private listener | `Arc<AtomicUsize>` | `main`, fixed at `WINDOW_MAX_WS` (8) | nothing | `ws::connect` |
| `push_interval_ms` | `Arc<AtomicU64>` | `Supervisor::new` | `Supervisor::adopt` | every push loop on both listeners, before each frame |
| CPU temperature | `Arc<AtomicU64>` in `CpuTemp` | `CpuTemp::start` | the `cpu-temp` thread | `SamplerState::refresh` |

A WebSocket slot is reserved in `ws::connect` by `Slot::try_reserve`
([ws.rs](../src/server/ws.rs)), an explicit `compare_exchange_weak` loop,
so concurrent connects can't overshoot the cap. (It is a loop rather than
`fetch_update`, which newer Rust deprecates in favour of `try_update`, not
available at the crate's 1.95 MSRV.) The slot is reserved before the
worker id is claimed, so a client turned away for capacity keeps its id
and can retry. `Slot`'s `Drop` gives the slot back, so every exit path — a
normal close, an error, an upgrade that never completes — releases it.
`max_ws` is read once per connect, so lowering it doesn't close sessions
already open.

The server's atomics use `Acquire` and `Release`. The CPU temperature is an
`f64` stored as its bits (`f64::to_bits`), with `NaN` meaning no reading;
it is one value with nothing to keep in step with, so it uses `Relaxed`.

### Thread-locals on the tray thread

Window state on the tray thread lives in `thread_local!`s, each a
`RefCell` or `Cell`:

- `STATE` in [tray.rs](../src/tray.rs) — the icon, the command sender, the
  address, the `Feed`, the `Panel`, the full dashboard's endpoint, the
  `ShutDown` to wait on at sign-out, and `ending`, set once the session is
  ending so the window procedure drops clicks, menu choices, a second
  copy's request to open the window and icon re-adds from then on.
- `OPEN` in [compact/host.rs](../src/compact/host.rs) and in
  [settings/host.rs](../src/settings/host.rs) — the open window, as an
  `Rc<Open>`.
- `WINDOW` and `CREATING` in [window.rs](../src/window.rs) — the full
  dashboard's window, and a flag that stops a second one being made while
  WebView2 creation runs the message loop.
- `INSTALLED` and `NEWEST` in [native/surface.rs](../src/native/surface.rs)
  — whether this thread has installed Vigil's Slint platform, and the
  surface Slint asked for last. Slint's own context is thread-local too.

Thread-locals need no locks, because only one thread ever touches them,
and they let the Win32 window procedures (plain `extern "system"`
functions with no `self`) find their state. The one rule: don't keep a
`RefCell` borrowed while calling into Win32 or Slint. Making, showing or
closing a window calls straight back into this thread's window procedures,
which borrow the same state, and a `RefCell` still borrowed then can
panic. So the code clones the `Rc` (or the fields it needs) out first —
see `open()` in compact/host.rs and `tray::open_vigil`. Where a call can
arrive while the state is borrowed, it uses `try_borrow_mut` and leaves
the work to a later call: `window::close`, run by the tray's
`WM_ENDSESSION` while the window's own code holds `WINDOW`, leaves the
window open, and the close on the way out shuts it.

### `OnceLock` and the tracing reload handle

[log.rs](../src/log.rs) sets `CONTROL: OnceLock<Control>` once, in
`log::init`. It holds `env_override` (whether `RUST_LOG` is set) and the
`reload::Handle` for the `EnvFilter`, which sits inside a
`tracing_subscriber::reload::Layer`. `log::apply`, called by
`Supervisor::adopt` on Apply and Restart, builds a new filter and
swaps it in with `handle.modify`. The layer keeps the filter behind its own
`RwLock`, so every thread that logs gets the new level from its next event.
With `RUST_LOG` set the level is left alone. Either way `apply` sets the
log file's switch (see `FILE` above). When logging is on and the file
isn't open yet, the switch opens it, and so empties it; `log::init` does
the same at startup, so a run that starts with logging off leaves the
last run's app.log as it was.

The other `OnceLock`s are caches for the life of the process, which survive
sampler state rebuilds: `PSS_SUPPORTED` in
[process.rs](../src/metrics/process.rs), and `USER`, `DISTRO` and `KERNEL`
in [platform.rs](../src/metrics/platform.rs).

## Why state is boxed and shuttled

Inside the sampler tick loop ([sampler.rs](../src/sampler.rs)):

```rust
let kept = state.take();
let join = tokio::task::spawn_blocking(
    move || -> anyhow::Result<(Snapshot, Box<SamplerState>)> {
        let mut s = match kept {
            Some(s) => s,
            // None after a failed tick: build fresh state, here on the pool.
            None => Box::new(SamplerState::new()?),
        };
        let snap = s.refresh();
        Ok((snap, s))
    },
)
.await;
match join {
    Ok(Ok((snapshot, returned))) => {
        state = Some(returned);
        json.publish(&snapshot);
        readings.send_replace(Arc::new(snapshot));
    }
    // The rebuild failed: still no state; the next tick tries again.
    Ok(Err(e)) => tracing::warn!("sampler state rebuild failed: {e}"),
    Err(e) => {
        // The tick panicked: state stays None and is rebuilt next tick.
        tracing::warn!("sampler tick failed, rebuilding state: {e}");
    }
}
```

What's going on:

- `refresh` needs `&mut SamplerState`: sysinfo's handles and Vigil's own
  `*_prev` fields keep the previous counters to work out rates. We want
  exactly one owner that mutates it — no clones, no locks.
- `spawn_blocking` requires its closure to be `'static + Send`, so the
  state has to be **moved** into it. After the closure runs, the state has
  to come back to the loop for the next tick.
- The pattern: `Option<Box<SamplerState>>` lives in the loop. Each tick
  takes the value out (`Option::take`), moves it into the closure, and the
  closure returns it as part of the result tuple. The loop puts it back.
- `Box` keeps the move cheap (a pointer move, whatever the struct's size).
- When there is no state to move in, the closure builds one first, so the
  rebuild (a full process scan, the SMBIOS table and, on Windows, new
  reader threads) runs on the blocking pool too. The two layers of
  `Result` tell the cases apart: the outer one is the task (a panic), the
  inner one the rebuild.
- Publishing happens back on the runtime thread: `CachedJson::publish`
  serialises the views, and `send_replace` hands the `Snapshot` to the
  compact window.

If a tick panics (debug and test builds only), `await` returns
`Err(JoinError)`, the `Box` went down with the failed task, and the next
tick builds fresh state, logging "sampler state rebuild failed" and trying
again each tick if sysinfo itself can't initialise. Fresh state starts new
`cpu-temp` and `gpu` threads (on Windows) and has no previous counters, so
its first network and disk rates read zero. Readers keep seeing the last
good snapshot until a tick succeeds.

This pattern is idiomatic in Tokio for "single-threaded mutable state that
occasionally needs the blocking pool". A C# analogy: an `async` method that
hands a mutable struct to `Task.Run`, then awaits and reassigns it on
return.

## Lifetime patterns

### Cheaply-cloneable handle types

Several types are made to be cloned per request, per task or per window:

- [`AppState`](../src/server/mod.rs) — `Arc`s (the JSON cache, the worker
  registry, the WebSocket count and cap, the push interval), a
  `reqwest::Client` and the `closing` receiver. axum clones it for every
  handler that takes `State`.
- [`Panel`](../src/server/control.rs) — the command sender, a `Status`
  receiver, the public server's `active_ws` and `max_ws`, and the start
  time. Cloned into the tray, the Settings window and the private
  listener's `Control`.
- [`compact::Feed`](../src/compact/host.rs) — the `readings` receiver, the
  runtime `Handle` and a `reqwest::Client`.
- `reqwest::Client` — internally `Arc`'d, so cloning shares the connection
  pool.
- `TrayHandle` ([tray.rs](../src/tray.rs)) — `Copy`; only the hidden
  window's handle, as a `usize`.

If you add a shared resource, follow the same pattern: hold an `Arc`, or a
type that is already a cheap handle (a channel end, a `reqwest::Client`),
never a plain owned value that every clone would copy.

### Per-run server state

`server::serve` builds a new `AppState` every time a listener starts: a new
`WorkerRegistry`, a new `reqwest::Client` for the service checks and a new
`closing` channel. Only what comes in through `Serve` — `sampler_json`,
`push_interval_ms`, `max_ws`, `active_ws`, and `control` for the private
listener — outlives a run. So Stop serving, Restart or a move drops
unclaimed worker ids and the probe connection pool, and a worker id from
one listener isn't valid on the other. Both listeners share the same
`Arc<CachedJson>` and `push_interval_ms`.

### Borrowed views over `Snapshot`

`Snapshot` ([snapshot.rs](../src/snapshot.rs)) doesn't derive `Serialize`;
three borrowed views do: `HttpSystemView<'a>`, `WsSystemView<'a>` and
`NetworkView<'a>`. They're built by `Snapshot::http_view`, `ws_view` and
`network_view` and serialised at once. The `'a` lifetime means they cannot
outlive the snapshot they borrow from — which is fine because they are
only built inside `CachedJson::publish`, each for one call to
`serde_json::to_vec`.

This avoids cloning the snapshot's vectors and strings (`disks`, the three
process lists, `interfaces`, `network_stats` and the rest) only to feed
them to serde.

### Threads that stop when their owner goes

`CpuTemp` and the Windows `gpu::Reader` own an `Arc` to their latest value
(`Arc<AtomicU64>`, `Arc<Mutex<Latest>>`) and give their thread only a
`Weak`. On each poll the thread upgrades the `Weak`. Once the
`SamplerState` that owns the reader is dropped, the upgrade fails and the
thread returns. There is no stop flag and no join: dropping the owner is
the stop signal, and the thread notices at its next poll, within about a
second.

### Values handed across in a window message

`TrayHandle::set_url` sends a `Box<Option<String>>` to the tray thread by
turning it into a raw pointer (`Box::into_raw`) and posting it as
`WM_SERVER_CHANGED`'s `lparam`. The tray thread's window procedure takes
ownership back with `Box::from_raw` and frees it. If the post fails
because the tray has gone, `set_url` takes the box back and frees it
itself, so the string is freed exactly once either way.

## Shutdown propagation

What ends a run:

- **A signal**: Ctrl-C or SIGTERM on Unix; on Windows a console control
  event (Ctrl-C, Ctrl-Break, closing the console). The logoff and
  shutdown events are listened for too, but Windows sends them only to
  services and never to a process that has loaded `user32.dll`, as Vigil
  has, so they don't come. `wait_for_signal`
  in [main.rs](../src/main.rs) registers for them when `Supervisor::run`
  first polls it.
- **`Command::Quit`**: from the tray menu, `WM_ENDSESSION` (signing out or
  shutting down), Settings' Quit, or `POST /control/quit`. In tray mode
  the process has no console, so a Quit is the only clean way out.
- **The public server ending by itself**, when `stays_up` is off: a run
  with no tray and no private listener (Linux and macOS, or Windows
  `--foreground`, unless `VIGIL_CONTROL_PORT` and `VIGIL_CONTROL_TOKEN`
  open one) has nothing that could start it again, so `run` returns an
  error.

```
signal ─┐
Quit ───┼─► Supervisor::run returns                        (main task)
server  │          │
ended ──┘          ▼
         drop(requests)        commands queued or sent from here on are
                   │           refused at once
                   ▼
         tray.close()          Windows: posts WM_CLOSE and goes on; the tray
                   │           thread removes the icon and closes the windows
                   ▼
         Supervisor::shutdown
           stop(): Running.shutdown.notify_one()
                   │
                   ▼
           graceful-shutdown future resolves
             ├─ closing = true ─► WS push loops send Close 1001
             └─ axum stops accepting, finishes requests in flight
                   │
                   ▼
           wait ≤ 2 s for active_ws == 0
           (the whole stop is capped at 5 s, then aborted)
                   │
                   ▼
           sampler.stop(): notify_waiters() + abort
                   │
                   ▼
         window_stop.notify_one() ─► private listener: the same, capped at 3 s
                   │
                   ▼
         drop(tray)            Windows: ShutDown::finish, then main joins
                   │           the tray thread
                   ▼
         main returns run's result; the runtime drops
```

Sequence:

1. `Supervisor::run` returns: `Ok` after a signal or a `Quit`, or an
   error when the public server ended by itself with `stays_up` off.
2. `main` drops `requests`, the command receiver. A command still queued,
   or sent from now on (a Settings window job, `PUT /control/settings`,
   `POST /control/server/…`), gets "Vigil is shutting down." from
   `Panel::ask` at once, and the control API answers 409.
3. Windows tray mode: `Tray::close` posts `WM_CLOSE` to the hidden window
   and returns without waiting. The tray thread destroys its window, which
   removes the icon; its message loop ends, and it calls
   `settings::close`, `compact::close` (which also aborts the readings
   forwarder) and `window::close`, each saving its window's place, and the
   thread ends. This comes before the server stops so quitting looks
   immediate while connections close behind it. If the full dashboard's
   window is still being made, wry is waiting for WebView2 in a message
   loop of its own, which keeps the `WM_QUIT` to itself; `window.rs` posts
   it again (see `not_made`), so the tray's own loop still ends.
4. `Supervisor::shutdown` logs "Shutting down gracefully..." and calls
   `stop()`: `notify_one()` on this run's `Running.shutdown`. axum's
   graceful-shutdown future resolves and sets `closing`; each WebSocket
   push loop sends Close `1001`; axum stops accepting and waits for
   requests in flight. `server::serve` then waits up to
   `WS_DRAIN_TIMEOUT` (2 s) for `active_ws` to reach 0. `stop()` caps all
   of this at `STOP_TIMEOUT` (5 s), then aborts the task. That ends only
   the server task's wait. The port was already freed when axum stopped
   accepting, because it drops the listener before it waits for requests
   in flight. Each connection runs on a task axum spawned, so a request
   still in flight (a `/probes` call waiting on its timeout, say) carries
   on: after a Stop serving or a Restart it still answers, and at exit it
   lasts until the runtime drops.
5. `Supervisor::shutdown` calls `sampler.stop()`: `notify_waiters()` on the
   sampler's own `Notify`, then abort. The sampler keeps publishing until
   here.
6. If there is a private listener, `main` calls `window_stop.notify_one()`.
   It shuts down the same way (`closing`, Close `1001`, the 2 s drain),
   capped at 3 s, then aborted.
7. Windows tray mode: `drop(tray)`. `Tray`'s `Drop` calls
   `ShutDown::finish`, which lets a sign-out the tray thread is holding
   go on (see below), then joins the tray thread.
8. `main` returns `run`'s result. The runtime drops, cancelling the tasks
   still alive (worker expiry tasks, the status forwarder, a connection
   still serving a request past its server's cap, any WebSocket session
   that didn't close in time) and joining the blocking pool's threads, and
   the process exits. `cpu-temp` and `gpu` end with it if they haven't
   already. If `run` returned an error, it is printed on stderr after
   `Error:` (`the server stopped by itself`, the server's own error, or
   `the server task failed: …`) and the exit status is 1, so systemd's
   `Restart=on-failure` or launchd's `KeepAlive` can start Vigil again.

Step 4 isn't only for exit: `Supervisor::stop` runs the same path on every
Stop serving, Restart, and move to another port or address, so connected
dashboards get Close `1001` then too.

**Signing out or shutting down** (`WM_ENDSESSION` with `wParam` TRUE)
starts on the tray thread, in `session_ending`, because Windows may end
the process as soon as every program has answered that message. The tray
thread logs "Windows is signing out or shutting down", closes Settings,
the compact window and the full dashboard's window (each saving its
place), sets `State.ending`, removes the icon and sends `Quit`. Then it
waits on `ShutDown` before it answers: until step 7, or for
`END_SESSION_WAIT` (4.5 s) at most, after which it logs "Windows is going
on before Vigil has finished stopping" and lets the session end. While
`ending` is set, the window procedure lets go of what was queued behind
`WM_ENDSESSION` or arrives later (`WM_TRAY`, `WM_COMMAND`,
`WM_OPEN_DASHBOARD`, `WM_TIMER` and `TaskbarCreated`), so nothing reopens
and the icon doesn't come back. The `WM_CLOSE` from step 3 waits in the
queue until the tray thread has answered. The closes it leads to do
nothing the second time, unless `window::close` had to leave the full
dashboard's window open (see
[Thread-locals on the tray thread](#thread-locals-on-the-tray-thread)),
which this later call then shuts.

Upgraded WebSocket connections aren't tracked by axum's graceful shutdown
(each session runs in a task axum spawned at the upgrade), which is why
they get their own `closing` signal and drain wait. Without it a session
would outlive its server, and at exit the runtime would drop it
mid-stream, which clients see as an abnormal closure (1006).

## When to break the rules

- **Holding a std lock across `.await`**: never. Use `tokio::sync::Mutex`
  if you truly need async-aware mutual exclusion (nothing does today).
- **Blocking the tray thread on the runtime**: never; it can deadlock at
  startup or exit. Spawn onto `Feed::runtime()` and post the answer back.
  The sign-out wait on `ShutDown` is the one exception: `main` releases
  it before it joins the thread, and it is capped at `END_SESSION_WAIT`.
- **Calling into a window from another thread**: never. Post it a message.
- **`spawn_blocking` for trivial work**: don't. It hands the work to
  another thread and back, which only pays for work that would otherwise
  hold the runtime thread for a noticeable time.
- **Adding new tasks**: think about shutdown. `closing` means "this server
  run is ending": it also fires on Stop serving, Restart and moves, and is
  reachable only through that run's `AppState`, so it suits tasks that
  belong to one server run. A task that must last as long as the process
  should be stopped from `Supervisor::shutdown` or `main`'s exit path (as
  the sampler is), end when its channel closes (as the status forwarder
  does), or be aborted by whatever owns it (as `compact::close` does with
  the readings forwarder). Anything else ends only when the runtime drops,
  with no chance to clean up.
