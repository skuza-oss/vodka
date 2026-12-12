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
    let temp = tempfile::Builder::new().suffix(".lnk").tempfile_in(desktop)?.into_temp_path();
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
        .with_context(|| format!("Could not create {}. Existing shortcuts are kept.", destination.display()))?;
    Ok(destination)
}

#[test]
fn quick_play_link_preserves_existing_files_and_sets_the_play_argument() -> Result<()> {
    use windows::Win32::System::Com::STGM_READ;

    let dir = tempfile::tempdir()?;
    let exe = std::env::current_exe()?;
    let path = create(dir.path(), &exe)?;
    let contents = std::fs::read(&path)?;
    assert!(create(dir.path(), &exe).is_err());
    assert_eq!(std::fs::read(&path)?, contents);
    with_com(|| {
        let mut args = [0; 64];
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
            link.GetArguments(&mut args)?;
        }
        assert_eq!(String::from_utf16_lossy(&args).trim_end_matches('\0'), "--play");
        Ok(())
    })
}
