// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Collects every span and event the current thread emits as plain text, so
//! a test can assert that a planted provider marker never reaches a log or a
//! span. Scoped to the creating thread (a current-thread test runtime keeps
//! every task of the test on it) until the capture is dropped.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::DefaultGuard;
use tracing::{Event, Metadata, Subscriber};

struct Collector {
    text: Arc<Mutex<String>>,
    next: AtomicU64,
}

struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn core::fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

impl Subscriber for Collector {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn register_callsite(&self, _: &'static Metadata<'static>) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::always()
    }

    fn max_level_hint(&self) -> Option<tracing::level_filters::LevelFilter> {
        Some(tracing::level_filters::LevelFilter::TRACE)
    }

    fn new_span(&self, attributes: &Attributes<'_>) -> Id {
        let mut text = self.text.lock();
        let _ = write!(
            text,
            "span {} {}",
            attributes.metadata().target(),
            attributes.metadata().name()
        );
        attributes.record(&mut Fields(&mut text));
        text.push('\n');
        Id::from_u64(self.next.fetch_add(1, Ordering::SeqCst) + 1)
    }

    fn record(&self, _: &Id, values: &Record<'_>) {
        let mut text = self.text.lock();
        text.push_str("record");
        values.record(&mut Fields(&mut text));
        text.push('\n');
    }

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut text = self.text.lock();
        let _ = write!(
            text,
            "event {} {}",
            event.metadata().target(),
            event.metadata().name()
        );
        event.record(&mut Fields(&mut text));
        text.push('\n');
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// Everything logged and spanned on this thread since [`LogCapture::start`].
pub struct LogCapture {
    text: Arc<Mutex<String>>,
    _guard: DefaultGuard,
}

/// A second, silent dispatcher alive for the whole process. With exactly one
/// dispatcher registered, `tracing` rebuilds a callsite's cached interest
/// from the *calling* thread's default, so a concurrent test thread without
/// a subscriber would switch the capture's spans off. Two registered
/// dispatchers make every rebuild consider both.
static ANCHOR: LazyLock<tracing::Dispatch> =
    LazyLock::new(|| tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default()));

impl LogCapture {
    pub fn start() -> Self {
        LazyLock::force(&ANCHOR);
        let text = Arc::new(Mutex::new(String::new()));
        let guard = tracing::subscriber::set_default(Collector {
            text: text.clone(),
            next: AtomicU64::new(0),
        });
        Self {
            text,
            _guard: guard,
        }
    }

    /// The captured spans, their recorded fields and events.
    pub fn text(&self) -> String {
        self.text.lock().clone()
    }
}
