//! Stub adapter implementing CommentReferencePort — no real I/O.

use ideapot_application::ports::CommentReferencePort;
use ideapot_application::{CommentReferenceService, DomainError, RecordedDomainEvent};
use ideapot_wire::CommentWire;

/// Trivial stub adapter that delegates to the application reference service.
pub struct StubCommentReferenceAdapter;

impl CommentReferencePort for StubCommentReferenceAdapter {
    fn record_comment(&self, body: &str) -> Result<RecordedDomainEvent, DomainError> {
        let wire = CommentWire {
            body: body.to_owned(),
        };
        CommentReferenceService::record(&wire)
    }
}
