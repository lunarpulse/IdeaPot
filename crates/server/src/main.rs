use ideapot_web::app::App;
use ideapot_web::app_state::{init_app_state, AppState};

#[cfg(feature = "server")]
use ideapot_application::testkit::{
    determinism_fakes::{FakeClock, FakeId},
    fakes::make_in_memory_ledger,
    render_stub::StubContentRenderPort,
    acquisition_stub::AcquisitionStub,
};

#[cfg(feature = "server")]
use ideapot_kernel::canonical::Hash;

fn main() {
    #[cfg(feature = "server")]
    {
        let (ledger_writer, ledger_reader) = make_in_memory_ledger();
        let renderer = StubContentRenderPort::new();
        let acquisition = AcquisitionStub::with_body_and_hash("# Untitled\n\nBody.", Hash::from_bytes([0; 32]));
        let id_port = FakeId::new(1, 1);
        let clock_port = FakeClock::new(0);

        init_app_state(AppState {
            ledger_writer: Box::new(ledger_writer),
            ledger_reader: Box::new(ledger_reader),
            renderer: Box::new(renderer),
            acquisition: Box::new(acquisition),
            id_port: Box::new(id_port),
            clock_port: Box::new(clock_port),
        });
    }

    dioxus::launch(App);
}
