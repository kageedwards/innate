//! The Innate Wayland compositor.

// Only the headless backend exists so far, so normal builds cannot reach most code yet.
#![cfg_attr(
    not(feature = "testing"),
    allow(
        dead_code,
        reason = "the udev and winit backends arrive with user story 1"
    )
)]

mod backend;
mod cli;
mod input;
mod ipc;
mod runtime;
mod state;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::{EventLoop, Interest, Mode, PostAction};
use clap::Parser;
use smithay::reexports::wayland_server::Display;
use smithay::wayland::socket::ListeningSocketSource;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use crate::backend::Backend;
use crate::cli::{BackendKind, Cli};
use crate::ipc::server::IpcServer;
use crate::runtime::IpcSocket;
use crate::state::{ClientState, LoopData, State};

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_logging(&cli);
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{e}");
            ExitCode::from(1)
        }
    }
}

fn init_logging(cli: &Cli) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(cli.log.as_str()));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}

fn config_path(cli: &Cli) -> Option<PathBuf> {
    if let Some(path) = &cli.config {
        return Some(path.clone());
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("innate").join("config.kdl"))
}

fn load_config(cli: &Cli) -> innate_config::Config {
    let Some(path) = config_path(cli) else {
        return innate_config::Config::default();
    };
    match innate_config::load(&path) {
        Ok(config) => config,
        Err(diagnostics) => {
            for d in &diagnostics {
                warn!(
                    "{}:{}:{}: {}",
                    d.file.display(),
                    d.line,
                    d.column,
                    d.message
                );
            }
            warn!("invalid configuration, using the built-in defaults");
            innate_config::Config::default()
        }
    }
}

fn create_backend(
    kind: BackendKind,
    cli: &Cli,
    display: &smithay::reexports::wayland_server::DisplayHandle,
) -> Result<Backend, String> {
    #[cfg(not(feature = "testing"))]
    let _ = (cli, display);
    match kind {
        #[cfg(feature = "testing")]
        BackendKind::Headless => Ok(Backend::Headless(backend::headless::HeadlessBackend::new(
            display,
            &cli.headless_outputs,
        )?)),
        BackendKind::Udev | BackendKind::Winit => {
            Err(format!("the {kind:?} backend is not available yet"))
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let kind = cli.backend.unwrap_or_else(BackendKind::from_env);
    let config = load_config(&cli);

    let mut event_loop: EventLoop<'static, LoopData> =
        EventLoop::try_new().map_err(|e| format!("cannot create the event loop: {e}"))?;
    let handle = event_loop.handle();
    let stop = event_loop.get_signal();
    let signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT])
        .map_err(|e| format!("cannot watch signals: {e}"))?;
    handle
        .insert_source(signals, move |event, _, _| {
            info!(signal = ?event.signal(), "shutting down");
            stop.stop();
        })
        .map_err(|e| format!("cannot watch signals: {e}"))?;

    let mut display: Display<State> =
        Display::new().map_err(|e| format!("cannot create the Wayland display: {e}"))?;
    let dh = display.handle();

    let backend = create_backend(kind, &cli, &dh)?;

    // The headless backend never connects to a host compositor, so WAYLAND_DISPLAY names the
    // socket it creates. The other backends pick a free name.
    let requested: Option<String> = match kind {
        #[cfg(feature = "testing")]
        BackendKind::Headless => std::env::var("WAYLAND_DISPLAY")
            .ok()
            .filter(|n| !n.is_empty()),
        _ => None,
    };
    let source = match &requested {
        Some(name) => ListeningSocketSource::with_name(name),
        None => ListeningSocketSource::new_auto(),
    }
    .map_err(|e| format!("cannot create the Wayland socket: {e}"))?;
    let display_name = source.socket_name().to_string_lossy().into_owned();

    let runtime_dir = runtime::runtime_dir().map_err(|e| e.to_string())?;
    let (ipc_socket, listener) =
        IpcSocket::bind(&runtime_dir, &display_name).map_err(|e| e.to_string())?;
    let ipc = IpcServer::new(ipc_socket, listener, &handle)
        .map_err(|e| format!("cannot start the IPC server: {e}"))?;

    handle
        .insert_source(source, |stream, _, data: &mut LoopData| {
            if let Err(e) = data
                .state
                .display_handle
                .insert_client(stream, Arc::new(ClientState::default()))
            {
                warn!(error = %e, "cannot accept Wayland client");
            }
        })
        .map_err(|e| format!("cannot listen on the Wayland socket: {e}"))?;

    let poll_fd = display
        .backend()
        .poll_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("cannot watch the Wayland display: {e}"))?;
    handle
        .insert_source(
            Generic::new(poll_fd, Interest::READ, Mode::Level),
            |_, _, data: &mut LoopData| {
                if let Err(e) = data.display.dispatch_clients(&mut data.state) {
                    warn!(error = %e, "Wayland dispatch failed");
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| format!("cannot watch the Wayland display: {e}"))?;

    let state = State::new(config, dh, handle, backend, ipc)?;
    let mut data = LoopData { state, display };

    #[cfg(feature = "testing")]
    {
        let names: Vec<String> = data
            .state
            .backend
            .outputs()
            .into_iter()
            .map(|o| o.name)
            .collect();
        for name in names {
            backend::headless::schedule_redraw(&mut data.state, &name);
        }
    }

    info!(
        wayland = %display_name,
        ipc = %data.state.ipc.socket.path.display(),
        "Innate is running"
    );
    event_loop
        .run(None, &mut data, |data| {
            if let Err(e) = data.display.flush_clients() {
                warn!(error = %e, "cannot flush Wayland clients");
            }
        })
        .map_err(|e| format!("event loop failed: {e}"))?;
    info!("exiting");
    Ok(())
}
