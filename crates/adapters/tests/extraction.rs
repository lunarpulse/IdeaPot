// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! `DocumentExtractor` over in-test PDF and DOCX fixtures: clean extraction,
//! every unconfirmed reason, the budget limits and the concurrency slot.
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::io::{Cursor, Write};

use ideapot_adapters::extraction::DocumentExtractor;
use ideapot_application::input_budget::{input_budget, InputBudget};
use ideapot_application::{ExtractionIssue, ExtractionOutcome, ExtractionPort, InputChannel};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

// ---------------------------------------------------------------- fixtures

/// Content stream drawing `text` in Helvetica, or nothing.
fn content_stream(text: Option<&str>) -> String {
    match text {
        Some(text) => format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET"),
        None => String::new(),
    }
}

struct PdfSpec<'a> {
    pages: &'a [Option<&'a str>],
    media_box: bool,
    encrypted: bool,
}

/// A minimal PDF 1.4 with correct xref offsets: catalog, page tree, one
/// Helvetica font, then a page and a content stream per entry of `pages`.
fn pdf(spec: &PdfSpec<'_>) -> Vec<u8> {
    let page_count = spec.pages.len();
    let kids: Vec<String> = (0..page_count)
        .map(|index| format!("{} 0 R", 4 + 2 * index))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
            kids.join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_owned(),
    ];
    for (index, text) in spec.pages.iter().enumerate() {
        let media_box = if spec.media_box {
            "/MediaBox [0 0 612 792] "
        } else {
            ""
        };
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R {media_box}/Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * index
        ));
        let stream = content_stream(*text);
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ));
    }
    let mut trailer_extra = String::new();
    if spec.encrypted {
        let key = "A".repeat(64);
        objects.push(format!(
            "<< /Filter /Standard /V 1 /R 2 /O <{key}> /U <{key}> /P -4 >>"
        ));
        trailer_extra = format!(
            " /Encrypt {} 0 R /ID [<{}> <{}>]",
            objects.len(),
            "0".repeat(32),
            "0".repeat(32)
        );
    }
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = bytes.len();
    let size = objects.len() + 1;
    bytes.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {size} /Root 1 0 R{trailer_extra} >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .as_bytes(),
    );
    bytes
}

fn text_pdf(pages: &[Option<&str>]) -> Vec<u8> {
    pdf(&PdfSpec {
        pages,
        media_box: true,
        encrypted: false,
    })
}

const W_NAMESPACE: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// `word/document.xml` with `body` inside `w:body`.
fn document_xml(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NAMESPACE}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><w:body>{body}</w:body></w:document>"#
    )
}

fn paragraph(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

/// A zip archive holding `entries` (name, bytes), deflated.
fn zip_archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(false);
    for (name, bytes) in entries {
        writer.start_file(*name, options).expect("start zip entry");
        writer.write_all(bytes).expect("write zip entry");
    }
    writer.finish().expect("finish zip").into_inner()
}

fn docx(document: &str) -> Vec<u8> {
    zip_archive(&[
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#,
        ),
        ("word/document.xml", document.as_bytes()),
    ])
}

/// Overwrites the little-endian `u32` at `offset` of every record starting
/// with `signature` (zip local/central headers) for the entry `name`.
fn patch_zip_records(
    bytes: &mut [u8],
    signature: &[u8; 4],
    name_offset: usize,
    field: usize,
    value: u32,
    name: &[u8],
) {
    let mut start = 0;
    while let Some(found) = bytes[start..]
        .windows(4)
        .position(|window| window == signature)
    {
        let record = start + found;
        let name_at = record + name_offset;
        if bytes.get(name_at..name_at + name.len()) == Some(name) {
            bytes[record + field..record + field + 4].copy_from_slice(&value.to_le_bytes());
        }
        start = record + 4;
    }
}

// ---------------------------------------------------------------- helpers

fn budget() -> InputBudget {
    input_budget().clone()
}

async fn extract_with(
    budget: &InputBudget,
    channel: InputChannel,
    bytes: Vec<u8>,
) -> ExtractionOutcome {
    DocumentExtractor::new(budget)
        .extract(channel, bytes, budget)
        .await
}

async fn extract(channel: InputChannel, bytes: Vec<u8>) -> ExtractionOutcome {
    extract_with(&budget(), channel, bytes).await
}

fn extracted(text: &str) -> ExtractionOutcome {
    ExtractionOutcome::Extracted {
        text: text.to_owned(),
    }
}

fn unconfirmed(reason: ExtractionIssue) -> ExtractionOutcome {
    ExtractionOutcome::Unconfirmed { reason }
}

// ---------------------------------------------------------------- PDF

#[tokio::test]
async fn text_pdf_is_extracted_with_page_markers() {
    let bytes = text_pdf(&[Some("IdeaPot page one"), Some("IdeaPot page two")]);
    assert_eq!(
        extract(InputChannel::Pdf, bytes).await,
        extracted("[page 1]\nIdeaPot page one\n\n[page 2]\nIdeaPot page two")
    );
}

#[tokio::test]
async fn pdf_with_a_page_without_text_is_unconfirmed() {
    let bytes = text_pdf(&[Some("IdeaPot page one"), None]);
    assert_eq!(
        extract(InputChannel::Pdf, bytes).await,
        unconfirmed(ExtractionIssue::PageWithoutText)
    );
}

#[tokio::test]
async fn header_only_pdf_is_unconfirmed_without_failing() {
    assert_eq!(
        extract(InputChannel::Pdf, b"%PDF-1.4\n%%EOF\n".to_vec()).await,
        unconfirmed(ExtractionIssue::ReadFailed)
    );
}

#[tokio::test]
async fn pdf_without_pages_is_unconfirmed() {
    assert_eq!(
        extract(InputChannel::Pdf, text_pdf(&[])).await,
        unconfirmed(ExtractionIssue::ReadFailed)
    );
}

#[tokio::test]
async fn parser_panic_is_caught_as_read_failed() {
    // pdf-extract panics on a page without a MediaBox.
    let bytes = pdf(&PdfSpec {
        pages: &[Some("IdeaPot page one")],
        media_box: false,
        encrypted: false,
    });
    assert_eq!(
        extract(InputChannel::Pdf, bytes).await,
        unconfirmed(ExtractionIssue::ReadFailed)
    );
}

#[tokio::test]
async fn encrypted_pdf_is_unconfirmed() {
    let bytes = pdf(&PdfSpec {
        pages: &[Some("IdeaPot page one")],
        media_box: true,
        encrypted: true,
    });
    assert_eq!(
        extract(InputChannel::Pdf, bytes).await,
        unconfirmed(ExtractionIssue::Encrypted)
    );
}

#[tokio::test]
async fn pdf_over_the_page_limit_is_unconfirmed() {
    let mut budget = budget();
    budget.pdf.max_pages = 1;
    let bytes = text_pdf(&[Some("IdeaPot page one"), Some("IdeaPot page two")]);
    assert_eq!(
        extract_with(&budget, InputChannel::Pdf, bytes).await,
        unconfirmed(ExtractionIssue::LimitExceeded)
    );
}

#[tokio::test]
async fn pdf_over_the_character_limit_is_unconfirmed() {
    let mut budget = budget();
    budget.extraction.max_chars = 20;
    let bytes = text_pdf(&[Some("IdeaPot page one"), Some("IdeaPot page two")]);
    assert_eq!(
        extract_with(&budget, InputChannel::Pdf, bytes).await,
        unconfirmed(ExtractionIssue::LimitExceeded)
    );
}

#[tokio::test]
async fn pdf_over_the_size_limit_is_not_parsed() {
    let mut budget = budget();
    let bytes = text_pdf(&[Some("IdeaPot page one")]);
    budget.pdf.max_bytes = u64::try_from(bytes.len()).expect("small") - 1;
    assert_eq!(
        extract_with(&budget, InputChannel::Pdf, bytes).await,
        unconfirmed(ExtractionIssue::LimitExceeded)
    );
}

// ---------------------------------------------------------------- DOCX

#[tokio::test]
async fn docx_is_extracted_with_paragraph_markers() {
    let body = [
        paragraph("IdeaPot paragraph one"),
        // Empty paragraphs are skipped and not numbered.
        "<w:p/>".to_owned(),
        "<w:p><w:r><w:t xml:space=\"preserve\">   </w:t></w:r></w:p>".to_owned(),
        // Tab stops in paragraph properties are not text; run tabs and
        // breaks are; entities resolve; split runs join.
        concat!(
            "<w:p><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"720\"/></w:tabs></w:pPr>",
            "<w:r><w:t>Tom &amp; Jerry</w:t><w:tab/><w:t>&#x41;B</w:t></w:r>",
            "<w:r><w:br/><w:t xml:space=\"preserve\">second line </w:t></w:r>",
            "<w:r><w:t>end</w:t></w:r></w:p>",
        )
        .to_owned(),
        // Markup-compatibility fallback content repeats the choice: skipped.
        concat!(
            "<w:p><w:r><w:t>Box:</w:t></w:r><mc:AlternateContent>",
            "<mc:Choice Requires=\"wps\"><w:r><w:t> chosen</w:t></w:r></mc:Choice>",
            "<mc:Fallback><w:r><w:t> fallback</w:t></w:r></mc:Fallback>",
            "</mc:AlternateContent></w:p>",
        )
        .to_owned(),
    ]
    .concat();
    assert_eq!(
        extract(InputChannel::Docx, docx(&document_xml(&body))).await,
        extracted(concat!(
            "[paragraph 1]\nIdeaPot paragraph one\n\n",
            "[paragraph 2]\nTom & Jerry\tAB\nsecond line end\n\n",
            "[paragraph 3]\nBox: chosen",
        ))
    );
}

#[tokio::test]
async fn docx_with_only_empty_paragraphs_has_no_text() {
    let body = "<w:p/><w:p><w:r><w:t> </w:t></w:r></w:p>";
    assert_eq!(
        extract(InputChannel::Docx, docx(&document_xml(body))).await,
        unconfirmed(ExtractionIssue::NoText)
    );
}

#[tokio::test]
async fn docx_without_document_part_is_unconfirmed() {
    let bytes = zip_archive(&[("word/other.xml", b"<x/>")]);
    assert_eq!(
        extract(InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::ReadFailed)
    );
}

#[tokio::test]
async fn docx_with_malformed_xml_is_unconfirmed() {
    for document in [
        // Mismatched end tag.
        document_xml("<w:p><w:r><w:t>broken</w:r></w:p>"),
        // Unclosed elements at the end of the part.
        format!("<w:document xmlns:w=\"{W_NAMESPACE}\"><w:body><w:p><w:r><w:t>cut"),
        // Undeclared entity.
        document_xml(&paragraph("&nbsp;")),
    ] {
        assert_eq!(
            extract(InputChannel::Docx, docx(&document)).await,
            unconfirmed(ExtractionIssue::ReadFailed),
            "{document}"
        );
    }
}

#[tokio::test]
async fn non_zip_docx_is_unconfirmed() {
    assert_eq!(
        extract(InputChannel::Docx, b"not a zip archive".to_vec()).await,
        unconfirmed(ExtractionIssue::ReadFailed)
    );
}

#[tokio::test]
async fn docx_zip_bomb_is_stopped_at_the_uncompressed_limit() {
    let budget = budget();
    let filler = " ".repeat(usize::try_from(budget.docx.max_uncompressed_bytes).expect("fits"));
    let bytes = docx(&document_xml(&paragraph(&filler)));
    assert!(bytes.len() < 64 * 1024, "the bomb compresses well");
    assert_eq!(
        extract_with(&budget, InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::LimitExceeded)
    );
}

#[tokio::test]
async fn docx_zip_bomb_with_a_lying_declared_size_is_still_stopped() {
    let budget = budget();
    let filler = " ".repeat(usize::try_from(budget.docx.max_uncompressed_bytes).expect("fits"));
    let mut bytes = docx(&document_xml(&paragraph(&filler)));
    // Declare 100 uncompressed bytes in the local and central headers. The
    // zip reader stops at the declared size, so the entry's CRC no longer
    // matches; the adapter's own read cap backs that up.
    patch_zip_records(&mut bytes, b"PK\x03\x04", 30, 22, 100, b"word/document.xml");
    patch_zip_records(&mut bytes, b"PK\x01\x02", 46, 24, 100, b"word/document.xml");
    assert_eq!(
        extract_with(&budget, InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::ReadFailed)
    );
}

#[tokio::test]
async fn e2e_fixtures_extract_as_the_browser_flow_expects() {
    let cases: [(InputChannel, &[u8], &str); 3] = [
        (
            InputChannel::Pdf,
            include_bytes!("../../../e2e/fixtures/extraction-text.pdf"),
            "[page 1]\nIdeaPot extraction page one\n\n[page 2]\nIdeaPot extraction page two",
        ),
        (
            InputChannel::Pdf,
            include_bytes!("../../../e2e/fixtures/extraction-revised.pdf"),
            "[page 1]\nIdeaPot revised extraction page one",
        ),
        (
            InputChannel::Docx,
            include_bytes!("../../../e2e/fixtures/extraction-text.docx"),
            "[paragraph 1]\nIdeaPot extraction paragraph one\n\n[paragraph 2]\nIdeaPot extraction paragraph two",
        ),
    ];
    for (channel, bytes, text) in cases {
        assert_eq!(extract(channel, bytes.to_vec()).await, extracted(text));
    }
}

#[tokio::test]
async fn docx_with_too_many_entries_is_unconfirmed() {
    let budget = budget();
    let names: Vec<String> = (0..budget.docx.max_entries)
        .map(|index| format!("word/media/{index}.txt"))
        .collect();
    let document = document_xml(&paragraph("IdeaPot"));
    let mut entries: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), &b"x"[..]))
        .collect();
    entries.push(("word/document.xml", document.as_bytes()));
    assert_eq!(
        extract_with(&budget, InputChannel::Docx, zip_archive(&entries)).await,
        unconfirmed(ExtractionIssue::LimitExceeded)
    );
}

#[tokio::test]
async fn docx_with_an_encrypted_document_part_is_unconfirmed() {
    let mut bytes = docx(&document_xml(&paragraph("IdeaPot")));
    // Set general-purpose flag bit 0 (encrypted) in both headers of the
    // document part, the last entry written.
    let central = bytes
        .windows(4)
        .rposition(|window| window == b"PK\x01\x02")
        .expect("central header");
    bytes[central + 8] |= 1;
    let local = bytes
        .windows(4)
        .rposition(|window| window == b"PK\x03\x04")
        .expect("local header");
    bytes[local + 6] |= 1;
    assert_eq!(
        extract(InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::Encrypted)
    );
}

#[tokio::test]
async fn docx_over_the_character_limit_is_unconfirmed() {
    let mut budget = budget();
    budget.extraction.max_chars = 10;
    let bytes = docx(&document_xml(&paragraph("IdeaPot paragraph one")));
    assert_eq!(
        extract_with(&budget, InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::LimitExceeded)
    );
}

#[tokio::test]
async fn text_dominated_by_replacement_characters_is_unreadable() {
    let bytes = docx(&document_xml(&paragraph("IdeaPot \u{FFFD}\u{FFFD}")));
    assert_eq!(
        extract(InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::UnreadableText)
    );
    // One replacement character in more than a hundred visible ones is fine.
    let text = format!("{}\u{FFFD}", "a".repeat(120));
    assert_eq!(
        extract(InputChannel::Docx, docx(&document_xml(&paragraph(&text)))).await,
        extracted(&format!("[paragraph 1]\n{text}"))
    );
}

// ---------------------------------------------------------------- time and slots

/// A DOCX whose parse takes far longer than a millisecond: megabytes of
/// paragraphs, stored uncompressed inside the budget's archive limits.
fn slow_docx(budget: &InputBudget) -> Vec<u8> {
    let paragraph = paragraph("IdeaPot timing paragraph");
    let count =
        usize::try_from(budget.docx.max_uncompressed_bytes).expect("fits") / paragraph.len() - 16;
    docx(&document_xml(&paragraph.repeat(count)))
}

fn slow_budget() -> InputBudget {
    let mut budget = budget();
    budget.docx.max_bytes = u64::MAX;
    budget.extraction.max_chars = u64::MAX;
    budget
}

#[tokio::test]
async fn extraction_over_the_time_limit_is_unconfirmed() {
    let mut budget = slow_budget();
    budget.extraction.timeout_ms = 1;
    let bytes = slow_docx(&budget);
    assert_eq!(
        extract_with(&budget, InputChannel::Docx, bytes).await,
        unconfirmed(ExtractionIssue::TimedOut)
    );
}

#[tokio::test]
async fn one_slot_serialises_extractions_and_survives_a_timeout() {
    let mut budget = budget();
    budget.extraction.max_concurrent = 1;
    let extractor = DocumentExtractor::new(&budget);

    let first = docx(&document_xml(&paragraph("first")));
    let second = text_pdf(&[Some("second")]);
    let (first, second) = tokio::join!(
        extractor.extract(InputChannel::Docx, first, &budget),
        extractor.extract(InputChannel::Pdf, second, &budget),
    );
    assert_eq!(first, extracted("[paragraph 1]\nfirst"));
    assert_eq!(second, extracted("[page 1]\nsecond"));

    // A timed-out parse keeps the only slot until it ends, then frees it.
    let mut hurried = slow_budget();
    hurried.extraction.timeout_ms = 1;
    assert_eq!(
        extractor
            .extract(InputChannel::Docx, slow_docx(&hurried), &hurried)
            .await,
        unconfirmed(ExtractionIssue::TimedOut)
    );
    assert_eq!(
        extractor
            .extract(
                InputChannel::Docx,
                docx(&document_xml(&paragraph("after"))),
                &budget
            )
            .await,
        extracted("[paragraph 1]\nafter")
    );
}
