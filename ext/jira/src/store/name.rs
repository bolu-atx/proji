//! The name of the database file for one site.
//!
//! One file for each site. The name is safe (only `a-z`, `0-9`, `.` and `-`), stable (a fixed hash,
//! not Rust's `DefaultHasher`, which may change between versions) and different for each site and
//! for each test server. While `JIRA_API_BASE` points at a local test server, its origin is in the
//! name too, so test data can never mix with the data of a real site.

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const MAX_LABEL: usize = 48;

/// FNV-1a, 64 bit. Fixed forever: the file name depends on it.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

/// `https://Example.atlassian.net:443/` is already normalized by `config.rs`
/// (`url.origin().ascii_serialization()`), so the origin is compared as it is. This only makes
/// the readable part of the name.
fn label(origin: &str) -> String {
    let host = origin.split_once("://").map_or(origin, |(_, rest)| rest);
    let mut out: String = host
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    out.truncate(MAX_LABEL);
    out
}

/// The file name for `site` (an origin such as `https://example.atlassian.net`).
/// `test_base` is the origin from `JIRA_API_BASE`, if it is set.
pub fn file_name(site: &str, test_base: Option<&str>) -> String {
    match test_base {
        None => {
            let hash = fnv1a(format!("proji-site|{site}").as_bytes());
            format!("jira-{}-{hash:016x}.sqlite", label(site))
        }
        Some(base) => {
            let hash = fnv1a(format!("proji-site|{site}|test|{base}").as_bytes());
            format!("jira-test-{}-{hash:016x}.sqlite", label(base))
        }
    }
}

/// True if `name` is the file name of a local test server's data (see [`file_name`]). A real site
/// never gives such a name. The change flows use it as their first check.
pub fn is_test_name(name: &str) -> bool {
    name.starts_with("jira-test-")
}
