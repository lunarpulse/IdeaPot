//! UI component modules for the IdeaPot web shell (Story 1.7a).

pub mod command_palette;
pub mod consensus_rail;
pub mod convergence_panel;
pub mod dag_view;
pub mod document_view;
pub mod outline_rail;
pub mod shell;

// Re-export the top-level shell so `ideapot_web::components::Shell` resolves.
pub use shell::Shell;
