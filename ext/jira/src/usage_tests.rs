//! What is counted, and the exact moments when the light changes. The tests move the clock.

use std::sync::atomic::{AtomicU64, Ordering};

use reqwest::header::{HeaderName, HeaderValue};

use super::*;

struct World {
    usage: Usage,
    millis: Arc<AtomicU64>,
}

fn world() -> World {
    let millis = Arc::new(AtomicU64::new(5_000_000));
    let clock = millis.clone();
    let usage = Usage::new(Arc::new(move || {
        Duration::from_millis(clock.load(Ordering::SeqCst))
    }));
    World { usage, millis }
}

impl World {
    fn wait(&self, millis: u64) {
        self.millis.fetch_add(millis, Ordering::SeqCst);
    }

    fn answer(&self, status: u16, headers: &[(&'static str, &str)], wait: Option<u64>) {
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            map.insert(
                HeaderName::from_static(name),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        let wait = wait.map(Duration::from_secs);
        self.usage.answered(status, &map, wait);
    }

    fn left(&self, remaining: &str, limit: &str) {
        let headers = [
            ("x-ratelimit-limit", limit),
            ("x-ratelimit-remaining", remaining),
        ];
        self.answer(200, &headers, None);
    }

    fn level(&self) -> UseLevel {
        self.usage.read().level
    }

    fn has(&self, line: &str) -> bool {
        self.usage.read().lines.iter().any(|one| one == line)
    }
}

#[test]
fn it_says_no_data_until_jira_sends_limit_information() {
    let w = world();
    assert_eq!(w.level(), UseLevel::NoData);
    assert!(w.has("No requests to Jira yet"));
    w.usage.sent(Kind::Other);
    w.answer(200, &[], None);
    assert_eq!(w.level(), UseLevel::NoData);
    assert!(w.has("Jira sent no limit information"));
    // Broken information is none.
    for (remaining, limit) in [
        ("5", "0"),
        ("351", "350"),
        ("x", "350"),
        ("-1", "350"),
        ("", ""),
    ] {
        w.left(remaining, limit);
        assert_eq!(w.level(), UseLevel::NoData, "{remaining} of {limit}");
    }
    w.answer(200, &[("x-ratelimit-nearlimit", "maybe")], None);
    assert_eq!(w.level(), UseLevel::NoData);
    w.left("349", "350");
    let read = w.usage.read();
    assert_eq!((read.level, read.word.as_str()), (UseLevel::Ok, "OK"));
    // It stays while nothing is sent: that brings no limit nearer.
    w.wait(2 * 3_600_000);
    assert_eq!(w.level(), UseLevel::Ok);
    assert!(w.has("Last hour: 0 requests"));
}

#[test]
fn a_fifth_or_less_of_any_limit_is_near_for_a_minute() {
    for (remaining, limit, level) in [
        ("71", "350", UseLevel::Ok),
        ("70", "350", UseLevel::Near),
        ("0", "350", UseLevel::Near),
        ("21", "100", UseLevel::Ok),
        ("20", "100", UseLevel::Near),
        ("18446744073709551615", "18446744073709551615", UseLevel::Ok),
    ] {
        let w = world();
        w.left(remaining, limit);
        assert_eq!(w.level(), level, "{remaining} of {limit}");
    }
    // The least PART counts, not the least number, and a later good answer does not hide it.
    let w = world();
    w.left("60", "350");
    w.left("40", "50");
    w.wait(1000);
    w.left("349", "350");
    assert_eq!(w.level(), UseLevel::Near);
    assert!(w.has("Least left in the last minute: 60 of 350"));
    w.wait(58_999);
    assert_eq!(w.level(), UseLevel::Near);
    w.wait(1);
    assert_eq!(w.level(), UseLevel::Ok);
    assert!(w.has("Least left in the last minute: 349 of 350"));
}

#[test]
fn jiras_own_warning_is_near_for_a_minute() {
    let w = world();
    w.answer(200, &[("x-ratelimit-nearlimit", "false")], None);
    assert_eq!(w.level(), UseLevel::Ok);
    w.answer(200, &[("x-ratelimit-nearlimit", " TRUE ")], None);
    w.answer(200, &[("x-ratelimit-nearlimit", "false")], None);
    assert_eq!(w.level(), UseLevel::Near);
    w.wait(59_999);
    assert_eq!(w.level(), UseLevel::Near);
    w.wait(1);
    assert_eq!(w.level(), UseLevel::Ok);
}

#[test]
fn a_429_is_limited_for_a_minute_and_stays_in_the_count_for_an_hour() {
    let w = world();
    w.left("10", "350");
    w.answer(429, &[], None);
    assert_eq!(w.usage.read().word, "Limited", "it comes before near");
    assert!(w.has("Limited by Jira in the last hour: 1 time"));
    w.answer(429, &[], None);
    w.wait(59_999);
    assert_eq!(w.level(), UseLevel::Limited);
    w.wait(1);
    assert_eq!(w.level(), UseLevel::Ok);
    assert!(w.has("Limited by Jira in the last hour: 2 times"));
    w.wait(3_600_000 - 60_001);
    assert!(w.has("Limited by Jira in the last hour: 2 times"));
    w.wait(1);
    assert!(
        !w.usage
            .read()
            .lines
            .iter()
            .any(|line| line.contains("Limited by"))
    );
}

#[test]
fn a_wait_that_jira_asked_for_is_limited_until_it_ends() {
    for status in [429, 503] {
        let w = world();
        w.answer(status, &[], Some(300));
        // A shorter wait does not end the longer one.
        w.answer(status, &[], Some(5));
        assert!(w.has("Wait: 5 min left"));
        w.wait(240_000);
        assert!(w.has("Wait: 60 s left"));
        w.wait(59_999);
        assert_eq!(w.level(), UseLevel::Limited, "{status}");
        assert!(w.has("Wait: 1 s left"));
        w.wait(1);
        assert_eq!(w.level(), UseLevel::NoData, "{status}");
    }
    let w = world();
    // Only those two can ask for a wait. A 503 with no wait is another kind of problem.
    w.answer(200, &[], Some(300));
    w.answer(503, &[], None);
    assert_eq!(w.level(), UseLevel::NoData);
    // Never longer than the engine waits.
    w.answer(429, &[], Some(u64::MAX));
    assert!(w.has("Wait: 60 min left"));
}

#[test]
fn the_counts_are_for_a_minute_and_an_hour_and_by_kind() {
    let w = world();
    for kind in [Kind::Issues, Kind::Issues, Kind::Boards, Kind::Changes] {
        w.usage.sent(kind);
    }
    assert!(w.has("Last minute: 4 requests"));
    assert!(w.has("Issues 2 · Boards 1 · Changes 1"));
    w.wait(59_000);
    w.usage.sent(Kind::Details);
    assert!(w.has("Last minute: 5 requests"));
    w.wait(1000);
    assert!(w.has("Last minute: 1 request"));
    assert!(w.has("Last hour: 5 requests"));
    assert!(w.has("Issues 2 · Boards 1 · Details 1 · Changes 1"));
    w.wait(3_600_000 - 60_000);
    assert!(w.has("Last hour: 1 request"));
    let read = w.usage.read();
    for line in &read.lines {
        assert!(
            read.name.contains(line.as_str()),
            "the spoken name says: {line}"
        );
    }
    assert!(read.name.starts_with("Jira requests: No data. "));
}

#[test]
fn an_hour_of_many_requests_keeps_one_entry_for_each_second() {
    let w = world();
    for _ in 0..4000 {
        for _ in 0..3 {
            w.usage.sent(Kind::Issues);
            w.left("300", "350");
        }
        w.wait(1000);
    }
    let state = w.usage.state();
    assert!(state.tries.len() <= 3600, "{}", state.tries.len());
    assert!(state.left.len() <= 61, "{}", state.left.len());
}

#[test]
fn the_kind_of_a_read_comes_from_its_path() {
    for (path, kind) in [
        ("/rest/api/3/search/jql", Kind::Issues),
        ("/rest/api/3/issue/bulkfetch", Kind::Issues),
        ("/rest/agile/1.0/board?projectKeyOrId=APP", Kind::Boards),
        ("/rest/software/1.0/board/7/backlog?x=1", Kind::Boards),
        ("/rest/api/3/issue/101?fields=project", Kind::Details),
        ("/rest/api/3/issue/101/comment?startAt=0", Kind::Details),
        ("/rest/api/3/myself", Kind::Other),
        ("/rest/api/3/priority/search?startAt=0", Kind::Other),
        ("/rest/api/3/project/APP", Kind::Other),
    ] {
        assert_eq!(Kind::of_read(path), kind, "{path}");
    }
}

#[test]
fn the_words_name_a_limit_only_after_a_429() {
    let first = |w: &World| w.usage.read().lines[0].clone();
    // A 503 with a wait can be maintenance.
    let w = world();
    w.answer(503, &[], Some(300));
    assert_eq!(w.level(), UseLevel::Limited);
    assert_eq!(first(&w), "Jira asked proji to wait");
    assert!(w.has("Wait: 5 min left"));
    w.answer(429, &[], None);
    assert_eq!(first(&w), "Jira is limiting requests");
    // A long wait after a 429 is still the limit, after its minute too.
    let w = world();
    w.answer(429, &[], Some(300));
    w.wait(120_000);
    assert_eq!(first(&w), "Jira is limiting requests");
    assert!(w.has("Wait: 3 min left"));
}

#[test]
fn one_true_among_several_warnings_is_near() {
    let w = world();
    let mut headers = HeaderMap::new();
    for value in ["false", "true"] {
        headers.append("x-ratelimit-nearlimit", HeaderValue::from_static(value));
    }
    w.usage.answered(200, &headers, None);
    assert_eq!(w.level(), UseLevel::Near);
}
