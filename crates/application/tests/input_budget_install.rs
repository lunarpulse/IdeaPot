// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The install is process-global, so the whole sequence is one test in its
//! own process.

use ideapot_application::input_budget::{input_budget, install_input_budget};

const SOURCE: &str = include_str!("../../../config/input-budget.json");

#[test]
fn installed_budget_replaces_the_embedded_one_and_cannot_be_swapped() {
    let embedded_pdf = input_budget().pdf.max_bytes;
    assert_ne!(embedded_pdf, 777);

    // Refused text installs nothing.
    assert!(install_input_budget(&SOURCE.replace("\"version\": 5", "\"version\": 4")).is_err());
    assert_eq!(input_budget().pdf.max_bytes, embedded_pdf);

    let text = SOURCE.replacen(
        &format!("\"max_bytes\": {embedded_pdf}"),
        "\"max_bytes\": 777",
        1,
    );
    assert_ne!(text, SOURCE);
    let installed = install_input_budget(&text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(installed.pdf.max_bytes, 777);
    assert_eq!(input_budget().pdf.max_bytes, 777);

    // The same budget again is fine; a different one is refused.
    assert!(install_input_budget(&text).is_ok());
    assert!(install_input_budget(SOURCE).is_err());
    assert_eq!(input_budget().pdf.max_bytes, 777);
}
