<script setup lang="ts">
/**
 * The dashboard as the full dashboard's window shows it when made narrow:
 * one tight column made to be read at a glance and to fit without
 * scrolling. See useCompactLayout for when it is shown.
 */
import { computed } from "vue";
import { useSystemStore } from "@/stores/system";
import { formatSize } from "@/utilities/format-size";
import { formatRate } from "@/utilities/format-rate";
import { mapTemperatureColor } from "@/utilities/color-map";
import { diskName, diskThroughput, gpuModel, memoryName, shownDisks } from "@/utilities/hardware";
import CompactCard from "./CompactCard.vue";
import CompactProcesses from "./CompactProcesses.vue";
import CompactServices from "./CompactServices.vue";
import SparkLine from "./SparkLine.vue";

const system = useSystemStore();

const now = computed(() => (system.live ? system.realtime : system.data));
const platform = computed(() => system.data.platform);

const platformLogo = computed(() => {
  const file = /windows/i.test(platform.value?.distro ?? "") ? "windows.png" : "linux.png";
  return `${import.meta.env.BASE_URL}images/${file}`;
});

// "1 day, 6 hrs, 6 mins, 4 secs" as "1d 6h 6m 4s".
const uptime = computed(() => {
  const text = system.realtime.uptime ?? platform.value?.uptime ?? "";
  return text
    .replace(/\s*days?/g, "d")
    .replace(/\s*hrs?/g, "h")
    .replace(/\s*mins?/g, "m")
    .replace(/\s*secs?/g, "s")
    .replace(/,/g, "");
});

const percent = (value: number | undefined, decimals: number) =>
  typeof value === "number" && Number.isFinite(value) ? value.toFixed(decimals) : "–";

const frequency = computed(() => {
  const mhz = now.value.cpu?.freq ?? 0;
  if (mhz <= 0) return null;
  return mhz >= 1000 ? `${(mhz / 1000).toFixed(2)} GHz` : `${Math.round(mhz)} MHz`;
});

// Used and total in one unit, the total's: "12.4 / 31.8 GiB".
function usage(detail: { used?: number; total?: number; free?: number } | undefined) {
  const total = formatSize(detail?.total, "GiB", 1);
  const scale = { MiB: 1 / 1024, GiB: 1, TiB: 1024 }[total.unit];
  const inTotalUnit = (gib: number | undefined) =>
    typeof gib === "number" && Number.isFinite(gib) ? (gib / scale).toFixed(1) : "–";
  return {
    used: inTotalUnit(detail?.used),
    total: total.value,
    unit: total.unit,
    free: inTotalUnit(detail?.free),
  };
}
const memory = computed(() => usage(now.value.mem));
// The graphics card, on a machine that has one the collector can read.
const gpu = computed(() => now.value.gpu ?? null);
const gpuMemory = computed(() => usage(gpu.value?.mem));

const rate = (bytes: number | undefined) => formatRate(bytes ?? 0);

// The Disk cards: one for each disk the collector lists, or one for the
// primary disk alone from a collector that lists none. Live readings
// carry the list only from newer collectors; until then it is as it was
// when the page loaded.
const disks = computed(() => {
  const live = system.live ? system.realtime.disks : undefined;
  const listed = shownDisks(live?.length ? live : system.data.disks);
  if (!listed.length) {
    const io = now.value.disk_io;
    return [
      {
        key: "",
        name: undefined,
        percent: now.value.disk?.percent,
        usage: usage(now.value.disk),
        io: rate((io?.read_bytes_per_sec ?? 0) + (io?.write_bytes_per_sec ?? 0)),
        ioTitle: "Reads and writes, all disks",
        history: system.history.diskIo,
      },
    ];
  }
  return listed.map((disk) => {
    // Nothing to say or draw for a disk whose reads and writes aren't
    // known.
    const throughput = diskThroughput(disk, listed, now.value.disk_io);
    return {
      key: disk.mountpoint,
      name: diskName(disk),
      percent: disk.percent,
      usage: usage(disk),
      io: throughput === null ? null : rate(throughput),
      ioTitle: "Reads and writes",
      history: throughput === null ? null : (system.history.disks[disk.mountpoint] ?? []),
    };
  });
});
const rx = computed(() => rate(now.value.network?.rx_bytes_per_sec));
const tx = computed(() => rate(now.value.network?.tx_bytes_per_sec));

const RX = "var(--t-cyan)";
const TX = "var(--t-rose)";
</script>

<template>
  <div class="compact-root">
    <CompactCard :title="platform?.distro || 'Platform'" tone="blue">
      <template #icon><img :src="platformLogo" alt="" /></template>
      <template #sub>
        <span class="k">Kernel</span> {{ platform?.kernel || "–" }}
      </template>
      <template #aside>
        <div class="aside-label">Uptime</div>
        <div class="aside-value">{{ uptime || "–" }}</div>
      </template>
    </CompactCard>

    <CompactCard
      title="CPU"
      :name="now.cpu?.name || undefined"
      icon="fa-solid fa-microchip"
      tone="purple"
      :value="percent(now.cpu?.usage, 1)"
      unit="%"
    >
      <template #sub>
        <template v-if="frequency">{{ frequency }} · </template>{{ now.cpu?.cores ?? "–" }} cores<template
          v-if="(now.cpu?.temp ?? 0) > 0"
        >
          ·
          <span :style="{ color: mapTemperatureColor(now.cpu.temp) }">{{ now.cpu.temp.toFixed(0) }} °C</span>
        </template>
      </template>
      <template #spark>
        <SparkLine
          :series="[{ values: system.history.cpu, color: 'var(--t-purple)' }]"
          :floor="25"
          label="CPU use over the last minute"
        />
      </template>
    </CompactCard>

    <CompactCard
      v-if="gpu"
      title="GPU"
      :name="gpuModel(gpu.name) || undefined"
      icon="fa-solid fa-gpu-card"
      tone="pink"
      :value="percent(gpu.usage, 1)"
      unit="%"
    >
      <template #sub>
        {{ gpuMemory.used }} / {{ gpuMemory.total }} {{ gpuMemory.unit }}<template v-if="gpu.temp > 0">
          ·
          <span :style="{ color: mapTemperatureColor(gpu.temp) }">{{ gpu.temp.toFixed(0) }} °C</span>
        </template>
      </template>
      <template #spark>
        <SparkLine
          :series="[{ values: system.history.gpu, color: 'var(--t-pink)' }]"
          :floor="25"
          label="GPU use over the last minute"
        />
      </template>
    </CompactCard>

    <CompactCard
      title="Memory"
      :name="memoryName(now.mem) || undefined"
      icon="fa-solid fa-memory"
      tone="amber"
      :value="percent(now.mem?.percent, 1)"
      unit="%"
      :bar="now.mem?.percent ?? 0"
    >
      <template #sub>
        {{ memory.used }} / {{ memory.total }} {{ memory.unit }} · {{ memory.free }} free
      </template>
      <template #spark>
        <SparkLine
          :series="[{ values: system.history.mem, color: 'var(--t-amber)' }]"
          :max="100"
          label="Memory use over the last minute"
        />
      </template>
    </CompactCard>

    <CompactCard
      v-for="disk in disks"
      :key="disk.key"
      title="Disk"
      :name="disk.name"
      icon="fa-solid fa-hard-drive"
      tone="green"
      :value="percent(disk.percent, 1)"
      unit="%"
      :bar="disk.percent ?? 0"
    >
      <template #sub>
        {{ disk.usage.used }} / {{ disk.usage.total }} {{ disk.usage.unit }}<template v-if="disk.io">
          ·
          <span :title="disk.ioTitle">{{ disk.io.value }} {{ disk.io.unit }}</span>
        </template>
      </template>
      <template v-if="disk.history" #spark>
        <SparkLine
          :series="[{ values: disk.history, color: 'var(--t-green)' }]"
          :floor="1024 * 1024"
          :label="`Reads and writes${disk.name ? ` of ${disk.name}` : ''} over the last minute`"
        />
      </template>
    </CompactCard>

    <CompactCard title="Network" icon="fa-solid fa-tower-broadcast" tone="cyan">
      <template #sub>
        <span :style="{ color: RX }">↓ {{ rx.value }} {{ rx.unit }}</span>
        ·
        <span :style="{ color: TX }">↑ {{ tx.value }} {{ tx.unit }}</span>
      </template>
      <template #spark>
        <SparkLine
          :series="[
            { values: system.history.tx, color: TX },
            { values: system.history.rx, color: RX },
          ]"
          :floor="64 * 1024"
          label="Network traffic in and out over the last minute"
        />
      </template>
    </CompactCard>

    <CompactServices />
    <CompactProcesses />
  </div>
</template>

<style scoped>
.compact-root {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px;
  min-width: 0;
}
.k {
  color: var(--c-dim);
}
.aside-label {
  font-family: "IBM Plex Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--c-dim);
  line-height: 1.15;
}
.aside-value {
  margin-top: 2px;
  font-family: "IBM Plex Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  color: var(--c-text);
  font-variant-numeric: tabular-nums;
  line-height: 1.15;
}
</style>

<!-- Shared by the cards and panels under this root, which are separate
     components. -->
<style>
.compact-root {
  --c-surface: var(--surface-glass);
  --c-border: rgba(15, 23, 42, 0.08);
  --c-hair: rgba(15, 23, 42, 0.07);
  --c-track: rgba(15, 23, 42, 0.09);
  --c-text: #1e293b;
  --c-muted: #64748b;
  --c-dim: #8492a6;
  --c-accent: #2563eb;
  --c-ok: #059669;
  --c-warn: #d97706;
  --c-crit: #dc2626;
  /* The accent of each card, its sparkline and its bar. On a light surface
     these are a step deeper than in the dark theme, where the same hues
     are lit up to stand out from near-black. */
  --t-blue: #3b82f6;
  --t-purple: #9a5cf0;
  --t-pink: #db3f93;
  --t-amber: #d98a0b;
  --t-green: #10a37a;
  --t-cyan: #0e9bb8;
  --t-rose: #e5486a;
  --t-red: #e0484d;
  --t-slate: #64748b;
}
body[data-theme="dark"] .compact-root {
  --c-surface: rgba(15, 23, 42, 0.6);
  --c-border: rgba(148, 163, 184, 0.14);
  --c-hair: rgba(148, 163, 184, 0.09);
  --c-track: rgba(148, 163, 184, 0.14);
  --c-text: #f1f5f9;
  --c-muted: #94a3b8;
  --c-dim: #64748b;
  --c-accent: #60a5fa;
  --c-ok: #34d399;
  --c-warn: #fbbf24;
  --c-crit: #f87171;
  --t-blue: #60a5fa;
  --t-purple: #c084fc;
  --t-pink: #f472b6;
  --t-amber: #fbbf24;
  --t-green: #34d399;
  --t-cyan: #22d3ee;
  --t-rose: #fb7185;
  --t-red: #f87171;
  --t-slate: #cbd5e1;
}

.compact-root .compact-panel {
  border-radius: 9px;
  background: var(--c-surface);
  border: 1px solid var(--c-border);
  overflow: hidden;
  min-width: 0;
}
.compact-root .panel-head {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 32px;
  padding: 0 10px;
  color: var(--c-text);
}
.compact-root .panel-icon {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 6px;
  font-size: 10px;
  color: var(--t-green);
  background: rgba(16, 185, 129, 0.15);
  box-shadow: inset 0 0 0 1px rgba(16, 185, 129, 0.25);
}
.compact-root .panel-icon.tone-red {
  color: var(--t-red);
  background: rgba(239, 68, 68, 0.15);
  box-shadow: inset 0 0 0 1px rgba(239, 68, 68, 0.25);
}
.compact-root .panel-title {
  margin: 0;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.09em;
  line-height: 1;
  text-transform: uppercase;
  color: var(--c-text);
}
.compact-root .panel-link {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 0;
  border: 0;
  background: none;
  font-size: 10.5px;
  font-weight: 600;
  color: var(--c-accent);
  cursor: pointer;
}
.compact-root .panel-link:hover { text-decoration: underline; }
.compact-root .panel-link:focus-visible {
  outline: 2px solid var(--c-accent);
  outline-offset: 2px;
  border-radius: 3px;
}
.compact-root .panel-link svg { font-size: 9px; }
</style>
