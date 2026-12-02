use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use bytes::Bytes;
use sysinfo::{
    CpuRefreshKind, DiskRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System, Users,
};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, Interval, MissedTickBehavior};

use crate::metrics;
use crate::metrics::cpu::Sensors;
use crate::metrics::disk::{DiskIoPrev, VolumeIoPrev};
use crate::metrics::net::NetIoPrev;
use crate::snapshot::{Process, ProcessCpu, Snapshot};

// Slow-tick cadences for the heavy refresh phases. Profiling on a typical
// host shows ``processes_refresh`` is ~63% of a tick (~7 ms walking
// /proc/*/{stat,status,statm}) and ``disks.refresh()`` is ~13% (per-mount
// statvfs we then redo ourselves for psutil parity). Top-N-by-memory
// rankings are stable from one tick to the next, and mounts change rarely,
// so rate-limiting these is essentially free of UX impact while cutting
// idle CPU by ~70%.
//
// Both count ticks, and a tick is ``ws_push_interval`` (1 s by default):
// PROCESS_SCAN_EVERY = 5  → top-N refreshed every 5 ticks (5 s at 1 s).
// DISK_LIST_REFRESH_EVERY = 60 → mount table re-scanned every 60 ticks
// (once a minute at 1 s).
const PROCESS_SCAN_EVERY: u64 = 5;
const DISK_LIST_REFRESH_EVERY: u64 = 60;

/// Everything a tick reads from and carries over to the next. It is built
/// when the sampler starts and kept for as long as the loop runs: a new
/// tick rate keeps it too. Only a failed tick, which loses it, has a new
/// one built.
struct SamplerState {
    sys: System,
    disks: Disks,
    networks: Networks,
    sensors: Sensors,
    gpu: metrics::gpu::Reader,
    users: Users,
    cores: u32,
    /// The processor's model and the memory fitted: read when the state
    /// is built, as neither changes while the machine runs.
    cpu_name: String,
    modules: metrics::smbios::Modules,
    disk_io_prev: Option<DiskIoPrev>,
    /// The same for each listed volume's own counters.
    volume_io_prev: VolumeIoPrev,
    net_io_prev: Option<NetIoPrev>,
    tick: u64,
    cached_processes: Vec<Process>,
    cached_processes_metric: String,
    cached_processes_by_cpu: Vec<ProcessCpu>,
    cached_processes_by_gpu: Vec<Process>,
}

impl SamplerState {
    fn new() -> anyhow::Result<Self> {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything())
                .with_processes(metrics::process::refresh_kind()),
        )?;
        // Disks and networks start as empty lists: the first ``refresh``
        // below lists them and reads them (the disks by its tick-0
        // re-scan).
        let disks = Disks::new()?;
        let networks = Networks::new()?;
        let users = Users::new()?;
        let sensors = Sensors::new();
        let cores = sys.cpus().len() as u32;
        let cpu_name = metrics::cpu::model(&sys);
        Ok(Self {
            sys,
            disks,
            networks,
            sensors,
            gpu: metrics::gpu::Reader::start(),
            users,
            cores,
            cpu_name,
            modules: metrics::smbios::modules(),
            disk_io_prev: None,
            volume_io_prev: VolumeIoPrev::default(),
            net_io_prev: None,
            tick: 0,
            cached_processes: Vec::new(),
            cached_processes_metric: String::from("rss"),
            cached_processes_by_cpu: Vec::new(),
            cached_processes_by_gpu: Vec::new(),
        })
    }

    fn refresh(&mut self) -> Snapshot {
        // Cheap, every tick. CPU usage is the change in cumulative
        // counters between two refreshes, so it covers the tick just gone
        // (``ws_push_interval``); memory is a point reading. The network
        // rates (rx/tx bytes/sec) and disk_io are counter deltas too.
        //
        // ``refresh_cpu_usage`` reads only ``/proc/stat`` (~50 µs); the
        // full ``refresh_cpu_all`` would also touch per-CPU frequency
        // files for every core (~2 ms on a 16-core box). Frequency is a
        // slow-moving display value, so we refresh it on the same slow
        // tick as processes below.
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        // ``true`` drops interfaces that went away; new ones (VPN up, USB
        // NIC plugged in) are picked up by the same call.
        self.networks.refresh(true);
        self.sensors.refresh();

        // Slow, every-Nth-tick: process scan dominates the per-tick CPU
        // budget. Top-N by memory is stable across short windows, so
        // running this every PROCESS_SCAN_EVERY ticks (5 s at the default
        // 1 s tick) gives a ~5x reduction in average tick cost without
        // visible UX impact. CPU frequency is rolled into the same cadence
        // — it's a display value that doesn't need refreshing every tick,
        // and reading it per-core-per-tick was ~2 ms by itself.
        if self.tick.is_multiple_of(PROCESS_SCAN_EVERY) {
            self.sys.refresh_cpu_frequency();
            self.users.refresh();
            self.sys.refresh_processes_specifics(
                sysinfo::ProcessesToUpdate::All,
                true,
                metrics::process::refresh_kind(),
            );
            // Which process is using the graphics card, where that is
            // known: as it was at the card's newest reading.
            #[cfg(windows)]
            let gpu = self.gpu.by_process();
            #[cfg(not(windows))]
            let gpu = None;
            self.cached_processes = metrics::process::collect_top(&self.sys, &self.users, &gpu);
            self.cached_processes_metric =
                metrics::process::process_metric_label(&self.sys).to_string();
            self.cached_processes_by_cpu =
                metrics::process::collect_top_cpu(&self.sys, &self.users, &gpu);
            self.cached_processes_by_gpu =
                metrics::process::collect_top_gpu(&self.sys, &self.users, &gpu);
        }

        // Slow, every-Mth-tick: re-scan the mount table to catch new
        // mounts/unmounts. Per-disk usage is read per-tick by
        // ``metrics::disk`` itself (statvfs / GetDiskFreeSpaceExW), so
        // sysinfo's stored usage is only a fallback and its storage read
        // rides along with the re-scan. Kind (SSD/HDD) isn't used, and
        // per-volume I/O is read by ``metrics::disk`` too; both are
        // skipped.
        if self.tick.is_multiple_of(DISK_LIST_REFRESH_EVERY) {
            self.disks
                .refresh_specifics(true, DiskRefreshKind::nothing().with_storage());
        }

        self.tick = self.tick.wrapping_add(1);

        let cpu = metrics::cpu::collect(&self.sys, &self.sensors, self.cores, &self.cpu_name);
        let gpu = self.gpu.read();
        let mem = metrics::mem::collect(&self.sys, &self.modules);
        let disk_root = metrics::disk::collect_root(&self.disks);
        let all_disks = metrics::disk::collect_all(&self.disks, &mut self.volume_io_prev);
        let disk_io = metrics::disk::collect_io(&mut self.disk_io_prev);
        let hidden = metrics::net::hidden_interfaces();
        let net = metrics::net::collect_throughput(&self.networks, &hidden, &mut self.net_io_prev);
        let plat = metrics::platform::collect();
        let user = metrics::platform::user();
        let interfaces = metrics::net::interface_names(&self.networks, &hidden);
        let network_stats = metrics::net::statistics(&self.networks, &hidden);

        Snapshot {
            cpu,
            gpu,
            mem,
            disk: disk_root,
            disks: all_disks,
            disk_io,
            network: net,
            user,
            uptime: plat.uptime.clone(),
            platform: plat,
            processes: self.cached_processes.clone(),
            processes_metric: self.cached_processes_metric.clone(),
            processes_by_cpu: self.cached_processes_by_cpu.clone(),
            processes_by_gpu: self.cached_processes_by_gpu.clone(),
            interfaces,
            network_stats,
        }
    }
}

/// Triple-cached snapshot bytes — one per wire-format projection.
///
/// Stored as ``Bytes`` so handing a buffer to an HTTP body or a WebSocket
/// frame is a refcount bump rather than a copy of the JSON.
pub struct CachedJson {
    pub http_system: ArcSwap<Bytes>,
    pub ws_system: ArcSwap<Bytes>,
    pub network: ArcSwap<Bytes>,
}

impl CachedJson {
    fn new() -> Self {
        Self {
            http_system: ArcSwap::from_pointee(Bytes::from_static(b"{}")),
            ws_system: ArcSwap::from_pointee(Bytes::from_static(b"{}")),
            network: ArcSwap::from_pointee(Bytes::from_static(
                br#"{"interfaces":[],"statistics":{}}"#,
            )),
        }
    }

    fn publish(&self, snap: &Snapshot) {
        let store = |slot: &ArcSwap<Bytes>, json: serde_json::Result<Vec<u8>>| match json {
            Ok(b) => slot.store(Arc::new(Bytes::from(b))),
            Err(e) => tracing::warn!("failed to serialize snapshot: {e}"),
        };
        store(&self.http_system, serde_json::to_vec(&snap.http_view()));
        store(&self.ws_system, serde_json::to_vec(&snap.ws_view()));
        store(&self.network, serde_json::to_vec(&snap.network_view()));
    }
}

/// The tick period for a ``ws_push_interval`` setting: at least 100 ms,
/// at most a day, and 100 ms for anything that isn't a number.
fn tick_interval(secs: f64) -> Duration {
    let secs = if secs.is_nan() { 0.1 } else { secs };
    Duration::from_secs_f64(secs.clamp(0.1, 86_400.0))
}

/// When the tick loop next takes a reading. Like a plain
/// ``tokio::time::interval`` it keeps a steady cadence (the tick's own
/// refresh time doesn't add to the period), and a stalled tick (machine
/// suspended, heavy load) resumes the cadence rather than firing a burst
/// to catch up. A new period from ``Sampler::set_interval`` applies from
/// the next tick (see ``next_tick``).
struct Clock {
    period: watch::Receiver<Duration>,
    ticker: Interval,
    /// When the last tick came (at first, when the clock started).
    last: Instant,
}

impl Clock {
    fn new(mut period: watch::Receiver<Duration>) -> Self {
        let every = *period.borrow_and_update();
        let now = Instant::now();
        Self {
            period,
            ticker: ticker(now + every, every),
            last: now,
        }
    }

    /// Waits for the next tick, taking on a new period on the way.
    /// ``false`` once the ``Sampler`` is gone.
    async fn tick(&mut self) -> bool {
        loop {
            tokio::select! {
                biased;
                changed = self.period.changed() => {
                    if changed.is_err() {
                        return false;
                    }
                    let every = *self.period.borrow_and_update();
                    self.ticker = ticker(next_tick(self.last, every, Instant::now()), every);
                }
                _ = self.ticker.tick() => {
                    self.last = Instant::now();
                    return true;
                }
            }
        }
    }
}

/// When the first tick at a new period ``every`` comes: one period after
/// the ``last`` tick, or at once if that time has already passed. Never a
/// long wait for the old period to run out, and never a burst of the
/// ticks a shorter period would have had.
fn next_tick(last: Instant, every: Duration, now: Instant) -> Instant {
    (last + every).max(now)
}

/// A tick every ``every``, the first at ``first``. ``Delay`` is what
/// keeps a stalled tick from turning into a burst.
fn ticker(first: Instant, every: Duration) -> Interval {
    let mut ticker = tokio::time::interval_at(first, every);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticker
}

pub struct Sampler {
    /// The tick period. The running loop watches it, so a change applies
    /// to the loop as it is.
    period: watch::Sender<Duration>,
    json: Arc<CachedJson>,
    /// The newest readings as they were taken, for the compact window,
    /// which shows them without a trip through JSON. Also how it hears
    /// that there are new ones.
    readings: watch::Sender<Arc<Snapshot>>,
    stop: Arc<Notify>,
    handle: Option<JoinHandle<()>>,
}

impl Sampler {
    pub fn new(interval_secs: f64) -> Self {
        Self {
            period: watch::Sender::new(tick_interval(interval_secs)),
            json: Arc::new(CachedJson::new()),
            readings: watch::Sender::new(Arc::new(Snapshot::default())),
            stop: Arc::new(Notify::new()),
            handle: None,
        }
    }

    pub fn interval(&self) -> Duration {
        *self.period.borrow()
    }

    pub fn json(&self) -> Arc<CachedJson> {
        self.json.clone()
    }

    /// The newest readings, and word of each new set.
    #[cfg(windows)]
    pub fn readings(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.readings.subscribe()
    }

    /// Start the sampling loop. Fails only if sysinfo can't initialise at
    /// all on this platform, which leaves nothing to serve.
    pub fn start(&mut self) -> anyhow::Result<()> {
        if self.handle.is_some() {
            return Ok(());
        }

        let period = self.period.subscribe();
        let json = self.json.clone();
        let readings = self.readings.clone();
        let stop = self.stop.clone();

        // Seed once synchronously, so the first client to connect gets a
        // full payload rather than the placeholder ``{}``. Its rates
        // (``network``, ``disk_io``, ``disks[].io``) are still zero: a rate
        // needs an earlier reading, which the first tick has.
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
                            break;
                        }
                    }
                }
                let kept = state.take();
                // Heavy refresh runs on the blocking pool — sysinfo touches
                // /proc (or the Win32 process/perf APIs) and we don't want
                // the runtime thread stalled for 5-10ms each tick. So does
                // building a new state when there is none (the last tick
                // failed): a full process scan, the firmware table and new
                // reader threads.
                let join = tokio::task::spawn_blocking(
                    move || -> anyhow::Result<(Snapshot, Box<SamplerState>)> {
                        let mut s = match kept {
                            Some(s) => s,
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
                    // Still no state; the next tick tries again.
                    Ok(Err(e)) => tracing::warn!("sampler state rebuild failed: {e}"),
                    Err(e) => {
                        // The sampler must never die on a transient error;
                        // the state is rebuilt on the next tick. Previous
                        // snapshot stays in place until then.
                        tracing::warn!("sampler tick failed, rebuilding state: {e}");
                    }
                }
            }
        });

        self.handle = Some(handle);
        Ok(())
    }

    /// Changes the tick rate, whether the loop is running or not. A
    /// running loop keeps its state, so its rates carry on from the last
    /// reading and the process scan and disk re-scan keep their cadence:
    /// nothing is rebuilt, re-read or published on the spot. The next tick
    /// comes one new period after the last one, or at once if that time
    /// has already passed.
    pub fn set_interval(&mut self, interval_secs: f64) {
        let interval = tick_interval(interval_secs);
        self.period.send_if_modified(|period| {
            let changed = *period != interval;
            *period = interval;
            changed
        });
    }

    pub fn stop(&mut self) {
        self.stop.notify_waiters();
        if let Some(h) = self.handle.take() {
            h.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::watch;
    use tokio::time::{Instant, timeout};

    use super::{Clock, Sampler, next_tick, tick_interval};

    /// Far longer than any of these should take, so only a hang fails.
    const PATIENCE: Duration = Duration::from_secs(30);

    #[test]
    fn the_tick_is_held_to_its_range() {
        assert_eq!(tick_interval(1.0), Duration::from_secs(1));
        assert_eq!(tick_interval(2.5), Duration::from_millis(2500));
        assert_eq!(tick_interval(0.01), Duration::from_millis(100));
        assert_eq!(tick_interval(-5.0), Duration::from_millis(100));
        assert_eq!(tick_interval(f64::NAN), Duration::from_millis(100));
        assert_eq!(tick_interval(f64::NEG_INFINITY), Duration::from_millis(100));
        assert_eq!(tick_interval(1e12), Duration::from_secs(86_400));
        assert_eq!(tick_interval(f64::INFINITY), Duration::from_secs(86_400));
    }

    #[test]
    fn a_new_period_counts_from_the_last_tick() {
        let last = Instant::now();
        let second = Duration::from_secs(1);
        // Not due yet: one new period after the last tick.
        assert_eq!(
            next_tick(last, 5 * second, last + second),
            last + 5 * second
        );
        // Overdue: at once, rather than the ticks that were missed.
        assert_eq!(
            next_tick(last, second, last + 10 * second),
            last + 10 * second
        );
    }

    #[tokio::test]
    async fn a_shorter_period_does_not_wait_for_the_old_one() {
        let (period, rx) = watch::channel(Duration::from_secs(3600));
        let mut clock = Clock::new(rx);
        period.send_replace(Duration::from_millis(100));
        // Not an hour away: the new period, from when the clock started.
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(true)));
        let first = Instant::now();
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(true)));
        assert!(first.elapsed() >= Duration::from_millis(80));
    }

    #[tokio::test]
    async fn an_overdue_tick_comes_once_and_not_as_a_burst() {
        let (period, rx) = watch::channel(Duration::from_secs(3600));
        let mut clock = Clock::new(rx);
        tokio::time::sleep(Duration::from_millis(400)).await;
        // Four of these periods have gone by since the clock started.
        period.send_replace(Duration::from_millis(100));
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(true)));
        // The one after it is a whole period later.
        let first = Instant::now();
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(true)));
        assert!(first.elapsed() >= Duration::from_millis(80));
    }

    #[tokio::test]
    async fn a_longer_period_counts_from_the_last_tick() {
        let (period, rx) = watch::channel(Duration::from_millis(50));
        let mut clock = Clock::new(rx);
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(true)));
        let last = Instant::now();
        period.send_replace(Duration::from_millis(400));
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(true)));
        assert!(last.elapsed() >= Duration::from_millis(350));
    }

    #[tokio::test]
    async fn the_clock_stops_with_its_sampler() {
        let (period, rx) = watch::channel(Duration::from_secs(3600));
        let mut clock = Clock::new(rx);
        drop(period);
        assert!(matches!(timeout(PATIENCE, clock.tick()).await, Ok(false)));
    }

    #[test]
    fn only_a_real_change_is_passed_on() {
        let mut sampler = Sampler::new(1.0);
        let mut period = sampler.period.subscribe();
        sampler.set_interval(1.0);
        assert!(!period.has_changed().unwrap());
        sampler.set_interval(0.0001);
        assert!(period.has_changed().unwrap());
        assert_eq!(*period.borrow_and_update(), Duration::from_millis(100));
        // The same tick, once held to its range.
        sampler.set_interval(0.05);
        assert!(!period.has_changed().unwrap());
        assert_eq!(sampler.interval(), Duration::from_millis(100));
    }

    /// The real sampler, reading this machine.
    #[tokio::test]
    async fn a_rate_set_while_stopped_is_the_one_it_starts_at() {
        let mut sampler = Sampler::new(3600.0);
        sampler.set_interval(0.1);
        assert_eq!(sampler.interval(), Duration::from_millis(100));
        let mut readings = sampler.readings.subscribe();
        sampler.start().unwrap();
        // The seed, then a tick well within the hour it was made with.
        readings.borrow_and_update();
        assert!(matches!(
            timeout(PATIENCE, readings.changed()).await,
            Ok(Ok(()))
        ));
        sampler.stop();
    }

    /// The real sampler, reading this machine.
    #[tokio::test]
    async fn a_new_rate_retimes_the_running_loop_without_starting_it_again() {
        let mut sampler = Sampler::new(3600.0);
        let mut readings = sampler.readings.subscribe();
        sampler.start().unwrap();
        let seed = readings.borrow_and_update().clone();
        // Let the loop get going, and settle in for its hour.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!readings.has_changed().unwrap());
        sampler.set_interval(0.1);
        // Nothing is rebuilt, so nothing new is published on the spot.
        assert!(!readings.has_changed().unwrap());
        assert!(Arc::ptr_eq(&seed, &readings.borrow()));
        // And the next tick comes at the new rate, not an hour after the
        // seed.
        assert!(matches!(
            timeout(PATIENCE, readings.changed()).await,
            Ok(Ok(()))
        ));
        sampler.stop();
    }
}
