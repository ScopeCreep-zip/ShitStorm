//! A file's POSIX access ACL, read from its `system.posix_acl_access`
//! attribute (Linux `posix_acl_xattr` layout: a version word, then entries
//! of tag, permissions and id).

use std::fs::File;

#[cfg(any(target_os = "linux", test))]
const VERSION: u32 = 2;
#[cfg(any(target_os = "linux", test))]
const USER_OBJ: u16 = 0x01;
#[cfg(any(target_os = "linux", test))]
const USER: u16 = 0x02;
#[cfg(any(target_os = "linux", test))]
const GROUP_OBJ: u16 = 0x04;
#[cfg(any(target_os = "linux", test))]
const GROUP: u16 = 0x08;
#[cfg(any(target_os = "linux", test))]
const MASK: u16 = 0x10;
#[cfg(any(target_os = "linux", test))]
const OTHER: u16 = 0x20;

/// The parts of an ACL that decide who besides the owner can read.
#[derive(Debug, PartialEq, Eq)]
pub struct Access {
    /// Users named in the ACL with any permission.
    named_users: Vec<u32>,
    /// The owning group or a named group has any permission.
    any_group: bool,
    /// Others have any permission.
    other: bool,
}

impl Access {
    /// Nobody but the owner and `uid` has any access.
    pub fn only_for(&self, uid: u32) -> bool {
        !self.any_group && !self.other && self.named_users.iter().all(|&u| u == uid)
    }
}

/// Parse the attribute. `None` for anything not in the expected layout.
#[cfg(any(target_os = "linux", test))]
pub fn parse(raw: &[u8]) -> Option<Access> {
    let (version, entries) = raw.split_first_chunk::<4>()?;
    let (entries, []) = entries.as_chunks::<8>() else {
        return None;
    };
    if u32::from_le_bytes(*version) != VERSION {
        return None;
    }
    let mut access = Access {
        named_users: Vec::new(),
        any_group: false,
        other: false,
    };
    for entry in entries {
        let tag = u16::from_le_bytes([entry[0], entry[1]]);
        let granted = u16::from_le_bytes([entry[2], entry[3]]) & 0o7 != 0;
        let id = u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]);
        match tag {
            USER if granted => access.named_users.push(id),
            USER_OBJ | MASK | USER => {}
            GROUP_OBJ | GROUP => access.any_group |= granted,
            OTHER => access.other |= granted,
            _ => return None,
        }
    }
    Some(access)
}

/// The file's access ACL, if it has one that can be read and parsed.
#[cfg(target_os = "linux")]
pub fn read_access(file: &File) -> Option<Access> {
    use std::os::fd::AsRawFd;
    let mut raw = [0u8; 4 + 8 * 32];
    // SAFETY: the name is NUL-terminated and `raw` is valid for its length.
    let len = unsafe {
        libc::fgetxattr(
            file.as_raw_fd(),
            c"system.posix_acl_access".as_ptr(),
            raw.as_mut_ptr().cast(),
            raw.len(),
        )
    };
    let len = usize::try_from(len).ok()?;
    parse(raw.get(..len)?)
}

/// Other systems: no ACL is consulted, so only the mode bits decide.
#[cfg(not(target_os = "linux"))]
pub fn read_access(_file: &File) -> Option<Access> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acl(entries: &[(u16, u16, u32)]) -> Vec<u8> {
        let mut raw = VERSION.to_le_bytes().to_vec();
        for &(tag, perm, id) in entries {
            raw.extend_from_slice(&tag.to_le_bytes());
            raw.extend_from_slice(&perm.to_le_bytes());
            raw.extend_from_slice(&id.to_le_bytes());
        }
        raw
    }

    const ANY: u32 = u32::MAX;

    #[test]
    fn systemds_credential_acl_admits_only_the_service_user() {
        // 0400 root plus `user:station-transmitter:r`, which shows as 0440.
        let raw = acl(&[
            (USER_OBJ, 0o4, ANY),
            (USER, 0o4, 990),
            (GROUP_OBJ, 0, ANY),
            (MASK, 0o4, ANY),
            (OTHER, 0, ANY),
        ]);
        let access = parse(&raw).unwrap();
        assert!(access.only_for(990));
        assert!(!access.only_for(991));
    }

    #[test]
    fn a_readable_group_or_others_entry_is_refused() {
        for extra in [(GROUP_OBJ, 0o4, ANY), (GROUP, 0o4, 100), (OTHER, 0o4, ANY)] {
            let raw = acl(&[
                (USER_OBJ, 0o6, ANY),
                (USER, 0o4, 990),
                extra,
                (MASK, 0o4, ANY),
            ]);
            assert!(!parse(&raw).unwrap().only_for(990), "{extra:?}");
        }
    }

    #[test]
    fn an_unknown_layout_is_not_parsed() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&1u32.to_le_bytes()), None);
        let mut short = acl(&[(USER_OBJ, 0o4, ANY)]);
        short.pop();
        assert_eq!(parse(&short), None);
        assert_eq!(parse(&acl(&[(0x40, 0o4, ANY)])), None);
    }
}
