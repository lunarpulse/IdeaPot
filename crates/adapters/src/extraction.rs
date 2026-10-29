// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! [`ExtractionPort`] over PDF (`pdf-extract`) and DOCX (`zip` + `quick-xml`)
//! originals — pure Rust, no OCR, no native libraries.
//!
//! Originals are untrusted input, so every extraction runs inside the input
//! budget:
//!
//! - **Size:** bytes above the channel's `max_bytes` are not parsed (the
//!   upload already rejects them; this is defence in depth).
//! - **Pages:** a PDF with more than `pdf.max_pages` pages is not extracted;
//!   the page tree is counted before any text is produced.
//! - **Archive:** a DOCX with more than `docx.max_entries` entries is not
//!   opened further; `word/document.xml` is rejected when its declared size
//!   exceeds `docx.max_uncompressed_bytes`, and it is read through a hard cap
//!   of that many bytes, because the declared size of a zip bomb can lie.
//! - **Characters:** text production stops once more than
//!   `extraction.max_chars` characters are emitted (counted before the block
//!   text is trimmed).
//! - **Time:** one `extract` call — waiting for a slot included — returns
//!   `TimedOut` after `extraction.timeout_ms`.
//! - **Concurrency:** at most `extraction.max_concurrent` parses run at once.
//!   A blocking parse cannot be cancelled, so a timed-out parse keeps its
//!   slot until it really ends; the limits above bound how long that is.
//! - **Panics:** a parser panic is caught and reported as `ReadFailed`.
//!
//! Every failure is an [`ExtractionOutcome::Unconfirmed`] reason, never an
//! error, so a failed extraction never fails the registration carrying it.

use std::fmt;
use std::io::{Cursor, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ideapot_application::input_budget::InputBudget;
use ideapot_application::{
    position_marked, ExtractionIssue, ExtractionOutcome, ExtractionPort, InputChannel, PositionUnit,
};
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::NsReader;
use tokio::sync::Semaphore;
use zip::result::ZipError;

/// Extracted text whose U+FFFD replacement characters exceed this percentage
/// of its non-whitespace characters is `UnreadableText`: the glyphs did not
/// map to Unicode, so the text cannot serve as evidence.
const MAX_REPLACEMENT_PERCENT: usize = 1;

/// The DOCX main document part.
const DOCX_DOCUMENT_PART: &str = "word/document.xml";

/// WordprocessingML namespaces (transitional and strict OOXML).
const WORDPROCESSING_NAMESPACES: [&[u8]; 2] = [
    b"http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    b"http://purl.oclc.org/ooxml/wordprocessingml/main",
];

/// Markup-compatibility namespace; `mc:Fallback` repeats `mc:Choice` content.
const MARKUP_COMPATIBILITY_NAMESPACE: &[u8] =
    b"http://schemas.openxmlformats.org/markup-compatibility/2006";

/// PDF and DOCX text extraction inside the input budget.
///
/// The concurrency limit is fixed at construction; every other limit comes
/// from the budget passed to each [`ExtractionPort::extract`] call.
#[derive(Debug, Clone)]
pub struct DocumentExtractor {
    slots: Arc<Semaphore>,
}

impl DocumentExtractor {
    /// Extractor allowing `budget.extraction.max_concurrent` parses at once.
    pub fn new(budget: &InputBudget) -> Self {
        let slots = usize::try_from(budget.extraction.max_concurrent)
            .unwrap_or(Semaphore::MAX_PERMITS)
            .clamp(1, Semaphore::MAX_PERMITS);
        Self {
            slots: Arc::new(Semaphore::new(slots)),
        }
    }
}

#[async_trait]
impl ExtractionPort for DocumentExtractor {
    async fn extract(
        &self,
        channel: InputChannel,
        bytes: Vec<u8>,
        budget: &InputBudget,
    ) -> ExtractionOutcome {
        let timeout = Duration::from_millis(budget.extraction.timeout_ms);
        let slots = Arc::clone(&self.slots);
        let budget = budget.clone();
        let run = async move {
            let Ok(slot) = slots.acquire_owned().await else {
                return unconfirmed(ExtractionIssue::ReadFailed);
            };
            let parse = tokio::task::spawn_blocking(move || {
                // The slot moves into the blocking run: it is released when
                // the parse really ends, not when the caller stops waiting.
                let _slot = slot;
                catch_unwind(AssertUnwindSafe(|| {
                    extract_blocking(channel, &bytes, &budget)
                }))
                .unwrap_or_else(|_| unconfirmed(ExtractionIssue::ReadFailed))
            });
            parse
                .await
                .unwrap_or_else(|_| unconfirmed(ExtractionIssue::ReadFailed))
        };
        tokio::time::timeout(timeout, run)
            .await
            .unwrap_or_else(|_| unconfirmed(ExtractionIssue::TimedOut))
    }
}

fn unconfirmed(reason: ExtractionIssue) -> ExtractionOutcome {
    ExtractionOutcome::Unconfirmed { reason }
}

fn extract_blocking(
    channel: InputChannel,
    bytes: &[u8],
    budget: &InputBudget,
) -> ExtractionOutcome {
    let (max_bytes, unit) = match channel {
        InputChannel::Pdf => (budget.pdf.max_bytes, PositionUnit::Page),
        InputChannel::Docx => (budget.docx.max_bytes, PositionUnit::Paragraph),
        // Images carry a contributor's interpretation and are never sent
        // here; one that arrives anyway is not read.
        InputChannel::Image => return unconfirmed(ExtractionIssue::ContributorInterpretation),
    };
    if u64::try_from(bytes.len()).map_or(true, |len| len > max_bytes) {
        return unconfirmed(ExtractionIssue::LimitExceeded);
    }
    let max_chars = usize::try_from(budget.extraction.max_chars).unwrap_or(usize::MAX);
    let blocks = match unit {
        PositionUnit::Page => pdf_pages(bytes, budget, max_chars),
        PositionUnit::Paragraph => docx_paragraphs(bytes, budget, max_chars),
    };
    match blocks.and_then(readable) {
        Ok(blocks) => ExtractionOutcome::Extracted {
            text: position_marked(unit, blocks.iter().map(String::as_str)),
        },
        Err(reason) => unconfirmed(reason),
    }
}

/// Rejects text dominated by U+FFFD (see [`MAX_REPLACEMENT_PERCENT`]).
fn readable(blocks: Vec<String>) -> Result<Vec<String>, ExtractionIssue> {
    let (mut replaced, mut visible) = (0usize, 0usize);
    for character in blocks.iter().flat_map(|block| block.chars()) {
        if character == char::REPLACEMENT_CHARACTER {
            replaced += 1;
        }
        if !character.is_whitespace() {
            visible += 1;
        }
    }
    if replaced.saturating_mul(100) > visible.saturating_mul(MAX_REPLACEMENT_PERCENT) {
        return Err(ExtractionIssue::UnreadableText);
    }
    Ok(blocks)
}

/// Text sink that refuses to grow past the remaining character budget.
struct CappedText {
    text: String,
    remaining: usize,
    exceeded: bool,
}

impl CappedText {
    fn new(remaining: usize) -> Self {
        Self {
            text: String::new(),
            remaining,
            exceeded: false,
        }
    }

    fn push_str(&mut self, text: &str) -> Result<(), ExtractionIssue> {
        let count = text.chars().count();
        if count > self.remaining {
            self.exceeded = true;
            return Err(ExtractionIssue::LimitExceeded);
        }
        self.remaining -= count;
        self.text.push_str(text);
        Ok(())
    }
}

impl fmt::Write for CappedText {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push_str(text).map_err(|_| fmt::Error)
    }
}

impl<'a> pdf_extract::ConvertToFmt for &'a mut CappedText {
    type Writer = &'a mut CappedText;

    fn convert(self) -> Self::Writer {
        self
    }
}

/// One trimmed text block per PDF page.
fn pdf_pages(
    bytes: &[u8],
    budget: &InputBudget,
    max_chars: usize,
) -> Result<Vec<String>, ExtractionIssue> {
    let document = pdf_extract::Document::load_mem(bytes).map_err(|error| match error {
        pdf_extract::Error::Decryption(_) | pdf_extract::Error::InvalidPassword => {
            ExtractionIssue::Encrypted
        }
        _ => ExtractionIssue::ReadFailed,
    })?;
    // lopdf silently decrypts documents with an empty user password; those are
    // still encrypted originals whose owner restricted them, so none is read.
    if document.is_encrypted()
        || document.was_encrypted()
        || document.trailer.get(b"Encrypt").is_ok()
    {
        return Err(ExtractionIssue::Encrypted);
    }
    let max_pages = usize::try_from(budget.pdf.max_pages).unwrap_or(usize::MAX);
    let page_count = document
        .page_iter()
        .take(max_pages.saturating_add(1))
        .count();
    if page_count == 0 {
        return Err(ExtractionIssue::ReadFailed);
    }
    if page_count > max_pages {
        return Err(ExtractionIssue::LimitExceeded);
    }
    let mut remaining = max_chars;
    let mut pages = Vec::with_capacity(page_count);
    for page in 1..=page_count {
        let page = u32::try_from(page).map_err(|_| ExtractionIssue::LimitExceeded)?;
        let mut sink = CappedText::new(remaining);
        let written = pdf_extract::output_doc_page(
            &document,
            &mut pdf_extract::PlainTextOutput::new(&mut sink),
            page,
        );
        if sink.exceeded {
            return Err(ExtractionIssue::LimitExceeded);
        }
        written.map_err(|_| ExtractionIssue::ReadFailed)?;
        remaining = sink.remaining;
        let text = sink.text.trim();
        if text.is_empty() {
            return Err(ExtractionIssue::PageWithoutText);
        }
        pages.push(text.to_owned());
    }
    Ok(pages)
}

/// One trimmed text block per non-empty DOCX paragraph.
fn docx_paragraphs(
    bytes: &[u8],
    budget: &InputBudget,
    max_chars: usize,
) -> Result<Vec<String>, ExtractionIssue> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| ExtractionIssue::ReadFailed)?;
    if u64::try_from(archive.len()).map_or(true, |len| len > u64::from(budget.docx.max_entries)) {
        return Err(ExtractionIssue::LimitExceeded);
    }
    let index = archive
        .index_for_name(DOCX_DOCUMENT_PART)
        .ok_or(ExtractionIssue::ReadFailed)?;
    let cap = budget.docx.max_uncompressed_bytes;
    {
        let entry = archive
            .by_index_data(index)
            .map_err(|_| ExtractionIssue::ReadFailed)?;
        if entry.encrypted() {
            return Err(ExtractionIssue::Encrypted);
        }
        if entry.size() > cap {
            return Err(ExtractionIssue::LimitExceeded);
        }
    }
    let part = archive.by_index(index).map_err(|error| match error {
        ZipError::InvalidPassword => ExtractionIssue::Encrypted,
        ZipError::UnsupportedArchive(reason) if reason == ZipError::PASSWORD_REQUIRED => {
            ExtractionIssue::Encrypted
        }
        _ => ExtractionIssue::ReadFailed,
    })?;
    let mut xml = Vec::new();
    part.take(cap.saturating_add(1))
        .read_to_end(&mut xml)
        .map_err(|_| ExtractionIssue::ReadFailed)?;
    if u64::try_from(xml.len()).map_or(true, |len| len > cap) {
        return Err(ExtractionIssue::LimitExceeded);
    }
    let paragraphs = document_paragraphs(&xml, max_chars)?;
    if paragraphs.is_empty() {
        return Err(ExtractionIssue::NoText);
    }
    Ok(paragraphs)
}

/// Elements of `word/document.xml` the text walk cares about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// `w:p` — one paragraph block.
    Paragraph,
    /// `w:r` — a run; only runs carry text, tabs and breaks.
    Run,
    /// `w:t` — run text.
    Text,
    /// `w:tab` — a tab character inside a run (a tab stop elsewhere).
    Tab,
    /// `w:br` / `w:cr` — a line break inside a run.
    Break,
    /// `mc:Fallback` — duplicate content for older readers, skipped.
    Fallback,
    Other,
}

fn classify(namespace: &ResolveResult<'_>, local_name: &[u8]) -> Part {
    let ResolveResult::Bound(namespace) = namespace else {
        return Part::Other;
    };
    if WORDPROCESSING_NAMESPACES.contains(&namespace.0) {
        match local_name {
            b"p" => Part::Paragraph,
            b"r" => Part::Run,
            b"t" => Part::Text,
            b"tab" => Part::Tab,
            b"br" | b"cr" => Part::Break,
            _ => Part::Other,
        }
    } else if namespace.0 == MARKUP_COMPATIBILITY_NAMESPACE && local_name == b"Fallback" {
        Part::Fallback
    } else {
        Part::Other
    }
}

/// Text-walk state over `word/document.xml`.
struct Walk {
    /// Paragraphs still open (text boxes nest paragraphs in paragraphs).
    open_paragraphs: Vec<String>,
    /// Non-empty paragraphs, trimmed, in closing order.
    kept: Vec<String>,
    /// Characters still allowed by `extraction.max_chars`.
    remaining: usize,
    runs: usize,
    texts: usize,
    fallbacks: usize,
}

impl Walk {
    fn emit(&mut self, text: &str) -> Result<(), ExtractionIssue> {
        if self.fallbacks > 0 {
            return Ok(());
        }
        let Some(paragraph) = self.open_paragraphs.last_mut() else {
            return Ok(());
        };
        let count = text.chars().count();
        if count > self.remaining {
            return Err(ExtractionIssue::LimitExceeded);
        }
        self.remaining -= count;
        paragraph.push_str(text);
        Ok(())
    }

    fn start(&mut self, part: Part) -> Result<(), ExtractionIssue> {
        match part {
            Part::Paragraph if self.fallbacks == 0 => self.open_paragraphs.push(String::new()),
            Part::Run => self.runs += 1,
            Part::Text => self.texts += 1,
            Part::Fallback => self.fallbacks += 1,
            Part::Tab | Part::Break => self.empty(part)?,
            _ => {}
        }
        Ok(())
    }

    /// A self-closing element; also the start of a non-empty `w:tab`/`w:br`.
    fn empty(&mut self, part: Part) -> Result<(), ExtractionIssue> {
        match part {
            Part::Tab if self.runs > 0 => self.emit("\t"),
            Part::Break if self.runs > 0 => self.emit("\n"),
            _ => Ok(()),
        }
    }

    fn end(&mut self, part: Part) -> Result<(), ExtractionIssue> {
        match part {
            Part::Paragraph if self.fallbacks == 0 => {
                let paragraph = self
                    .open_paragraphs
                    .pop()
                    .ok_or(ExtractionIssue::ReadFailed)?;
                let text = paragraph.trim();
                if !text.is_empty() {
                    self.kept.push(text.to_owned());
                }
            }
            Part::Run => self.runs = self.runs.saturating_sub(1),
            Part::Text => self.texts = self.texts.saturating_sub(1),
            Part::Fallback => self.fallbacks = self.fallbacks.saturating_sub(1),
            _ => {}
        }
        Ok(())
    }
}

/// Walks the document part: text of `w:t`, `w:tab` as a tab and
/// `w:br`/`w:cr` as a newline, grouped by `w:p`. A paragraph nested in a text
/// box becomes its own block, emitted before the paragraph holding it. Any
/// XML error, unknown entity or unclosed element is `ReadFailed`.
fn document_paragraphs(xml: &[u8], max_chars: usize) -> Result<Vec<String>, ExtractionIssue> {
    let mut reader = NsReader::from_reader(xml);
    reader.config_mut().check_end_names = true;
    let mut buffer = Vec::new();
    let mut open: Vec<Part> = Vec::new();
    let mut walk = Walk {
        open_paragraphs: Vec::new(),
        kept: Vec::new(),
        remaining: max_chars,
        runs: 0,
        texts: 0,
        fallbacks: 0,
    };
    loop {
        buffer.clear();
        let (namespace, event) = reader
            .read_resolved_event_into(&mut buffer)
            .map_err(|_| ExtractionIssue::ReadFailed)?;
        match event {
            Event::Start(element) => {
                let part = classify(&namespace, element.local_name().as_ref());
                walk.start(part)?;
                open.push(part);
            }
            Event::Empty(element) => {
                walk.empty(classify(&namespace, element.local_name().as_ref()))?;
            }
            Event::End(_) => walk.end(open.pop().ok_or(ExtractionIssue::ReadFailed)?)?,
            Event::Text(text) if walk.texts > 0 => {
                let text = text
                    .xml10_content()
                    .map_err(|_| ExtractionIssue::ReadFailed)?;
                walk.emit(&text)?;
            }
            Event::CData(text) if walk.texts > 0 => {
                let text = text.decode().map_err(|_| ExtractionIssue::ReadFailed)?;
                walk.emit(&text)?;
            }
            Event::GeneralRef(reference) if walk.texts > 0 => {
                let resolved = reference
                    .resolve_char_ref()
                    .map_err(|_| ExtractionIssue::ReadFailed)?;
                let mut utf8 = [0u8; 4];
                let text = match resolved {
                    Some(character) => &*character.encode_utf8(&mut utf8),
                    None => {
                        let name = reference
                            .decode()
                            .map_err(|_| ExtractionIssue::ReadFailed)?;
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .ok_or(ExtractionIssue::ReadFailed)?
                    }
                };
                walk.emit(text)?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !open.is_empty() {
        return Err(ExtractionIssue::ReadFailed);
    }
    Ok(walk.kept)
}
