//! Compositor state shared by all backends.

use std::time::Instant;

use calloop::LoopHandle;
use innate_config::Config;
use smithay::delegate_compositor;
use smithay::delegate_output;
use smithay::delegate_seat;
use smithay::delegate_shm;
use smithay::input::keyboard::XkbConfig;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Display, DisplayHandle};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{CompositorClientState, CompositorHandler, CompositorState};
use smithay::wayland::output::{OutputHandler, OutputManagerState};
use smithay::wayland::shm::{ShmHandler, ShmState};

use crate::backend::Backend;
use crate::ipc::server::IpcServer;

/// Everything the event loop callbacks receive.
pub struct LoopData {
    pub state: State,
    pub display: Display<State>,
}

pub struct State {
    pub start_time: Instant,
    pub config: Config,
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, LoopData>,

    pub compositor_state: CompositorState,
    pub shm_state: ShmState,
    #[allow(dead_code, reason = "keeps the wl_output globals' manager alive")]
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<State>,
    #[allow(dead_code, reason = "input routing arrives with user story 1")]
    pub seat: Seat<State>,

    pub backend: Backend,
    pub ipc: IpcServer,
}

impl State {
    pub fn new(
        config: Config,
        display_handle: DisplayHandle,
        loop_handle: LoopHandle<'static, LoopData>,
        backend: Backend,
        ipc: IpcServer,
    ) -> Result<Self, String> {
        let compositor_state = CompositorState::new::<Self>(&display_handle);
        let shm_state = ShmState::new::<Self>(&display_handle, vec![]);
        let output_manager_state = OutputManagerState::new();
        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(&display_handle, "seat0");

        let keyboard = &config.keyboard;
        let xkb = XkbConfig {
            rules: "",
            model: &keyboard.model,
            layout: &keyboard.layout,
            variant: &keyboard.variant,
            options: (!keyboard.options.is_empty()).then(|| keyboard.options.clone()),
        };
        let delay = i32::try_from(keyboard.repeat_delay).unwrap_or(600);
        let rate = i32::try_from(keyboard.repeat_rate).unwrap_or(25);
        seat.add_keyboard(xkb, delay, rate)
            .map_err(|e| format!("cannot create the keyboard: {e}"))?;
        seat.add_pointer();

        Ok(Self {
            start_time: Instant::now(),
            config,
            display_handle,
            loop_handle,
            compositor_state,
            shm_state,
            output_manager_state,
            seat_state,
            seat,
            backend,
            ipc,
        })
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        match client.get_data::<ClientState>() {
            Some(data) => &data.compositor_state,
            // Every client is inserted with `ClientState`.
            None => unreachable!("client without ClientState"),
        }
    }

    fn commit(&mut self, _surface: &WlSurface) {}
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }
}

impl OutputHandler for State {}

delegate_compositor!(State);
delegate_shm!(State);
delegate_seat!(State);
delegate_output!(State);
