//! The error a server function answers a refusal with, as a test compares it:
//! the code's name as the message and the versioned code with its typed
//! arguments as the payload `data`. A different code, or the same code with
//! other arguments, renders differently.

use dioxus::prelude::ServerFnError;
use ideapot_wire::{refusal_details, refusal_token, MessageCodeWire};

/// The rendering of the refusal `code`.
pub fn refusal(code: MessageCodeWire) -> String {
    ServerFnError::ServerError {
        message: refusal_token(code),
        code: 500,
        details: Some(refusal_details(code)),
    }
    .to_string()
}
