/// Clipboard and selection capture.
///
/// On Windows: read the pre-selection clipboard, simulate Ctrl+C on the
/// foreground window, read the new clipboard and diff. The original
/// clipboard content is restored asynchronously so the user's clipboard
/// survives the capture (design constraint C1).
///
/// Selection capture reads back whatever the app put on the clipboard,
/// which may contain internal formats; only plain text is used.

#[cfg(target_os = "windows")]
pub fn current_clipboard_text() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    cb.get_text().ok()
}

#[cfg(target_os = "windows")]
pub fn capture_selection(before: Option<String>) -> Option<String> {
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};

    let mut enigo = Enigo::new(&Settings::default()).ok()?;
    enigo.key(Key::Control, Direction::Press).ok()?;
    enigo.key(Key::Unicode('c'), Direction::Click).ok()?;
    enigo.key(Key::Control, Direction::Release).ok()?;
    drop(enigo);

    // Give the target app a moment to put the selection on the clipboard.
    std::thread::sleep(std::time::Duration::from_millis(80));

    let after = current_clipboard_text();

    // Restore the user's previous clipboard content shortly after reading,
    // best-effort only.
    if let Some(old) = before.clone() {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(old);
            }
        });
    }

    match after {
        Some(text) if !text.trim().is_empty() && Some(text.trim()) != before.as_deref().map(str::trim) => {
            Some(text)
        }
        _ => None,
    }
}

#[cfg(target_os = "windows")]
/// Lowercase executable file name of the current foreground window,
/// e.g. "explorer.exe". Returns None when the lookup fails; callers then
/// treat the exclusion list as empty (requirements 6.4).
pub fn foreground_process_name() -> Option<String> {
    use std::path::Path;

    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && len > 0 {
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            Path::new(&path)
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
        } else {
            None
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn current_clipboard_text() -> Option<String> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn capture_selection(_before: Option<String>) -> Option<String> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn foreground_process_name() -> Option<String> {
    None
}

/// True when the foreground app must be ignored for drag-select capture.
pub fn is_excluded(excluded: &[String], process: &str) -> bool {
    let p = process.to_lowercase();
    excluded.iter().any(|e| e.to_lowercase() == p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_matches_case_insensitive() {
        let list = vec!["cmd.exe".to_string(), "Terminal.exe".to_string()];
        assert!(is_excluded(&list, "CMD.exe"));
        assert!(is_excluded(&list, "terminal.EXE"));
    }

    #[test]
    fn exclusion_misses_unknown_process() {
        let list = vec!["cmd.exe".to_string()];
        assert!(!is_excluded(&list, "explorer.exe"));
    }

    #[test]
    fn exclusion_empty_list_never_matches() {
        assert!(!is_excluded(&[], "cmd.exe"));
    }
}
