pub mod agreement;
pub mod app;
pub mod app_state;
pub mod artifacts;
pub mod attention;
pub mod breadth_depth;
pub mod client_relay;
pub(crate) mod command;
pub mod components;
pub mod concept;
pub mod controls;
pub mod execution;
pub mod expert_request;
pub mod home;
pub(crate) mod i18n;
pub mod impact;
pub(crate) mod key_questions;
pub(crate) mod live_updates;
pub(crate) mod locale_switch;
pub mod login;
pub mod official;
pub mod online_material;
pub(crate) mod page_title;
pub mod reconsideration;
pub(crate) mod refusal;
pub mod routes;
pub mod scope_objection;
pub mod sharing;
pub mod sharing_policy;
pub mod understanding;
pub mod wording_clarification;
pub(crate) mod wording_refinement;
pub mod workbench;

pub use routes::Route;

#[cfg(all(test, feature = "server"))]
mod a11y_shell_keyflow_tests;
#[cfg(all(test, feature = "server"))]
mod locale_ssr_tests;
#[cfg(test)]
mod test_support;
