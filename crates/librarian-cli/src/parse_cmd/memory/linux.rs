//! Size the initial reader pool against the current process's visible hierarchy.
//! A service manager can restrict a slice while leaving its children unlimited.
use std::{
    fs,
    io::{self, ErrorKind},
    path::{Component, Path},
};

pub fn available() -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    let mut room = line
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)?;
    let own = fs::read_to_string("/proc/self/cgroup").ok()?;
    let mounts = fs::read_to_string("/proc/self/mountinfo").ok()?;
    // On a hybrid system only one hierarchy can own the memory controller.
    let mut unified = None;
    let mut legacy = None;
    for line in own.lines() {
        let mut fields = line.splitn(3, ':').skip(1);
        let controllers = fields.next()?;
        if controllers.is_empty() {
            unified = fields.next();
        } else if memory(controllers) {
            legacy = fields.next();
        }
    }
    let Some(group) = legacy.or(unified) else {
        return Some(room);
    };
    let group = Path::new(group);
    if !group.is_absolute() || group.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let old = legacy.is_some();
    let mut visible = false;
    for line in mounts.lines() {
        let Some((paths, mount)) = line.split_once(" - ") else {
            continue;
        };
        let mut fields = mount.split_whitespace();
        let Some(kind) = fields.next() else { continue };
        if old {
            if kind != "cgroup" || !fields.nth(1).is_some_and(memory) {
                continue;
            }
        } else if kind != "cgroup2" {
            continue;
        }
        let mut paths = paths.split_whitespace().skip(3);
        let root = unescape(paths.next()?);
        let mountpoint = unescape(paths.next()?);
        let mountpoint = Path::new(&mountpoint);
        // Both names are relative to the current cgroup namespace.
        let Ok(relative) = group.strip_prefix(&root) else {
            continue;
        };
        let leaf = mountpoint.join(relative);
        // A narrower alias must not hide an inaccessible ancestor.
        if !fs::metadata(&leaf).ok()?.is_dir() {
            return None;
        }
        for folder in leaf.ancestors() {
            if let Some(allowance) = remaining(folder, old).ok()? {
                visible = true;
                room = room.min(allowance);
            }
            if folder == mountpoint {
                // The real v2 root has neither a limit nor a cgroup.type.
                // A delegated subtree without controller files is ambiguous.
                if !old && !folder.join("cgroup.type").try_exists().ok()? {
                    visible = true;
                }
                break;
            }
        }
    }
    visible.then_some(room)
}

fn memory(kinds: &str) -> bool {
    kinds.split(',').any(|kind| kind == "memory")
}

fn unescape(field: &str) -> String {
    // Decode the backslash last to avoid interpreting literal octal names.
    field
        .replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

fn bytes(field: &str) -> io::Result<u64> {
    field
        .trim()
        .parse()
        .map_err(|e| io::Error::new(ErrorKind::InvalidData, e))
}

// A missing file is normal at the root or when an ancestor has not
// delegated this controller. Other read failures make the estimate unknown.
fn remaining(path: &Path, old: bool) -> io::Result<Option<u64>> {
    let caps = if old {
        [
            ("memory.limit_in_bytes", "memory.usage_in_bytes"),
            ("memory.memsw.limit_in_bytes", "memory.memsw.usage_in_bytes"),
        ]
    } else {
        // high can trigger heavy reclaim well before the hard limit.
        [
            ("memory.max", "memory.current"),
            ("memory.high", "memory.current"),
        ]
    };
    let mut room = None;
    let mut cache = None;
    for (bound, usage) in caps {
        let cap = match fs::read_to_string(path.join(bound)) {
            Ok(n) if n.trim() == "max" => u64::MAX,
            Ok(n) => bytes(&n)?,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let remaining = if cap == u64::MAX {
            cap
        } else {
            let used = bytes(&fs::read_to_string(path.join(usage))?)?;
            let reclaimable = *cache.get_or_insert_with(|| cold(path, old).unwrap_or(0));
            cap.saturating_sub(used.saturating_sub(reclaimable))
        };
        room = Some(remaining.min(room.unwrap_or(u64::MAX)));
    }
    Ok(room)
}

fn stat(text: &str, name: &str) -> Option<u64> {
    text.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))?
        .trim()
        .parse()
        .ok()
}

// Estimate only inactive file pages, discounting pending writes. Do not
// borrow protected pages from other services in a v2 subtree.
fn cold(path: &Path, old: bool) -> Option<u64> {
    let (inactive, dirty, writing) = if old {
        ("total_inactive_file", "total_dirty", "total_writeback")
    } else {
        let counts = fs::read_to_string(path.join("cgroup.stat")).ok()?;
        if stat(&counts, "nr_descendants")? != 0 {
            return None;
        }
        ("inactive_file", "file_dirty", "file_writeback")
    };
    let info = fs::read_to_string(path.join("memory.stat")).ok()?;
    Some(
        stat(&info, inactive)?
            .saturating_sub(stat(&info, dirty)?)
            .saturating_sub(stat(&info, writing)?),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pages of files fill every group with a limit after a while.
    #[test]
    fn clean_file_pages_are_free_in_both_interfaces() {
        let folder = tempfile::tempdir().unwrap();
        let left = |old: bool, files: &[(&str, &str)]| {
            for (name, text) in files {
                fs::write(folder.path().join(name), text).unwrap();
            }
            remaining(folder.path(), old).unwrap()
        };
        assert_eq!(left(false, &[]), None);
        let present = [
            ("memory.max", "1000\n"),
            ("memory.high", "max\n"),
            ("memory.current", "900\n"),
            ("cgroup.stat", "nr_descendants 0\n"),
            (
                "memory.stat",
                "inactive_file 300\nfile_dirty 40\nfile_writeback 10\n",
            ),
        ];
        assert_eq!(left(false, &present), Some(350));
        assert_eq!(left(false, &[("memory.high", "800\n")]), Some(150));
        // The pages below another group can be protected.
        assert_eq!(
            left(false, &[("cgroup.stat", "nr_descendants 1\n")]),
            Some(0)
        );
        let earlier = [
            ("memory.limit_in_bytes", "1000\n"),
            ("memory.usage_in_bytes", "900\n"),
            (
                "memory.stat",
                "inactive_file 1\ntotal_inactive_file 300\ntotal_dirty 0\ntotal_writeback 0\n",
            ),
        ];
        assert_eq!(left(true, &earlier), Some(400));
    }
}
