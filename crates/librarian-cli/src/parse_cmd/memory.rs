use std::collections::HashMap;
#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "linux")]
fn number(path: &str) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[cfg(target_os = "linux")]
pub fn available() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let whole = line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024;
    // The limits of a container, in the present and the earlier interface.
    // Pages of files count as used although the kernel gives them up first.
    let limit = [
        ("memory.max", "memory.current", "memory.stat"),
        (
            "memory/memory.limit_in_bytes",
            "memory/memory.usage_in_bytes",
            "memory/memory.stat",
        ),
    ]
    .into_iter()
    .find_map(|(most, used, parts)| {
        let place = |name: &str| format!("/sys/fs/cgroup/{name}");
        let most = number(&place(most))?;
        let parts = std::fs::read_to_string(place(parts)).unwrap_or_default();
        let files = parts
            .lines()
            .find_map(|l| l.strip_prefix("inactive_file ")?.trim().parse().ok());
        let used = number(&place(used)).unwrap_or(0);
        Some(most.saturating_sub(used.saturating_sub(files.unwrap_or(0))))
    });
    Some(limit.map_or(whole, |limit| whole.min(limit)))
}

#[cfg(target_os = "macos")]
pub fn available() -> Option<u64> {
    let output = Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    let whole: u64 = String::from_utf8(output.stdout).ok()?.trim().parse().ok()?;
    Some(whole / 10 * 7)
}

#[cfg(windows)]
pub fn available() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let told = unsafe { GlobalMemoryStatusEx(&mut status) };
    (told != 0).then_some(status.ullAvailPhys)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn available() -> Option<u64> {
    None
}

#[cfg(target_os = "linux")]
pub fn held(processes: &[u32]) -> HashMap<u32, u64> {
    processes
        .iter()
        .filter_map(|id| {
            let text = std::fs::read_to_string(format!("/proc/{id}/status")).ok()?;
            let line = text.lines().find(|l| l.starts_with("RssAnon:"))?;
            let held: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
            Some((*id, held * 1024))
        })
        .collect()
}

#[cfg(target_os = "macos")]
pub fn held(processes: &[u32]) -> HashMap<u32, u64> {
    let list = processes
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let Ok(output) = Command::new("/bin/ps")
        .args(["-o", "pid=,rss=", "-p", &list])
        .output()
    else {
        return HashMap::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some((
                fields.next()?.parse().ok()?,
                fields.next()?.parse::<u64>().ok()? * 1024,
            ))
        })
        .collect()
}

#[cfg(windows)]
pub fn held(processes: &[u32]) -> HashMap<u32, u64> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    let held = |id: u32| {
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let told = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if process.is_null() {
                return None;
            }
            let told = K32GetProcessMemoryInfo(process, &mut counters, size);
            CloseHandle(process);
            told
        };
        (told != 0).then_some((id, counters.PagefileUsage as u64))
    };
    processes.iter().filter_map(|id| held(*id)).collect()
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn held(_: &[u32]) -> HashMap<u32, u64> {
    HashMap::new()
}
