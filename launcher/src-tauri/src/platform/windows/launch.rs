use std::process::Command;
pub fn command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

use crate::{
    config::{Config, GAME_EXE},
    process::Kind,
};
use anyhow::Result;
use std::{ffi::OsStr, path::Path};
pub(crate) struct LaunchContext;
impl LaunchContext {
    pub(crate) fn new(_: &mut Config, _: Kind) -> Result<Self> {
        Ok(Self)
    }
    pub(crate) fn child(&self, c: &Config, root: &Path, _: Kind) -> Command {
        let mut cmd = command(&c.paths.larp_exe);
        cmd.current_dir(root);
        for (key, _) in std::env::vars_os() {
            if crate::process::is_managed_larp_env(&key.to_string_lossy().to_ascii_uppercase()) {
                cmd.env_remove(key);
            }
        }
        cmd
    }
    pub(crate) fn inherited(&self, _: &str) -> Option<&OsStr> {
        None
    }
    pub(crate) fn play(&self, cmd: &mut Command, c: &Config) {
        cmd.arg("run")
            .arg(c.paths.game_dir.join(GAME_EXE))
            .arg("--execute");
    }
    pub(crate) fn preflight(&self, _: &Command, _: bool) -> Result<String> {
        Ok(String::new())
    }
}
pub(crate) fn prepare(cmd: &mut Command, c: &Config, translate: bool) {
    cmd.arg(if translate {
        "translate"
    } else {
        "prepare-shaders"
    })
    .arg(&c.paths.game_dir);
}
pub(crate) fn validate_runtime(_: &Path) -> Result<()> {
    Ok(())
}

pub(crate) struct RunningChild {
    pub(crate) child: std::process::Child,
    /// The job holding vodka.exe and anything it starts: a game that
    /// relaunches itself is still running, so its save profile stays locked.
    job: Option<crate::job::Job>,
    exited: Option<std::process::ExitStatus>,
}
impl RunningChild {
    pub(crate) fn spawn(
        cmd: Command,
        installation: &mut crate::instance::Installation,
    ) -> Result<Self> {
        use anyhow::Context;
        let child = installation.spawn(cmd).context("Starting vodka.exe")?;
        let job = crate::job::Job::holding(&child);
        Ok(Self { child, job, exited: None })
    }
    /// vodka.exe's exit status, once it and everything it started have ended.
    pub(crate) fn poll(&mut self, cancel: bool) -> Result<Option<std::process::ExitStatus>> {
        if cancel {
            // Stop ends a relaunched game too.
            if let Some(job) = &self.job {
                job.terminate();
            }
            if self.child.try_wait()?.is_none() {
                self.child.kill()?;
            }
        }
        if self.exited.is_none() {
            self.exited = self.child.try_wait()?;
        }
        let rest_ended = self.job.as_ref().is_none_or(|job| job.running() == 0);
        Ok(self.exited.filter(|_| rest_ended))
    }
}

impl LaunchContext {
    pub(crate) fn settings_changes(
        &self,
        _: &Config,
        changes: crate::settings::Values,
    ) -> crate::settings::Values {
        changes
    }
    pub(crate) fn warp(&self) -> Option<std::ffi::OsString> {
        std::env::var_os("LARP_WARP")
    }
    pub(crate) fn mouse_override(&self) -> Option<std::ffi::OsString> {
        std::env::var_os("LARP_MOUSE_RAW_THREAD")
    }
}
