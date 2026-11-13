//! The one marker the application sets on the document once its client is
//! running: `data-client-ready="true"` on `<html>`. Server rendering never sets
//! it (an effect runs only in the browser after hydration), so a test can wait
//! for it before asserting that something did not happen on the client. It
//! carries no content and is not part of any screen.

use dioxus::prelude::*;

/// Sets the marker from a client-only effect at the application root.
pub(crate) fn use_client_ready_marker() {
    use_effect(|| {
        let _ =
            document::eval("document.documentElement.setAttribute('data-client-ready', 'true');");
    });
}
