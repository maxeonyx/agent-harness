//! The keeper on Windows: [`Windows`], its [`Platform`](crate::platform::Platform)
//! over Max's own Edge, built from plain blocking calls: where Edge's data
//! is, whether it runs and starting it ([`edge`]), clicking its Allow
//! ([`allow`]), bringing a window forward (`raise`) and handing over to a new build ([`build`]). Clients reach
//! it through its named pipe ([`pipe`]), and it logs to a file ([`log`]).

pub mod allow;
pub mod build;
pub mod edge;
pub mod log;
pub mod pipe;
mod platform;
mod raise;

pub use platform::Windows;

/// Text for a Windows error: the call that failed and what Windows said.
fn failed(what: &str, e: ::windows::core::Error) -> String {
    format!("{what}: {}", e.message())
}
