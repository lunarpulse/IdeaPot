//! IdeaPot domain — pure deterministic logic. Dependencies: `kernel` only.
//!
//! Pattern-0 enforcement: clippy.toml forbids I/O types; crate-level denials below
//! forbid unwrap/expect/panic/todo/unimplemented/unreachable.

#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::todo)]
#![deny(clippy::unimplemented)]
#![deny(clippy::unreachable)]

pub use ideapot_kernel;

// TRACER — replaced by real reference aggregate in Story 1.2

/// Domain error — pure, no I/O.
#[derive(Debug)]
pub enum DomainError {
    /// The command is invalid for the current aggregate state.
    InvalidCommand(String),
}

impl core::fmt::Display for DomainError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidCommand(msg) => write!(f, "invalid command: {msg}"),
        }
    }
}

impl std::error::Error for DomainError {}

/// Domain event produced by `decide`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainEvent {
    // TRACER — replaced by real reference aggregate in Story 1.2
    PingPonged { tag: String },
}

// TRACER — replaced by real reference aggregate in Story 1.2
/// Ping command for the tracer.
#[derive(Debug, Clone)]
pub struct PingCommand {
    pub tag: String,
}

/// Pure decision function: `decide(command) -> Result<Vec<Event>, DomainError>`.
/// No I/O, no mutation — Pattern 0.
pub fn decide_ping(cmd: &PingCommand) -> Result<Vec<DomainEvent>, DomainError> {
    if cmd.tag.is_empty() {
        return Err(DomainError::InvalidCommand(
            "ping tag must not be empty".into(),
        ));
    }
    Ok(vec![DomainEvent::PingPonged {
        tag: cmd.tag.clone(),
    }])
}

// TRACER — replaced by real reference aggregate in Story 1.2
/// Ping aggregate state (trivial for the tracer).
#[derive(Debug, Default)]
pub struct PingState {
    pub pong_count: u64,
}

// TRACER — replaced by real reference aggregate in Story 1.2
/// Pure evolve (fold) function: apply events to state.
pub fn evolve_ping(state: &mut PingState, event: &DomainEvent) {
    match event {
        DomainEvent::PingPonged { .. } => {
            state.pong_count += 1;
        }
    }
}
