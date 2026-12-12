use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface, w},
};

fn with_com<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    // SAFETY: every successful initialization is balanced on this same thread.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let _apartment = Apartment;
    work()
}

pub fn create(desktop: &Path, exe: &Path) -> Result<PathBuf> {
    let destination = desktop.join("VODKA Quick Play.lnk");
    let temp = tempfile::Builder::new()
        .suffix(".lnk")
        .tempfile_in(desktop)?
        .into_temp_path();
    with_com(|| {
        let folder = exe.parent().context("Missing launcher folder")?;
        // SAFETY: the link and file interfaces live inside this COM apartment.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe))?;
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
            link.SetArguments(w!("--play"))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(temp.as_os_str()), true)?;
        }
        Ok(())
    })?;
    temp.persist_noclobber(&destination)
        .with_context(|| destination.display().to_string())?;
    Ok(destination)
}

#[test]
fn quick_play_link_preserves_existing_files_and_sets_the_play_argument() -> Result<()> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::Win32::System::Com::STGM_READ;

    let dir = tempfile::tempdir()?;
    let install = tempfile::Builder::new().prefix("VODKA 測試 ").tempdir()?;
    let exe = install.path().join("vodka-launcher.exe");
    std::fs::write(&exe, b"fixture")?;
    let path = create(dir.path(), &exe)?;
    let contents = std::fs::read(&path)?;
    assert!(create(dir.path(), &exe).is_err());
    assert_eq!(std::fs::read(&path)?, contents);
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
    with_com(|| {
        let mut args = [0; 64];
        let mut target = vec![0u16; 32768];
        let mut folder = vec![0u16; 32768];
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
            link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
            link.GetArguments(&mut args)?;
            link.GetWorkingDirectory(&mut folder)?;
        }
        let read_path = |buffer: &[u16]| -> Result<PathBuf> {
            let end = buffer
                .iter()
                .position(|&ch| ch == 0)
                .context("Unterminated shortcut path")?;
            Ok(PathBuf::from(OsString::from_wide(&buffer[..end])).canonicalize()?)
        };
        assert_eq!(read_path(&target)?, exe.canonicalize()?);
        assert_eq!(read_path(&folder)?, install.path().canonicalize()?);
        assert_eq!(
            String::from_utf16_lossy(&args).trim_end_matches('\0'),
            "--play"
        );
        Ok(())
    })
}
