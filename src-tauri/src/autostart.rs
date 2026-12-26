//! Windows native OS helpers:
//! - Autostart via HKCU\Software\Microsoft\Windows\CurrentVersion\Run (`--minimized`)
//! - Ultra-fast Win32 process enumeration (`CreateToolhelp32Snapshot`) for Game Auto-Profiles
//! - Native Windows Toast notifications for low battery alerts

use anyhow::Result;
use std::collections::BTreeSet;
use tracing::{debug, warn};

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "OpenArctisCompanion";
const SINGLE_INSTANCE_MUTEX: &str = r"Local\OpenArctisCompanion_SingleInstance_Mutex_v1";

/// RAII handle holding the Windows named mutex that prevents two instances from
/// competing for the headset's single Bluetooth RFCOMM SPP channel.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: isize,
}

impl SingleInstanceGuard {
    /// Try to acquire the single-instance lock.
    /// If another instance is already running, brings its window to the foreground
    /// (even if minimized/hidden to the system tray) and returns `None`.
    pub fn acquire_or_focus_existing() -> Option<Self> {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
            use windows::Win32::System::Threading::CreateMutexW;
            use windows::Win32::UI::WindowsAndMessaging::{
                FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
            };

            let name_w: Vec<u16> = SINGLE_INSTANCE_MUTEX
                .encode_utf16()
                .chain(Some(0))
                .collect();
            unsafe {
                let Ok(handle) = CreateMutexW(None, true, PCWSTR(name_w.as_ptr())) else {
                    return Some(Self { handle: 0 });
                };
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    // Wake up existing window (works even when hidden to system tray)
                    let title_w: Vec<u16> = "Open Arctis Companion"
                        .encode_utf16()
                        .chain(Some(0))
                        .collect();
                    if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
                        if !hwnd.0.is_null() {
                            let _ = ShowWindow(hwnd, SW_SHOW);
                            let _ = ShowWindow(hwnd, SW_RESTORE);
                            let _ = SetForegroundWindow(hwnd);
                        }
                    }
                    return None;
                }
                Some(Self {
                    handle: handle.0 as isize,
                })
            }
        }
        #[cfg(not(windows))]
        {
            Some(Self {})
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.handle != 0 {
            use windows::Win32::Foundation::{CloseHandle, HANDLE};
            use windows::Win32::System::Threading::ReleaseMutex;
            unsafe {
                let h = HANDLE(self.handle as *mut core::ffi::c_void);
                let _ = ReleaseMutex(h);
                let _ = CloseHandle(h);
            }
            self.handle = 0;
        }
    }
}

pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        };
        let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().chain(Some(0)).collect();
        let val_name: Vec<u16> = RUN_VALUE_NAME.encode_utf16().chain(Some(0)).collect();
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let mut size = 0u32;
            let exists = RegQueryValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                None,
                None,
                None,
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            exists
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn set_autostart_enabled(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_WRITE, REG_SZ,
        };
        let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().chain(Some(0)).collect();
        let val_name: Vec<u16> = RUN_VALUE_NAME.encode_utf16().chain(Some(0)).collect();
        let mut hkey = HKEY::default();
        unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_WRITE,
                &mut hkey,
            )
            .ok()?;

            let res = if enabled {
                let exe = std::env::current_exe()?;
                let cmd = format!("\"{}\" --minimized", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(Some(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                RegSetValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    0,
                    REG_SZ,
                    Some(bytes),
                )
                .ok()
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
                Ok(())
            };
            let _ = RegCloseKey(hkey);
            res?;
        }
        debug!("Windows autostart set to {enabled}");
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

/// Enumerate all currently running process executable names (e.g. `cs2.exe`, `chrome.exe`)
/// using Win32 ToolHelp snapshot — sub-millisecond, zero subprocess overhead.
pub fn list_running_process_names() -> Vec<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };

        let mut names = BTreeSet::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Vec::new();
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    if !name.is_empty() && name.to_ascii_lowercase().ends_with(".exe") {
                        names.insert(name);
                    }
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        names.into_iter().collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Normalize any BCP-47 / POSIX locale tag (e.g. "ru-RU", "zh_CN", "de") into one of the
/// 13 supported language codes, defaulting to English (`"en"`).
pub fn normalize_supported_language(raw: &str) -> &'static str {
    let base = raw
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match base.as_str() {
        "ru" => "ru",
        "uk" => "uk",
        "de" => "de",
        "fr" => "fr",
        "es" => "es",
        "pt" => "pt",
        "pl" => "pl",
        "it" => "it",
        "tr" => "tr",
        "zh" => "zh",
        "ja" => "ja",
        "ko" => "ko",
        _ => "en",
    }
}

/// Detect the user's Windows UI/regional locale from `HKCU\Control Panel\International\LocaleName`
/// (with English `"en"` fallback if unavailable or unsupported).
pub fn detect_system_language() -> &'static str {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        };
        let subkey: Vec<u16> = r"Control Panel\International"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let val_name: Vec<u16> = "LocaleName".encode_utf16().chain(Some(0)).collect();
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                let mut buf = [0u16; 64];
                let mut byte_len = (buf.len() * std::mem::size_of::<u16>()) as u32;
                let ok = RegQueryValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    None,
                    None,
                    Some(buf.as_mut_ptr() as *mut u8),
                    Some(&mut byte_len),
                )
                .is_ok();
                let _ = RegCloseKey(hkey);
                if ok && byte_len >= 2 {
                    let u16_len = (byte_len as usize) / 2;
                    let slice = &buf[..u16_len.min(buf.len())];
                    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                    let locale = String::from_utf16_lossy(&slice[..end]);
                    return normalize_supported_language(&locale);
                }
            }
        }
        "en"
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG")
            .ok()
            .map(|s| normalize_supported_language(&s))
            .unwrap_or("en")
    }
}

pub fn resolve_effective_language(setting: Option<&str>) -> &'static str {
    match setting.map(str::trim) {
        None | Some("") | Some("auto") => detect_system_language(),
        Some(code) => normalize_supported_language(code),
    }
}

/// Send a native Windows Toast notification (non-blocking background thread) for low battery alerts.
pub fn send_windows_toast(title: &str, body: &str) {
    #[cfg(windows)]
    {
        let title_esc = title.replace('\'', "''").replace('<', "").replace('>', "");
        let body_esc = body.replace('\'', "''").replace('<', "").replace('>', "");
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let script = format!(
                "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
                 $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
                 $xml.LoadXml('<toast><visual><binding template=\"ToastGeneric\"><text>{title_esc}</text><text>{body_esc}</text></binding></visual></toast>'); \
                 $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
                 $notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Open Arctis Companion'); \
                 $notifier.Show($toast)"
            );
            if let Err(e) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
            {
                warn!("Low-battery toast failed: {e}");
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
    }
}
