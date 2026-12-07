//! Lock / sleep / restart / shutdown. Only ever called by `RealBackend`; tests use `RecordingBackend`.
use anyhow::{bail, Context};
use std::os::windows::process::CommandExt;
use std::process::Command;
use tessel_core::config::PowerCmd;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Arguments for `shutdown.exe`, or `None` if the command isn't done through it.
pub fn shutdown_args(c: PowerCmd) -> Option<[&'static str; 3]> {
    match c {
        PowerCmd::Shutdown => Some(["/s", "/t", "0"]),
        PowerCmd::Restart => Some(["/r", "/t", "0"]),
        PowerCmd::Lock | PowerCmd::Sleep => None,
    }
}

pub(super) fn run(c: PowerCmd) -> anyhow::Result<()> {
    if let Some(args) = shutdown_args(c) {
        Command::new("shutdown").args(args).creation_flags(CREATE_NO_WINDOW).spawn().context("running shutdown.exe")?;
        return Ok(());
    }
    match c {
        PowerCmd::Lock => unsafe { LockWorkStation() }.context("LockWorkStation")?,
        PowerCmd::Sleep => {
            // hibernate=false, force=false, disable_wake_events=false
            if !unsafe { SetSuspendState(false, false, false) } {
                bail!("SetSuspendState failed");
            }
        }
        PowerCmd::Shutdown | PowerCmd::Restart => unreachable!("handled above"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_and_restart_args() {
        assert_eq!(shutdown_args(PowerCmd::Shutdown), Some(["/s", "/t", "0"]));
        assert_eq!(shutdown_args(PowerCmd::Restart), Some(["/r", "/t", "0"]));
        assert_eq!(shutdown_args(PowerCmd::Lock), None);
        assert_eq!(shutdown_args(PowerCmd::Sleep), None);
    }
}
