//! Opening a file another service left in a spool directory (TCASVS V2.4.7,
//! V3.5.4, V4.3.4).
//!
//! The file is opened without following a final symbolic link, and every
//! check is made on the open handle (fstat), so nothing can swap the path
//! between the check and the read. A spool file must be a regular file owned
//! by the account that owns its directory: only the writing service may put
//! files there (`deploy/station-tmpfiles.conf`), so a file owned by anyone
//! else did not come from it.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

/// Why a spool file was not opened.
#[derive(Debug)]
pub enum SpoolFileError {
    /// The path exists but is not a file the spool's writer left.
    Refused { path: PathBuf, cause: String },
    /// The path could not be opened or examined (including `NotFound`).
    Io { path: PathBuf, error: io::Error },
}

impl SpoolFileError {
    /// True when the file is simply absent.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self, SpoolFileError::Io { error, .. } if error.kind() == io::ErrorKind::NotFound)
    }
}

impl fmt::Display for SpoolFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpoolFileError::Refused { path, cause } => {
                write!(f, "spool file {} refused: {cause}", path.display())
            }
            SpoolFileError::Io { path, error } => {
                write!(f, "spool file {}: {error}", path.display())
            }
        }
    }
}

impl std::error::Error for SpoolFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SpoolFileError::Refused { .. } => None,
            SpoolFileError::Io { error, .. } => Some(error),
        }
    }
}

impl From<SpoolFileError> for io::Error {
    fn from(e: SpoolFileError) -> Self {
        match e {
            SpoolFileError::Refused { .. } => io::Error::new(io::ErrorKind::InvalidData, e),
            SpoolFileError::Io { ref error, .. } => io::Error::new(error.kind(), e),
        }
    }
}

/// The ownership rule: a spool file belongs to its directory's owner.
pub fn check_owner(file_uid: u32, dir_uid: u32) -> Result<(), String> {
    if file_uid == dir_uid {
        Ok(())
    } else {
        Err(format!(
            "owned by uid {file_uid}, the spool directory by uid {dir_uid}"
        ))
    }
}

/// Open `path` for reading if it is a regular file owned by the owner of
/// its parent directory.
pub fn open(path: &Path) -> Result<File, SpoolFileError> {
    let io_err = |error| SpoolFileError::Io {
        path: path.to_path_buf(),
        error,
    };
    let refused = |cause: String| SpoolFileError::Refused {
        path: path.to_path_buf(),
        cause,
    };
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir_meta = fs::symlink_metadata(dir).map_err(io_err)?;
    if !dir_meta.is_dir() {
        return Err(refused(format!("{} is not a directory", dir.display())));
    }
    // O_NONBLOCK keeps a FIFO from blocking the open until a writer appears;
    // it has no effect on the regular file that passes the check below.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| {
            if error.raw_os_error() == Some(libc::ELOOP) {
                refused("is a symbolic link".into())
            } else {
                io_err(error)
            }
        })?;
    let meta = file.metadata().map_err(io_err)?;
    let kind = meta.file_type();
    if !kind.is_file() {
        let what = if kind.is_dir() {
            "a directory"
        } else if kind.is_symlink() {
            "a symbolic link"
        } else {
            "not a regular file (FIFO, socket or device)"
        };
        return Err(refused(format!("is {what}")));
    }
    check_owner(meta.uid(), dir_meta.uid()).map_err(refused)?;
    Ok(file)
}
