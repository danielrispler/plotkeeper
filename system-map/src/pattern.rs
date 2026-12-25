//! The map's path patterns: a trailing `/` owns a folder, `*` matches within one segment, `**`
//! across segments, and anything else names one file.

pub(crate) struct Pattern {
    text: String,
    folder: bool,
    segments: Vec<String>,
}

impl Pattern {
    pub(crate) fn new(text: &str) -> Pattern {
        let folder = text.ends_with('/');
        let segments = text
            .trim_end_matches('/')
            .split('/')
            .map(str::to_string)
            .collect();
        Pattern {
            text: text.to_string(),
            folder,
            segments,
        }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn matches(&self, path: &str) -> bool {
        let path: Vec<&str> = path.split('/').collect();
        if self.folder {
            // Some folder above the file, never the file itself.
            (1..path.len()).any(|end| segments_match(&self.segments, &path[..end]))
        } else {
            segments_match(&self.segments, &path)
        }
    }
}

/// Whether `pattern` matches all of `path`. A loop, not a recursion: the pattern may come from an untrusted
/// repository, and one of any length must not use more stack. It costs no more than the pattern's length times the path's.
fn segments_match(pattern: &[String], path: &[&str]) -> bool {
    // Whether the pattern's segments read so far match the path's first `at` ones, for each `at`.
    let mut matched = vec![false; path.len() + 1];
    matched[0] = true;
    for segment in pattern {
        let Some(first) = matched.iter().position(|&m| m) else {
            return false;
        };
        if segment == "**" {
            matched[first..].fill(true);
        } else {
            for at in (first..path.len()).rev() {
                matched[at + 1] = matched[at] && segment_matches(segment, path[at]);
            }
            matched[first] = false;
        }
    }
    matched[path.len()]
}

/// `*` matches any run of characters within one segment.
pub(crate) fn segment_matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if parts.len() == 1 {
        return pattern == name;
    }
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    for middle in &parts[1..parts.len() - 1] {
        match rest.find(middle) {
            Some(at) => rest = &rest[at + middle.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// Whether the map path `pattern` covers `path`: a folder with a trailing `/` owns what is under it, a path with a `*` is matched as
/// the map matches it, and any other names one file. The paths with no `*` need no pattern built.
pub fn covers(pattern: &str, path: &str) -> bool {
    if pattern.contains('*') {
        Pattern::new(pattern).matches(path)
    } else if pattern.ends_with('/') {
        path.starts_with(pattern)
    } else {
        path == pattern
    }
}
