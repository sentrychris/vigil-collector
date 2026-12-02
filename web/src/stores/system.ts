import type { SystemResponse, RealtimeSystemResponse } from "@/interfaces/SystemResponse";
import type {
  ConnectionStatus,
  ConnectionTypes,
} from "@/interfaces/types/ConnectionTypes";
import type { ProcessInformation } from "@/interfaces/SystemInformation";
import type { ProcessMetric } from "@/interfaces/types/SystemTypes";
import { markRaw } from "vue";
import { defineStore } from "pinia";
import { useLoadingStore } from "./loading";
import { config } from "@/config";
import { diskThroughput, shownDisks } from "@/utilities/hardware";

/** How many readings the compact layout's sparklines keep: a minute's
 *  worth at the collector's usual one a second. */
export const HISTORY_LENGTH = 60;

/** How long the live feed waits before it is tried again, after it failed
 *  or was lost. Each failed try doubles the wait, up to the longest, and
 *  the first frame that arrives brings it back to the shortest. */
export const RETRY_FIRST_MS = 1_000;
export const RETRY_LONGEST_MS = 30_000;

/** The live feed is taken as lost when no frame has come for this many
 *  times the longest of the latest gaps between its frames, and never
 *  sooner than ``QUIET_SHORTEST_MS`` (also how long its first frame may
 *  take). A machine that sleeps, is switched off or loses its network
 *  ends the feed without a word, and a browser may not see the socket
 *  close for several minutes. */
export const QUIET_GAPS = 3;
export const QUIET_SHORTEST_MS = 10_000;

/** How many of the latest gaps between frames are weighed. */
const GAPS_WEIGHED = 3;

function remember(series: number[], value: number) {
  series.push(Number.isFinite(value) ? value : 0);
  if (series.length > HISTORY_LENGTH) series.splice(0, series.length - HISTORY_LENGTH);
}

/** While the dashboard has had no data yet, says on the loading overlay
 *  how far it has got (and takes down an error shown before). */
function progress(message: string) {
  const loader = useLoadingStore();
  if (loader.loaded) return;
  loader.toggle(false);
  loader.setMessage(message);
}

/** While the dashboard has had no data yet, says on the loading overlay
 *  that /system couldn't be read. */
function unreachable() {
  const loader = useLoadingStore();
  if (!loader.loaded) loader.setError("Unable to reach the system monitor. Trying again...");
}

/** Asks the collector for the one-time id that opens the live feed
 *  (POST /worker). Throws if there is no such answer. */
async function newWorker(): Promise<string> {
  const response = await fetch(config.api.urls.worker, {
    method: "POST",
    body: JSON.stringify({ connection: "monitor" }),
  });
  if (!response.ok) throw new Error(`POST /worker answered ${response.status}`);
  const worker = await response.json();
  if (typeof worker?.id !== "string" || worker.id === "") {
    throw new Error("POST /worker gave no worker id");
  }
  return worker.id;
}

export const useSystemStore = defineStore("system", {
  state: () => ({
    data: { disks: [] } as unknown as SystemResponse,
    realtime: <RealtimeSystemResponse>{
      cpu: {
        freq: 0,
        temp: 0,
        usage: 0,
        cores: 0,
      },
      gpu: null,
      mem: {
        total: 0,
        used: 0,
        free: 0,
        percent: 0,
      },
      disk: {
        total: 0,
        used: 0,
        free: 0,
        percent: 0,
      },
      disks: [],
      network: {
        rx_bytes_per_sec: 0,
        tx_bytes_per_sec: 0,
      },
      disk_io: {
        read_bytes_per_sec: 0,
        write_bytes_per_sec: 0,
        read_iops: 0,
        write_iops: 0,
      },
      uptime: null,
      processes: [],
      processes_by_cpu: [],
      processes_by_gpu: [],
    },
    // The last minute of live readings, oldest first, for sparklines.
    // Kept here rather than in a chart so it survives a change of view.
    history: {
      cpu: [] as number[],
      gpu: [] as number[],
      mem: [] as number[],
      diskIo: [] as number[],
      // Each shown disk's own reads and writes, by its mount point.
      disks: {} as Record<string, number[]>,
      rx: [] as number[],
      tx: [] as number[],
    },
    // The live feed's socket, while there is one.
    connection: <WebSocket | null>null,
    // The mode chosen with the navbar's switch: "websocket" (live) or
    // "http" (static). Kept in the browser, so the page opens in it again.
    connectionType: <ConnectionTypes | null>null,
    // Frames are arriving over the live feed.
    live: false,
    // The collector couldn't be reached on the last try: the live feed
    // failed or was lost and no frame has come since, or (static) the last
    // read of /system failed.
    failed: false,
    // ``connect`` has started the current mode and ``stop`` hasn't ended it.
    running: false,
    // Static mode's timer for reading /system again.
    poll: <ReturnType<typeof setInterval> | null>null,
    // The live feed's next try, while it waits for it.
    retry: <ReturnType<typeof setTimeout> | null>null,
    retryDelay: RETRY_FIRST_MS,
    // The live feed's wait for its next frame: when it runs out, the
    // feed is taken as lost.
    overdue: <ReturnType<typeof setTimeout> | null>null,
    // The latest gaps between the feed's frames, in ms, newest last: how
    // often the collector sends one, which the page isn't told.
    frameGaps: [] as number[],
    // Counts every start and stop, so that an answer arriving for an
    // earlier try, from before the mode was changed, is dropped.
    attempt: 0,
  }),
  getters: {
    /** What the navbar's chip shows. */
    status: (state): ConnectionStatus => {
      if (state.connectionType === "http") return state.failed ? "offline" : "static";
      if (state.live) return "live";
      return state.failed ? "reconnecting" : "connecting";
    },
  },
  actions: {
    /**
     * Starts the dashboard's data in the mode given, unless it is already
     * running in that mode (the dashboard asks each time it is shown).
     *
     * Live: reads /system, then opens the WebSocket feed (POST /worker,
     * then /connect?id=), and does all of that again after a wait whenever
     * the feed fails, is lost or goes quiet. Static: reads /system now and again every
     * ``config.services.pollInterval``.
     */
    connect({ websocket }: { websocket: boolean }) {
      const type: ConnectionTypes = websocket ? "websocket" : "http";
      if (this.running && this.connectionType === type) return;
      this.stop();
      this.connectionType = type;
      this.running = true;
      if (websocket) {
        void this.tryLive(this.attempt);
      } else {
        this.startPollingApi(config.services.pollInterval);
      }
    },
    /** Switches between live and static. */
    toggle() {
      this.connect({ websocket: this.connectionType !== "websocket" });
    },
    /**
     * Stops whichever mode is running: static mode's timer, the live feed
     * and any try at opening it again. Nothing more is asked of the
     * collector until ``connect`` is called.
     */
    stop() {
      this.attempt++;
      this.running = false;
      this.stopPollingApi();
      if (this.retry !== null) clearTimeout(this.retry);
      this.retry = null;
      this.retryDelay = RETRY_FIRST_MS;
      this.closeSocket();
      this.feedEnded();
      this.frameGaps = [];
      this.failed = false;
    },
    /** Static mode: reads /system now, and again every ``interval``. */
    startPollingApi(interval: number = config.services.pollInterval) {
      const attempt = this.attempt;
      void this.readStatic(attempt);
      if (this.poll === null) {
        this.poll = setInterval(() => void this.readStatic(attempt), interval);
      }
    },
    stopPollingApi() {
      if (this.poll !== null) clearInterval(this.poll);
      this.poll = null;
    },
    /** Reads /system. Null if it couldn't be read. */
    async readSystem(): Promise<SystemResponse | null> {
      try {
        const { data } = await this.http.get<SystemResponse>("system");
        return data;
      } catch {
        return null;
      }
    },
    /** One read of /system in static mode. */
    async readStatic(attempt: number) {
      const loader = useLoadingStore();
      if (!loader.loaded && !loader.error) loader.setMessage("Connecting to system monitor...");
      const data = await this.readSystem();
      if (attempt !== this.attempt) return;
      this.failed = data === null;
      if (data === null) return unreachable();
      this.staticUpdate(data);
      loader.toggle(true);
    },
    /** One try at the live feed: /system, then a worker id, then the socket. */
    async tryLive(attempt: number) {
      const loader = useLoadingStore();
      if (!loader.loaded && !loader.error) loader.setMessage("Connecting to system monitor...");
      const data = await this.readSystem();
      if (attempt !== this.attempt) return;
      if (data === null) {
        unreachable();
        return this.retryLive();
      }
      this.staticUpdate(data);

      progress("Opening websocket connection...");
      let id: string;
      try {
        id = await newWorker();
      } catch (error) {
        if (attempt !== this.attempt) return;
        console.log({ error });
        // The snapshot just read is shown while the feed is tried again.
        loader.toggle(true);
        return this.retryLive();
      }
      if (attempt !== this.attempt) return;
      this.openSocket(id);
    },
    /** Opens the live feed with the worker id given and follows it. */
    openSocket(id: string) {
      const loader = useLoadingStore();
      let socket: WebSocket;
      try {
        socket = markRaw(new WebSocket(`${config.api.urls.websocket}?id=${id}`));
      } catch (error) {
        console.log({ error });
        loader.toggle(true);
        return this.retryLive();
      }
      this.connection = socket;
      // When this socket's last frame came, once one has.
      let lastFrame: number | null = null;

      socket.onopen = () => {
        progress("Websocket connected, loading dashboard...");
        // The collector sends its first frame as soon as the feed opens.
        this.watchFeed(socket, QUIET_SHORTEST_MS, false);
      };
      socket.onmessage = (event) => {
        // Any frame, even one that can't be read, shows the link works.
        lastFrame = this.frameCame(socket, lastFrame);
        let data: RealtimeSystemResponse;
        try {
          data = JSON.parse(event.data) as RealtimeSystemResponse;
        } catch (error) {
          console.log({ error });
          return;
        }
        this.liveUpdate(data);
        if (!this.live) {
          this.live = true;
          this.failed = false;
          // Working again: the next loss starts over with the shortest wait.
          this.retryDelay = RETRY_FIRST_MS;
          loader.toggle(true);
        }
      };
      // A socket that fails (refused, or turned away at the connection
      // limit) is closed too, so the close is where both are handled.
      socket.onclose = () => {
        if (this.connection !== socket) return;
        this.connection = null;
        console.log("websocket connection closed");
        // The /system snapshot is shown until frames arrive again.
        loader.toggle(true);
        this.retryLive();
      };
    },
    /**
     * A frame came over ``socket``, the one before it at ``previous``
     * (null for its first). Notes the gap between them and waits for the
     * next frame as long as the latest gaps say is enough. Gives the time
     * this one came.
     */
    frameCame(socket: WebSocket, previous: number | null): number {
      const now = Date.now();
      if (previous !== null) {
        this.frameGaps.push(Math.max(0, now - previous));
        if (this.frameGaps.length > GAPS_WEIGHED) this.frameGaps.shift();
      }
      this.unwatchFeed();
      // How often frames come isn't known until two have (the collector
      // may send one a second or one an hour), so until then nothing is
      // waited for.
      if (this.frameGaps.length === 0) return now;
      const wait = Math.max(QUIET_SHORTEST_MS, QUIET_GAPS * Math.max(...this.frameGaps));
      // A socket's first frame waits on gaps an earlier socket saw.
      this.watchFeed(socket, wait, previous === null);
      return now;
    },
    /**
     * Takes the live feed over ``socket`` as lost if no frame comes within
     * ``wait``: it is closed and tried again. ``borrowed``: the wait came
     * from an earlier socket's gaps, which a longer push interval set
     * since may have outdated, so they are forgotten if it runs out.
     */
    watchFeed(socket: WebSocket, wait: number, borrowed: boolean) {
      this.unwatchFeed();
      this.overdue = setTimeout(() => {
        this.overdue = null;
        if (this.connection !== socket) return;
        if (borrowed) this.frameGaps = [];
        console.log("websocket feed went quiet");
        this.closeSocket();
        // As after a close: the /system snapshot is shown meanwhile.
        useLoadingStore().toggle(true);
        this.retryLive();
      }, wait);
    },
    /** Stops waiting for the live feed's next frame. */
    unwatchFeed() {
      if (this.overdue !== null) clearTimeout(this.overdue);
      this.overdue = null;
    },
    /**
     * The live feed failed or was lost: it is tried again after a wait
     * that doubles each time, up to ``RETRY_LONGEST_MS``. Each try reads
     * /system first, so the cards show its newer answers meanwhile.
     */
    retryLive() {
      this.feedEnded();
      this.failed = true;
      if (this.retry !== null) clearTimeout(this.retry);
      const delay = this.retryDelay;
      this.retryDelay = Math.min(delay * 2, RETRY_LONGEST_MS);
      const attempt = this.attempt;
      this.retry = setTimeout(() => {
        this.retry = null;
        void this.tryLive(attempt);
      }, delay);
    },
    /** The live feed has stopped giving readings. */
    feedEnded() {
      this.unwatchFeed();
      this.live = false;
      // The uptime is shown from the feed when it has one, else from
      // /system: the feed's last word mustn't hide /system's newer ones.
      this.realtime.uptime = null;
    },
    /** Closes the live feed's socket, with nothing to follow from it. */
    closeSocket() {
      const socket = this.connection;
      this.connection = null;
      if (socket === null) return;
      socket.onopen = null;
      socket.onmessage = null;
      socket.onerror = null;
      socket.onclose = null;
      socket.close();
    },
    staticUpdate(data: SystemResponse) {
      this.$patch({ data });
    },
    liveUpdate(realtime: RealtimeSystemResponse) {
      this.$patch({ realtime });
      this.realtime.processes = realtime.processes;
      this.realtime.processes_by_cpu = realtime.processes_by_cpu ?? [];
      this.realtime.processes_by_gpu = realtime.processes_by_gpu ?? [];
      this.realtime.disks = realtime.disks ?? [];
      remember(this.history.cpu, realtime.cpu?.usage);
      remember(this.history.gpu, realtime.gpu?.usage ?? 0);
      remember(this.history.mem, realtime.mem?.percent);
      remember(
        this.history.diskIo,
        (realtime.disk_io?.read_bytes_per_sec ?? 0) + (realtime.disk_io?.write_bytes_per_sec ?? 0),
      );
      // A disk keeps its line while it is listed; one that is taken away
      // loses it, and starts again if it comes back.
      const shown = shownDisks(realtime.disks);
      const disks: Record<string, number[]> = {};
      for (const disk of shown) {
        const series = this.history.disks[disk.mountpoint] ?? [];
        remember(series, diskThroughput(disk, shown, realtime.disk_io) ?? 0);
        disks[disk.mountpoint] = series;
      }
      this.history.disks = disks;
      remember(this.history.rx, realtime.network?.rx_bytes_per_sec ?? 0);
      remember(this.history.tx, realtime.network?.tx_bytes_per_sec ?? 0);
    },
    setConnectionType(type: ConnectionTypes) {
      this.connectionType = type;
    },
    seriesToColor(str: string) {
      const map = {
        mysqld: "#00758f",
        "next-server (v14.2.6)": "#d9534f",
        "php-fpm8.2": "#8892bf",
        node: "#5cb85c",
        "PM2 v5.4.2: God": "#5D3FD3",
        php: "#8892bf",
        "systemd-journald": "#f0ad4e",
        "npm start": "#5cb85c",
      };

      const colour = map[str as keyof typeof map];
      if (!colour) {
        let hash = 0;
        for (let i = 0; i < str.length; i++) {
          hash = str.charCodeAt(i) + ((hash << 5) - hash);
        }
        const hex = (hash & 0x00ffffff).toString(16).toUpperCase();
        return "#" + "00000".substring(0, 6 - hex.length) + hex;
      }

      return colour;
    },
    formatBarChartDataForSystem(series: Array<ProcessInformation>, key: ProcessMetric) {
      const response: Array<{ name: string; color: string; data: Array<number> }> = [];

      series.forEach((point) => {
        const dp = response.find((dp) => {
          return dp.name === point.name;
        });

        if (dp) {
          dp.data[0] += point.mem;
        } else {
          response.push({
            name: point.name,
            color: this.seriesToColor(point.name),
            data: [(<unknown>point[key]) as number],
          });
        }
      });

      return response;
    },
    formatPieChartDataForProcesses(series: Array<ProcessInformation>) {
      const response: Array<{ name: string; color: string; y: number }> = [];
      series.forEach((point) => {
        const dp = response.find((dp) => {
          return dp.name === point.name;
        });

        if (dp) {
          dp.y += point.mem;
        } else {
          response.push({
            name: point.name,
            color: this.seriesToColor(point.name),
            y: (<unknown>point.mem) as number,
          });
        }
      });

      return response;
    },
  },
  persist: {
    storage: localStorage,
    pick: ["connectionType"],
  },
});
