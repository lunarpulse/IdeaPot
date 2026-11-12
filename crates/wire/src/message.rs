//! Versioned message codes carried in the `data` field of the existing Dioxus
//! server-function error payload (`{message, code, data}`). The code vocabulary
//! lives here; the UI maps a code to a catalog sentence.

use serde::{Deserialize, Serialize};

use crate::WIRE_SCHEMA_VERSION;

/// Message codes a refusal can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageCodeWire {
    /// A topic read was refused: nonexistent, inaccessible or unresolvable id,
    /// deliberately indistinguishable.
    TopicUnavailable,
}

/// Refusal detail placed in the error payload `data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalWire {
    pub schema_version: u32,
    pub code: MessageCodeWire,
}

/// Error-payload `data` for a refusal with `code`.
pub fn refusal_details(code: MessageCodeWire) -> serde_json::Value {
    serde_json::to_value(RefusalWire {
        schema_version: WIRE_SCHEMA_VERSION,
        code,
    })
    .unwrap_or(serde_json::Value::Null)
}

/// Decode refusal details; a different schema version or an unknown/undecodable
/// shape yields `None`.
pub fn refusal_code(details: &serde_json::Value) -> Option<MessageCodeWire> {
    let refusal = RefusalWire::deserialize(details).ok()?;
    (refusal.schema_version == WIRE_SCHEMA_VERSION).then_some(refusal.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_have_the_exact_wire_shape() {
        let refusal = RefusalWire {
            schema_version: WIRE_SCHEMA_VERSION,
            code: MessageCodeWire::TopicUnavailable,
        };
        assert_eq!(
            serde_json::to_string(&refusal).expect("json"),
            r#"{"schema_version":1,"code":"TopicUnavailable"}"#
        );
        let expected: serde_json::Value =
            serde_json::from_str(r#"{"schema_version":1,"code":"TopicUnavailable"}"#)
                .expect("json");
        assert_eq!(refusal_details(MessageCodeWire::TopicUnavailable), expected);
    }

    #[test]
    fn code_round_trips() {
        let details = refusal_details(MessageCodeWire::TopicUnavailable);
        assert_eq!(
            refusal_code(&details),
            Some(MessageCodeWire::TopicUnavailable)
        );
    }

    #[test]
    fn unknown_code_other_version_or_shape_decode_to_none() {
        for raw in [
            r#"{"schema_version":1,"code":"SomethingNew"}"#,
            r#"{"schema_version":2,"code":"TopicUnavailable"}"#,
            r#"{"schema_version":0,"code":"TopicUnavailable"}"#,
            r#"{"code":"TopicUnavailable"}"#,
            r#""TopicUnavailable""#,
            "null",
            "[]",
        ] {
            let details: serde_json::Value = serde_json::from_str(raw).expect("json");
            assert_eq!(refusal_code(&details), None, "{raw}");
        }
    }
}
