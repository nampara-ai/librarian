use crate::publish_synced;
use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub struct Outputs<'a, T> {
    folder: &'a Path,
    staged: Vec<Entry<T>>,
}

struct Entry<T> {
    result: T,
    files: Vec<(PathBuf, NamedTempFile)>,
}

impl<'a, T> Outputs<'a, T> {
    pub fn new(folder: &'a Path) -> Self {
        Self {
            folder,
            staged: Vec::new(),
        }
    }

    pub fn stage<'b>(
        &mut self,
        result: T,
        members: impl IntoIterator<Item = (&'b Path, &'b [u8])>,
    ) -> Result<()> {
        let mut files = Vec::new();
        for (path, bytes) in members {
            ensure!(
                path.parent() == Some(self.folder),
                "Output left the parse folder"
            );
            let mut temp = NamedTempFile::new_in(self.folder)?;
            temp.write_all(bytes)?;
            #[cfg(target_os = "macos")]
            rustix::fs::fsync(temp.as_file())?;
            #[cfg(not(target_os = "macos"))]
            temp.as_file().sync_all()?;
            files.push((path.to_owned(), temp));
        }
        self.staged.push(Entry { result, files });
        Ok(())
    }

    pub fn publish(
        self,
        mut collided: impl FnMut(&mut T, &Path, File) -> Result<()>,
    ) -> Result<Vec<(T, Result<()>)>> {
        #[cfg(unix)]
        let last = self.staged.iter().rev().find_map(|e| e.files.last());
        #[cfg(target_os = "macos")]
        if let Some((_, file)) = last {
            file.as_file().sync_all()?;
        }
        #[cfg(unix)]
        let directory = last.map(|_| File::open(self.folder)).transpose()?;
        let mut completed = Vec::with_capacity(self.staged.len());
        for Entry { mut result, files } in self.staged {
            let status =
                files
                    .into_iter()
                    .try_for_each(|(path, temp)| match publish_synced(temp, &path) {
                        Ok(()) => Ok(()),
                        Err(failure) if failure.error.kind() == io::ErrorKind::AlreadyExists => {
                            collided(&mut result, &path, failure.file.reopen()?)
                        }
                        Err(failure) => Err(failure.error)
                            .with_context(|| format!("Could not save {}", path.display())),
                    });
            completed.push((result, status));
        }
        #[cfg(unix)]
        if let Some(directory) = directory {
            directory.sync_all().context("Files were published but folder durability could not be confirmed. Retry this folder.")?;
        }
        Ok(completed)
    }
}
