//! UI component modules for the IdeaPot web shell.

pub mod app_header;
pub mod command_palette;
pub mod comment_card;
pub mod comment_composer;
pub mod comment_thread;
pub mod consensus_rail;
pub mod convergence_panel;
pub mod dag_view;
pub mod document_view;
pub mod outline_rail;
pub mod presence_chip;
pub mod session_list_home;
pub mod shell;

// Re-export the top-level components so `ideapot_web::components::Shell`
// (etc.) resolve.
pub use session_list_home::SessionListHome;
pub use shell::Shell;
