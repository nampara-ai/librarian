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
    let limit = number("/sys/fs/cgroup/memory.max")
        .map(|most| most.saturating_sub(number("/sys/fs/cgroup/memory.current").unwrap_or(0)));
    Some(limit.map_or(whole, |limit| whole.min(limit)))
}

// Sample the memory available alongside the editor and local models
// once before sizing the worker pool. Installed RAM supplies a ceiling.
// Exclude active, wired, compressed and swapped pages from the estimate.
#[cfg(target_os = "macos")]
fn reclaimable() -> Option<u64> {
    let out = Command::new("/usr/bin/vm_stat")
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    out.status.success().then_some(())?;
    let report = std::str::from_utf8(&out.stdout).ok()?;
    let bytes: u64 = report
        .lines()
        .next()?
        .split_once("page size of ")?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |label: &str| {
        report
            .lines()
            .find_map(|line| line.strip_prefix(label))?
            .trim()
            .trim_end_matches('.')
            .parse::<u64>()
            .ok()
    };
    pages("Pages free:")?
        .checked_add(pages("Pages inactive:")?)?
        .checked_mul(bytes)
}

#[cfg(target_os = "macos")]
pub fn available() -> Option<u64> {
    let installed = Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let ceiling = installed.map(|whole| whole / 10 * 7);
    match (ceiling, reclaimable()) {
        (Some(max), Some(free)) => Some(max.min(free)),
        (None, Some(free)) => Some(free),
        // Missing system tools must not grant unlimited parser concurrency.
        (_, None) => Some(ceiling.unwrap_or(u64::MAX).min(2 << 30)),
    }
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
    // Sandboxed commands may not be able to launch /bin/ps. Read the
    // bytes from each owned worker without starting any helper processes.
    processes
        .iter()
        .filter_map(|&id| {
            let pid = libc::pid_t::try_from(id).ok()?;
            let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
            let size = size_of::<libc::proc_taskinfo>() as libc::c_int;
            // SAFETY: PROC_PIDTASKINFO accepts a writable proc_taskinfo of this
            // size. Ignore failures and short reads before accessing the field.
            let got = unsafe {
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDTASKINFO,
                    0,
                    info.as_mut_ptr().cast(),
                    size,
                )
            };
            if got != size {
                return None;
            }
            // SAFETY: libproc returned a complete proc_taskinfo.
            Some((id, unsafe { info.assume_init() }.pti_resident_size))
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
