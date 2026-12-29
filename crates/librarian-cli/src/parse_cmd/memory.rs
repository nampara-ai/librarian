use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "linux")]
fn number(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[cfg(target_os = "linux")]
pub fn available() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let whole = line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024;
    let own = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    Some(groups(&own).iter().filter_map(room).fold(whole, u64::min))
}

/// The groups that may limit the memory of this process, each with the names of
/// its files: from its own group up to the root, in the present and the earlier
/// interface. A service manager sets the limit on the group itself. In a
/// container the path can be that of the host, and only the root is visible.
#[cfg(target_os = "linux")]
fn groups(own: &str) -> Vec<(PathBuf, [&'static str; 2])> {
    let mut found = Vec::new();
    for line in own.lines() {
        let mut parts = line.splitn(3, ':').skip(1);
        let (Some(kinds), Some(path)) = (parts.next(), parts.next()) else {
            continue;
        };
        let (root, names) = if kinds.is_empty() {
            ("/sys/fs/cgroup", ["memory.max", "memory.current"])
        } else if kinds.split(',').any(|kind| kind == "memory") {
            (
                "/sys/fs/cgroup/memory",
                ["memory.limit_in_bytes", "memory.usage_in_bytes"],
            )
        } else {
            continue;
        };
        let path = Path::new(path.trim_start_matches('/'));
        found.extend(path.ancestors().map(|at| (Path::new(root).join(at), names)));
    }
    found
}

/// What a group may still take. Pages of files count as used, although the
/// kernel gives them up before it ends a process. After a while they fill every
/// group that has a limit.
#[cfg(target_os = "linux")]
fn room((folder, [most, used]): &(PathBuf, [&str; 2])) -> Option<u64> {
    let most = number(&folder.join(most))?;
    let used = number(&folder.join(used)).unwrap_or(0);
    let parts = std::fs::read_to_string(folder.join("memory.stat")).unwrap_or_default();
    Some(most.saturating_sub(used.saturating_sub(files(&parts))))
}

/// The pages of files in the statistics of a group. The earlier interface
/// counts the groups below only in the total.
#[cfg(target_os = "linux")]
fn files(parts: &str) -> u64 {
    let part = |name: &str| {
        let value = |name: &str| {
            parts
                .lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(' '))
        };
        value(&format!("total_{name}"))
            .or_else(|| value(name))?
            .trim()
            .parse::<u64>()
            .ok()
    };
    let both = ["inactive_file", "active_file"].into_iter();
    both.filter_map(part).sum()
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn the_limit_of_the_own_group_and_of_every_group_above_it_counts() {
        let of = |own: &str| {
            let list = super::groups(own).into_iter();
            list.map(|(folder, [most, _])| folder.join(most).display().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of("4:cpu,memory:/jobs/one\n3:cpuset:/\n0::/\n"),
            [
                "/sys/fs/cgroup/memory/jobs/one/memory.limit_in_bytes",
                "/sys/fs/cgroup/memory/jobs/memory.limit_in_bytes",
                "/sys/fs/cgroup/memory/memory.limit_in_bytes",
                "/sys/fs/cgroup/memory.max",
            ]
        );
        assert_eq!(
            of("0::/system.slice/reader.service\n").len(),
            3,
            "own group, slice and root"
        );
    }

    #[test]
    fn pages_of_files_are_free_in_both_interfaces() {
        let earlier =
            "inactive_file 1\nactive_file 2\ntotal_inactive_file 30\ntotal_active_file 40\n";
        assert_eq!(super::files(earlier), 70);
        assert_eq!(
            super::files("file_mapped 9\ninactive_file 5\nactive_file 6\n"),
            11
        );
        assert_eq!(super::files(""), 0);
    }
}
