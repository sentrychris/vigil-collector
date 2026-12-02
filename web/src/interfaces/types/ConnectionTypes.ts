export type ConnectionTypes = "http" | "websocket";

/**
 * Where the dashboard's data stands, as the navbar's chip shows it: frames
 * arriving over the live feed, the feed being opened for the first time or
 * again after it was lost, the static snapshot, or a snapshot that couldn't
 * be read again.
 */
export type ConnectionStatus = "live" | "connecting" | "reconnecting" | "static" | "offline";
