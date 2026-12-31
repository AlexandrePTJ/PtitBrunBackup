//! Windows implementation. Nothing here requires administrator rights.

use std::ffi::c_void;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::Win32::Storage::FileSystem::{
    BusTypeUsb, CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
};
use windows::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SPI_GETCLIENTAREAANIMATION, SW_RESTORE, SW_SHOWNORMAL,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow, ShowWindow, SystemParametersInfoW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};

use super::{Platform, Volume};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn external_volumes(&self) -> Vec<Volume> {
        // Without this, an empty card reader could open an "insert a disk" window.
        let mut previous = THREAD_ERROR_MODE::default();
        // SAFETY: plain calls, `previous` outlives them.
        let changed =
            unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut previous)) }.is_ok();
        let drives = unsafe { GetLogicalDrives() };
        let volumes = (0..26u8)
            .filter(|n| drives & (1 << n) != 0)
            .filter_map(|n| external_volume(char::from(b'A' + n)))
            .collect();
        if changed {
            let _ = unsafe { SetThreadErrorMode(previous, None) };
        }
        volumes
    }

    fn display_language(&self) -> Option<String> {
        let mut count = 0;
        let mut length = 0;
        // SAFETY: the first call only computes the length, the second one receives a buffer of
        // that length.
        unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length).ok()?;
            let mut buffer = vec![0u16; length as usize];
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut length,
            )
            .ok()?;
            Some(until_nul(&buffer))
        }
    }

    fn reduced_motion(&self) -> bool {
        let mut animations = BOOL::from(true);
        // SAFETY: this setting is written as a `BOOL`, which outlives the call.
        let result = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut animations).cast::<c_void>()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        result.is_ok() && !animations.as_bool()
    }

    fn keep_awake(&self, awake: bool) {
        let state = if awake { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
        // SAFETY: plain call. The system cancels the request if the thread or the process ends.
        unsafe { SetThreadExecutionState(state) };
    }
}

fn external_volume(letter: char) -> Option<Volume> {
    let root = format!("{letter}:\\");
    let wide_root = HSTRING::from(&root);
    // SAFETY: `wide_root` is a valid string during the call.
    let drive_type = unsafe { GetDriveTypeW(&wide_root) };
    if !matches!(drive_type, DRIVE_REMOVABLE | DRIVE_FIXED) || !is_usb(letter) {
        return None;
    }

    let mut label = [0u16; 261];
    let mut serial = 0;
    // SAFETY: all buffers are valid during the calls.
    unsafe {
        GetVolumeInformationW(&wide_root, Some(&mut label), Some(&mut serial), None, None, None)
            .ok()?;
    }
    Some(Volume {
        id: format!("{:04X}-{:04X}", serial >> 16, serial & 0xFFFF),
        name: until_nul(&label),
        letter: format!("{letter}:"),
        free_bytes: free_bytes(Path::new(&root))?,
        root: PathBuf::from(root),
    })
}

/// Space available on the disk that holds a folder.
pub fn free_bytes(folder: &Path) -> Option<u64> {
    let mut free_bytes = 0;
    // SAFETY: the path and the result are valid during the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free_bytes), None, None) }
        .ok()?;
    Some(free_bytes)
}

/// USB hard drives are often presented as fixed disks, only the bus tells them apart.
fn is_usb(letter: char) -> bool {
    struct Device(HANDLE);
    impl Drop for Device {
        fn drop(&mut self) {
            // SAFETY: the handle is valid and closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    let path = HSTRING::from(format!(r"\\.\{letter}:"));
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut descriptor = STORAGE_DEVICE_DESCRIPTOR::default();
    // SAFETY: the pointers and sizes describe local variables. The descriptor is truncated to the
    // size of the structure, which is allowed.
    unsafe {
        // Asking for no access right is enough to query properties.
        let Ok(handle) = CreateFileW(
            &path,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        ) else {
            return false;
        };
        let device = Device(handle);
        DeviceIoControl(
            device.0,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast::<c_void>()),
            size_of_val(&query) as u32,
            Some((&raw mut descriptor).cast::<c_void>()),
            size_of_val(&descriptor) as u32,
            None,
            None,
        )
        .is_ok()
            && descriptor.BusType == BusTypeUsb
    }
}

fn until_nul(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// Brings the window of the running instance to the front.
pub fn activate_window(title: &str) {
    // SAFETY: plain calls with a valid title.
    unsafe {
        if let Ok(window) = FindWindowW(PCWSTR::null(), &HSTRING::from(title)) {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
    }
}

/// Opens an address in the browser.
pub fn open_page(address: &str) {
    let (open, address) = (HSTRING::from("open"), HSTRING::from(address));
    // SAFETY: the texts are valid during the call.
    unsafe {
        ShellExecuteW(None, &open, &address, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// File being downloaded, with the proxy and the certificates of Windows.
pub struct Response {
    request: Handle,
    // Closed after the request.
    _connection: Handle,
    _session: Handle,
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() { Err(io::Error::last_os_error()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is valid, and used by nothing else.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Requests a file over HTTPS. Redirections are followed, but never to HTTP.
pub fn download(host: &str, path: &str) -> io::Result<Response> {
    let (agent, get) = (HSTRING::from("PtitBrunBackup"), HSTRING::from("GET"));
    let (host, path) = (HSTRING::from(host), HSTRING::from(path));
    let none = PCWSTR::null();
    // SAFETY: the texts, the handles and the buffers are valid during the calls.
    unsafe {
        let session = WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, none, none, 0);
        let session = Handle::new(session)?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000)?;
        let connection = WinHttpConnect(session.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0);
        let connection = Handle::new(connection)?;
        let request = WinHttpOpenRequest(
            connection.0,
            &get,
            &path,
            none,
            none,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        let request = Handle::new(request)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            none,
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(io::Error::other(format!("status {status}")));
        }
        Ok(Response { request, _connection: connection, _session: session })
    }
}

impl Read for Response {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut read = 0;
        let size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        // SAFETY: the buffer is valid during the call, and has at least this size.
        unsafe { WinHttpReadData(self.request.0, buffer.as_mut_ptr().cast(), size, &mut read)? };
        Ok(read as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_can_be_downloaded() {
        // Redirected to another host, like the files of a release.
        let mut text = String::new();
        let path = "/AlexandrePTJ/PtitBrunBackup/raw/main/LICENSE";
        download("github.com", path).unwrap().read_to_string(&mut text).unwrap();
        assert!(text.contains("MIT License"), "{text}");
        assert!(download("github.com", "/AlexandrePTJ/PtitBrunBackup/raw/main/none").is_err());
        assert!(download("ptitbrun-backup.invalid", "/").is_err());
    }

    #[test]
    fn system_drive_is_not_external() {
        let system = std::env::var("SystemDrive").unwrap();
        assert!(WindowsPlatform.external_volumes().iter().all(|v| v.letter != system));
    }

    #[test]
    fn settings_and_sleep_can_be_used() {
        WindowsPlatform.reduced_motion();
        WindowsPlatform.keep_awake(true);
        // SAFETY: plain call, which returns the previous state.
        let previous = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        assert_eq!(previous, ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
    }

    #[test]
    fn display_language_is_a_tag() {
        let tag = WindowsPlatform.display_language().unwrap();
        assert!(tag.len() >= 2 && tag.is_ascii(), "{tag}");
    }
}
