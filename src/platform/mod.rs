use crate::input::{Action, Job, Result, Text, Window};

#[cfg(all(windows, target_arch = "x86_64", not(feature = "mock")))]
mod windows;
#[cfg(all(windows, target_arch = "x86_64", not(feature = "mock")))]
pub use windows::*;

#[cfg(all(target_os = "linux", target_arch = "x86_64", not(feature = "mock")))]
mod linux;
#[cfg(all(target_os = "linux", target_arch = "x86_64", not(feature = "mock")))]
pub use linux::*;

#[cfg(feature = "mock")]
mod mock {
    use super::*;
    pub const MODE: &str = "mock";
    pub struct Backend;
    impl Backend {
        pub fn init() -> crate::Result<Self> {
            Ok(Self)
        }
        pub fn paste_supported(&self) -> bool {
            true
        }
        pub fn startup_notice(&self) -> Option<&'static str> {
            None
        }
        pub fn foreground(&mut self) -> Window {
            Window {
                handle: 1,
                pid: 1,
                app: "Notepad.exe".into(),
            }
        }
        pub fn write(&mut self, _: &Job, _: &Text, to: Option<&Window>) -> Result<Action> {
            Ok(if to.is_some() {
                Action::MockPaste
            } else {
                Action::MockClipboard
            })
        }
    }
    pub fn show(code: &str) -> crate::Result<()> {
        println!("Pairing code: {code} (5 minutes, 5 attempts)");
        Ok(())
    }
    pub fn blocks(s: &str) {
        print!("{s}")
    }
}
#[cfg(feature = "mock")]
pub use mock::*;

#[cfg(not(any(
    feature = "mock",
    all(windows, target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64")
)))]
compile_error!("Use --features mock for development outside Windows/Linux x64");
