pub mod app;
pub mod components;
pub mod routes;

pub use routes::Route;

#[cfg(all(test, feature = "server"))]
mod a11y_shell_keyflow_tests;
