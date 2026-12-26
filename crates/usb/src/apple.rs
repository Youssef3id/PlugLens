//! Windows has no driver for iPhones of its own. This finds out what is missing when one is
//! plugged in but cannot be reached.

use std::fmt;

/// Apple's own installer. The iTunes in the Microsoft Store does not always start the service
/// that we need.
pub const DRIVER_URL: &str = "https://www.apple.com/itunes/download/win64";

/// Why an iPhone that is plugged in cannot be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// Apple's driver is not installed.
    Driver,
    /// It is installed, but its service is not running.
    Service,
    /// The service runs, but does not see the iPhone.
    Trust,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Driver => "the iPhone is plugged in, but Apple's driver is not installed",
            Self::Service => "the iPhone is plugged in, but Apple's driver is not running",
            Self::Trust => "the iPhone is plugged in, but it is locked or does not trust this PC",
        })
    }
}

impl std::error::Error for Missing {}

/// None if no iPhone is plugged in. `answers` tells whether Apple's service could be reached.
#[cfg(windows)]
pub fn missing(answers: bool) -> Option<Missing> {
    if !windows::plugged_in(windows_sys::w!("USB"))
        .iter()
        .any(|id| is_iphone(id))
    {
        return None;
    }
    Some(if answers {
        Missing::Trust
    } else if windows::service_is_installed() {
        Missing::Service
    } else {
        Missing::Driver
    })
}

/// Elsewhere the system comes with everything that is needed.
#[cfg(not(windows))]
pub fn missing(_answers: bool) -> Option<Missing> {
    None
}

/// Reads names such as `USB\VID_05AC&PID_12A8\0000811000...`. Apple uses 1290 to 12AF for
/// iPhones and iPads, and other numbers for keyboards and mice.
#[cfg(any(windows, test))]
fn is_iphone(id: &str) -> bool {
    let id = id.to_ascii_uppercase();
    id.strip_prefix(r"USB\VID_05AC&PID_")
        .and_then(|rest| u16::from_str_radix(rest.get(..4)?, 16).ok())
        .is_some_and(|product| (0x1290..=0x12AF).contains(&product))
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_Device_ID_List_SizeW,
        CM_Get_Device_ID_ListW, CR_SUCCESS,
    };
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS,
    };
    use windows_sys::core::PCWSTR;
    use windows_sys::w;

    /// The devices that are there now. `kind` is how they are connected, and ends with a zero.
    pub fn plugged_in(kind: PCWSTR) -> Vec<String> {
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut length = 0;
        // SAFETY: the filter ends with a zero, and `length` outlives the call.
        let result = unsafe { CM_Get_Device_ID_List_SizeW(&mut length, kind, flags) };
        if result != CR_SUCCESS {
            return Vec::new();
        }
        let mut names = vec![0u16; length as usize];
        // SAFETY: `names` has room for `length` characters.
        let result = unsafe { CM_Get_Device_ID_ListW(kind, names.as_mut_ptr(), length, flags) };
        if result != CR_SUCCESS {
            return Vec::new();
        }
        names
            .split(|c| *c == 0)
            .filter(|name| !name.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }

    pub fn service_is_installed() -> bool {
        // SAFETY: the names end with a zero, and each handle is closed once.
        unsafe {
            let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if manager.is_null() {
                return false;
            }
            let name = w!("Apple Mobile Device Service");
            let service = OpenServiceW(manager, name, SERVICE_QUERY_STATUS);
            CloseServiceHandle(manager);
            if service.is_null() {
                return false;
            }
            CloseServiceHandle(service);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::is_iphone;

    /// Every Windows PC has devices of this kind, also one without USB. Wine has none.
    #[cfg(windows)]
    #[test]
    fn windows_lists_its_devices() {
        let found = super::windows::plugged_in(windows_sys::w!("ROOT"));
        assert!(found.iter().any(|id| id.starts_with("ROOT\\")), "{found:?}");
    }

    #[test]
    fn tells_iphones_from_other_usb_devices() {
        assert!(is_iphone(r"USB\VID_05AC&PID_12A8\00008101000A1B2C3D4E001E"));
        assert!(is_iphone(r"usb\vid_05ac&pid_12a8&mi_00\6&1a2b3c&0&0000"));
        for other in [
            r"USB\VID_05AC&PID_024F\keyboard",
            r"USB\VID_18D1&PID_12A8\another-maker",
            r"USB\ROOT_HUB30\4&1&0&0",
            r"USB\VID_05AC&PID_12",
            "",
        ] {
            assert!(!is_iphone(other), "{other}");
        }
    }
}
