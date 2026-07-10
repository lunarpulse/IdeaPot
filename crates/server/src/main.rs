#[cfg(not(feature = "server"))]
use ideapot_web::app::App;
#[cfg(feature = "server")]
use ideapot_web::app_state::{init_app_state, AppState};

#[cfg(feature = "server")]
use ideapot_application::testkit::{
    acquisition_stub::AcquisitionStub,
    determinism_fakes::{FakeClock, FakeId},
    identity_stub::DevStubIdentity,
    render_stub::StubContentRenderPort,
};

#[cfg(feature = "server")]
use ideapot_adapters::pg::ledger::make_pg_ledger;
#[cfg(feature = "server")]
use ideapot_kernel::canonical::Hash;
#[cfg(feature = "server")]
use sqlx::postgres::PgPoolOptions;
#[cfg(feature = "server")]
use std::sync::Arc;

fn main() {
    #[cfg(feature = "server")]
    {
        // Production ledger is Postgres. A missing or malformed DATABASE_URL is
        // a fatal configuration error — the server never silently falls back to
        // an in-memory fake ledger. The pool is created lazily so it is not tied
        // to a transient startup runtime; the real connections are established
        // inside the serving runtime by the ledger adapters and the supervised
        // changefeed forwarder below.
        let database_url = std::env::var("DATABASE_URL")
            .expect("DATABASE_URL must be set to a PostgreSQL connection string");
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_lazy(&database_url)
            .expect("DATABASE_URL must be a valid PostgreSQL connection string");

        let (ledger_writer, ledger_reader) = make_pg_ledger(pool.clone());
        let renderer = StubContentRenderPort::new();
        let acquisition =
            AcquisitionStub::with_body_and_hash("# Untitled\n\nBody.", Hash::from_bytes([0; 32]));
        let id_port = FakeId::new(1, 1);
        let clock_port = FakeClock::new(0);

        let identity_stub = DevStubIdentity::new("member");

        let hub = Arc::new(ideapot_server::sse::SseHub::default());
        let sse_state = Arc::new(ideapot_server::sse::SseState::new(
            Arc::clone(&hub),
            Arc::new(ledger_reader.clone()),
        ));
        let durable_doorbell = {
            let hub = Arc::clone(&hub);
            Arc::new(move |cursor| {
                let _ = hub.ring(cursor);
            })
        };
        init_app_state(AppState {
            ledger_writer: Box::new(ledger_writer),
            ledger_reader: Box::new(ledger_reader),
            renderer: Box::new(renderer),
            acquisition: Box::new(acquisition),
            id_port: Box::new(id_port),
            clock_port: Box::new(clock_port),
            identity: Box::new(identity_stub),
            durable_doorbell,
        });

        dioxus::serve(move || {
            let sse_state = Arc::clone(&sse_state);
            let pool = pool.clone();
            let hub = Arc::clone(&hub);
            async move {
                // Supervised, reconnecting LISTEN/NOTIFY forwarder — started
                // exactly once per process inside the serving runtime. Transient
                // feed errors back off and reconnect forever; no single error
                // can permanently stop future reconnect attempts.
                ideapot_server::changefeed::spawn_reconnecting_forwarder(pool, hub);
                Ok(ideapot_server::app_router_with_state(sse_state))
            }
        });
    }

    #[cfg(not(feature = "server"))]
    dioxus::launch(App);
}
