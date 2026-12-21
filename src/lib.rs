mod auth;
mod cli;
mod input;
mod platform;
mod server;
mod tls;
#[cfg(any(test, all(any(windows, target_os = "linux"), not(feature = "mock"))))]
mod update;
mod web;
pub use cli::run;
type Result<T> = std::result::Result<T, &'static str>;
const VERSION: &str = env!("TYPEPORT_VERSION");
#[used]
static REVISION: &str = env!("TYPEPORT_REVISION");
