//! Opening a URL in the app that takes it: the page in the browser at start, and on Windows an editor's URL, the
//! switchboard's fallback (#1209).

use std::io;

/// Opens `url` in the default browser: `open` on macOS, `xdg-open` on Linux.
#[cfg(unix)]
pub fn open_url(url: &str) -> io::Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(url)
        .status()
        .map(drop)
}

/// Opens `url` in the program its scheme is registered to through `ShellExecuteExW`, never `cmd /c start`, whose `%`
/// expansion would meet a percent-encoded path (#936, "Browser opener"). `SEE_MASK_NOASYNC` makes it finish before it
/// returns, as its docs ask of a caller that may exit next, which a second start does.
#[cfg(windows)]
pub fn open_url(url: &str) -> io::Result<()> {
    use windows_sys::Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx},
        UI::{
            Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };
    let (verb, file) = (wide("open"), wide(url));
    // SAFETY: the reserved pointer is null, as the call requires. Its result is ignored: a thread that already set COM
    // up, in either model, still opens the URL.
    unsafe {
        CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: `info` is a whole `SHELLEXECUTEINFOW` with its size set; `verb` and `file` are NUL-terminated UTF-16 that
    // outlive the call; every other pointer is null, which the call accepts.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Whether Windows has a program registered for `scheme`'s URLs: the scheme's `URL Protocol` value, for this user or the
/// machine.
#[cfg(windows)]
pub fn registered(scheme: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW},
    };
    let (key, value) = (wide(scheme), wide("URL Protocol"));
    // SAFETY: `key` and `value` are NUL-terminated UTF-16 that outlive the call; the null pointers ask for no data back.
    let found = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    found == ERROR_SUCCESS
}

/// No scheme off Windows, where an installed editor is known by its app (`Switchboard::installed`).
#[cfg(unix)]
pub fn registered(_: &str) -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
