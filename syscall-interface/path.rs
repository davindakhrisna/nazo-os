use crate::services::mem;

pub(super) const PATH_MAX: usize = 256;

pub(super) struct UserPath {
    buffer: [u8; PATH_MAX],
    len: usize,
}

impl UserPath {
    pub(super) fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buffer[..self.len]).unwrap_or("")
    }
}

pub(super) fn user_path(ptr: u64, len: u64, cs: u64) -> Option<UserPath> {
    if len == 0 || len > PATH_MAX as u64 {
        return None;
    }
    if cs & 0x3 == 0x3 && !mem::user_range_ok(ptr, len, false) {
        return None;
    }

    let mut buffer = [0u8; PATH_MAX];
    unsafe {
        core::ptr::copy_nonoverlapping(ptr as *const u8, buffer.as_mut_ptr(), len as usize);
    }
    let len = len as usize;
    if core::str::from_utf8(&buffer[..len]).is_err() {
        return None;
    }
    Some(UserPath { buffer, len })
}
