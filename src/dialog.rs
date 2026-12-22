//! Native file and folder pickers: the Win32 dialogs on Windows, `rfd` (GTK / portal / Cocoa) elsewhere.

#[cfg(windows)]
mod win {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn open_file(title: &str, kind: &str) -> Option<String> {
        let f = match kind {
            "exe" => "Java (java.exe;javaw.exe)\0java.exe;javaw.exe\0All files\0*.*\0\0",
            "png" => "PNG (*.png)\0*.png\0\0",
            _ => "Instances and packs (*.zip;*.mrpack)\0*.zip;*.mrpack\0All files\0*.*\0\0",
        };
        let filter: Vec<u16> = f.encode_utf16().collect();
        let mut buf = [0u16; 2048];
        let t = wide(title);
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = crate::native::win::handle() as _;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
        if unsafe { GetOpenFileNameW(&mut ofn) } != 0 {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..n]))
        } else {
            None
        }
    }

    /// The folder picker of Windows Explorer (address bar, search, quick access).
    pub fn open_folder(title: &str) -> Option<String> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
        let run = || -> windows::core::Result<String> {
            // SAFETY: plain COM calls on this thread; the returned string is copied and then freed as documented
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
                d.SetTitle(&HSTRING::from(title))?;
                let owner = crate::native::win::handle();
                d.Show((owner != 0).then_some(HWND(owner as *mut _)))?;
                let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                Ok(path)
            }
        };
        // cancelling is reported as an error as well
        run().ok().filter(|p| !p.is_empty())
    }
}
/// Blocks until the window is closed; call it from `spawn_blocking`.
pub fn pick(kind: &str, title: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let title = &crate::native::i18n::tr(title);
        if kind == "folder" {
            win::open_folder(title)
        } else {
            win::open_file(title, kind)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (kind, title);
        None
    }
}

/// The same as [`pick`] without blocking the caller: Win32 dialogs run on a blocking thread, the other platforms use
/// rfd's async API (on macOS the panel has to be shown from the main thread, which rfd takes care of).
pub async fn pick_async(kind: &'static str, title: String) -> Option<String> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(move || pick(kind, &title)).await.ok().flatten()
    }
    #[cfg(not(windows))]
    {
        let d = rfd::AsyncFileDialog::new().set_title(&title);
        let d = match kind {
            "folder" => return d.pick_folder().await.map(|h| h.path().to_string_lossy().to_string()),
            "exe" => d,
        "png" => d.add_filter("PNG", &["png"]),
            _ => d.add_filter("Instances and packs", &["zip", "mrpack"]),
        };
        d.pick_file().await.map(|h| h.path().to_string_lossy().to_string())
    }
}
