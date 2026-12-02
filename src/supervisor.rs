//! Runs the public server and lets it be stopped, started, restarted and
//! moved to another address or port without ending the process.
//!
//! ``main`` used to be a straight line: bind, serve until told to stop,
//! exit (and, for a restart, start a new copy of the program). Vigil's
//! windows live in this process, so a restart can no longer be a new one.
//! The supervisor owns everything that can change while Vigil runs:
//!
//! - the public listener, which is closed and opened again by the tray
//!   menu and Settings;
//! - the sampler, which keeps ticking throughout (the windows still show
//!   live data while the public server is stopped);
//! - the settings that apply live: the connection cap, the tick rate and
//!   the log level.
//!
//! It takes ``Command``s from the tray menu and the control API, and
//! publishes a ``Status`` both of them show.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{Notify, oneshot, watch};
use tokio::task::JoinHandle;

use crate::config::{self, Settings};
use crate::sampler::{CachedJson, Sampler};
use crate::server::{self, Serve};

/// How a command's sender hears whether it worked. The error is a
/// sentence fit to show in Settings.
pub type Reply = oneshot::Sender<Result<(), String>>;

pub enum Command {
    /// Open the public listener, if it is closed.
    Start(Option<Reply>),
    /// Close the public listener. Connected dashboards are told the
    /// server is going away.
    Stop(Option<Reply>),
    /// Stop, read the settings file again, and start.
    Restart(Option<Reply>),
    /// Use these settings from now on. ``address_set`` and ``port_set``
    /// say that the sender chose that value on purpose, which ends a
    /// ``--address`` or ``--port`` override for this run. A port chosen
    /// also ends the free-port search (see ``Supervisor::apply``).
    Apply {
        settings: Box<Settings>,
        address_set: bool,
        port_set: bool,
        reply: Reply,
    },
    /// Stop everything and exit.
    Quit,
}

/// What the tray menu and Settings show about the public server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    pub serving: bool,
    /// The address being listened on, such as ``0.0.0.0:4500``.
    pub listen: Option<String>,
    /// Where a browser on this computer reaches it.
    pub url: Option<String>,
    /// The address and port a start would use.
    pub address: String,
    pub port: u16,
    /// That value came from ``--address`` / ``--port`` rather than the
    /// settings file.
    pub address_from_cli: bool,
    pub port_from_cli: bool,
    /// Why the server isn't running, when that wasn't asked for.
    pub error: Option<String>,
}

/// How long a stop waits for requests in flight before closing them.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

struct Running {
    addr: SocketAddr,
    shutdown: Arc<Notify>,
    task: JoinHandle<anyhow::Result<()>>,
}

pub struct Supervisor {
    settings: Settings,
    cli_address: Option<String>,
    cli_port: Option<u16>,
    /// A taken port may be swapped for the next free one (Windows,
    /// double-clicked, until a port is chosen in Settings).
    search: bool,
    /// Whether the process outlives a server that stops by itself. It does
    /// when something can start the server again: the tray menu, or
    /// Settings through the private listener's control API (``main`` says
    /// so with ``stay_up``). Otherwise such a stop ends the process with
    /// an error, so whatever started it (systemd, launchd) can notice.
    stays_up: bool,
    sampler: Sampler,
    push_interval_ms: Arc<AtomicU64>,
    max_ws: Arc<AtomicUsize>,
    active_ws: Arc<AtomicUsize>,
    running: Option<Running>,
    last_error: Option<String>,
    status: watch::Sender<Status>,
}

impl Supervisor {
    /// ``cli_address`` and ``cli_port`` are the command line's overrides
    /// of the settings file. The sampler is created here and started by
    /// ``start_sampler``.
    pub fn new(
        settings: Settings,
        cli_address: Option<String>,
        cli_port: Option<u16>,
        search: bool,
        active_ws: Arc<AtomicUsize>,
    ) -> Self {
        let sampler = Sampler::new(settings.ws_push_interval);
        let push_interval_ms = Arc::new(AtomicU64::new(sampler.interval().as_millis() as u64));
        let max_ws = Arc::new(AtomicUsize::new(settings.max_ws_connections));
        let (status, _) = watch::channel(Status::default());
        let supervisor = Self {
            settings,
            cli_address,
            cli_port,
            search,
            stays_up: false,
            sampler,
            push_interval_ms,
            max_ws,
            active_ws,
            running: None,
            last_error: None,
            status,
        };
        supervisor.publish();
        supervisor
    }

    /// Keep running when the server stops by itself (see ``stays_up``).
    pub fn stay_up(&mut self) {
        self.stays_up = true;
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }

    pub fn sampler_json(&self) -> Arc<CachedJson> {
        self.sampler.json()
    }

    /// The sampler's readings as they are taken, for the compact window.
    #[cfg(windows)]
    pub fn readings(&self) -> watch::Receiver<Arc<crate::snapshot::Snapshot>> {
        self.sampler.readings()
    }

    pub fn push_interval_ms(&self) -> Arc<AtomicU64> {
        self.push_interval_ms.clone()
    }

    /// The public server's connection cap, as it stands now.
    pub fn max_ws(&self) -> Arc<AtomicUsize> {
        self.max_ws.clone()
    }

    pub fn start_sampler(&mut self) -> anyhow::Result<()> {
        self.sampler.start()
    }

    /// The address and port a start would use: the command line's, where
    /// given, else the settings file's.
    fn endpoint(&self) -> (String, u16) {
        (
            self.cli_address
                .clone()
                .unwrap_or_else(|| self.settings.address.clone()),
            self.cli_port.unwrap_or(self.settings.port_number),
        )
    }

    fn publish(&self) {
        let (address, port) = self.endpoint();
        let addr = self.running.as_ref().map(|r| r.addr);
        self.status.send_replace(Status {
            serving: addr.is_some(),
            listen: addr.map(|a| a.to_string()),
            url: addr.map(|a| format!("http://{}", server::browsable(a))),
            address,
            port,
            address_from_cli: self.cli_address.is_some(),
            port_from_cli: self.cli_port.is_some(),
            error: self.last_error.clone(),
        });
    }

    /// Opens the listening socket for the current address and port.
    pub async fn bind(&self) -> anyhow::Result<tokio::net::TcpListener> {
        let (address, port) = self.endpoint();
        let addr = server::resolve_addr(&address, port).await?;
        server::bind(addr, self.search).await
    }

    /// Starts serving on a socket from ``bind``.
    pub fn serve_on(&mut self, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
        let addr = listener.local_addr()?;
        let shutdown = Arc::new(Notify::new());
        let stop = shutdown.clone();
        let serve = Serve {
            sampler_json: self.sampler.json(),
            push_interval_ms: self.push_interval_ms.clone(),
            max_ws: self.max_ws.clone(),
            active_ws: self.active_ws.clone(),
            control: None,
        };
        // ``notify_one`` stores a permit, so a stop that lands before the
        // task first runs is not lost.
        let task = tokio::spawn(server::serve(listener, serve, async move {
            stop.notified().await;
        }));
        tracing::info!("Listening on http://{addr}");
        #[cfg(windows)]
        crate::tray::notify_listening();
        self.running = Some(Running {
            addr,
            shutdown,
            task,
        });
        self.last_error = None;
        self.publish();
        Ok(())
    }

    async fn start(&mut self) -> Result<(), String> {
        if self.running.is_some() {
            return Ok(());
        }
        let started = match self.bind().await {
            Ok(listener) => self.serve_on(listener),
            Err(e) => Err(e),
        };
        started.map_err(|e| {
            let message = sentence(&e.to_string());
            tracing::error!("{message}");
            self.last_error = Some(message.clone());
            self.publish();
            message
        })
    }

    async fn stop(&mut self) {
        let Some(mut running) = self.running.take() else {
            return;
        };
        running.shutdown.notify_one();
        match tokio::time::timeout(STOP_TIMEOUT, &mut running.task).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(e))) => tracing::warn!("The server stopped with an error: {e}"),
            Ok(Err(e)) => tracing::warn!("The server task failed: {e}"),
            Err(_) => {
                // Requests still open after the wait are closed, which
                // also frees the port for the next start.
                running.task.abort();
                let _ = running.task.await;
                tracing::debug!("stop: closed connections that were still open");
            }
        }
        tracing::info!("Stopped listening on http://{}", running.addr);
        self.publish();
    }

    /// Stop, read the settings file again, start: what the tray's Restart
    /// has always done, without a new process.
    async fn restart(&mut self) -> Result<(), String> {
        tracing::info!("Restarting");
        self.stop().await;
        self.adopt(config::read_settings());
        self.start().await
    }

    /// Takes on the settings that apply without touching the listener.
    fn adopt(&mut self, settings: Settings) {
        self.max_ws
            .store(settings.max_ws_connections, Ordering::Release);
        self.sampler.set_interval(settings.ws_push_interval);
        self.push_interval_ms.store(
            self.sampler.interval().as_millis() as u64,
            Ordering::Release,
        );
        crate::log::apply(&settings.log_level, settings.logging_enabled);
        self.settings = settings;
    }

    /// Uses ``new`` from now on. If the address or port changes while
    /// serving, the listener moves: a new port is opened before the old
    /// one is closed, so a port that can't be used leaves the server as
    /// it was and the error comes back to the sender. Nothing changes
    /// then, not even the overrides or the free-port search.
    ///
    /// Free-port search may have moved the server on from the port
    /// configured (4501 for 4500, say). A port chosen on purpose
    /// (``port_set``) is the one listened on from then on, even the
    /// configured one again, and it ends the search. Otherwise the server
    /// keeps the port it found: a new address alone moves it there.
    async fn apply(
        &mut self,
        new: Settings,
        address_set: bool,
        port_set: bool,
    ) -> Result<(), String> {
        let before = self.endpoint();
        let cli = (self.cli_address.clone(), self.cli_port);
        if address_set {
            self.cli_address = None;
        }
        if port_set {
            self.cli_port = None;
        }
        let target = (
            self.cli_address
                .clone()
                .unwrap_or_else(|| new.address.clone()),
            self.cli_port.unwrap_or(new.port_number),
        );

        // The port to listen on: the one asked for when it was chosen or
        // its setting changed, else the one in use.
        let in_use = self.running.as_ref().map(|r| r.addr.port());
        let port = match in_use {
            Some(in_use) if !port_set && target.1 == before.1 => in_use,
            _ => target.1,
        };
        let moves = target.0 != before.0 || port != in_use.unwrap_or(before.1);
        if moves && let Err(e) = self.move_to(&target.0, port).await {
            (self.cli_address, self.cli_port) = cli;
            self.publish();
            return Err(sentence(&e.to_string()));
        }
        if port_set {
            self.search = false;
        }
        self.adopt(new);
        self.publish();
        Ok(())
    }

    /// Moves a running server to ``address:port``, unless it is there
    /// already (``localhost`` for ``127.0.0.1``, say). When not serving it
    /// only checks that the address means something.
    async fn move_to(&mut self, address: &str, port: u16) -> anyhow::Result<()> {
        let addr = server::resolve_addr(address, port).await?;
        let Some(old) = self.running.as_ref().map(|r| r.addr) else {
            return Ok(());
        };
        if addr == old {
            return Ok(());
        }
        if addr.port() != old.port() {
            let listener = server::bind(addr, false).await?;
            self.stop().await;
            return self.serve_on(listener);
        }
        // Same port on another address: the old socket has to go first.
        // If the new one can't be opened, go back to the old.
        self.stop().await;
        match server::bind(addr, false).await {
            Ok(listener) => self.serve_on(listener),
            Err(e) => {
                match server::bind(old, false).await {
                    Ok(listener) => self.serve_on(listener)?,
                    Err(back) => {
                        self.last_error = Some(sentence(&back.to_string()));
                        tracing::error!("Couldn't go back to {old}: {back}");
                    }
                }
                Err(e)
            }
        }
    }

    /// Handles commands until ``Quit`` or ``signal`` (Ctrl-C, SIGTERM,
    /// sign-out). An error means the server stopped by itself and nothing
    /// is here to start it again (see ``stays_up``): ``main`` then exits
    /// with it.
    pub async fn run<S>(
        &mut self,
        commands: &mut UnboundedReceiver<Command>,
        signal: S,
    ) -> anyhow::Result<()>
    where
        S: Future<Output = ()>,
    {
        enum Event {
            Signal,
            Command(Option<Command>),
            Ended(Result<anyhow::Result<()>, tokio::task::JoinError>),
        }

        let mut signal = std::pin::pin!(signal);
        // Whether anything can still send commands. Without a tray or a
        // private listener nothing ever could: ``main`` has dropped every
        // sender before the run starts.
        let mut commands_open = true;
        loop {
            let event = {
                let ended = async {
                    match self.running.as_mut() {
                        Some(running) => (&mut running.task).await,
                        None => std::future::pending().await,
                    }
                };
                tokio::select! {
                    _ = &mut signal => Event::Signal,
                    command = commands.recv(), if commands_open => Event::Command(command),
                    result = ended => Event::Ended(result),
                }
            };
            match event {
                Event::Signal | Event::Command(Some(Command::Quit)) => return Ok(()),
                // No more commands: from here a signal ends the run, and so
                // does the server stopping by itself unless ``stays_up``.
                Event::Command(None) => commands_open = false,
                Event::Command(Some(Command::Start(reply))) => {
                    answer(reply, self.start().await);
                }
                Event::Command(Some(Command::Stop(reply))) => {
                    self.stop().await;
                    answer(reply, Ok(()));
                }
                Event::Command(Some(Command::Restart(reply))) => {
                    answer(reply, self.restart().await);
                }
                Event::Command(Some(Command::Apply {
                    settings,
                    address_set,
                    port_set,
                    reply,
                })) => {
                    let result = self.apply(*settings, address_set, port_set).await;
                    answer(Some(reply), result);
                }
                Event::Ended(result) => {
                    self.running = None;
                    let error = match result {
                        Ok(Ok(())) => anyhow::anyhow!("the server stopped by itself"),
                        Ok(Err(e)) => e,
                        Err(e) => anyhow::anyhow!("the server task failed: {e}"),
                    };
                    if !self.stays_up {
                        return Err(error);
                    }
                    let message = sentence(&error.to_string());
                    tracing::error!("{message}");
                    self.last_error = Some(message);
                    self.publish();
                }
            }
        }
    }

    /// Stops the server and the sampler, before the process exits.
    pub async fn shutdown(&mut self) {
        tracing::info!("Shutting down gracefully...");
        self.stop().await;
        self.sampler.stop();
    }
}

fn answer(reply: Option<Reply>, result: Result<(), String>) {
    if let Some(reply) = reply {
        let _ = reply.send(result);
    }
}

/// An error message as a sentence for Settings: capitalised,
/// with a full stop.
fn sentence(message: &str) -> String {
    let mut chars = message.trim().chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out: String = first.to_uppercase().chain(chars).collect();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    /// A port nothing is listening on. Another program could take it
    /// between this call and its use; the tests accept that small chance.
    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn settings(port: u16) -> Settings {
        // The server's probe client needs a TLS provider, as in ``main``.
        let _ = rustls::crypto::ring::default_provider().install_default();
        Settings {
            address: "127.0.0.1".into(),
            port_number: port,
            logging_enabled: false,
            ..Settings::default()
        }
    }

    fn supervisor(port: u16) -> Supervisor {
        let mut s = Supervisor::new(
            settings(port),
            None,
            None,
            false,
            Arc::new(AtomicUsize::new(0)),
        );
        s.stay_up();
        s
    }

    /// A port another program has taken, held until the listener is
    /// dropped. It is below the ranges systems hand out for port 0
    /// (``free_port``), so the ports after it, where a search moves on to,
    /// aren't ones the other tests are likely to be given meanwhile.
    fn taken_port() -> (std::net::TcpListener, u16) {
        use std::hash::{BuildHasher, Hasher};
        let seed = std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish();
        for i in 0..1000 {
            let port = 20_000 + (seed.wrapping_add(i * 37) % 10_000) as u16;
            if let Ok(taken) = std::net::TcpListener::bind(("127.0.0.1", port)) {
                return (taken, port);
            }
        }
        panic!("no port free to take");
    }

    /// As a double-clicked copy on Windows has it: a taken port moves the
    /// server on to the next free one.
    fn searching(port: u16) -> Supervisor {
        let mut s = Supervisor::new(
            settings(port),
            None,
            None,
            true,
            Arc::new(AtomicUsize::new(0)),
        );
        s.stay_up();
        s
    }

    async fn reachable(port: u16) -> bool {
        tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
    }

    /// Where the server listens now.
    fn listening(s: &Supervisor) -> SocketAddr {
        s.running.as_ref().expect("serving").addr
    }

    /// What tells the server that is running now to stop, which is new
    /// for every start: the same one means the server wasn't restarted.
    fn this_run(s: &Supervisor) -> Arc<Notify> {
        s.running.as_ref().expect("serving").shutdown.clone()
    }

    /// Ends the server task as if it had stopped by itself: the
    /// supervisor didn't ask for it.
    fn end_by_itself(s: &Supervisor) {
        this_run(s).notify_one();
    }

    /// Runs ``s`` until it returns, or fails the test after a while.
    async fn run_to_end(
        s: &mut Supervisor,
        commands: &mut mpsc::UnboundedReceiver<Command>,
    ) -> anyhow::Result<()> {
        tokio::time::timeout(
            Duration::from_secs(20),
            s.run(commands, std::future::pending()),
        )
        .await
        .expect("the run ended")
    }

    #[test]
    fn errors_read_as_sentences() {
        assert_eq!(sentence("could not listen"), "Could not listen.");
        assert_eq!(sentence("Already fine."), "Already fine.");
        assert_eq!(sentence("  "), "");
    }

    #[tokio::test]
    async fn stops_and_starts_on_the_same_port() {
        let port = free_port();
        let mut s = supervisor(port);
        s.start().await.unwrap();
        assert!(reachable(port).await);
        let status = s.status().borrow().clone();
        assert!(status.serving);
        assert_eq!(
            status.url.as_deref(),
            Some(&*format!("http://127.0.0.1:{port}"))
        );

        s.stop().await;
        assert!(!reachable(port).await);
        assert!(!s.status().borrow().serving);

        s.start().await.unwrap();
        assert!(reachable(port).await);
        s.stop().await;
    }

    #[tokio::test]
    async fn apply_moves_to_a_new_port() {
        let (old, new) = (free_port(), free_port());
        let mut s = supervisor(old);
        s.start().await.unwrap();
        s.apply(settings(new), false, true).await.unwrap();
        assert!(reachable(new).await);
        assert!(!reachable(old).await);
        assert_eq!(s.status().borrow().port, new);
        s.stop().await;
    }

    #[tokio::test]
    async fn a_taken_port_leaves_the_server_where_it_was() {
        let old = free_port();
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let taken_port = taken.local_addr().unwrap().port();
        let mut s = supervisor(old);
        s.start().await.unwrap();

        let error = s
            .apply(settings(taken_port), false, true)
            .await
            .unwrap_err();
        assert!(error.contains(&taken_port.to_string()), "{error}");
        assert!(reachable(old).await);
        let status = s.status().borrow().clone();
        assert!(status.serving);
        assert_eq!(status.port, old);
        s.stop().await;
    }

    #[tokio::test]
    async fn apply_changes_the_cap_without_moving() {
        let port = free_port();
        let mut s = supervisor(port);
        s.start().await.unwrap();
        let mut new = settings(port);
        new.max_ws_connections = 3;
        s.apply(new, false, false).await.unwrap();
        assert_eq!(s.max_ws().load(Ordering::Acquire), 3);
        assert!(reachable(port).await);
        s.stop().await;
    }

    #[tokio::test]
    async fn a_command_line_port_holds_until_one_is_chosen() {
        let (file, cli, chosen) = (free_port(), free_port(), free_port());
        let mut s = Supervisor::new(
            settings(file),
            None,
            Some(cli),
            false,
            Arc::new(AtomicUsize::new(0)),
        );
        s.start().await.unwrap();
        assert!(reachable(cli).await);
        assert!(s.status().borrow().port_from_cli);

        // Saving something else keeps the command line's port.
        let mut other = settings(file);
        other.max_ws_connections = 5;
        s.apply(other, false, false).await.unwrap();
        assert!(reachable(cli).await);

        // Choosing a port ends the override.
        s.apply(settings(chosen), false, true).await.unwrap();
        assert!(reachable(chosen).await);
        assert!(!reachable(cli).await);
        assert!(!s.status().borrow().port_from_cli);
        s.stop().await;
    }

    #[tokio::test]
    async fn run_answers_commands_until_quit() {
        let port = free_port();
        let mut s = supervisor(port);
        s.start().await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();

        let (reply, stopped) = oneshot::channel();
        tx.send(Command::Stop(Some(reply))).unwrap();
        let (reply, started) = oneshot::channel();
        tx.send(Command::Start(Some(reply))).unwrap();
        tx.send(Command::Quit).unwrap();

        s.run(&mut rx, std::future::pending()).await.unwrap();
        assert_eq!(stopped.await.unwrap(), Ok(()));
        assert_eq!(started.await.unwrap(), Ok(()));
        assert!(reachable(port).await);
        s.shutdown().await;
        assert!(!reachable(port).await);
    }

    #[tokio::test]
    async fn a_server_that_stops_by_itself_ends_a_run_nothing_else_can_end() {
        // As ``main`` has it with no tray and no private listener (Linux,
        // macOS, ``--foreground``): not staying up, and no sender left.
        let port = free_port();
        let mut s = Supervisor::new(
            settings(port),
            None,
            None,
            false,
            Arc::new(AtomicUsize::new(0)),
        );
        s.start().await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        drop(tx);

        end_by_itself(&s);
        let error = run_to_end(&mut s, &mut rx).await.unwrap_err();
        assert!(error.to_string().contains("stopped by itself"), "{error}");
    }

    #[tokio::test]
    async fn with_a_way_to_start_it_again_the_run_outlives_the_server() {
        let port = free_port();
        let mut s = supervisor(port);
        s.start().await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut status = s.status();

        end_by_itself(&s);
        let quit_once_stopped = async {
            while status.borrow_and_update().serving {
                status.changed().await.unwrap();
            }
            tx.send(Command::Quit).unwrap();
        };
        let (ran, ()) = tokio::join!(run_to_end(&mut s, &mut rx), quit_once_stopped);
        ran.unwrap();
        let status = s.status().borrow().clone();
        assert!(!status.serving);
        assert!(status.error.is_some());
    }

    #[tokio::test]
    async fn choosing_the_configured_port_moves_a_searching_copy_back_to_it() {
        let (taken, configured) = taken_port();
        let mut s = searching(configured);
        s.start().await.unwrap();
        let moved = listening(&s).port();
        assert_ne!(moved, configured);
        assert_eq!(s.status().borrow().port, configured);

        // Still taken: refused, and nothing changes.
        let error = s
            .apply(settings(configured), false, true)
            .await
            .unwrap_err();
        assert!(error.contains(&configured.to_string()), "{error}");
        assert_eq!(listening(&s).port(), moved);
        assert!(s.search);

        drop(taken);
        s.apply(settings(configured), false, true).await.unwrap();
        assert!(reachable(configured).await);
        assert!(!reachable(moved).await);
        assert!(!s.search);
        s.stop().await;
    }

    #[tokio::test]
    async fn choosing_the_port_in_use_keeps_the_server_running_there() {
        let (_taken, configured) = taken_port();
        let mut s = searching(configured);
        s.start().await.unwrap();
        let moved = listening(&s).port();
        let run = this_run(&s);

        s.apply(settings(moved), false, true).await.unwrap();
        assert!(Arc::ptr_eq(&this_run(&s), &run));
        assert!(!s.search);
        assert_eq!(s.status().borrow().port, moved);
        s.stop().await;
    }

    #[tokio::test]
    async fn a_new_address_keeps_the_port_the_search_found() {
        if std::net::TcpListener::bind("[::1]:0").is_err() {
            // No IPv6 loopback here to move to.
            return;
        }
        let (_taken, configured) = taken_port();
        let mut s = searching(configured);
        s.start().await.unwrap();
        let moved = listening(&s).port();

        let mut new = settings(configured);
        new.address = "::1".into();
        s.apply(new, true, false).await.unwrap();
        let listening = listening(&s);
        assert_eq!(listening.port(), moved);
        assert!(listening.ip().is_ipv6());
        // No port was chosen, so the search goes on.
        assert!(s.search);
        assert_eq!(s.status().borrow().port, configured);
        s.stop().await;
    }

    #[tokio::test]
    async fn the_same_address_by_another_name_leaves_the_server_running() {
        let port = free_port();
        let mut s = supervisor(port);
        s.start().await.unwrap();
        let run = this_run(&s);

        let mut new = settings(port);
        new.address = "localhost".into();
        s.apply(new, true, false).await.unwrap();
        assert!(Arc::ptr_eq(&this_run(&s), &run));
        assert_eq!(s.status().borrow().address, "localhost");
        s.stop().await;
    }
}
