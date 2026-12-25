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

#[cfg(target_os = "macos")]
pub fn available() -> Option<u64> {
    let output = Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    let whole: u64 = String::from_utf8(output.stdout).ok()?.trim().parse().ok()?;
    Some(whole / 10 * 7)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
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

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn held(_: &[u32]) -> HashMap<u32, u64> {
    HashMap::new()
}
