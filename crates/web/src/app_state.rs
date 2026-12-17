#[cfg(feature = "server")]
use std::sync::{Arc, OnceLock};

#[cfg(feature = "server")]
use ideapot_application::ports::{
    acquisition::AcquisitionPort,
    ai_session::{AiSessionReadPort, ModelPort},
    determinism::{ClockPort, IdPort},
    identity::IdentityPort,
    ledger::{LedgerReaderPort, LedgerWriterPort},
    render::ContentRenderPort,
    CursorTokenPort,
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
    pub cursor: Arc<dyn CursorTokenPort>,
    pub topic_commit: Option<Arc<dyn ideapot_application::CommitPort>>,
    pub topic_content: Option<Arc<dyn ideapot_application::ContentStorePort>>,
    /// Binary originals (PDF attachments); bytes are stored before commit.
    pub blob_store: Option<Arc<dyn ideapot_application::BlobStorePort>>,
    /// PDF·DOCX text extraction of registered and revised originals.
    pub extraction: Option<Arc<dyn ideapot_application::ExtractionPort>>,
    /// Online sources (epic 11); `None` in tests that fetch nothing.
    pub connector: Option<Arc<dyn ideapot_application::ConnectorFetchPort>>,
    pub topic_access: Option<Arc<dyn ideapot_application::AccessReadPort>>,
    pub topic_list: Option<Arc<dyn ideapot_application::TopicListPort>>,
    pub workbench_read: Option<Arc<dyn ideapot_application::ports::workbench::WorkbenchReadPort>>,
    pub ai_session_read: Option<Arc<dyn AiSessionReadPort>>,
    /// Keyed model data-processing approvals' read side (S-12's panel).
    pub data_processing_read: Option<Arc<dyn ideapot_application::DataProcessingReadPort>>,
    pub ai_model: Option<Arc<dyn ModelPort>>,
    pub ai_model_id: Option<String>,
    pub ai_question_limit: Option<u32>,
    pub ai_context_input_budget: Option<u32>,
    /// Runs after each stage of a private question is reported; `None` in
    /// production, the test kit's pacing in the `test-kit` build (14.1).
    pub ai_stage_hook: Option<Arc<dyn ideapot_application::StageHook>>,
    /// Server-owned callback fired after a command commits one durable event.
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

/// The ports a requested deletion's progress read and removal retry need
/// beyond [`AppState`] (8.9). A slot of its own so `AppState` keeps its shape;
/// a process that never initializes it answers those two reads `unavailable`
/// and skips the removal after a request.
#[cfg(feature = "server")]
pub struct DeletionRuntime {
    /// Removes the stored texts of a request.
    pub eraser: Arc<dyn ideapot_application::ContentEraserPort>,
    /// Removes the stored file bytes of a request, when a blob store exists.
    pub blobs: Option<Arc<dyn ideapot_application::BlobEraserPort>>,
    /// The operator's backup and provider copy statements.
    pub retention: Arc<dyn ideapot_application::RetentionTrackerPort>,
    /// The configured recovery record; `None` when none is configured.
    pub record: Option<Arc<dyn ideapot_application::RecoveryRecordPort>>,
    pub ledger: Arc<dyn LedgerReaderPort>,
    pub approvals: Arc<dyn ideapot_application::DataProcessingReadPort>,
}

#[cfg(feature = "server")]
static DELETION_RUNTIME: OnceLock<Arc<DeletionRuntime>> = OnceLock::new();

/// The deletion runtime, when the server binary initialized one.
#[cfg(feature = "server")]
pub fn deletion_runtime() -> Option<&'static Arc<DeletionRuntime>> {
    DELETION_RUNTIME.get()
}

/// Initialize the deletion runtime. Must be called at most once.
#[cfg(feature = "server")]
pub fn init_deletion_runtime(runtime: DeletionRuntime) {
    if DELETION_RUNTIME.set(Arc::new(runtime)).is_err() {
        eprintln!("warning: init_deletion_runtime called more than once; second runtime discarded");
    }
}

/// Initialize the application state. Must be called exactly once.
#[cfg(feature = "server")]
pub fn init_app_state(state: AppState) {
    if STATE.set(Arc::new(state)).is_err() {
        eprintln!("warning: init_app_state called more than once; second state discarded");
    }
}
