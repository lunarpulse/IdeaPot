//! Who is signed in, as the server tells the HTML render. The server's
//! authentication layer reads the handle from the account store for the
//! session's account; the web render shows it. The type carries no account id,
//! session token or credential.

use serde::{Deserialize, Serialize};

/// A request that carries a valid session. `handle` is `None` when the account
/// store could not name the account; the shell then shows a handle-less
/// "signed in" state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedInWire {
    pub handle: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signed_in_state_round_trips_with_and_without_a_handle() {
        for handle in [Some("tracer_owner".to_owned()), None] {
            let wire = SignedInWire { handle };
            let encoded = serde_json::to_string(&wire).expect("serialize");
            assert!(!encoded.contains("account"), "no account id field");
            let decoded: SignedInWire = serde_json::from_str(&encoded).expect("deserialize");
            assert_eq!(decoded, wire);
        }
    }
}
