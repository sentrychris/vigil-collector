use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use sysinfo::{Pid, System, Users};

use crate::snapshot::{Process, ProcessCpu};

use super::round2;

#[derive(Default)]
struct Aggregated {
    mem_mb: f64,
    cpu_pct: f64,
    gpu_pct: f64,
    pids: Vec<u32>,
    usernames: BTreeSet<String>,
}

#[derive(Default)]
struct AggregatedCpu {
    cpu_pct: f64,
    /// Representative pid: the group member using the most CPU.
    pid: u32,
    pid_cpu: f64,
    usernames: BTreeSet<String>,
    /// Every member, for the group's memory.
    members: Aggregated,
}

/// Entries the top-N lists never show. On Windows sysinfo reports pid 0,
/// "System Idle Process", whose CPU% is the idle time of every core; left
/// in, it tops ``processes_by_cpu`` on any machine that isn't saturated.
fn skip_process(pid: Pid, proc_: &sysinfo::Process) -> bool {
    // sysinfo can list kernel tasks (threads) on Linux. psutil counts only
    // main processes, so threads here would (a) double-count RSS for any
    // multi-threaded program and (b) pollute the top-N with thread names
    // like "tokio-runtime-w" or "DelayedTaskSche". Skip them.
    if proc_.thread_kind().is_some() {
        return true;
    }
    cfg!(windows) && pid.as_u32() == 0
}

fn username_of(proc_: &sysinfo::Process, users: &Users) -> Option<String> {
    proc_
        .user_id()
        .and_then(|uid| users.get_user_by_id(uid))
        .map(|u| u.name().to_string())
        .filter(|n| !n.is_empty())
}

#[cfg(target_os = "linux")]
fn read_pss_kb(pid: u32) -> Option<u64> {
    // /proc/<pid>/smaps_rollup is the cheap PSS source — the kernel
    // pre-aggregates the per-mapping smaps into one rollup entry. Reading
    // requires root or same-uid; AccessDenied surfaces here as ``None`` so
    // the caller falls back to RSS for that process individually.
    let raw = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("Pss:") {
            let val = rest.split_whitespace().next()?;
            return val.parse::<u64>().ok();
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn read_pss_kb(_pid: u32) -> Option<u64> {
    None
}

static PSS_SUPPORTED: OnceLock<bool> = OnceLock::new();

#[cfg(target_os = "linux")]
fn detect_pss(sys: &System) -> bool {
    let own_pid = std::process::id();
    // Sort foreign PIDs ascending so the probe sees the same first
    // candidate the Python collector does (psutil iterates /proc in
    // listdir order, which on Linux is pid-ascending). Without sorting,
    // sysinfo's HashMap order is hash-based and might land on a same-uid
    // process first, making us report "pss" where Python reports "rss".
    let mut pids: Vec<u32> = sys
        .processes()
        .keys()
        .map(|p| p.as_u32())
        .filter(|p| *p != own_pid)
        .collect();
    pids.sort_unstable();

    for p in pids {
        // First foreign process whose smaps_rollup is readable proves PSS
        // is available; first one whose isn't proves the opposite.
        // ``None`` here covers both EACCES (which is the load-bearing
        // signal) and ENOENT (process exited mid-probe — try the next).
        match read_pss_kb(p) {
            Some(_) => return true,
            None => {
                // Distinguish "doesn't exist" from "denied" via a fresh
                // existence check; if the directory is still there but
                // we couldn't read smaps_rollup, that's denied.
                if std::path::Path::new(&format!("/proc/{p}")).exists() {
                    return false;
                }
                // Process raced away — keep looking.
                continue;
            }
        }
    }
    false
}

#[cfg(not(target_os = "linux"))]
fn detect_pss(_sys: &System) -> bool {
    false
}

pub fn pss_supported(sys: &System) -> bool {
    *PSS_SUPPORTED.get_or_init(|| detect_pss(sys))
}

pub fn process_metric_label(sys: &System) -> &'static str {
    if pss_supported(sys) { "pss" } else { "rss" }
}

/// PSS sum for a process group in MB, falling back per-pid to the
/// process's RSS (from sysinfo's already-cached value) when smaps_rollup
/// is denied or the process exited mid-tick.
fn group_pss_mb(sys: &System, agg: &Aggregated) -> f64 {
    let mut sum_bytes: u64 = 0;
    for &pid in &agg.pids {
        let bytes = match read_pss_kb(pid) {
            Some(kb) => kb.saturating_mul(1024),
            None => sys
                .process(Pid::from_u32(pid))
                .map(|p| p.memory())
                .unwrap_or(0),
        };
        sum_bytes = sum_bytes.saturating_add(bytes);
    }
    sum_bytes as f64 / (1024.0 * 1024.0)
}

/// How busy each process keeps the graphics card, in percent, by pid;
/// ``None`` where that can't be told apart by process, which leaves
/// ``gpu`` out of every entry.
pub type GpuByProcess = Option<HashMap<u32, f64>>;

/// A group's share of the graphics card: its members' added up. They
/// can share an engine, so the sum is held to the whole card.
fn group_gpu(gpu: &GpuByProcess, pct: f64) -> Option<f64> {
    gpu.as_ref().map(|_| round2(pct.min(100.0)))
}

fn gpu_of(gpu: &GpuByProcess, pid: u32) -> f64 {
    gpu.as_ref()
        .and_then(|by_pid| by_pid.get(&pid))
        .copied()
        .unwrap_or(0.0)
}

pub fn collect_top(sys: &System, users: &Users, gpu: &GpuByProcess) -> Vec<Process> {
    // First pass: aggregate by name using RSS only. PSS would require a
    // /proc/<pid>/smaps_rollup syscall per process — hundreds per slow tick
    // on a busy host. PSS ≤ RSS, which lets the second pass skip most of
    // them via the streaming bound below.
    let mut by_name: HashMap<String, Aggregated> = HashMap::new();

    for (pid, proc_) in sys.processes() {
        if skip_process(*pid, proc_) {
            continue;
        }

        let name = display_name(proc_);
        let mem_mb = proc_.memory() as f64 / (1024.0 * 1024.0);

        let entry = by_name.entry(name).or_default();
        entry.mem_mb += mem_mb;
        entry.cpu_pct += proc_.cpu_usage() as f64;
        entry.gpu_pct += gpu_of(gpu, pid.as_u32());
        entry.pids.push(pid.as_u32());
        if let Some(username) = username_of(proc_, users) {
            entry.usernames.insert(username);
        }
    }

    let mut entries: Vec<(String, Aggregated)> = by_name.into_iter().collect();
    entries.sort_by(|a, b| {
        b.1.mem_mb
            .partial_cmp(&a.1.mem_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    const TOP_N: usize = 10;

    let final_entries: Vec<(String, Aggregated)> = if pss_supported(sys) {
        // Streaming top-N by PSS. Walk RSS-descending, keeping the top-N
        // by PSS seen so far (sorted desc). Stop once the next candidate's
        // RSS no longer exceeds the smallest PSS in the running top-N —
        // RSS is monotone descending and PSS ≤ RSS, so no later entry can
        // break in either. Exact result; typically ~10-20 groups' PSS is
        // read on a normal system (one smaps_rollup per member pid),
        // degrading to reading all entries only under pathological
        // shared-page compression.
        let mut top: Vec<(String, Aggregated)> = Vec::with_capacity(TOP_N + 1);
        for (name, mut agg) in entries.into_iter() {
            if top.len() == TOP_N && agg.mem_mb <= top[TOP_N - 1].1.mem_mb {
                break;
            }
            agg.mem_mb = group_pss_mb(sys, &agg);
            top.push((name, agg));
            top.sort_by(|a, b| {
                b.1.mem_mb
                    .partial_cmp(&a.1.mem_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if top.len() > TOP_N {
                top.pop();
            }
        }
        top
    } else {
        entries.truncate(TOP_N);
        entries
    };

    final_entries
        .into_iter()
        .map(|(name, agg)| Process {
            // Lowest pid in the group: usually the parent of a forking
            // server, and stable from scan to scan (HashMap order isn't).
            pid: agg.pids.iter().min().copied().unwrap_or(0),
            name,
            username: agg.usernames.into_iter().collect::<Vec<_>>().join(", "),
            mem: round2(agg.mem_mb),
            cpu: round2(agg.cpu_pct),
            gpu: group_gpu(gpu, agg.gpu_pct),
        })
        .collect()
}

/// Resolve a process display name. Matches psutil: returns the kernel
/// ``comm`` field as-is (sysinfo's ``Process::name()``), so multi-threaded
/// runtimes that overwrite it via ``PR_SET_NAME`` keep showing the same
/// label across both implementations. We rely on the thread-filter above
/// to drop the actual thread tasks; what's left is the process leader,
/// whose comm is normally the binary name.
fn display_name(proc_: &sysinfo::Process) -> String {
    let name = proc_.name().to_string_lossy();
    if name.is_empty() {
        "unknown".to_string()
    } else {
        name.into_owned()
    }
}

pub fn refresh_kind() -> sysinfo::ProcessRefreshKind {
    // Only the bits we surface: memory, CPU, and user. Skipping exe,
    // cmdline, etc. saves the per-process overhead sysinfo would
    // otherwise pay. CPU% needs two refreshes spaced in time to produce a
    // non-zero value; the sampler's 5-tick cadence provides that window.
    sysinfo::ProcessRefreshKind::nothing()
        .with_memory()
        .with_cpu()
        .with_user(sysinfo::UpdateKind::OnlyIfNotSet)
}

/// Top-N processes by CPU%, aggregated by display name. Mirrors the
/// shape of ``collect_top`` but sorts on summed CPU instead of memory.
/// sysinfo's per-process CPU% is computed from utime/stime deltas
/// between consecutive refreshes — with the sampler scanning every 5
/// ticks (5 s at the default 1 s tick), values reflect that window, not
/// instantaneous load. The streaming bound used for PSS doesn't apply
/// here: CPU% has no cheap upper bound, so we sort the full set and
/// truncate.
pub fn collect_top_cpu(sys: &System, users: &Users, gpu: &GpuByProcess) -> Vec<ProcessCpu> {
    let mut by_name: HashMap<String, AggregatedCpu> = HashMap::new();

    for (pid, proc_) in sys.processes() {
        if skip_process(*pid, proc_) {
            continue;
        }

        let pid_u: u32 = pid.as_u32();
        let name = display_name(proc_);
        let cpu_pct = proc_.cpu_usage() as f64;

        let entry = by_name.entry(name).or_default();
        entry.cpu_pct += cpu_pct;
        entry.members.mem_mb += proc_.memory() as f64 / (1024.0 * 1024.0);
        entry.members.gpu_pct += gpu_of(gpu, pid_u);
        entry.members.pids.push(pid_u);
        // Keep a single representative pid per name group — the
        // highest-CPU one, the process actually driving the load. (Vigil's
        // own pages use it only as a row's key. Ties keep the lower pid so
        // an idle group doesn't flip between members from scan to scan.)
        if entry.pid == 0
            || cpu_pct > entry.pid_cpu
            || (cpu_pct == entry.pid_cpu && pid_u < entry.pid)
        {
            entry.pid = pid_u;
            entry.pid_cpu = cpu_pct;
        }
        if let Some(username) = username_of(proc_, users) {
            entry.usernames.insert(username);
        }
    }

    let mut entries: Vec<(String, AggregatedCpu)> = by_name.into_iter().collect();
    entries.sort_by(|a, b| {
        b.1.cpu_pct
            .partial_cmp(&a.1.cpu_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    const TOP_N: usize = 10;
    entries.truncate(TOP_N);

    // Memory for the ten that made it, by the accounting ``collect_top``
    // uses, so a process in both lists shows one figure. Where that is PSS
    // it costs a read per member, which is why it waits until here.
    let pss = pss_supported(sys);

    entries
        .into_iter()
        .map(|(name, agg)| ProcessCpu {
            pid: agg.pid,
            name,
            username: agg.usernames.into_iter().collect::<Vec<_>>().join(", "),
            cpu: round2(agg.cpu_pct),
            gpu: group_gpu(gpu, agg.members.gpu_pct),
            mem: round2(if pss {
                group_pss_mb(sys, &agg.members)
            } else {
                agg.members.mem_mb
            }),
        })
        .collect()
}

/// Top-N processes by their share of the graphics card, aggregated by
/// display name the way ``collect_top`` does. Few programs use the card
/// at all, so the rest of the ten are the busiest on the processor.
/// Empty where the card's use can't be told apart by process.
pub fn collect_top_gpu(sys: &System, users: &Users, gpu: &GpuByProcess) -> Vec<Process> {
    if gpu.is_none() {
        return Vec::new();
    }

    let mut by_name: HashMap<String, Aggregated> = HashMap::new();

    for (pid, proc_) in sys.processes() {
        if skip_process(*pid, proc_) {
            continue;
        }

        let entry = by_name.entry(display_name(proc_)).or_default();
        entry.mem_mb += proc_.memory() as f64 / (1024.0 * 1024.0);
        entry.cpu_pct += proc_.cpu_usage() as f64;
        entry.gpu_pct += gpu_of(gpu, pid.as_u32());
        entry.pids.push(pid.as_u32());
        if let Some(username) = username_of(proc_, users) {
            entry.usernames.insert(username);
        }
    }

    let mut entries: Vec<(String, Aggregated)> = by_name.into_iter().collect();
    entries.sort_by(|a, b| {
        by_gpu(
            (a.1.gpu_pct, a.1.cpu_pct, &a.0),
            (b.1.gpu_pct, b.1.cpu_pct, &b.0),
        )
    });

    const TOP_N: usize = 10;
    entries.truncate(TOP_N);

    // Memory by the accounting the other two lists use.
    let pss = pss_supported(sys);

    entries
        .into_iter()
        .map(|(name, agg)| Process {
            pid: agg.pids.iter().min().copied().unwrap_or(0),
            mem: round2(if pss {
                group_pss_mb(sys, &agg)
            } else {
                agg.mem_mb
            }),
            cpu: round2(agg.cpu_pct),
            gpu: group_gpu(gpu, agg.gpu_pct),
            username: agg.usernames.into_iter().collect::<Vec<_>>().join(", "),
            name,
        })
        .collect()
}

/// The order of the list by graphics card: most of the card first, as
/// the figure is shown (two decimals, held to 100), then most of the
/// processor, then by name so that equals keep their places from scan
/// to scan. Each side is its card share, its CPU% and its name.
fn by_gpu(a: (f64, f64, &str), b: (f64, f64, &str)) -> std::cmp::Ordering {
    let shown = |pct: f64| round2(pct.min(100.0));
    shown(b.0)
        .total_cmp(&shown(a.0))
        .then_with(|| b.1.total_cmp(&a.1))
        .then_with(|| a.2.cmp(b.2))
}

#[cfg(test)]
mod tests {
    use super::by_gpu;

    #[test]
    fn the_list_by_gpu_falls_back_to_cpu_and_then_the_name() {
        let mut groups = [
            (0.0, 3.0, "explorer.exe"),
            (41.5, 2.0, "game.exe"),
            (0.0, 80.0, "cargo.exe"),
            (7.25, 300.0, "chrome.exe"),
            (0.0, 3.0, "discord.exe"),
            // Two that fill the card are told apart by the processor.
            (240.0, 1.0, "miner.exe"),
            (100.0, 9.0, "render.exe"),
        ];
        groups.sort_by(|a, b| by_gpu(*a, *b));
        let names: Vec<&str> = groups.iter().map(|group| group.2).collect();
        assert_eq!(
            names,
            [
                "render.exe",
                "miner.exe",
                "game.exe",
                "chrome.exe",
                "cargo.exe",
                "discord.exe",
                "explorer.exe",
            ]
        );
    }
}
