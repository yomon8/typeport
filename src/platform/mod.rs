use crate::{
    input::{Action, Result},
    input::{Job, Text, Window},
};
#[cfg(all(windows, target_arch = "x86_64", not(feature = "mock")))]
mod native;
#[cfg(all(windows, target_arch = "x86_64", not(feature = "mock")))]
pub use native::*;
#[cfg(feature = "mock")]
mod mock {
    use super::*;
    pub const MODE: &str = "mock";
    pub fn foreground() -> Window {
        Window {
            handle: 1,
            pid: 1,
            app: "Notepad.exe".into(),
        }
    }
    pub fn write(_: &Job, _: &Text, to: Option<&Window>) -> Result<Action> {
        Ok(if to.is_some() {
            Action::MockPaste
        } else {
            Action::MockClipboard
        })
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
#[cfg(not(any(feature = "mock", all(windows, target_arch = "x86_64"))))]
compile_error!("Use --features mock for development outside Windows x64");
