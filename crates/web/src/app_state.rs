#[cfg(feature = "server")]
use std::sync::{Arc, OnceLock};

#[cfg(feature = "server")]
use ideapot_application::ports::{
    acquisition::AcquisitionPort,
    determinism::{ClockPort, IdPort},
    identity::IdentityPort,
    ledger::{LedgerReaderPort, LedgerWriterPort},
    render::ContentRenderPort,
    PresenceBusPort, PresencePort,
};

/// Server-side composition root (Story 1.8).
///
/// Holds all ports that server functions need. Initialized once by the server
/// binary before `dioxus::launch`. Using `OnceLock` because the concrete adapters
/// are injected at runtime from `crates/server/src/main.rs`.
#[cfg(feature = "server")]
pub struct AppState {
    pub ledger_writer: Box<dyn LedgerWriterPort>,
    pub ledger_reader: Box<dyn LedgerReaderPort>,
    pub renderer: Box<dyn ContentRenderPort>,
    pub acquisition: Box<dyn AcquisitionPort>,
    pub id_port: Box<dyn IdPort>,
    pub clock_port: Arc<dyn ClockPort>,
    pub identity: Box<dyn IdentityPort>,
    pub presence: Arc<dyn PresencePort>,
    pub presence_bus: Arc<dyn PresenceBusPort>,
    /// Server-owned callback fired after a command commits one durable event.
    ///
    /// Receives the event store's global delivery cursor, never a per-stream
    /// version or domain event id. The web crate owns only this opaque seam;
    /// `crates/server` supplies the concrete realtime fanout.
    pub durable_doorbell: Arc<dyn Fn(u64) + Send + Sync>,
}

#[cfg(feature = "server")]
static STATE: OnceLock<Arc<AppState>> = OnceLock::new();

/// Access the initialized application state.
///
/// # Panics
///
/// Panics if `init_app_state` has not been called before the first server
/// function invocation.
#[cfg(feature = "server")]
pub fn app_state() -> &'static Arc<AppState> {
    STATE
        .get()
        .expect("app_state must be initialized before serving")
}

/// Initialize the application state. Must be called exactly once.
#[cfg(feature = "server")]
pub fn init_app_state(state: AppState) {
    if STATE.set(Arc::new(state)).is_err() {
        eprintln!("warning: init_app_state called more than once; second state discarded");
    }
}
