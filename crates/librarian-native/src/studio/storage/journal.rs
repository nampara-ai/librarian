//! Journal and image writes stay relative to the directory that supplied the lock.
use super::{LOG, LockedProject, MAP, png_matches};
use crate::studio::ProjectError;
use anyhow::{Context, Result, ensure};
use rustix::fs::{
    AtFlags, CWD, FileType, Mode, OFlags, Stat, fstat, open, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;
use std::{
    fs::File,
    io::{Read, Write},
    os::fd::AsFd,
    path::Path,
};

fn directory_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

pub(super) fn directory(dir: &Path) -> Result<File> {
    // A trailing slash or "/." would let the kernel follow a final symlink.
    Ok(open(dir.components().as_path(), directory_flags(), Mode::empty())?.into())
}

pub(super) fn regular(root: &File, name: &str) -> Result<File> {
    let entry = statat(root, name, AtFlags::SYMLINK_NOFOLLOW)?;
    ensure!(
        FileType::from_raw_mode(entry.st_mode) == FileType::RegularFile,
        "Expected a regular {name} file"
    );
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = File::from(openat(root, name, flags, Mode::empty())?);
    ensure!(file.metadata()?.is_file(), "Expected a regular {name} file");
    Ok(file)
}

fn same_file(held: &Stat, entry: &Stat) -> bool {
    held.st_dev == entry.st_dev && held.st_ino == entry.st_ino
}

fn points_to(dir: impl AsFd, name: &Path, file: &File) -> Result<bool> {
    let held = fstat(file)?;
    let entry = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(same_file(&held, &entry))
}

/// Keep both inodes alive across requests, even if the user moves the
/// directory and replaces it with an identical copy. Never clone the
/// locked handle here: its advisory lock must end with the transaction.
pub(super) struct Location {
    pub(super) root: File,
    pub(super) map: File,
}

impl Location {
    pub(super) fn bind(dir: &Path, file: &File) -> Result<Self> {
        let root = directory(dir)?;
        let map = regular(&root, MAP)?;
        ensure!(same_file(&fstat(&map)?, &fstat(file)?), ProjectError::Stale);
        Ok(Self { root, map })
    }

    pub(super) fn require(&self, root: &File, map: &File) -> Result<()> {
        ensure!(
            same_file(&fstat(&self.root)?, &fstat(root)?)
                && same_file(&fstat(&self.map)?, &fstat(map)?),
            ProjectError::Moved
        );
        Ok(())
    }
}

impl LockedProject<'_> {
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            points_to(&self.root, Path::new(MAP), &self.anchor)?
                && points_to(&self.root, Path::new(LOG), &self.history)?
                && points_to(CWD, self.dir.components().as_path(), &self.root)?,
            ProjectError::Stale
        );
        super::check_project_root(self.dir)
    }

    pub(super) fn write_record(
        &self,
        name: &str,
        bytes: &[u8],
        verify: impl FnOnce() -> Result<bool>,
        published: ProjectError,
    ) -> Result<()> {
        let mut temp = Pending::stage(&self.root, bytes, || self.check())?;
        let replace = verify()?;
        self.check()?;
        temp.publish(name, replace)?;
        // The rename is visible. Report a published revision on any later
        // failure so a resident client cannot silently retry this mutation.
        (|| -> Result<()> {
            self.root.sync_all()?;
            ensure!(
                points_to(&self.root, Path::new(name), &temp.file)?
                    && points_to(&self.root, Path::new(MAP), &self.anchor)?
                    && (name == LOG || points_to(&self.root, Path::new(LOG), &self.history)?)
                    && points_to(CWD, self.dir.components().as_path(), &self.root)?,
                ProjectError::Stale
            );
            Ok(())
        })()
        .context(published)
    }

    pub(super) fn write_png(&self, hash: &blake3::Hash, bytes: &[u8]) -> Result<()> {
        let assets: File = openat(&self.root, "assets", directory_flags(), Mode::empty())?.into();
        let filename = format!("{hash}.png");
        let name = filename.as_str();
        let open_image = |expected: &Stat| -> Result<File> {
            let file = regular(&assets, name)?;
            ensure!(same_file(expected, &fstat(&file)?), ProjectError::Stale);
            Ok(file)
        };
        let check = |expected: Option<&Stat>| {
            self.check()?;
            ensure!(
                points_to(&self.root, Path::new("assets"), &assets)?,
                ProjectError::Stale
            );
            if let Some(before) = expected {
                // Also catch an in-place edit during a long read or sync.
                let now = statat(&assets, name, AtFlags::SYMLINK_NOFOLLOW)?;
                ensure!(
                    same_file(before, &now)
                        && before.st_size == now.st_size
                        && before.st_ctime == now.st_ctime
                        && before.st_ctime_nsec == now.st_ctime_nsec,
                    ProjectError::Stale
                );
            }
            Ok(())
        };

        // Only absence at the initial lookup allows a new, exclusive install.
        // Keep a damaged file open so a different inode cannot pass the recheck.
        let previous = match statat(&assets, name, AtFlags::SYMLINK_NOFOLLOW) {
            Err(Errno::NOENT) => None,
            Err(e) => return Err(e.into()),
            Ok(entry) => {
                let file = open_image(&entry)?;
                if png_matches(file.try_clone()?, bytes)? {
                    return check(Some(&entry));
                }
                Some((file, entry))
            }
        };
        let damaged = previous.as_ref().map(|(_, entry)| entry);
        let mut temp = Pending::stage(&assets, bytes, || check(damaged))?;
        check(damaged)?;
        temp.publish(name, damaged.is_some())?;
        (|| -> Result<()> {
            assets.sync_all()?;
            let published = fstat(&temp.file)?;
            ensure!(
                png_matches(open_image(&published)?, bytes)?,
                "Image does not match its saved digest"
            );
            check(Some(&published))
        })()
        .context(ProjectError::ImagePublished(*hash))
    }
}

struct Pending<'a> {
    root: &'a File,
    name: String,
    file: File,
    published: bool,
}

impl<'a> Pending<'a> {
    fn stage(root: &'a File, bytes: &[u8], check: impl FnOnce() -> Result<()>) -> Result<Self> {
        let mut nonce = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut nonce)?;
        let name = format!(".librarian-record-{:032x}", u128::from_ne_bytes(nonce));
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        check()?;
        let file = openat(root, name.as_str(), flags, Mode::RUSR | Mode::WUSR)?;
        let mut temp = Self {
            root,
            name,
            file: file.into(),
            published: false,
        };
        temp.file.write_all(bytes)?;
        temp.file.sync_all()?;
        Ok(temp)
    }

    fn publish(&mut self, name: &str, replace: bool) -> Result<()> {
        ensure!(
            Path::new(name).file_name() == Some(std::ffi::OsStr::new(name)),
            "Invalid project file name"
        );
        ensure!(self.owns_name()?, ProjectError::Stale);
        // A directory move cannot redirect either operand.
        if replace {
            renameat(self.root, self.name.as_str(), self.root, name)?;
        } else {
            use rustix::fs::{RenameFlags, renameat_with};
            renameat_with(
                self.root,
                self.name.as_str(),
                self.root,
                name,
                RenameFlags::NOREPLACE,
            )?;
        }
        self.published = true;
        Ok(())
    }

    fn owns_name(&self) -> Result<bool> {
        points_to(self.root, Path::new(&self.name), &self.file)
    }
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if !self.published && self.owns_name().unwrap_or(false) {
            let _ = unlinkat(self.root, self.name.as_str(), AtFlags::empty());
        }
    }
}
