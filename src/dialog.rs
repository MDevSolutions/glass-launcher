//! Natywne okna wyboru pliku i folderu (Windows). Na innych systemach zwracają `None`.

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    use windows_sys::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn open_file(title: &str, exe: bool) -> Option<String> {
        let f = if exe { "Java (java.exe;javaw.exe)\0java.exe;javaw.exe\0Wszystkie pliki\0*.*\0\0" } else { "Instancje i paczki (*.zip;*.mrpack)\0*.zip;*.mrpack\0Wszystkie pliki\0*.*\0\0" };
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

/// Blokuje do zamknięcia okna – wołaj z `spawn_blocking`.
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
