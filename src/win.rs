use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::Threading::{
    GetProcessHandleCount, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn process_name(pid: u32) -> String {
    if pid == 0 {
        return "Unknown".to_string();
    }

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return "Unknown".to_string();
        }

        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(handle);

        if ok == 0 {
            return "Unknown".to_string();
        }

        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or(path.as_str())
            .to_string()
    }
}

pub fn handle_count(pid: u32) -> u32 {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid);
        if handle.is_null() {
            return 0;
        }

        let mut count = 0u32;
        let ok = GetProcessHandleCount(handle, &mut count);
        CloseHandle(handle);
        if ok != 0 {
            count
        } else {
            0
        }
    }
}

pub fn thread_count(pid: u32) -> u32 {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return 0;
        }

        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;

        if Thread32First(snapshot, &mut entry) == 0 {
            CloseHandle(snapshot);
            return 0;
        }

        let mut count = 0u32;
        loop {
            if entry.th32OwnerProcessID == pid {
                count += 1;
            }
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            if Thread32Next(snapshot, &mut entry) == 0 {
                break;
            }
        }

        CloseHandle(snapshot);
        count
    }
}

pub fn shell_execute_runas(file: &str, params: &str) -> bool {
    let operation = wide("runas");
    let file_w = wide(file);
    let params_w = wide(params);

    unsafe {
        let result = ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file_w.as_ptr(),
            params_w.as_ptr(),
            std::ptr::null(),
            1,
        );
        result as isize > 32
    }
}

pub fn open_url(url: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
}
