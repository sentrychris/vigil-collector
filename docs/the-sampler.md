# The sampler

The sampler is the single source of metric truth. Every other component is
either feeding the sampler ([config.rs](../src/config.rs), startup) or
consuming what it published: the HTTP and WebSocket handlers in
[server/](../src/server/), and on Windows the compact window in
[compact/](../src/compact/).

For the structural map, see [ARCHITECTURE.md](./ARCHITECTURE.md). For
end-to-end lifecycle, see [how-it-flows.md](./how-it-flows.md). For runtime
primitives, see [runtime-semantics.md](./runtime-semantics.md).

## Outer shape

```
Sampler                       (start/stop wrapper, owned by Supervisor in supervisor.rs)
├── period: watch::Sender<Duration>          (the tick, watched by the running loop)
├── json: Arc<CachedJson>                    (three pre-serialized Bytes)
├── readings: watch::Sender<Arc<Snapshot>>   (the newest Snapshot, for the compact window)
├── stop: Arc<Notify>
└── handle: Option<JoinHandle<()>>           (the tick task)
```

[sampler.rs](../src/sampler.rs).

`Sampler` itself is small — it owns the tick period, the tick task's
handle and the two outputs. The actual sysinfo state lives behind the
spawn boundary in `SamplerState`.

The [`Supervisor`](../src/supervisor.rs) owns it. `Supervisor::new` builds
it from `ws_push_interval`, main starts it once through
`Supervisor::start_sampler` (a failure there ends the process),
`Supervisor::adopt` changes its interval with `Sampler::set_interval` (see
[Changing the interval](#changing-the-interval)), and `Supervisor::shutdown`
stops it.

The interval is `ws_push_interval` passed through `tick_interval`: at least
0.1 s, at most 86,400 s (a day), and 0.1 s for NaN. The default is 1 s.
Settings accepts only 0.1 to 3600 s (`Settings::validate`), but a value
written into the settings file by hand is not checked, so the clamp is what
holds it.

## `SamplerState` — what gets refreshed

```rust
struct SamplerState {
    sys: System,                              // CPU, memory, processes
    disks: Disks,                             // mount list + sysinfo's stored usage
    networks: Networks,                       // per-interface counters
    sensors: Sensors,                         // CPU temperature (cpu-temp thread on Windows)
    gpu: metrics::gpu::Reader,                // graphics card (gpu thread on Windows, sysfs on Linux)
    users: Users,                             // uid/SID -> name lookup
    cores: u32,                               // logical CPUs, read when built
    cpu_name: String,                         // tidied model, read when built
    modules: metrics::smbios::Modules,        // memory kind and maker, read when built
    disk_io_prev: Option<DiskIoPrev>,         // machine-wide disk counters, for disk_io
    volume_io_prev: VolumeIoPrev,             // per-mount disk counters, for disks[].io
    net_io_prev: Option<NetIoPrev>,           // each interface's rx/tx totals, for network
    tick: u64,
    cached_processes: Vec<Process>,           // top 10 by memory (slow tier)
    cached_processes_metric: String,          // "pss" or "rss"
    cached_processes_by_cpu: Vec<ProcessCpu>, // top 10 by CPU (slow tier)
    cached_processes_by_gpu: Vec<Process>,    // top 10 by GPU (slow tier, Windows)
}
```

[sampler.rs](../src/sampler.rs).

Construction in [`SamplerState::new`](../src/sampler.rs) returns a `Result`
(sysinfo 0.40's constructors are fallible). Only the process refresh is
narrowed up front: `System::new_with_specifics` gets CPU and memory in full
and processes limited to memory, CPU and the owner's user id
([`metrics::process::refresh_kind`](../src/metrics/process.rs), which skips
the executable path, command line and the rest), and runs that refresh
once. `Disks`, `Networks` and `Users` start as empty lists that the first
`refresh` fills. The rest of the narrowing happens per call in `refresh`:
`refresh_cpu_usage` every tick and `refresh_cpu_frequency` on the slow tier,
rather than every CPU field at once, and a disk re-scan that asks for
storage only.

The constructor also starts the two readers that keep state of their own —
`Sensors` (sysinfo's `Components` on Unix, the `cpu-temp` thread on Windows)
and `gpu::Reader` (the `gpu` thread on Windows) — and reads the core count,
the CPU model and the SMBIOS table. Each Windows thread holds only a `Weak`
reference to what it publishes and returns at its next poll once that is
gone, so dropping a `SamplerState` ends its threads, and every new state
starts its own. A state is built when the sampler starts, and again only
after a failed tick (see [Tick loop](#tick-loop)). A new interval keeps it.

## Tiered refresh cadences

Profiling on a typical Linux host showed `processes_refresh` at ~63% of a
tick and `disks.refresh()` at ~13%. These rate limits are the difference
between ~11 ms/tick and ~3 ms/tick at idle:

| Cadence | What runs | Why |
|---|---|---|
| Every tick | CPU usage, memory, the network interface list and counters (`networks.refresh(true)`, which also adds new interfaces and drops gone ones), sysinfo's temperature sensors (Unix only); then every collector: CPU (usage, load average, temperature), the GPU reading, memory, usage for the primary disk, usage and I/O for every listed mount, machine-wide disk I/O, the Windows filter-interface list, network throughput, uptime, interface names and statistics | Rates need a steady window; the rest are cheap point reads (the per-mount usage walk is about 30 µs in all) |
| Every 5 ticks (`PROCESS_SCAN_EVERY`) | CPU frequency, the user list, a full process scan, the Windows per-process GPU share, and the three top-10 lists (memory, CPU, GPU) | Rankings are stable second to second; frequency is a display value |
| Every 60 ticks (`DISK_LIST_REFRESH_EVERY`) | Disk list re-scan | Mounts change rarely; per-mount usage is read separately every tick |
| Once per `SamplerState` | Core count, CPU model, SMBIOS modules; the Windows `cpu-temp` and `gpu` threads start | They don't change while the machine runs |
| Once per process (`OnceLock`) | PSS support, user, distro, kernel | They survive every rebuild of the state |

[`SamplerState::refresh`](../src/sampler.rs) is where the cadence
decisions live. The cadence constants are at the top of
[sampler.rs](../src/sampler.rs).

Cadences count ticks, and a tick is `ws_push_interval`, so they are seconds
only at the default of 1 s. At 0.1 s processes are scanned every 0.5 s and
the disk list every 6 s; at 3600 s, every 5 hours and every 60 hours. At
0.1 s the every-tick `refresh_cpu_usage` also runs more often than sysinfo's
`MINIMUM_CPU_UPDATE_INTERVAL` (200 ms). On Linux and macOS sysinfo skips a
CPU refresh that comes sooner than that after the last one, so `cpu.usage`
changes only every second or third tick and repeats in between; on Windows
its PDH counter is read every tick. The tick counter is tested before it is
incremented and the seed (below) is tick 0, so both slow tiers run in the
seed and then at ticks 5, 10, … and 60, 120, …. The count belongs to the
state, so it carries on through a change of interval.

On Windows the CPU temperature and the GPU are read by threads with a fixed
clock of their own (`POLL_EVERY`, 1 s in both), whatever the tick. The tick
only takes their newest value, so a faster tick repeats a reading and a
slower one skips some.

A subtle point: sysinfo's stored per-disk usage changes only when the list
is re-scanned (every 60 ticks: once a minute at the default interval), and
on Unix it counts root-reserved blocks as used, unlike `df`. So
[`metrics::disk`](../src/metrics/disk.rs) reads usage itself every tick
(`statvfs` on Unix, `GetDiskFreeSpaceExW` on Windows) and uses sysinfo's
stored values only as a fallback. The re-scan asks sysinfo for storage only
(`DiskRefreshKind::nothing().with_storage()`), skipping SSD/HDD detection,
which Vigil doesn't use, and sysinfo's per-volume I/O, because
`metrics::disk` reads each volume's counters itself for `disks[].io`. Its
`true` argument drops disks that are no longer listed.

## Tick loop

```rust
// Sampler::start
let mut state = Box::new(SamplerState::new()?);
let first = state.refresh();
json.publish(&first);
readings.send_replace(Arc::new(first));

let handle = tokio::spawn(async move {
    let mut clock = Clock::new(period);
    let mut state = Some(state);
    loop {
        tokio::select! {
            _ = stop.notified() => break,
            ticked = clock.tick() => {
                if !ticked {
                    break; // the Sampler is gone
                }
            }
        }
        let kept = state.take();
        let join = tokio::task::spawn_blocking(
            move || -> anyhow::Result<(Snapshot, Box<SamplerState>)> {
                let mut s = match kept {
                    Some(s) => s,
                    None => Box::new(SamplerState::new()?), // the last tick failed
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
            Ok(Err(e)) => tracing::warn!("sampler state rebuild failed: {e}"),
            Err(e) => tracing::warn!("sampler tick failed, rebuilding state: {e}"),
        }
    }
});
```

[sampler.rs](../src/sampler.rs).

Three things make this work:

- **The state shuttle**: see
  [runtime-semantics.md / Why state is boxed and shuttled](./runtime-semantics.md#why-state-is-boxed-and-shuttled).
- **Steady cadence**: the loop waits on a `Clock`, which wraps a
  `tokio::time::Interval` set to `MissedTickBehavior::Delay`. An
  `Interval` measures from tick to tick, so the refresh's own duration
  doesn't stretch the period. `Delay` means a stalled tick
  (suspend/resume, heavy load) resumes the cadence rather than firing a
  burst. The first real tick comes one period after the loop starts, just
  after the seed. The synchronous seed in
  [`Sampler::start`](../src/sampler.rs) is what makes the first HTTP/WS
  read non-empty. The `Clock` also watches the period, so a new interval
  retimes the loop as it runs (see
  [Changing the interval](#changing-the-interval)).
- **A failed tick rebuilds the state**: `refresh` returns no error, so a
  tick fails only if it panics, which ends the blocking task with a
  `JoinError`. Release builds set `panic = "abort"` in
  [Cargo.toml](../Cargo.toml), so there a panic ends the process and this
  path runs only in debug and test builds. When it runs, the state went
  down with the panicked closure. The next tick builds a fresh
  `SamplerState` inside its `spawn_blocking` call, on the blocking pool,
  and refreshes it there. If building fails, the loop logs "sampler state
  rebuild failed: …" and the tick after tries again. Readers keep the
  previous snapshot, in the `ArcSwap` buffers and the watch channel, until
  a tick succeeds.

The loop ends on `Sampler::stop`, which wakes the `select!` with
`notify_waiters` and then aborts the task, or when the `Sampler` is
dropped: the `Clock` sees the period's sender go, and `tick` returns
`false`.

### The first readings

`Sampler::start` builds the state and runs one `refresh` synchronously on
the calling thread (the runtime thread), and publishes it to both outputs
before the task is spawned. Without it the buffers would hold their
placeholders (`{}` for `/system` and the WebSocket frame,
`{"interfaces":[],"statistics":{}}` for `/network`) until the first tick.
The seed is tick 0, so both slow tiers run in it. It is not a full reading,
though:

- Rates are 0: `network`, `disk_io` and every readable `disks[].io` (which is
  there, with four zeros), as there is no earlier reading to take a
  difference from.
- `cpu.usage` isn't a reading of now. On Linux and macOS sysinfo skips the
  seed's CPU refresh, as it normally comes within
  `MINIMUM_CPU_UPDATE_INTERVAL` (200 ms) of the constructor's, so the seed
  shows the constructor's figure: the average since boot. On Windows it is
  PDH's figure over the short span since the constructor's sample. The
  first tick reads it properly (on Linux and macOS at a tick under 0.2 s,
  the first tick that comes 200 ms or more after the constructor's
  refresh).
- Process CPU% reads 0, or close to it. On Linux each process's CPU time
  since the constructor's refresh, moments earlier, is divided by the
  machine's CPU time since boot, for the reason just given. On Windows the
  seed's scan normally comes within 200 ms of the constructor's, so
  sysinfo leaves every figure at 0 and tick 5's scan is each process's
  second (see Process below). The next scan is at tick 5.
- On Windows, `cpu.temp` reads 0 unless the `cpu-temp` thread, started a
  moment earlier, has already finished its first poll (its value starts as
  NaN). `gpu` is `null` until the `gpu` thread has its second counter
  sample, about a second later. The per-process `gpu` fields and
  `processes_by_gpu` stay missing until the first scan after that (tick 5
  at the default interval).

The same holds for the first snapshot from the new `SamplerState` built
after a failed tick.

## Changing the interval

`Sampler::set_interval` is called from `Supervisor::adopt`, which runs on
every Apply from Settings (unless moving to a new address or port fails
first) and on every Restart (which reads the settings file again). It
clamps the new value with `tick_interval` and puts it in `period`, a
`watch` channel, passing it on only when it differs from the current one
(`send_if_modified`), so a Restart with the interval unchanged changes
nothing. It can't fail, and it works whether the loop is running or not:
a value set while the sampler is stopped is the one `start` begins at.

The running loop's `Clock` takes the new period on its way to the next
tick (`next_tick`). That tick comes one new period after the last one, or
at once if that time has already passed: never a wait for the old period
to run out, and never a burst of the ticks a shorter period would have
had. Going from 3600 s to 1 s ten minutes after a tick gives a tick at
once, then one a second; going from 1 s to 5 s just after a tick gives the
next tick 5 s after it.

Nothing else changes. The `SamplerState` is kept, with its sysinfo
handles, its Windows threads and its last counters, so the next tick's
rates are real readings over the time since the last tick, and `tick`
carries on, so the process scan and the disk re-scan keep their place in
the count. Nothing is published at the moment of the change: the next
snapshot comes with the next tick. `Supervisor::adopt` then copies the
interval into `push_interval_ms`, which each WebSocket session reads before
every frame, so a session's frames follow the new rate once its current
wait is over.

## Snapshot publishing

Each tick publishes twice. First,
[`CachedJson::publish`](../src/sampler.rs) serializes three views:

```rust
fn publish(&self, snap: &Snapshot) {
    let store = |slot: &ArcSwap<Bytes>, json: serde_json::Result<Vec<u8>>| match json {
        Ok(b) => slot.store(Arc::new(Bytes::from(b))),
        Err(e) => tracing::warn!("failed to serialize snapshot: {e}"),
    };
    store(&self.http_system, serde_json::to_vec(&snap.http_view()));
    store(&self.ws_system, serde_json::to_vec(&snap.ws_view()));
    store(&self.network, serde_json::to_vec(&snap.network_view()));
}
```

The three views ([snapshot.rs](../src/snapshot.rs)) are borrowed projections
over the same `Snapshot`, so this serializes the same underlying data into
three different shapes without cloning the inner vectors.

A serde error is logged and the previous buffer kept. In practice serde
never fails on this data (no foreign types, no maps with non-string keys),
but defensive: a serialization error doesn't tear down the loop.

Readers clone a buffer rather than build one. The `/system` and `/network`
handlers return a `Bytes::clone` of the loaded buffer (a refcount bump). A
WebSocket session loads `ws_system`, checks it is UTF-8
(`Utf8Bytes::try_from`, which doesn't copy) and sends it. The public
listener and the private listener the full dashboard's window loads from
are handed the same `Arc<CachedJson>`, so both serve the same bytes.

Second, `readings.send_replace(Arc::new(snapshot))` puts the `Snapshot`
itself in a `tokio::sync::watch` channel, for the compact window, which
shows the values without a trip through JSON. `Sampler::readings` (Windows
only) subscribes to it, and main hands that receiver, by way of
`Supervisor::readings`, to `compact::Feed` when it runs in tray mode.
While the compact window is open, a task on the runtime turns each
`changed()` into a `WM_READINGS` message and the window clones the
`Arc<Snapshot>` out of the channel; the task is aborted when the window
closes. Nothing else subscribes, and on Linux, macOS and a Windows run
without the tray nothing does, but the value is still replaced every
tick.

## Per-metric collectors

Each lives in [metrics/](../src/metrics/). They come in three kinds:

- **Functions called each tick** over the refreshed sysinfo handles, plus
  the previous reading a rate needs (`DiskIoPrev`, `VolumeIoPrev`,
  `NetIoPrev`, held in `SamplerState`), plus OS reads sysinfo doesn't cover:
  disk usage and I/O counters, the Windows filter-interface list, Linux
  drop counters and thermal zones, the load average. CPU, memory, disk,
  network and platform are of this kind. The process lists are too, but
  run only on the slow tier.
- **Readers with state of their own**, held in `SamplerState`:
  `gpu::Reader` (a background thread on Windows; on Linux it reads sysfs
  on the tick and remembers the chosen card's name) and, on Windows, the
  CPU temperature thread inside `Sensors`. The tick only takes the threads'
  newest values.
- **Values read once**: per `SamplerState` (core count, CPU model, SMBIOS
  modules), or per process in `OnceLock`s (PSS support, user, distro,
  kernel).

### CPU ([metrics/cpu.rs](../src/metrics/cpu.rs))

- `usage`: `global_cpu_usage()` from sysinfo, rounded to 2 decimals.
- `freq`: mean of the per-core frequencies in MHz, leaving out zeros.
  Refreshed only on the slow tier, so it can be up to 4 ticks old.
- `cores`: logical CPUs (`sys.cpus().len()`), read when the state is built.
- `temp` on Unix: sysinfo's `Components`, refreshed every tick. It takes
  the first component, in sysinfo's own order, that has a finite reading
  and whose label contains "package", "tctl", "tdie" or "cpu"
  (case-insensitive). The four words are not ranked against each other: a
  "cpu" sensor listed before a "package" one wins. Failing that, it takes
  the first finite reading of any component, which may be a disk, graphics
  or ACPI sensor. On Linux only, if no component has a reading (or
  `Components` couldn't be built), it reads the first
  `/sys/class/thermal/thermal_zone*`, in directory order, whose `type` is
  `x86_pkg_temp`, `cpu-thermal`, `cpu_thermal` or `soc_thermal`. macOS has
  no further fallback. Rounded to 0.1 °C, and `0` with no source.
- `temp` on Windows: see below.
- `load`: `[1m, 5m, 15m]` via `libc::getloadavg(3)` for full kernel
  precision (sysinfo's `/proc/loadavg` parser truncates to 2 decimals).
  `null` if it doesn't return all three, and always `null` on Windows,
  which has no load average.
- `name`: the model, tidied from the first logical CPU's brand string when
  the state is built ("" if sysinfo lists no CPUs). `without_marks` drops
  (R), (r), (TM), (tm), (C), ® and ™ and collapses spaces. Then everything
  from the first " @ ", and from the first " with ", is cut, as are
  "<Nth> Gen" pairs, the words CPU, Processor and APU in any case, and any
  word ending "-Core". "11th Gen Intel(R) Core(TM) i7-11700 @ 2.50GHz"
  becomes "Intel Core i7-11700", "AMD Ryzen 5 5600G with Radeon Graphics"
  becomes "AMD Ryzen 5 5600G", and "AMD FX(tm)-8350 Eight-Core Processor"
  becomes "AMD FX-8350".

**CPU temperature on Windows.** Windows has no driverless API for the CPU's
own sensor, so sysinfo's `component` feature is enabled for Unix only and
[temp_windows.rs](../src/metrics/temp_windows.rs) runs a thread named
`cpu-temp` instead. It polls once a second (`POLL_EVERY`), whatever the
tick, and stores the reading as `f64` bits in an `AtomicU64`, NaN for none,
which the tick loads. Each poll takes the first of:

1. HWiNFO's shared memory (`Global\HWiNFO_SENS_SM2`): temperature readings
   only, matched on the sensor's original label, exactly and
   case-insensitively, in this order: CPU Package, CPU (Tctl/Tdie), CPU Die
   (average), CPU (Tdie), CPU (Tctl), Core Max, CPU.
2. MSI Afterburner's shared memory (`MAHMSharedMemory`): the "CPU
   temperature" entry, else the hottest per-core entry (source id `0x80`,
   read only from version 2.0 layouts).
3. LibreHardwareMonitor's, then OpenHardwareMonitor's, WMI namespace:
   sensors under a CPU node (an identifier containing `cpu/`), in the order
   CPU Package, Core (Tctl/Tdie), Core (Tdie), Core (Tctl), Core Max, Core
   Average, else the hottest of them. While neither namespace is there it
   tries again at most every 30 s (`WMI_RETRY_EVERY`). A failed query drops
   the connection.
4. The "Thermal Zone Information" PDH counters: High Precision Temperature
   (tenths of a kelvin), or Temperature (whole kelvins) where that is
   missing. A zone counts only once its value has moved by 0.05 K or more
   since the thread started, because many desktops report a fixed
   placeholder. Among live zones one named for the CPU wins, else the
   hottest. Zones are sampled on every poll even while an app wins, so a
   live zone is already known when the app exits.

Every source must give a finite reading of 5–125 °C. HWiNFO's and
Afterburner's are converted from °F when the app is set to show it.
Shared memory is opened, copied (at most 16 MiB) and closed on each poll,
so an app that restarts is found again. The parsers are pure functions in
[temp_parse.rs](../src/metrics/temp_parse.rs). The thread logs at INFO
whenever the source changes, including to none. The line names the
source ("CPU temperature: reading from HWiNFO"), and for WMI the app
whose namespace answered, so a switch between LibreHardwareMonitor and
OpenHardwareMonitor is logged too. With no source the value is `0`, as on
psutil. If the thread can't be started, a warning is logged and `temp`
stays `0`.

### GPU ([metrics/gpu.rs](../src/metrics/gpu.rs))

`Snapshot::gpu` is `None` wherever there is no card a reader can read,
which serializes as `null`; the dashboards then leave the GPU card out.
`gpu::memory` turns the byte counts into GiB, holds `used` to the total
where the total is known, and gives a `percent` of 0 where it isn't.

- **Windows** ([gpu_windows.rs](../src/metrics/gpu_windows.rs)): a thread
  named `gpu`, polling once a second (`POLL_EVERY`) whatever the tick, like
  the CPU temperature's, so a slow counter read can't stall the sampler,
  which only clones the newest reading from behind a mutex.
  - It samples three PDH counters over all their instances
    ([pdh.rs](../src/metrics/pdh.rs)): `GPU Engine(*)\Utilization
    Percentage` (one instance per process per engine per card) and `GPU
    Adapter Memory(*)\Dedicated Usage` and `Shared Usage`. They are added
    by their English names, so a Windows in another language works too.
    The instance names carry the pid, the card's LUID and the engine;
    [gpu_counters.rs](../src/metrics/gpu_counters.rs) takes them apart and
    adds them up, as pure functions tested on every platform. A card's
    usage is each engine's summed over processes, then the busiest engine,
    held to 100.
  - Every 30 polls (`LOOK_EVERY`), starting with the first, the thread asks
    which cards there are (`D3DKMT` calls in gdi32). A card is kept only if
    it says it can render, isn't the software renderer or a display-only
    adapter, and answers the memory-size query. Its memory of its own is
    `DedicatedVideoMemorySize + DedicatedSystemMemorySize`, and shared is
    `SharedSystemMemorySize`. Its name is the driver's `AdapterString`
    without trademark signs (`without_marks`), or "Graphics card". The
    card shown has the most memory of its own; the first listed wins a
    tie. One with less than 512 MiB of its own (`OWN_MEMORY_FROM`:
    integrated graphics) is read by its shared size and the Shared Usage
    counter instead.
  - The engine counter is required. Where it can't be opened, `gpu` is
    `null` with no per-process figures, and opening is tried again every
    30 polls. A memory counter that can't be opened while the engine
    counter is open is tried again at the same 30-poll look; until it
    opens, the card's used memory reads 0.
  - Each poll asks the chosen card's driver for its temperature (tenths of
    a °C), except for a laptop's discrete card (`HybridDiscrete`), which is
    asked only while its engines are busy, so asking doesn't wake it; it
    reads 0 otherwise. Readings outside 5–125 °C count as none and read 0.
  - The first sample of a rate counter has no value, and a failed engine
    sample keeps the previous reading in place, so nothing is published
    until the second sample. The thread logs "GPU: reading <name>" or
    "GPU: no graphics card to read" when that changes. If it can't be
    started, a warning is logged and `gpu` stays `null`.
- **Linux** ([gpu_linux.rs](../src/metrics/gpu_linux.rs)): plain files
  under `/sys/class/drm/card<N>/device`, read on the sampler's tick. Today
  that means AMD cards: Intel's drivers publish no busy figure there, and
  NVIDIA's own driver publishes nothing.
  - The card shown is the one with the largest `mem_info_vram_total` of
    those that have a `gpu_busy_percent` file; a tie goes to the lowest
    card number (`card2` before `card10`).
  - Its name comes from the PCI vendor and device ids, looked up in
    `/usr/share/hwdata/pci.ids` or `/usr/share/misc/pci.ids`: the bracketed
    marketing name where there is one, prefixed AMD, NVIDIA or Intel for
    those makers. Without the list it is "<maker> graphics", and
    "Graphics card" for an unknown maker or unreadable ids. It is looked
    up again only when the chosen card changes.
  - A card the kernel has runtime-suspended is shown idle: its busy,
    used-memory and temperature files aren't read, as that would wake it,
    and its usage, temperature and used memory read 0 beside its real total.
  - Otherwise usage is `gpu_busy_percent`, held to 100; if that file can't
    be read, `gpu` is `null` for that tick. The temperature is the first
    `hwmon*/temp1_input`, in directory order, whose reading rounds to
    5–125 °C (`first_plausible`): a sensor that reads 0 or hundreds of
    degrees is passed over for the next, and with none it reads 0.
    Memory is `mem_info_vram_total` and `mem_info_vram_used`; there is no
    shared-memory rule as on Windows.
- **Elsewhere** there is no reader, and `gpu` is always `null`.

The same Windows sample also gives usage by pid, which the sampler hands
to the process collector on its slow tick (see Process below).

### Memory ([metrics/mem.rs](../src/metrics/mem.rs))

`used` is `total - available` and `free` is `available`
(`sys.available_memory()`), so `used + free == total` in bytes. Each is
then converted to GiB and rounded to 2 decimals on its own, so the
payload's sum can be 0.01 off. `percent` is worked out from the bytes and
rounded to 1 decimal. sysinfo's own `free_memory()` is `MemFree` on Linux,
which leaves out reclaimable cache and would break that identity.

`type` and `manufacturer` describe the modules fitted. They come from the
firmware's SMBIOS table ([smbios.rs](../src/metrics/smbios.rs)), read and
parsed when the sampler's state is built: `GetSystemFirmwareTable` on
Windows (dropping the 8-byte header Windows puts before the table),
`/sys/firmware/dmi/tables/DMI` on Linux (root only). macOS has no table.
Only Memory Device records (type 17) with a non-zero size count, so empty
slots are skipped. The kinds recognised are DDR to DDR5 and LPDDR to
LPDDR5; others are left out. Distinct kinds are joined with " / " and
distinct makers with ", ", in table order. A maker that is blank, is
"Unknown", "Undefined", "Not Specified", "Not Available", "None",
"No DIMM" or "To Be Filled By O.E.M." in any case, begins "Manufacturer",
or is all zeros counts as none. The usual JEDEC numbers are turned into
names (Samsung, SK Hynix, Micron, Kingston, Corsair, G.Skill, ADATA, Team
Group, Crucial), and other numbers are shown as they are. Parsing stops at
the first malformed or cut-short record. Where the table can't be read both
fields are empty strings.

### Disk ([metrics/disk.rs](../src/metrics/disk.rs))

- [`collect_root`](../src/metrics/disk.rs) — the primary partition: the
  first disk in sysinfo's list mounted at `/` on Unix, or at
  `%SystemDrive%` (normally `C:\`, compared without case or trailing
  backslash) on Windows. Failing that, the first disk listed, and zeros if
  there is none. It searches sysinfo's whole list, so on Linux it can be a
  mount that `collect_all` filters out, such as an `overlay` root in a
  container; `disks[0]` is then not the primary.
- [`collect_all`](../src/metrics/disk.rs) — one entry per mount point.
  On Linux sysinfo itself already leaves out `tmpfs`, `squashfs`,
  `iso9660`, network filesystems (`nfs`, `nfs4`, `cifs`, `autofs`), kernel
  pseudo-filesystems and mounts under `/sys`, `/proc` and `/run` (except
  `/run/media`). Vigil then drops entries whose device doesn't start with
  `/` or whose filesystem is marked `nodev` in `/proc/filesystems`, plus
  `fuse.snapfuse`, which that file doesn't list. On Windows sysinfo lists
  fixed and removable volumes, one entry for each mount path, drive
  letters and folder mounts alike; `device` is the mount point (`C:\`),
  as psutil reports it, because sysinfo's `name()` there is the volume
  label, which is sent as `label`. The primary partition is put first, and
  the rest keep sysinfo's order.
- Each listed partition also gets its own reads and writes (`io`), as a
  delta of that partition's counters between ticks
  ([`VolumeIoPrev`](../src/metrics/disk.rs) holds the last ones). On
  Linux they are the partition's own row of `/proc/diskstats`, found by
  following the mounted device to the kernel's name for it
  (`/dev/mapper/vg-root` is `dm-0`). On Windows they come from
  `IOCTL_DISK_PERFORMANCE` on the volume (`\\.\C:`), opened afresh each
  tick with no access rights, so nothing is held open that would get in
  the way of ejecting a drive. A volume seen for the first time gets `io`
  with four zeros. A volume mounted in a folder rather than at a drive
  letter has no `io`, nor does one whose counters can't be read, nor
  anything on macOS.
- Usage per mount: `statvfs` on Unix, with `df` arithmetic:
  `used = (f_blocks - f_bfree) × f_frsize` and `free = f_bavail × f_frsize`,
  so root-reserved blocks count as neither used nor free and drop out of
  the percentage. `GetDiskFreeSpaceExW` on Windows: `used = total -
  total_free`, `free` = available to the caller, which honours quotas.
  `percent` is `used / (used + free)` on both. If the call fails, the
  figures fall back to sysinfo's stored total and available space from the
  last re-scan, which count reserved blocks as used.
- [`collect_io`](../src/metrics/disk.rs) — bytes/sec and IOPS for the whole
  machine. On Linux from `/proc/diskstats`, summing the rows named in
  `/sys/block` (except `loop*` and `ram*`), which leaves out partitions so
  their bytes aren't counted twice with their disk's. `/sys/block` also
  lists stacked devices (`dm-N` for LVM and LUKS, `mdN`), so their traffic
  is added on top of the disks beneath them. Sectors are 512 bytes
  regardless of physical sector size — see kernel docs. On Windows from
  `IOCTL_DISK_PERFORMANCE` on `\\.\PhysicalDrive0` to `31`
  (`MAX_PHYSICAL_DRIVES`), tried every tick and summed over those that
  answer (physical drives, so again no double counting), which works
  without admin. Zeros where nothing answers, and on macOS.

Every rate is the counters' increase over the measured time since the last
reading, rounded to whole numbers; counters that went backwards count as
nothing, and the first reading is 0.

Disks join and leave sysinfo's list only at the re-scan, so a drive
plugged in appears in `disks[]` up to 60 ticks later, and one removed stays
listed until then. On Windows the removed drive's usage falls back to
sysinfo's last stored values and it loses `io`. On Linux it loses `io` once
its device or `/proc/diskstats` row is gone, but `statvfs` on its old mount
point succeeds while that directory exists, and then reports the
filesystem that holds it. The machine-wide `disk_io` doesn't wait for the
re-scan.

### Network ([metrics/net.rs](../src/metrics/net.rs))

- [`hidden_interfaces`](../src/metrics/net.rs) — on Windows, a
  `GetIfTable2` call every tick, collecting the alias of every interface
  with the `FilterInterface` flag set (bit 1 of
  `InterfaceAndOperStatusFlags`). These are NDIS lightweight filters
  ("WiFi-VirtualBox NDIS Light-Weight Filter-0000"), each a view of the
  adapter beneath it with that adapter's counters; sysinfo's own
  de-duplication doesn't catch them. Empty elsewhere. All three outputs
  below leave them out, so they are missing from `/network` as well as
  from throughput.
- [`collect_throughput`](../src/metrics/net.rs) — for each interface that
  is neither hidden nor loopback (`lo`, `lo0`, or every address loopback;
  sysinfo already drops the Windows loopback), the bytes received and sent
  since the last tick, added up and divided by the elapsed seconds.
  `NetIoPrev` keeps each interface's running totals by name. Only
  interfaces in both readings count. One that appears, or comes back,
  adds nothing on its first tick, rather than its whole running total: on
  Windows sysinfo drops an adapter while its media is disconnected and
  lists it again on reconnect, so a Wi-Fi reconnect would otherwise read
  as a one-tick spike. One that disappears takes nothing from the others.
  A counter that goes backwards counts as nothing for that interface
  alone. The first call returns zeros.
- [`statistics`](../src/metrics/net.rs) — per-iface stats, loopback
  included. `mb_sent` and `mb_received` are bytes / 1024², unrounded.
  sysinfo doesn't expose dropped-packet counters, so on Linux we backfill
  from `/proc/net/dev`
  ([read_proc_net_drops](../src/metrics/net.rs)); they are 0 elsewhere.
- [`interface_names`](../src/metrics/net.rs) — sorted name list for the
  `/network` payload, loopback included, in the same order as `statistics`.

### Process ([metrics/process.rs](../src/metrics/process.rs))

The most subtle collector. It runs only on the slow tier, after
`refresh_cpu_frequency`, `users.refresh()` and a full process refresh that
also drops processes that have exited. Processes are grouped by name
(sysinfo's `name()`, which is the kernel's `comm` on Linux, or "unknown"
when empty); a group's `username` is its members' distinct owners, sorted
and joined with ", ". Two algorithms for the memory list, depending on PSS
availability:

**RSS path** (whenever the PSS probe below says no, and always outside
Linux): aggregate by process name using `Process::memory()` (RSS; the
working set on Windows), sort descending, take top 10.

**PSS path** (when the probe finds `/proc/<pid>/smaps_rollup` readable,
which in practice means running as root): PSS reads are a file read per
process — hundreds per slow tick on a busy host would be expensive.
Instead we use a **streaming top-N** algorithm
([process.rs](../src/metrics/process.rs)):

1. Walk RSS-aggregated entries in descending order.
2. For each, compute PSS by summing per-pid `smaps_rollup` reads.
3. Maintain the running top-N by PSS, sorted descending.
4. Stop when the next candidate's RSS no longer exceeds the smallest PSS in
   the running top-N. Since PSS ≤ RSS and entries are RSS-descending, no
   later entry can break in.

This typically examines ~10–20 name groups instead of every process, at
one `smaps_rollup` read per member pid. A member whose file can't be read
(it exited mid-scan, or reading is denied) counts its RSS instead, so a
group reported as "pss" can mix the two.

PSS detection ([`detect_pss`](../src/metrics/process.rs)) runs once, on
the first scan, and is cached in a `OnceLock` for the life of the process.
It walks the other processes' pids in ascending order, skipping our own
(always readable, so it would prove nothing): the first readable
`smaps_rollup` means PSS, and the first unreadable one whose `/proc/<pid>`
still exists means RSS (a process that has exited in between is skipped).
The ascending order matches psutil's `/proc` listdir order — without it,
sysinfo's hash-ordered iteration could land on a same-uid process first
and mis-detect support. The lowest other pid is
normally 1, which belongs to root, so a same-uid process never decides it:
in practice the PSS path runs only when Vigil runs as root.

Threads are filtered via `proc_.thread_kind().is_some()`
([process.rs](../src/metrics/process.rs)). On Linux that covers userland
threads and kernel threads alike. Without the filter, multi-threaded
processes would double-count RSS and the top-N would be polluted with
thread names like `tokio-runtime-w`. It also means kernel threads such as
`kworker` and `ksoftirqd` never appear in any list, however busy. Outside
Linux sysinfo reports no thread kind, so the filter does nothing there. On
Windows pid 0 ("System Idle Process") is skipped too: its CPU% is every
core's idle time, so it would top `processes_by_cpu` on any machine that
isn't busy.

`processes_by_cpu` (`collect_top_cpu`) sums each group's CPU% (100 is one
whole core), sorts and keeps ten; no streaming bound applies, as CPU% has
no cheap upper bound. The same per-process figures make the `cpu` of the
memory and GPU lists. On Windows and macOS sysinfo measures a process's
CPU% between two process refreshes, so the figure covers the span since the
previous scan, 5 ticks. On Linux it divides the process's CPU time since
the previous scan by the machine's CPU time between the last two CPU
refreshes. That is only the last tick, because the tick's own
`refresh_cpu_usage` has just run and sysinfo skips its own CPU refresh
within `MINIMUM_CPU_UPDATE_INTERVAL` (200 ms) of it. So on Linux the
figures read about `PROCESS_SCAN_EVERY` (5) times the real share (less at
a tick under 0.2 s, where CPU refreshes are skipped too), held to 100 times
the core count for each process. On Linux and Windows a process reads 0 at
its first scan. On Windows sysinfo doesn't keep that first reading, as it
comes within 200 ms of the process being listed, so the second divides the
process's CPU time since it started by the machine's since boot: close to
0 unless it has run since boot. The 5-tick figure starts at its third scan.

The CPU list's `mem` uses the same accounting as the memory list, reading
PSS again for the members of its own ten groups where PSS is on, so a
process in both lists shows one figure.

The representative `pid` is the lowest pid in the group for the memory
and GPU lists, which is stable from scan to scan, and the busiest member
for the CPU list, which follows the load. Ties there go to the lower pid,
so an idle group doesn't flip between members.

Where the GPU reader can tell usage apart by process (Windows), every
entry of all three lists gets a `gpu` field: the sum of its members'
figures, each a process's busiest engine on any card (integrated graphics
included), held to 100 and rounded to 2 decimals. A member the counters
don't list counts 0, so the field reads 0 rather than going missing. The
figures are the GPU thread's newest sample at the time of the scan.
Elsewhere the field is left out of the payload altogether, so the
dashboards know not to show the column. On Windows it is also missing
until the GPU thread's first by-process reading (see
[The first readings](#the-first-readings)), and for as long as the GPU
Engine counter can't be opened.

On Windows the scan also makes a third list, `processes_by_gpu`: the ten
groups using the card most (`collect_top_gpu`). Few programs use the card
at all, so ties, which are mostly at zero, go to the busiest on the
processor and then by name, and the list is ten long wherever there are at
least ten process names. It is empty, and so left out of the payload, whenever
there is no by-process reading. It is what the GPU heading of the compact
process list sorts by, in the window and in the web page alike. Where it
is missing, the web page shows that heading as plain text rather than a
button, and the window keeps the CPU order when it is pressed.

The `processes_metric` string ("pss" or "rss") says which accounting
produced the `mem` figures. PSS divides shared pages among the processes
that map them, so it is at most RSS and often well below it for processes
heavy in shared libraries. It is there for API clients: neither the web
dashboard nor the compact window reads it.

### Platform ([metrics/platform.rs](../src/metrics/platform.rs))

- `user`: `whoami::username()`, the process's effective user (empty if it
  can't be read), cached in a `OnceLock`.
- `distro`: `/etc/os-release`'s `PRETTY_NAME`, then `NAME`, on Linux;
  otherwise, or if neither is there, `System::long_os_version()` ("Windows
  11 Pro", "macOS 15.1 Sequoia"), then `System::name()`, then "unknown".
  Cached.
- `kernel`: `System::kernel_version()`: the `uname(2)` release on Linux,
  the build number from the registry on Windows, empty on error. Cached, as
  it can't change while the process runs.
- `uptime`: human-readable string built by
  [`format_uptime`](../src/metrics/platform.rs) on every tick ("2 days,
  2 hrs, 2 mins"). Only non-zero components appear, singulars/plurals are
  correct, and it is empty when the uptime reads 0.

## Snapshot wire formats

[`Snapshot`](../src/snapshot.rs) is the rich internal model; it doesn't
derive `Serialize` itself. The three on-the-wire shapes are *projections* —
borrowed views constructed via inherent methods:

- [`http_view()`](../src/snapshot.rs) → `/system` payload.
- [`ws_view()`](../src/snapshot.rs) → WebSocket frame. Differs
  from the HTTP view: no `user`, no `platform`; `uptime` is
  top-level instead of nested.
- [`network_view()`](../src/snapshot.rs) → `/network` payload.

The per-endpoint shapes come from the original Python collector and are
kept for the clients written against it. Fields added since (`cpu.name`,
`gpu`, `mem.type` and `mem.manufacturer`, `disks[].label` and
`disks[].io`, per-process `gpu`, `processes_by_cpu`, `processes_by_gpu`)
go into both `/system` and the WebSocket frame, which has also gained
`disks`, so neither is byte-for-byte the Python collector's any more. If
you add a field, decide which views need it and update the matching
struct. Keys come out in struct field order.

What is `null` and what is left out:

- `gpu` is always present, `null` where there is no card to read.
- `cpu.load` is `null` where there is no load average.
- `processes_by_gpu` is left out when empty.
- `gpu` on a process entry and `io` on a `disks[]` entry are left out when
  not known.
- `Mem::kind` goes out as `type`.
- `Cpu::temp` and `Gpu::temp` share a custom serializer, `serialize_temp`,
  that emits integer `0` when the value is exactly `0.0` and a float
  otherwise, matching psutil's behaviour on platforms without thermal
  sensors. Mixed JSON types is intentional.

Sizes in GiB, `cpu.usage`, `cpu.freq` and the process lists' `mem`, `cpu`
and `gpu` are rounded to 2 decimals; other percentages and temperatures to
1; rates to whole numbers; `/network`'s `mb_*` values not at all.

## Tests

`cargo test` runs these. The tests in [snapshot.rs](../src/snapshot.rs)
pin the temperature and `null`-or-left-out rules above.

| File | Tests | What they check |
|---|---|---|
| [sampler.rs](../src/sampler.rs) | 9 | `tick_interval`'s range; when the first tick at a new period comes (`next_tick` and the `Clock`): no wait for the old period, no burst, a longer period counted from the last tick; the clock ending with its `Sampler`; `set_interval` passing on only a real change; and, with the real sampler on this machine, a rate set while stopped, and a running loop retimed with nothing published on the spot |
| [snapshot.rs](../src/snapshot.rs) | 7 | `temp` as integer 0 or a float; `gpu` `null` but present, and in both views; `disks` with and without `io` in both views; `processes_by_gpu` and per-process `gpu` sent only where known |
| [metrics/disk.rs](../src/metrics/disk.rs) | 7 | the `df` denominator, an empty filesystem, the primary mount, `/proc/diskstats` parsing, rates, drive root to `\\.\C:`; on Windows only, writing 8 MiB to the temp folder's volume and checking its write counters rose by at least 4 MiB |
| [metrics/gpu_counters.rs](../src/metrics/gpu_counters.rs) | 8 | instance names, the busiest engine, the cap at 100, per-process figures, the card chosen, own or shared memory, unreadable memory |
| [metrics/gpu_linux.rs](../src/metrics/gpu_linux.rs) | 11 | a made-up `/sys/class/drm` in the temp folder: card choice, a tie going to the lowest card number, a sleeping card, a missing temperature, the first plausible sensor reading, names from `pci.ids`; Linux only |
| [metrics/gpu_windows.rs](../src/metrics/gpu_windows.rs) | 2 | a smoke test that lists the real cards and reads twice, and a memory counter opened again after failing; Windows only |
| [metrics/temp_windows.rs](../src/metrics/temp_windows.rs) | 1 | each WMI namespace named as its own app in the log; Windows only |
| [metrics/net.rs](../src/metrics/net.rs) | 5 | throughput: the first reading, each interface's change added up, an adapter that comes back, one that goes, a counter that goes backwards |
| [metrics/gpu.rs](../src/metrics/gpu.rs) | 1 | video memory in GiB |
| [metrics/temp_parse.rs](../src/metrics/temp_parse.rs) | 12 | HWiNFO (4), Afterburner (3), LibreHardwareMonitor (2) and thermal zones (3) |
| [metrics/smbios.rs](../src/metrics/smbios.rs) | 5 | kinds and makers, mixed modules, blanks, cut-short or garbled tables, JEDEC numbers |
| [metrics/cpu.rs](../src/metrics/cpu.rs) | 1 | brand strings tidied into models |
| [metrics/mod.rs](../src/metrics/mod.rs) | 1 | `without_marks` |
| [metrics/platform.rs](../src/metrics/platform.rs) | 1 | `format_uptime` |
| [metrics/process.rs](../src/metrics/process.rs) | 1 | the order of the list by GPU |

`gpu_counters.rs` and `temp_parse.rs` are compiled under `cfg(test)` on
every platform, as are `parse_diskstats` and `volume_device` in disk.rs, so
those tests run anywhere, as do those in sampler.rs and net.rs. mem.rs
and pdh.rs have no tests, and nothing tests `CachedJson`, `collect_top`,
`collect_top_cpu`, `collect_top_gpu`, `detect_pss` or the streaming PSS
loop.

## Performance budget

The README's [Idle CPU usage](../README.md#idle-cpu-usage) table is the
authoritative reference. In one line: **about 0.23% of one core, regardless
of client count**, because the per-tick work is fixed and a client costs
only a read of a cached buffer: an `ArcSwap` load and a refcount bump per
request or frame, plus a UTF-8 check over the buffer for each WebSocket
frame.

If you change the sampler, run the binary alone for a minute and confirm
the figure hasn't drifted. The dominant term is process scanning (slow
tier); regressions usually come from making something that should be
slow-tier into fast-tier. Besides sysinfo's own refreshes, the fast tier
does this every tick:

- **Linux**: `/proc/diskstats` read twice (once for the per-volume `io`,
  once for `disk_io`), `/proc/filesystems`, `/sys/block` and
  `/proc/net/dev` once each, a `canonicalize` per listed device, a
  `statvfs` per mount (the root twice, once for `disk` and once in
  `disks`), `getloadavg`, and the graphics card's files under
  `/sys/class/drm` (a listing of the cards and a few small reads).
- **Windows**: `CreateFileW` on `\\.\PhysicalDrive0` to `31` (32 tries
  whatever the number of drives); an open, `IOCTL_DISK_PERFORMANCE` and
  close for each drive-letter volume; `GetDiskFreeSpaceExW` per volume
  (the system drive twice); and a `GetIfTable2` for the filter-interface
  list, on top of the one inside sysinfo's network refresh.

All of it scales with the tick rate: at a 0.1 s interval it runs ten times
as often as at the default.
