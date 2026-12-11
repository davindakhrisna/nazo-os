use super::node::{NAME_MAX, NODE_MAX, ensure_root, node};

pub(super) fn split_path(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(index) => (&trimmed[..index], &trimmed[index + 1..]),
        None => ("", trimmed),
    }
}

pub(super) fn find_child(parent: usize, name: &str) -> Option<usize> {
    for id in 1..NODE_MAX {
        let entry = node(id)?;
        if entry.used
            && entry.parent == parent
            && entry.name_len == name.len()
            && &entry.name[..entry.name_len] == name.as_bytes()
        {
            return Some(id);
        }
    }
    None
}

pub(super) fn resolve_locked(path: &str) -> Option<usize> {
    ensure_root();
    let trimmed = path.trim_matches('/');
    let mut current = 0usize;
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            continue;
        }
        if segment.len() > NAME_MAX || !node(current)?.dir {
            return None;
        }
        current = find_child(current, segment)?;
    }
    Some(current)
}

pub(super) fn matches(stored: &str, wanted: &str) -> bool {
    let wanted = wanted.strip_prefix("/bin").unwrap_or(wanted);
    if stored == wanted {
        return true;
    }
    match stored.strip_suffix(wanted) {
        Some(rest) => wanted.starts_with('/') || rest.ends_with('/'),
        None => false,
    }
}
