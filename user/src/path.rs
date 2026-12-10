//! Manajemen direktori kerja (`pwd`, `cd`) dan normalisasi path relatif (`#49`) tanpa heap.

pub const MAX_PATH_LEN: usize = 256;
const MAX_COMPONENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathError {
    TooLong,
    TooDeep,
}

/// Menyimpan current working directory (selalu dimulai dengan `/`).
pub struct Cwd {
    buf: [u8; MAX_PATH_LEN],
    len: usize,
}

impl Default for Cwd {
    fn default() -> Self {
        Self::new()
    }
}

impl Cwd {
    pub const fn new() -> Self {
        let mut buf = [0u8; MAX_PATH_LEN];
        buf[0] = b'/';
        Self { buf, len: 1 }
    }

    /// Mengembalikan path saat ini (`pwd`).
    pub fn pwd(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("/")
    }

    /// Mengubah direktori kerja (`cd`), mendukung path absolut, relatif, `.`, dan `..`.
    pub fn cd(&mut self, target: &str) -> Result<(), PathError> {
        let mut out = [0u8; MAX_PATH_LEN];
        let new_len = resolve_path(self.pwd(), target, &mut out)?;
        self.buf[..new_len].copy_from_slice(&out[..new_len]);
        self.len = new_len;
        Ok(())
    }
}

/// Menggabungkan `base` dan `target` lalu menormalisasi `.` dan `..` ke `out`.
pub fn resolve_path(
    base: &str,
    target: &str,
    out: &mut [u8; MAX_PATH_LEN],
) -> Result<usize, PathError> {
    let mut stack: [&str; MAX_COMPONENTS] = [""; MAX_COMPONENTS];
    let mut depth = 0usize;

    if !target.starts_with('/') {
        for part in base.split('/').filter(|p| !p.is_empty() && *p != ".") {
            if part == ".." {
                depth = depth.saturating_sub(1);
            } else {
                if depth >= MAX_COMPONENTS {
                    return Err(PathError::TooDeep);
                }
                stack[depth] = part;
                depth += 1;
            }
        }
    }

    for part in target.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." {
            depth = depth.saturating_sub(1);
        } else {
            if depth >= MAX_COMPONENTS {
                return Err(PathError::TooDeep);
            }
            stack[depth] = part;
            depth += 1;
        }
    }

    if depth == 0 {
        out[0] = b'/';
        return Ok(1);
    }

    let mut pos = 0usize;
    for comp in stack.iter().take(depth) {
        let bytes = comp.as_bytes();
        if pos + 1 + bytes.len() > MAX_PATH_LEN {
            return Err(PathError::TooLong);
        }
        out[pos] = b'/';
        pos += 1;
        out[pos..pos + bytes.len()].copy_from_slice(bytes);
        pos += bytes.len();
    }
    Ok(pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cd_and_pwd_relative_absolute() {
        let mut cwd = Cwd::new();
        assert_eq!(cwd.pwd(), "/");

        assert_eq!(cwd.cd("bin"), Ok(()));
        assert_eq!(cwd.pwd(), "/bin");

        assert_eq!(cwd.cd("../etc/./init"), Ok(()));
        assert_eq!(cwd.pwd(), "/etc/init");

        assert_eq!(cwd.cd("../../.."), Ok(()));
        assert_eq!(cwd.pwd(), "/");

        assert_eq!(cwd.cd("/usr/local/bin"), Ok(()));
        assert_eq!(cwd.pwd(), "/usr/local/bin");
    }
}
