/// Returns `true` if `segment` is a valid snake_case identifier segment.
/// Allowed: lowercase letters, digits, underscores; must start with a letter.
pub fn valid_segment(segment: &str) -> bool {
    let mut chars = segment.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return false;
        }
    }
    true
}

/// Returns `true` if `segment` is a valid kebab/snake identifier segment.
/// Allowed: lowercase letters, digits, underscores, hyphens; must start with a letter and not end with `-`.
pub fn valid_slug_segment(segment: &str) -> bool {
    let mut chars = segment.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    let mut last = first;
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
            return false;
        }
        last = c;
    }
    last != '-'
}

/// Validate a single path segment, optionally allowing a file extension (e.g. `photo.png`).
fn valid_path_segment(segment: &str, allow_extension: bool) -> bool {
    if !allow_extension {
        return valid_slug_segment(segment);
    }
    match segment.rsplit_once('.') {
        Some((base, ext)) => {
            valid_slug_segment(base)
                && !ext.is_empty()
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
        }
        None => valid_slug_segment(segment),
    }
}

/// Validate a full object path (may contain `/` separators). Each segment must be valid;
/// the final segment may carry a file extension.
pub fn valid_object_path(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let segments: Vec<&str> = path.split('/').collect();
    let (last, rest) = segments.split_last().unwrap();
    rest.iter().all(|s| valid_path_segment(s, false)) && valid_path_segment(last, true)
}

/// Validate a bucket name.
pub fn valid_bucket(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && valid_slug_segment(name)
}

/// Check whether the app is allowed to write into `bucket` given its allowed_buckets.
/// An empty allow list means the app may access all buckets. A trailing `*` treats the
/// entry as a prefix.
pub fn app_allows_bucket(allowed: &[String], bucket: &str) -> bool {
    if allowed.is_empty() {
        return true;
    }
    allowed.iter().any(|b| {
        b == bucket
            || bucket.starts_with(&format!("{b}/"))
            || (b.ends_with('*') && bucket.starts_with(&b[..b.len() - 1]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_validation() {
        assert!(valid_segment("avatars"));
        assert!(valid_segment("user_1"));
        assert!(!valid_segment("User"));
        assert!(!valid_segment("1abc"));
        assert!(!valid_segment("has-dash"));
        assert!(!valid_segment(""));
    }

    #[test]
    fn object_path_validation() {
        assert!(valid_object_path("avatars/user_1/profile_photo.png"));
        assert!(valid_object_path("padel-a/proofs/receipt-01.png"));
        assert!(valid_object_path("avatars"));
        assert!(valid_object_path("a/b_c/d.ext"));
        assert!(!valid_object_path("avatars//double"));
        assert!(!valid_object_path("root/User"));
        assert!(!valid_object_path("root/.hidden"));
        assert!(!valid_object_path("padel-/proofs"));
        assert!(!valid_object_path(""));
        assert!(!valid_object_path("../evil"));
    }

    #[test]
    fn bucket_validation() {
        assert!(valid_bucket("avatars"));
        assert!(valid_bucket("sitrin-stg"));
        assert!(valid_bucket("sesify-stg"));
        assert!(!valid_bucket("-leading"));
        assert!(!valid_bucket("trailing-"));
        assert!(!valid_bucket("Avatars"));
        assert!(!valid_bucket("a".repeat(65).as_str()));
    }

    #[test]
    fn scope_allows_bucket() {
        let allowed = vec!["avatars".to_string(), "documents/*".to_string()];
        assert!(app_allows_bucket(&allowed, "avatars"));
        assert!(app_allows_bucket(&allowed, "documents/receipts"));
        assert!(!app_allows_bucket(&allowed, "attachments"));
    }
}
