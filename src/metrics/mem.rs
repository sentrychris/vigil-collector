use sysinfo::System;

use crate::snapshot::Mem;

use super::smbios::Modules;
use super::{bytes_to_gib, round1};

/// ``modules`` is what the firmware says is fitted, read when the
/// sampler's state was built.
pub fn collect(sys: &System, modules: &Modules) -> Mem {
    // sysinfo's `available_memory` is the analogue of psutil's `available`:
    // memory that can be handed to a process without swapping. Using it as
    // the basis for `free` and `used` keeps `used + free == total` — the
    // raw `free_memory` (``MemFree`` on Linux) leaves out reclaimable
    // cache, so it and `used` wouldn't add up to `total`.
    let total = sys.total_memory();
    let available = sys.available_memory();
    let used = total.saturating_sub(available);
    let percent = if total > 0 {
        round1(used as f64 / total as f64 * 100.0)
    } else {
        0.0
    };

    Mem {
        total: bytes_to_gib(total),
        used: bytes_to_gib(used),
        free: bytes_to_gib(available),
        percent,
        kind: modules.kind.clone(),
        manufacturer: modules.manufacturer.clone(),
    }
}
