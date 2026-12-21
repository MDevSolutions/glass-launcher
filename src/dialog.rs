//! Native file and folder pickers: the Win32 dialogs on Windows, `rfd` (GTK / portal / Cocoa) elsewhere.

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    use windows_sys::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn open_file(title: &str, exe: bool) -> Option<String> {
        let f = if exe { "Java (java.exe;javaw.exe)\0java.exe;javaw.exe\0All files\0*.*\0\0" } else { "Instances and packs (*.zip;*.mrpack)\0*.zip;*.mrpack\0All files\0*.*\0\0" };
        let filter: Vec<u16> = f.encode_utf16().collect();
        let mut buf = [0u16; 2048];
        let t = wide(title);
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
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

    pub fn open_folder(title: &str) -> Option<String> {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as _);
            let t = wide(title);
            let mut bi: BROWSEINFOW = std::mem::zeroed();
            bi.lpszTitle = t.as_ptr();
            bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
            let pidl = SHBrowseForFolderW(&bi);
            if pidl.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
            CoTaskMemFree(pidl as _);
            if ok == 0 {
                return None;
            }
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..n]))
        }
    }
}

/// Blocks until the window is closed; call it from `spawn_blocking`.
pub fn pick(kind: &str, title: &str) -> Option<String> {
    #[cfg(windows)]
    {
        if kind == "folder" {
            win::open_folder(title)
        } else {
            win::open_file(title, kind == "exe")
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
            _ => d.add_filter("Instances and packs", &["zip", "mrpack"]),
        };
        d.pick_file().await.map(|h| h.path().to_string_lossy().to_string())
    }
}
