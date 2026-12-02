use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::time::Instant;

use sysinfo::Networks;

use crate::snapshot::{NetIfaceStats, Throughput};

/// Every counted interface's byte counters as they stood at the last
/// reading, by name, for the next reading to take its rates from.
#[derive(Clone, Debug)]
pub struct NetIoPrev {
    at: Instant,
    counters: HashMap<OsString, Counters>,
}

/// An interface's bytes received and sent, as its running totals.
#[derive(Clone, Copy, Debug)]
struct Counters {
    recv: u64,
    sent: u64,
}

/// Loopback by name (``lo`` on Linux, ``lo0`` on macOS/BSD), or by every
/// address on it being a loopback address, which also catches renamed or
/// aliased loopbacks. Windows never reaches this with its loopback: sysinfo
/// drops interfaces without a hardware address there.
fn is_loopback(name: &OsStr, data: &sysinfo::NetworkData) -> bool {
    if name == "lo" || name == "lo0" {
        return true;
    }
    let ips = data.ip_networks();
    !ips.is_empty() && ips.iter().all(|n| n.addr.is_loopback())
}

/// Interfaces to leave out of every network figure.
///
/// On Windows that's NDIS *filter* interfaces ("WiFi-VirtualBox NDIS
/// Light-Weight Filter-0000", "Ethernet-WFP Native MAC Layer LightWeight
/// Filter-0000", ...). Each is a view of an adapter it sits on top of and
/// reports that adapter's counters, so summing them double-counts its
/// traffic. They have their own GUID and MAC, so sysinfo's de-duplication
/// doesn't catch them; ``GetIfTable2``'s ``FilterInterface`` flag does.
/// Empty elsewhere.
#[derive(Default)]
pub struct Hidden(HashSet<OsString>);

impl Hidden {
    fn contains(&self, name: &OsStr) -> bool {
        self.0.contains(name)
    }
}

#[cfg(windows)]
pub fn hidden_interfaces() -> Hidden {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
    };

    // Bit 1 of InterfaceAndOperStatusFlags (HardwareInterface is bit 0).
    const FILTER_INTERFACE: u8 = 1 << 1;

    let mut set = HashSet::new();
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: GetIfTable2 allocates the table and stores its address in
    // ``table``; on success it holds ``NumEntries`` rows laid out
    // contiguously from ``Table``, and is released with FreeMibTable.
    unsafe {
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return Hidden(set);
        }
        let n = (*table).NumEntries as usize;
        let rows: &[MIB_IF_ROW2] =
            std::slice::from_raw_parts(std::ptr::addr_of!((*table).Table).cast(), n);
        for row in rows {
            if row.InterfaceAndOperStatusFlags._bitfield & FILTER_INTERFACE != 0 {
                let len = row
                    .Alias
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(row.Alias.len());
                set.insert(OsString::from_wide(&row.Alias[..len]));
            }
        }
        FreeMibTable(table.cast());
    }
    Hidden(set)
}

#[cfg(not(windows))]
pub fn hidden_interfaces() -> Hidden {
    Hidden::default()
}

/// Aggregate rx/tx bytes/sec over all interfaces (loopback and filter
/// interfaces excluded): what each received and sent since the last call,
/// added up. The first call (no previous reading) returns zeros.
pub fn collect_throughput(
    networks: &Networks,
    hidden: &Hidden,
    prev: &mut Option<NetIoPrev>,
) -> Throughput {
    let mut counters = HashMap::new();
    for (name, data) in networks.iter() {
        if is_loopback(name, data) || hidden.contains(name) {
            continue;
        }
        counters.insert(
            name.clone(),
            Counters {
                recv: data.total_received(),
                sent: data.total_transmitted(),
            },
        );
    }
    throughput(counters, Instant::now(), prev)
}

/// The rates from ``prev`` to ``counters``, read at ``now``, which then
/// become ``prev``. Only interfaces in both readings count. One that has
/// just appeared adds nothing yet: Windows drops a disconnected adapter
/// from the list and adds it again on reconnect, and its running total
/// would otherwise read as one tick's traffic. One that has gone takes
/// nothing away from the others. A counter that went backwards (an
/// adapter reset) counts as nothing.
fn throughput(
    counters: HashMap<OsString, Counters>,
    now: Instant,
    prev: &mut Option<NetIoPrev>,
) -> Throughput {
    let mut rates = Throughput::default();
    if let Some(last) = prev.as_ref() {
        let elapsed = now.duration_since(last.at).as_secs_f64();
        if elapsed > 0.0 {
            let mut recv = 0u64;
            let mut sent = 0u64;
            for (name, current) in &counters {
                let Some(before) = last.counters.get(name) else {
                    continue;
                };
                recv = recv.saturating_add(current.recv.saturating_sub(before.recv));
                sent = sent.saturating_add(current.sent.saturating_sub(before.sent));
            }
            rates = Throughput {
                rx_bytes_per_sec: (recv as f64 / elapsed).round() as u64,
                tx_bytes_per_sec: (sent as f64 / elapsed).round() as u64,
            };
        }
    }
    *prev = Some(NetIoPrev { at: now, counters });
    rates
}

/// Interface names, sorted so ``/network`` lists them in a stable order
/// (sysinfo stores them in a HashMap) that matches ``statistics``.
pub fn interface_names(networks: &Networks, hidden: &Hidden) -> Vec<String> {
    let mut names: Vec<String> = networks
        .keys()
        .filter(|name| !hidden.contains(name))
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort_unstable();
    names
}

pub fn statistics(networks: &Networks, hidden: &Hidden) -> BTreeMap<String, NetIfaceStats> {
    let mut out = BTreeMap::new();
    for (name, d) in networks.iter() {
        if hidden.contains(name) {
            continue;
        }
        let stats = NetIfaceStats {
            mb_sent: d.total_transmitted() as f64 / (1024.0 * 1024.0),
            mb_received: d.total_received() as f64 / (1024.0 * 1024.0),
            pk_sent: d.total_packets_transmitted(),
            pk_received: d.total_packets_received(),
            error_in: d.total_errors_on_received(),
            error_out: d.total_errors_on_transmitted(),
            // sysinfo doesn't expose dropped-packet counters; psutil reads
            // them from /proc/net/dev. Backfill from there on Linux,
            // otherwise report 0. (Windows has InDiscards/OutDiscards in
            // MIB_IF_ROW2, but sysinfo doesn't surface them either.)
            dropin: 0,
            dropout: 0,
        };
        out.insert(name.to_string_lossy().into_owned(), stats);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(drops) = read_proc_net_drops() {
            for (name, (din, dout)) in drops {
                if let Some(s) = out.get_mut(&name) {
                    s.dropin = din;
                    s.dropout = dout;
                }
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn read_proc_net_drops() -> Option<BTreeMap<String, (u64, u64)>> {
    // /proc/net/dev format:
    //   Inter-|   Receive ...                            |  Transmit ...
    //    face | bytes packets errs drop fifo frame compressed multicast | bytes ...
    let raw = std::fs::read_to_string("/proc/net/dev").ok()?;
    let mut out = BTreeMap::new();
    for line in raw.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim().to_string();
        let cols: Vec<&str> = rest.split_whitespace().collect();
        // Receive columns 0..7, Transmit columns 8..15. We want
        // receive[3] (rx drop) and transmit[3] (tx drop, i.e. cols[11]).
        if cols.len() >= 12 {
            let din: u64 = cols[3].parse().unwrap_or(0);
            let dout: u64 = cols[11].parse().unwrap_or(0);
            out.insert(iface, (din, dout));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::time::{Duration, Instant};

    use super::{Counters, NetIoPrev, throughput};

    /// One reading: each interface's name and its bytes received and sent.
    fn reading(interfaces: &[(&str, u64, u64)]) -> HashMap<OsString, Counters> {
        interfaces
            .iter()
            .map(|&(name, recv, sent)| (OsString::from(name), Counters { recv, sent }))
            .collect()
    }

    /// The rates over ``readings``, taken a second apart: the last pair's.
    fn rates(readings: &[&[(&str, u64, u64)]]) -> (u64, u64) {
        let start = Instant::now();
        let mut prev: Option<NetIoPrev> = None;
        let mut last = (0, 0);
        for (second, interfaces) in readings.iter().enumerate() {
            let at = start + Duration::from_secs(second as u64);
            let t = throughput(reading(interfaces), at, &mut prev);
            last = (t.rx_bytes_per_sec, t.tx_bytes_per_sec);
        }
        last
    }

    #[test]
    fn the_first_reading_has_nothing_to_measure_from() {
        assert_eq!(rates(&[&[("Ethernet", 5_000, 3_000)]]), (0, 0));
    }

    #[test]
    fn throughput_is_each_interfaces_change_added_up() {
        assert_eq!(
            rates(&[
                &[("Ethernet", 1_000, 500), ("Wi-Fi", 10_000, 2_000)],
                &[("Ethernet", 3_000, 900), ("Wi-Fi", 14_000, 2_400)],
            ]),
            (6_000, 800)
        );
        // Per second, over the time between the two.
        let start = Instant::now();
        let mut prev = None;
        throughput(reading(&[("Ethernet", 0, 0)]), start, &mut prev);
        let t = throughput(
            reading(&[("Ethernet", 8_000, 4_000)]),
            start + Duration::from_secs(4),
            &mut prev,
        );
        assert_eq!((t.rx_bytes_per_sec, t.tx_bytes_per_sec), (2_000, 1_000));
    }

    #[test]
    fn an_adapter_that_comes_back_is_no_spike() {
        // Windows takes a disconnected adapter off the list and puts it
        // back, its running total and all, when it reconnects.
        let wifi_total = 50_000_000_000;
        assert_eq!(
            rates(&[
                &[("Ethernet", 1_000, 1_000)],
                &[
                    ("Ethernet", 2_000, 1_500),
                    ("Wi-Fi", wifi_total, wifi_total)
                ],
            ]),
            (1_000, 500)
        );
        // From then on it counts like any other.
        assert_eq!(
            rates(&[
                &[("Ethernet", 1_000, 1_000)],
                &[
                    ("Ethernet", 2_000, 1_500),
                    ("Wi-Fi", wifi_total, wifi_total)
                ],
                &[
                    ("Ethernet", 2_000, 1_500),
                    ("Wi-Fi", wifi_total + 4_000, wifi_total + 1_000)
                ],
            ]),
            (4_000, 1_000)
        );
    }

    #[test]
    fn an_adapter_that_goes_leaves_the_others_counted() {
        assert_eq!(
            rates(&[
                &[("Ethernet", 1_000, 1_000), ("Wi-Fi", 90_000, 90_000)],
                &[("Ethernet", 3_000, 2_000)],
            ]),
            (2_000, 1_000)
        );
    }

    #[test]
    fn a_counter_that_starts_again_counts_as_nothing() {
        assert_eq!(
            rates(&[
                &[("Ethernet", 5_000, 5_000), ("Wi-Fi", 1_000, 1_000)],
                &[("Ethernet", 100, 100), ("Wi-Fi", 2_000, 3_000)],
            ]),
            (1_000, 2_000)
        );
        // And no time passing is no rate.
        let start = Instant::now();
        let mut prev = None;
        throughput(reading(&[("Ethernet", 0, 0)]), start, &mut prev);
        let t = throughput(reading(&[("Ethernet", 9_000, 9_000)]), start, &mut prev);
        assert_eq!((t.rx_bytes_per_sec, t.tx_bytes_per_sec), (0, 0));
    }
}
