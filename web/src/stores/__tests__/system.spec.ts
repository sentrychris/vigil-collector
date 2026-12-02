import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import {
  HISTORY_LENGTH,
  QUIET_GAPS,
  QUIET_SHORTEST_MS,
  RETRY_FIRST_MS,
  RETRY_LONGEST_MS,
  useSystemStore,
} from "../system";
import { useLoadingStore } from "../loading";
import { config } from "@/config";
import type { HttpMaker } from "@/plugins/http";
import { staticMockData } from "./mock/system-response";

describe("System Store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("patches", () => {
    const system = useSystemStore();

    expect(system.live).toBe(false);
    system.staticUpdate(staticMockData);
    expect(system.data).toEqual(staticMockData);
  });

  const reading = (cpu: number) => ({
    cpu: { usage: cpu, freq: 3200, temp: 0, cores: 16 },
    mem: { total: 32, used: 12, free: 20, percent: 37.5 },
    disk: { total: 475, used: 318, free: 157, percent: 66.9 },
    disk_io: { read_bytes_per_sec: 1000, write_bytes_per_sec: 24, read_iops: 1, write_iops: 1 },
    network: { rx_bytes_per_sec: 2048, tx_bytes_per_sec: 512 },
    uptime: "1 day, 6 hrs",
    processes: [],
  });

  it("keeps each live reading for the sparklines", () => {
    const system = useSystemStore();

    system.liveUpdate(reading(8));
    system.liveUpdate(reading(9));

    expect(system.history.cpu).toEqual([8, 9]);
    expect(system.history.mem).toEqual([37.5, 37.5]);
    // Reads and writes together.
    expect(system.history.diskIo).toEqual([1024, 1024]);
    expect(system.history.rx).toEqual([2048, 2048]);
    expect(system.history.tx).toEqual([512, 512]);
  });

  it("keeps no more than the last minute of them", () => {
    const system = useSystemStore();

    for (let i = 0; i < HISTORY_LENGTH + 5; i++) system.liveUpdate(reading(i));

    expect(system.history.cpu).toHaveLength(HISTORY_LENGTH);
    expect(system.history.cpu[0]).toBe(5);
    expect(system.history.cpu[HISTORY_LENGTH - 1]).toBe(HISTORY_LENGTH + 4);
  });

  it("keeps the graphics card's readings too, and nothing where there is no card", () => {
    const system = useSystemStore();
    const gpu = (usage: number) => ({
      name: "NVIDIA GeForce RTX 3070",
      usage,
      temp: 54,
      mem: { total: 8, used: 2, free: 6, percent: 25 },
    });

    system.liveUpdate({ ...reading(8), gpu: gpu(40) });
    system.liveUpdate({ ...reading(9), gpu: gpu(55) });
    expect(system.history.gpu).toEqual([40, 55]);
    expect(system.realtime.gpu?.name).toBe("NVIDIA GeForce RTX 3070");

    // The card goes away (or the collector has none to read).
    system.liveUpdate({ ...reading(9), gpu: null });
    expect(system.realtime.gpu).toBeNull();
    expect(system.history.gpu).toEqual([40, 55, 0]);
  });

  it("keeps each disk's reads and writes while it is listed", () => {
    const system = useSystemStore();
    const disk = (mountpoint: string, read: number) => ({
      device: mountpoint,
      mountpoint,
      fstype: "NTFS",
      total: 475,
      used: 318,
      free: 157,
      percent: 66.9,
      io: { read_bytes_per_sec: read, write_bytes_per_sec: 24, read_iops: 1, write_iops: 1 },
    });

    system.liveUpdate({ ...reading(8), disks: [disk("C:\\", 1000), disk("D:\\", 0)] });
    system.liveUpdate({ ...reading(9), disks: [disk("C:\\", 2000), disk("D:\\", 0)] });
    expect(system.history.disks).toEqual({ "C:\\": [1024, 2024], "D:\\": [24, 24] });
    expect(system.realtime.disks).toHaveLength(2);

    // D: is unplugged, then an older collector's reading lists none.
    system.liveUpdate({ ...reading(9), disks: [disk("C:\\", 0)] });
    expect(system.history.disks).toEqual({ "C:\\": [1024, 2024, 24] });
    system.liveUpdate(reading(9));
    expect(system.history.disks).toEqual({});
    expect(system.realtime.disks).toEqual([]);
  });

  it("takes a reading from an older collector, without the list by CPU", () => {
    const system = useSystemStore();

    system.liveUpdate(reading(8));

    expect(system.realtime.processes_by_cpu).toEqual([]);
  });

  it("drops the list by GPU when a reading comes without one", () => {
    const system = useSystemStore();
    const game = { pid: 7, username: "chris", name: "game.exe", cpu: 40, mem: 900, gpu: 82.5 };

    system.liveUpdate({ ...reading(8), processes_by_gpu: [game] });
    expect(system.realtime.processes_by_gpu).toEqual([game]);

    system.liveUpdate(reading(9));
    expect(system.realtime.processes_by_gpu).toEqual([]);
  });
});

/** A WebSocket the test opens, feeds and closes by hand. */
class FakeSocket {
  static made: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  onclose: (() => void) | null = null;
  closed = false;

  constructor(public url: string) {
    FakeSocket.made.push(this);
  }
  close() {
    this.closed = true;
  }

  open() {
    this.onopen?.();
  }
  send(reading: object) {
    this.onmessage?.({ data: JSON.stringify(reading) });
  }
  /** Refused, or turned away at the connection limit. */
  fail() {
    this.onerror?.();
    this.onclose?.();
  }
  /** The collector stopped, restarted or moved. */
  drop() {
    this.onclose?.();
  }
}

const latest = () => FakeSocket.made[FakeSocket.made.length - 1];

/** Lets every answer already given be acted on. */
async function settle() {
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

describe("System Store's connection", () => {
  const get = vi.fn();
  const fetchMock = vi.fn();

  const frame = (uptime = "1 day, 6 hrs") => ({
    cpu: { usage: 8, freq: 3200, temp: 0, cores: 16 },
    mem: { total: 32, used: 12, free: 20, percent: 37.5 },
    disk: { total: 475, used: 318, free: 157, percent: 66.9 },
    disk_io: { read_bytes_per_sec: 0, write_bytes_per_sec: 0, read_iops: 0, write_iops: 0 },
    network: { rx_bytes_per_sec: 0, tx_bytes_per_sec: 0 },
    uptime,
    processes: [],
  });
  const worker = (id = "w1") =>
    Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ id }) });

  function store() {
    const system = useSystemStore();
    system.http = { get } as unknown as HttpMaker;
    return system;
  }

  /** Live, with the first frame in. */
  async function live() {
    const system = store();
    system.connect({ websocket: true });
    await settle();
    latest().open();
    latest().send(frame());
    expect(system.status).toBe("live");
    return system;
  }

  /** Nothing new happens a moment before ``wait`` has passed, and a new
   *  try opens a new socket when it has. */
  async function triesAgainAfter(wait: number) {
    const sockets = FakeSocket.made.length;
    await vi.advanceTimersByTimeAsync(wait - 1);
    expect(FakeSocket.made).toHaveLength(sockets);
    await vi.advanceTimersByTimeAsync(1);
    await settle();
    expect(FakeSocket.made).toHaveLength(sockets + 1);
  }

  beforeEach(() => {
    setActivePinia(createPinia());
    vi.useFakeTimers();
    FakeSocket.made = [];
    get.mockReset();
    get.mockResolvedValue({ data: staticMockData });
    fetchMock.mockReset();
    fetchMock.mockImplementation(() => worker());
    vi.stubGlobal("fetch", fetchMock);
    vi.stubGlobal("WebSocket", FakeSocket);
    vi.spyOn(console, "log").mockImplementation(() => {});
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("reads /system, then opens the feed with a worker id, and is live once frames arrive", async () => {
    const system = store();
    const loader = useLoadingStore();

    system.connect({ websocket: true });
    expect(system.status).toBe("connecting");
    await settle();

    expect(get).toHaveBeenCalledWith("system");
    expect(system.data).toEqual(staticMockData);
    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe(config.api.urls.worker);
    expect(init.method).toBe("POST");
    expect(latest().url).toBe(`${config.api.urls.websocket}?id=w1`);
    expect(loader.loaded).toBe(false);

    latest().open();
    expect(loader.message).toBe("Websocket connected, loading dashboard...");
    expect(system.status).toBe("connecting");

    latest().send(frame());
    expect(system.live).toBe(true);
    expect(system.status).toBe("live");
    expect(loader.loaded).toBe(true);
    expect(system.realtime.uptime).toBe("1 day, 6 hrs");
  });

  it("tries again after the feed is lost, waiting twice as long after each failed try", async () => {
    const system = await live();
    const loader = useLoadingStore();

    latest().drop();
    expect(system.live).toBe(false);
    expect(system.status).toBe("reconnecting");
    // The dashboard stays up, on what /system said.
    expect(loader.loaded).toBe(true);

    let wait = RETRY_FIRST_MS;
    for (const expected of [1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]) {
      expect(wait).toBe(expected);
      await triesAgainAfter(wait);
      // Each try reads /system and asks for a new worker id first.
      expect(get).toHaveBeenCalledTimes(FakeSocket.made.length);
      expect(fetchMock).toHaveBeenCalledTimes(FakeSocket.made.length);
      latest().fail();
      expect(system.status).toBe("reconnecting");
      wait = Math.min(wait * 2, RETRY_LONGEST_MS);
    }

    // Back: live again, and the next loss starts over with the shortest wait.
    await triesAgainAfter(RETRY_LONGEST_MS);
    latest().open();
    latest().send(frame());
    expect(system.status).toBe("live");
    latest().drop();
    await triesAgainAfter(RETRY_FIRST_MS);
  });

  it("goes on trying when /system or POST /worker fails, and the error overlay goes once there is data", async () => {
    const system = store();
    const loader = useLoadingStore();
    get.mockRejectedValueOnce(new Error("Network Error"));
    fetchMock
      .mockRejectedValueOnce(new TypeError("Failed to fetch"))
      .mockResolvedValueOnce({
        ok: true,
        status: 200,
        json: () => Promise.reject(new SyntaxError("Unexpected token <")),
      })
      .mockResolvedValueOnce({ ok: false, status: 503, json: () => Promise.resolve({}) });

    // Nothing to show yet: the overlay says so.
    system.connect({ websocket: true });
    await settle();
    expect(loader.loaded).toBe(false);
    expect(loader.error).toBe(true);
    expect(loader.message).toBe("Unable to reach the system monitor. Trying again...");
    expect(system.status).toBe("reconnecting");

    // /system answers but POST /worker doesn't: the snapshot is shown.
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);
    await settle();
    expect(loader.loaded).toBe(true);
    expect(loader.error).toBe(false);
    expect(system.data).toEqual(staticMockData);
    expect(system.status).toBe("reconnecting");

    // Not JSON, then refused: still trying, with no socket yet.
    await vi.advanceTimersByTimeAsync(2_000);
    await settle();
    await vi.advanceTimersByTimeAsync(4_000);
    await settle();
    expect(FakeSocket.made).toHaveLength(0);
    expect(fetchMock).toHaveBeenCalledTimes(3);

    await vi.advanceTimersByTimeAsync(8_000);
    await settle();
    latest().send(frame());
    expect(system.status).toBe("live");
  });

  /** Sends ``count`` more frames over the latest socket, ``gap`` apart. */
  async function frames(count: number, gap: number) {
    for (let i = 0; i < count; i++) {
      await vi.advanceTimersByTimeAsync(gap);
      latest().send(frame());
    }
  }

  it("takes the feed as lost when its frames stop but the socket stays open", async () => {
    const system = await live();
    const socket = latest();
    // The collector's machine sleeps or loses its network: no word, and
    // the browser doesn't see the socket close.
    await frames(3, 1_000);

    await vi.advanceTimersByTimeAsync(QUIET_SHORTEST_MS - 1);
    expect(system.status).toBe("live");
    await vi.advanceTimersByTimeAsync(1);
    expect(system.status).toBe("reconnecting");
    expect(socket.closed).toBe(true);
    expect(system.connection).toBeNull();
    expect(system.realtime.uptime).toBeNull();

    // Tried again as after any loss, and live once frames come again.
    await triesAgainAfter(RETRY_FIRST_MS);
    latest().open();
    latest().send(frame());
    expect(system.status).toBe("live");
    // A frame the quiet socket might still deliver changes nothing.
    socket.send(frame("2 days"));
    expect(FakeSocket.made).toHaveLength(2);
  });

  it("waits longer for the next frame when the collector sends them less often", async () => {
    const system = await live();
    // Nothing is waited for until two frames tell how often they come.
    await vi.advanceTimersByTimeAsync(20_000);
    latest().send(frame());
    await frames(2, 20_000);

    await vi.advanceTimersByTimeAsync(QUIET_GAPS * 20_000 - 1);
    expect(system.status).toBe("live");
    await vi.advanceTimersByTimeAsync(1);
    expect(system.status).toBe("reconnecting");
  });

  it("waits as long as the longest of the latest gaps between frames", async () => {
    const system = await live();
    // One frame held up, then one hard on its heels.
    await frames(1, 5_000);
    await frames(1, 9_000);
    await frames(1, 10);

    await vi.advanceTimersByTimeAsync(QUIET_GAPS * 9_000 - 1);
    expect(system.status).toBe("live");
    await vi.advanceTimersByTimeAsync(1);
    expect(system.status).toBe("reconnecting");
  });

  it("tries again when the feed opens but sends nothing", async () => {
    const system = store();
    system.connect({ websocket: true });
    await settle();
    latest().open();

    await vi.advanceTimersByTimeAsync(QUIET_SHORTEST_MS - 1);
    expect(latest().closed).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(latest().closed).toBe(true);
    expect(system.status).toBe("reconnecting");
    // The /system snapshot is shown meanwhile, as after a close.
    expect(useLoadingStore().loaded).toBe(true);
    await triesAgainAfter(RETRY_FIRST_MS);
  });

  it("learns afresh how often frames come once the collector sends them less often", async () => {
    const system = await live();
    await frames(3, 1_000);

    // The push interval becomes a minute: the feed seems quiet once...
    await vi.advanceTimersByTimeAsync(QUIET_SHORTEST_MS);
    expect(system.status).toBe("reconnecting");
    await triesAgainAfter(RETRY_FIRST_MS);
    latest().open();
    latest().send(frame());
    // ...and once more, waiting on the gaps the last socket saw...
    await vi.advanceTimersByTimeAsync(QUIET_SHORTEST_MS);
    expect(system.status).toBe("reconnecting");
    await triesAgainAfter(RETRY_FIRST_MS);
    latest().open();
    latest().send(frame());

    // ...then waits for its second frame to tell how often they come.
    await frames(1, 60_000);
    expect(system.status).toBe("live");
    await vi.advanceTimersByTimeAsync(QUIET_GAPS * 60_000 - 1);
    expect(system.status).toBe("live");
    expect(FakeSocket.made).toHaveLength(3);
  });

  it("waits for no frame once switched to static or stopped", async () => {
    const system = await live();
    await frames(3, 1_000);
    system.toggle();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(system.status).toBe("static");

    system.toggle();
    await settle();
    latest().open();
    await frames(3, 1_000);
    system.stop();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(system.overdue).toBeNull();
    expect(FakeSocket.made).toHaveLength(2);
  });

  it("stops trying once switched to static", async () => {
    const system = await live();
    latest().drop();
    expect(system.retry).not.toBeNull();

    system.toggle();
    await settle();
    expect(system.connectionType).toBe("http");
    expect(system.status).toBe("static");
    expect(system.retry).toBeNull();

    await vi.advanceTimersByTimeAsync(60_000);
    expect(FakeSocket.made).toHaveLength(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    // The live try's read, static mode's own, and one every 30 s since.
    expect(get).toHaveBeenCalledTimes(4);
  });

  it("closes the feed when switched to static, and its uptime no longer hides /system's", async () => {
    const system = await live();
    const socket = latest();
    expect(system.realtime.uptime).toBe("1 day, 6 hrs");

    system.toggle();
    expect(socket.closed).toBe(true);
    expect(system.live).toBe(false);
    expect(system.connection).toBeNull();
    expect(system.realtime.uptime).toBeNull();

    // A frame the old socket might still deliver changes nothing.
    socket.send(frame("2 days"));
    expect(system.realtime.uptime).toBeNull();
  });

  it("switched to live when /system can't be read, leaves no static timer behind", async () => {
    const system = store();
    system.connect({ websocket: false });
    await settle();
    expect(system.status).toBe("static");
    expect(system.poll).not.toBeNull();

    get.mockRejectedValue(new Error("Network Error"));
    system.toggle();
    await settle();
    expect(system.poll).toBeNull();

    await vi.advanceTimersByTimeAsync(30_000);
    expect(system.connectionType).toBe("websocket");
    expect(system.status).toBe("reconnecting");
    // Static mode's one read, then the live tries at 0, 1, 3, 7 and 15 s.
    expect(get).toHaveBeenCalledTimes(6);
  });

  it("shows static mode as offline while /system can't be read, and clears the overlay when it can", async () => {
    const system = store();
    const loader = useLoadingStore();
    get.mockRejectedValueOnce(new Error("Network Error"));

    system.connect({ websocket: false });
    await settle();
    expect(system.status).toBe("offline");
    expect(loader.error).toBe(true);

    await vi.advanceTimersByTimeAsync(config.services.pollInterval);
    await settle();
    expect(system.status).toBe("static");
    expect(loader.loaded).toBe(true);
    expect(loader.error).toBe(false);
  });

  it("drops an answer that arrives for an earlier try", async () => {
    const system = store();
    let answer!: (value: unknown) => void;
    get.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));

    system.connect({ websocket: true });
    system.toggle();
    answer({ data: staticMockData });
    await settle();

    expect(fetchMock).not.toHaveBeenCalled();
    expect(FakeSocket.made).toHaveLength(0);
    expect(system.status).toBe("static");
  });

  it("does nothing when asked again for the mode already running", async () => {
    const system = await live();

    system.connect({ websocket: true });
    await settle();

    expect(get).toHaveBeenCalledTimes(1);
    expect(FakeSocket.made).toHaveLength(1);
    expect(latest().closed).toBe(false);
  });

  it("asks nothing more of the collector once stopped", async () => {
    const system = await live();
    latest().drop();

    system.stop();
    await vi.advanceTimersByTimeAsync(120_000);

    expect(system.running).toBe(false);
    expect(FakeSocket.made).toHaveLength(1);
    expect(get).toHaveBeenCalledTimes(1);
  });
});
