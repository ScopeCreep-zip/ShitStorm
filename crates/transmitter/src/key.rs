//! The stream key: read from a protected file, never from arguments or the
//! environment, never printed, wiped when dropped.

use std::fmt;
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

mod acl;

/// File name looked up inside `$CREDENTIALS_DIRECTORY`.
pub const CREDENTIAL_NAME: &str = "stream-key";
const MAX_KEY_BYTES: usize = 512;

pub struct StreamKey {
    value: Zeroizing<String>,
    fingerprint: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyError {
    Missing(PathBuf),
    Unreadable(PathBuf, String),
    NotARegularFile(PathBuf),
    /// Group or others can read (or write) the file.
    TooPermissive {
        path: PathBuf,
        mode: u32,
    },
    /// Owned by someone other than this user or root.
    WrongOwner {
        path: PathBuf,
        uid: u32,
    },
    Empty(PathBuf),
    TooLong(PathBuf),
    /// Contains something that cannot be part of a stream key. The offending
    /// content is deliberately not reported.
    Malformed(PathBuf),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::Missing(p) => write!(f, "stream key file {} does not exist", p.display()),
            KeyError::Unreadable(p, e) => {
                write!(f, "cannot read stream key file {}: {e}", p.display())
            }
            KeyError::NotARegularFile(p) => {
                write!(f, "stream key path {} is not a regular file", p.display())
            }
            KeyError::TooPermissive { path, mode } => write!(
                f,
                "stream key file {} has mode {:04o}; it must not be accessible to group or others (chmod 600)",
                path.display(),
                mode & 0o7777
            ),
            KeyError::WrongOwner { path, uid } => {
                write!(
                    f,
                    "stream key file {} is owned by uid {uid}, not by this user or root",
                    path.display()
                )
            }
            KeyError::Empty(p) => write!(f, "stream key file {} is empty", p.display()),
            KeyError::TooLong(p) => {
                write!(f, "stream key file {} is implausibly long", p.display())
            }
            KeyError::Malformed(p) => write!(
                f,
                "stream key file {} contains characters that cannot be in a stream key (expected one line of letters, digits, `_` and `-`)",
                p.display()
            ),
        }
    }
}

impl std::error::Error for KeyError {}

impl StreamKey {
    /// Read and check a key file. Permissions are checked on the opened
    /// descriptor, so the file that is checked is the file that is read.
    pub fn load(path: &Path) -> Result<Self, KeyError> {
        let mut file = File::open(path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => KeyError::Missing(path.to_path_buf()),
            _ => KeyError::Unreadable(path.to_path_buf(), err.to_string()),
        })?;
        let meta = file
            .metadata()
            .map_err(|err| KeyError::Unreadable(path.to_path_buf(), err.to_string()))?;
        if !meta.is_file() {
            return Err(KeyError::NotARegularFile(path.to_path_buf()));
        }
        // SAFETY: geteuid has no preconditions and cannot fail.
        let me = unsafe { libc::geteuid() };
        // With a POSIX ACL the group bits show the ACL mask, not a group's
        // access: systemd grants a service its credential that way (0400 plus
        // a read entry for the service user), so they are judged by the ACL.
        let group_ok =
            meta.mode() & 0o070 == 0 || acl::read_access(&file).is_some_and(|a| a.only_for(me));
        if meta.mode() & 0o007 != 0 || !group_ok {
            return Err(KeyError::TooPermissive {
                path: path.to_path_buf(),
                mode: meta.mode(),
            });
        }
        if meta.uid() != me && meta.uid() != 0 {
            return Err(KeyError::WrongOwner {
                path: path.to_path_buf(),
                uid: meta.uid(),
            });
        }
        if meta.len() > MAX_KEY_BYTES as u64 {
            return Err(KeyError::TooLong(path.to_path_buf()));
        }
        // Fixed-size buffer: never reallocated, so no stray copies; wiped on drop.
        let mut raw = Zeroizing::new([0u8; MAX_KEY_BYTES + 1]);
        let mut len = 0;
        loop {
            let n = file
                .read(&mut raw[len..])
                .map_err(|err| KeyError::Unreadable(path.to_path_buf(), err.to_string()))?;
            if n == 0 {
                break;
            }
            len += n;
            if len > MAX_KEY_BYTES {
                return Err(KeyError::TooLong(path.to_path_buf()));
            }
        }
        let mut end = len;
        while end > 0 && matches!(raw[end - 1], b'\n' | b'\r' | b' ' | b'\t') {
            end -= 1;
        }
        let body = &raw[..end];
        if body.is_empty() {
            return Err(KeyError::Empty(path.to_path_buf()));
        }
        if !body
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(KeyError::Malformed(path.to_path_buf()));
        }
        let mut value = Zeroizing::new(String::with_capacity(end));
        value.push_str(std::str::from_utf8(body).expect("checked ASCII"));
        Ok(Self::from_checked(value))
    }

    fn from_checked(value: Zeroizing<String>) -> Self {
        let digest = Sha256::digest(value.as_bytes());
        let fingerprint = format!(
            "{:08x}",
            u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
        );
        Self { value, fingerprint }
    }

    /// The secret itself. Only the RTMP publish command may use this.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.value
    }

    /// First eight hex digits of the key's SHA-256: enough to tell two keys
    /// apart in a log, useless for recovering either.
    #[must_use]
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Replace any occurrence of the key in `text`. Applied to every message
    /// derived from the network or from a library before it is logged.
    #[must_use]
    pub fn redact(&self, text: &str) -> String {
        text.replace(self.value.as_str(), "[stream key redacted]")
    }
}

impl fmt::Debug for StreamKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "StreamKey(sha256:{}…)", self.fingerprint)
    }
}

/// Where the key should come from, given the flag and the service
/// environment. `None` means no key source is configured at all.
pub fn key_path(flag: Option<&Path>, credentials_directory: Option<&Path>) -> Option<PathBuf> {
    flag.map(Path::to_path_buf)
        .or_else(|| credentials_directory.map(|dir| dir.join(CREDENTIAL_NAME)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("st-key-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, contents: &[u8], mode: u32) {
        fs::write(path, contents).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn owner_only_file_is_accepted_and_trimmed() {
        let dir = dir("ok");
        let path = dir.join("stream-key");
        for mode in [0o600, 0o400] {
            write(&path, b"live_123456_AbCdEf-xyz\n", 0o600);
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            let key = StreamKey::load(&path).unwrap();
            assert_eq!(key.expose(), "live_123456_AbCdEf-xyz");
            assert_eq!(key.fingerprint().len(), 8);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn group_or_world_access_is_refused() {
        let dir = dir("perm");
        let path = dir.join("stream-key");
        for mode in [
            0o640, 0o604, 0o660, 0o644, 0o666, 0o620, 0o602, 0o610, 0o601, 0o777,
        ] {
            write(&path, b"live_1_secret\n", mode);
            match StreamKey::load(&path) {
                Err(KeyError::TooPermissive { mode: found, .. }) => assert_eq!(found & 0o777, mode),
                other => panic!("mode {mode:o}: expected refusal, got {other:?}"),
            }
        }
        // The refusal message names the path and mode but nothing of the key.
        write(&path, b"live_1_secret\n", 0o644);
        let message = StreamKey::load(&path).unwrap_err().to_string();
        assert!(
            message.contains("0644") && !message.contains("secret"),
            "{message}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_empty_and_malformed_files_are_refused_without_echoing_content() {
        let dir = dir("bad");
        let path = dir.join("stream-key");
        assert_eq!(
            StreamKey::load(&path).unwrap_err(),
            KeyError::Missing(path.clone())
        );
        assert_eq!(
            StreamKey::load(&dir).unwrap_err(),
            KeyError::NotARegularFile(dir.clone())
        );

        write(&path, b"\n", 0o600);
        assert_eq!(
            StreamKey::load(&path).unwrap_err(),
            KeyError::Empty(path.clone())
        );

        for bad in [
            &b"live_1 secret"[..],
            b"live_1/secret",
            b"line1\nline2",
            b"k?bandwidthtest=true",
            b"\xff\xfe",
        ] {
            write(&path, bad, 0o600);
            let err = StreamKey::load(&path).unwrap_err();
            assert_eq!(err, KeyError::Malformed(path.clone()));
            assert!(!err.to_string().contains("secret"));
        }

        write(&path, &[b'a'; 513], 0o600);
        assert_eq!(
            StreamKey::load(&path).unwrap_err(),
            KeyError::TooLong(path.clone())
        );
        write(&path, &[b'a'; 512], 0o600);
        assert!(StreamKey::load(&path).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn key_is_not_shown_by_debug_and_can_be_redacted() {
        let dir = dir("dbg");
        let path = dir.join("stream-key");
        write(&path, b"live_987_TopSecretValue", 0o600);
        let key = StreamKey::load(&path).unwrap();
        let shown = format!("{key:?}");
        assert!(!shown.contains("TopSecret"), "{shown}");
        assert!(shown.contains(key.fingerprint()));
        assert_eq!(
            key.redact("server said: publishing live_987_TopSecretValue failed"),
            "server said: publishing [stream key redacted] failed"
        );
        // Different keys, different fingerprints; same key, same fingerprint.
        write(&path, b"live_987_OtherValue", 0o600);
        let other = StreamKey::load(&path).unwrap();
        assert_ne!(other.fingerprint(), key.fingerprint());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn key_path_prefers_the_flag_then_the_credentials_directory() {
        let flag = Path::new("/run/keys/k");
        let creds = Path::new("/run/credentials/station-transmitter.service");
        assert_eq!(key_path(Some(flag), Some(creds)).unwrap(), flag);
        assert_eq!(
            key_path(None, Some(creds)).unwrap(),
            creds.join("stream-key")
        );
        assert_eq!(key_path(None, None), None);
    }
}
