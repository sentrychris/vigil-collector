import { test, expect, type Page, type WebSocketRoute } from "@playwright/test";

// A smoke test of the dashboard: the page is served by Vite (see
// playwright.config.ts) and every call it makes to the collector is
// answered here, in the browser.

/** What GET /system answers: a small Linux machine with no GPU. */
const system = {
  cpu: { usage: 11.2, temp: 56.97, freq: 1500, cores: 4 },
  mem: { total: 3.75, used: 0.5, free: 2.08, percent: 18.5 },
  disk: { total: 28.99, used: 12.35, free: 15.43, percent: 44.4 },
  disks: [
    {
      device: "/dev/root",
      mountpoint: "/",
      fstype: "ext4",
      total: 28.99,
      used: 12.35,
      free: 15.43,
      percent: 44.4,
    },
  ],
  network: { rx_bytes_per_sec: 0, tx_bytes_per_sec: 0 },
  disk_io: { read_bytes_per_sec: 0, write_bytes_per_sec: 0, read_iops: 0, write_iops: 0 },
  platform: {
    distro: "Raspbian GNU/Linux 11 (bullseye)",
    kernel: "5.15.61-v7l+",
    uptime: "4 days, 19 hours, 42 minutes, 46 seconds",
  },
  user: "www-data",
  processes: [
    { pid: 634, username: "root", name: "Xorg", mem: 69.68, cpu: 1.5 },
    { pid: 16830, username: "pi", name: "lxterminal", mem: 28.3, cpu: 0.2 },
  ],
  processes_metric: "pss",
};

/** One reading of the live feed, as /connect sends one a second. */
const reading = (cpu: number) => ({
  cpu: { usage: cpu, temp: 57, freq: 1500, cores: 4 },
  gpu: null,
  mem: system.mem,
  disk: system.disk,
  disks: system.disks,
  disk_io: { read_bytes_per_sec: 4096, write_bytes_per_sec: 1024, read_iops: 3, write_iops: 1 },
  network: { rx_bytes_per_sec: 2048, tx_bytes_per_sec: 512 },
  uptime: "1 day, 6 hrs",
  processes: system.processes,
  processes_by_cpu: system.processes,
  processes_metric: "pss",
});

/** What GET /probes answers. */
const probes = {
  probes: [
    {
      name: "nginx",
      url: "http://127.0.0.1:80",
      ok: true,
      status_code: 200,
      latency_ms: 12,
      error: null,
    },
  ],
};

const timers = new Set<ReturnType<typeof setInterval>>();

/** Sends a reading now and one a second while the page keeps the socket. */
function stream(socket: WebSocketRoute) {
  let cpu = 10;
  const send = () => {
    try {
      socket.send(JSON.stringify(reading(cpu++ % 100)));
    } catch {
      clearInterval(timer);
    }
  };
  const timer = setInterval(send, 1000);
  timers.add(timer);
  socket.onClose(() => clearInterval(timer));
  send();
}

/**
 * Sends three readings a second apart, then nothing, and keeps the socket
 * open, as when the collector's machine sleeps or loses its network.
 */
function fallsQuiet(socket: WebSocketRoute) {
  let sent = 0;
  const send = () => {
    socket.send(JSON.stringify(reading(10 + sent)));
    if (++sent === 3) clearInterval(timer);
  };
  const timer = setInterval(send, 1000);
  timers.add(timer);
  send();
}

/**
 * Answers the page's calls to the collector: /system, /probes, /worker
 * and the /connect feed, which ``feed`` is handed (with how many sockets
 * came before it). /control answers 404, as on the public server.
 */
async function collector(page: Page, feed: (socket: WebSocketRoute, before: number) => void) {
  const calls = { system: 0, worker: 0, sockets: 0 };
  await page.route(
    (url) => url.pathname === "/system",
    (route) => {
      calls.system++;
      return route.fulfill({ json: system });
    },
  );
  await page.route(
    (url) => url.pathname === "/probes",
    (route) => route.fulfill({ json: probes }),
  );
  await page.route(
    (url) => url.pathname === "/worker",
    (route) => {
      calls.worker++;
      return route.fulfill({
        json: { id: `worker-${calls.worker}`, url: null, message: "Websocket connection ready" },
      });
    },
  );
  await page.route(
    (url) => url.pathname.startsWith("/control"),
    (route) => route.fulfill({ status: 404, body: "" }),
  );
  await page.routeWebSocket(
    (url) => url.pathname === "/connect",
    (socket) => feed(socket, calls.sockets++),
  );
  return calls;
}

/** The page's own errors, an unhandled rejection among them. */
function errors(page: Page) {
  const seen: string[] = [];
  page.on("pageerror", (error) => seen.push(error.message));
  return seen;
}

const chip = (page: Page) => page.locator(".status-chip");
const cards = ["Platform", "CPU", "Memory", "Disk"];
const liveCharts = ["Network Traffic", "Disk I/O", "CPU Usage", "Memory Usage"];

test.afterEach(() => {
  for (const timer of timers) clearInterval(timer);
  timers.clear();
});

test("shows the cards and the live charts", async ({ page }) => {
  const seen = errors(page);
  const calls = await collector(page, stream);

  await page.goto("/");

  await expect(chip(page)).toHaveText("LIVE");
  await expect(page.locator("#loading")).toHaveCount(0);
  await expect(page.locator(".stat-title")).toHaveText(cards);
  await expect(page.locator(".header-title")).toHaveText([
    "Service Status",
    "System Resources",
    ...liveCharts,
    "Top Processes",
    "Storage",
  ]);
  await expect(page.getByText("Raspbian GNU/Linux 11 (bullseye)")).toBeVisible();
  // The uptime comes from the feed while it is live.
  await expect(page.locator(".metric-row", { hasText: "UPTIME" })).toContainText("1 day, 6 hrs");
  await expect(page.locator(".service-name")).toHaveText(["nginx"]);
  // The readouts' arrows are drawn as icons, at the size of the text
  // beside them rather than stretched over the chart.
  await expect(page.locator(".net-readout svg")).toHaveCount(2);
  await expect(page.locator(".dio-readout svg")).toHaveCount(2);
  for (const arrow of await page.locator(".net-readout svg, .dio-readout svg").all()) {
    const box = await arrow.boundingBox();
    expect(box?.height ?? 0).toBeGreaterThan(0);
    expect(box?.height ?? 0).toBeLessThan(24);
  }
  await expect(page.locator(".gauge-svg")).toHaveCount(3);

  expect(calls.worker).toBe(1);
  expect(seen).toEqual([]);
});

test("shows the cards without the live charts in static mode", async ({ page }) => {
  const seen = errors(page);
  // The mode the navbar's switch chose last time, as the page keeps it.
  await page.addInitScript(() =>
    localStorage.setItem("system", JSON.stringify({ connectionType: "http" })),
  );
  const calls = await collector(page, stream);

  await page.goto("/");

  await expect(chip(page)).toHaveText("STATIC");
  await expect(page.locator(".stat-title")).toHaveText(cards);
  await expect(page.locator(".metric-row", { hasText: "UPTIME" })).toContainText("4 days");
  for (const title of liveCharts) {
    await expect(page.locator(".header-title", { hasText: title })).toHaveCount(0);
  }
  expect(calls.worker).toBe(0);
  expect(calls.sockets).toBe(0);
  expect(seen).toEqual([]);
});

test("reconnects on its own when the feed is lost", async ({ page }) => {
  const seen = errors(page);
  const calls = await collector(page, (socket, before) => {
    if (before > 0) return stream(socket);
    // The first one: a reading, then the collector restarts.
    socket.send(JSON.stringify(reading(10)));
    setTimeout(() => socket.close({ code: 1001, reason: "server shutting down" }), 1500);
  });

  await page.goto("/");
  await expect(chip(page)).toHaveText("LIVE");

  await expect(chip(page)).toHaveText("RECONNECTING");
  // The cards stay, on /system's answer, while the charts wait for frames.
  await expect(page.locator(".stat-title")).toHaveText(cards);
  await expect(page.locator(".metric-row", { hasText: "UPTIME" })).toContainText("4 days");

  await expect(chip(page)).toHaveText("LIVE");
  await expect(page.locator(".header-title", { hasText: "Network Traffic" })).toBeVisible();
  // A new /system read and a new worker id for the second socket.
  expect(calls.system).toBe(2);
  expect(calls.worker).toBe(2);
  expect(seen).toEqual([]);
});

test("reconnects on its own when the feed goes quiet", async ({ page }) => {
  // The page waits ten seconds for a frame before it gives up on the feed.
  test.setTimeout(45_000);
  const seen = errors(page);
  let quietClosed = false;
  const calls = await collector(page, (socket, before) => {
    if (before > 0) return stream(socket);
    socket.onClose(() => (quietClosed = true));
    fallsQuiet(socket);
  });

  await page.goto("/");
  await expect(chip(page)).toHaveText("LIVE");

  // Watched every frame: the page tries again a second later.
  await page.waitForFunction(
    () => document.querySelector(".status-chip")?.classList.contains("status-reconnecting"),
    null,
    { polling: "raf", timeout: 20_000 },
  );
  // The page closed the quiet socket itself.
  await expect.poll(() => quietClosed).toBe(true);

  await expect(chip(page)).toHaveText("LIVE");
  expect(calls.worker).toBe(2);
  expect(seen).toEqual([]);
});
