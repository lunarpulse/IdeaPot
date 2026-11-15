pub mod agreement;
pub(crate) mod agreement_forms;
pub(crate) mod ai_output;
pub(crate) mod answer_reuse;
pub mod app;
pub(crate) mod app_shell;
pub mod app_state;
pub mod artifacts;
pub(crate) mod assistant_forms;
pub mod attention;
pub mod breadth_depth;
pub(crate) mod claim_form;
pub(crate) mod claim_record;
pub(crate) mod client_ready;
pub mod client_relay;
pub(crate) mod command;
pub mod components;
pub mod concept;
pub(crate) mod concept_forms;
pub(crate) mod context_header;
pub(crate) mod context_summary;
pub mod controls;
pub mod execution;
pub(crate) mod execution_records;
pub(crate) mod expert_forms;
pub(crate) mod expert_records;
pub mod expert_request;
pub(crate) mod form;
pub mod home;
pub(crate) mod i18n;
pub mod impact;
pub(crate) mod impact_forms;
pub(crate) mod impact_review;
pub(crate) mod key_questions;
pub(crate) mod live_updates;
pub(crate) mod locale_switch;
pub mod login;
pub(crate) mod material_forms;
pub(crate) mod materials;
pub(crate) mod member_states;
pub(crate) mod not_found;
pub(crate) mod objection_forms;
pub mod official;
pub mod online_material;
pub(crate) mod overview;
pub(crate) mod page_title;
pub(crate) mod participation_scope;
pub(crate) mod permission_panel;
pub(crate) mod private_facilitator;
pub mod reconsideration;
pub(crate) mod reconsideration_records;
pub(crate) mod refusal;
pub(crate) mod relation_form;
pub(crate) mod relation_list;
pub(crate) mod review_form;
pub mod routes;
pub mod scope_objection;
pub(crate) mod section_scroll;
pub mod sharing;
pub mod sharing_policy;
pub(crate) mod sharing_preview;
pub(crate) mod topic_areas;
pub(crate) mod topic_forms;
pub(crate) mod topic_frame;
pub(crate) mod topic_links;
pub mod understanding;
pub(crate) mod understanding_forms;
pub(crate) mod upload;
pub mod wording_clarification;
pub(crate) mod wording_refinement;
pub(crate) mod wording_suggestions;
pub mod workbench;
pub(crate) mod workspace_nav;

pub use routes::Route;

#[cfg(all(test, feature = "server"))]
mod a11y_shell_keyflow_tests;
#[cfg(all(test, feature = "server"))]
mod legacy_shell_tests;
#[cfg(all(test, feature = "server"))]
mod locale_ssr_tests;
#[cfg(all(test, feature = "server"))]
mod ssr_pipeline_tests;
#[cfg(test)]
mod test_support;
#[cfg(all(test, feature = "server"))]
mod topic_screen_tests;
