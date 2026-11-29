//! The settings file: `config.toml` in the config folder (see `folders.rs`).
//!
//! The file holds one Jira site, an email, the project keys, and two optional
//! settings. It never holds a token. The code reads it into a plain TOML table
//! and checks every key by hand. That way no error repeats a value from the
//! file, which matters if someone pastes a token into the wrong key.

use std::fs;
use std::path::{Path, PathBuf};

/// The settings file name.
pub const FILE_NAME: &str = "config.toml";

/// Keys that look like a token. The file must not hold any of them.
const TOKEN_KEYS: [&str; 5] = ["token", "api_token", "apitoken", "password", "secret"];
const KNOWN_KEYS: [&str; 7] = [
    "site",
    "email",
    "projects",
    "token_command",
    "start_date_field",
    "sync_interval_seconds",
    "closed_issue_days",
];
/// The seconds between delta syncs when `sync_interval_seconds` is not set.
pub const DEFAULT_SYNC_INTERVAL: u32 = 30;
/// The least and the most seconds that `sync_interval_seconds` may be.
pub const SYNC_INTERVAL_RANGE: std::ops::RangeInclusive<u32> = 10..=3600;
/// The days a closed issue stays in scope when `closed_issue_days` is not set.
pub const DEFAULT_CLOSED_DAYS: u32 = 90;
/// The least and the most days that `closed_issue_days` may be.
pub const CLOSED_DAYS_RANGE: std::ops::RangeInclusive<u32> = 7..=365;
const MAX_FILE_BYTES: u64 = 64 * 1024;
/// The most project keys. Each is checked with its own request.
pub const MAX_PROJECTS: usize = 50;

/// Valid settings.
///
/// `Debug` shows only whether `token_command` is set, because its arguments can
/// hold a secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// The site as `https://host` (or `http://host:port` for a local test
    /// server). No path, user or query.
    pub site: String,
    /// The account email.
    pub email: String,
    /// The project keys, in file order. No duplicates.
    pub projects: Vec<String>,
    /// The program and arguments that print the token. Run without a shell.
    pub token_command: Option<Vec<String>>,
    /// The ID of the start date field, such as `customfield_10015`.
    pub start_date_field: Option<String>,
    /// The seconds between delta syncs, 10 to 3600. `None`: 30.
    pub sync_interval_seconds: Option<u32>,
    /// The days a closed issue stays in scope, 7 to 365. `None`: 90.
    pub closed_issue_days: Option<u32>,
}

impl Config {
    /// The days a closed issue stays in scope: the setting, or 90.
    pub fn closed_days(&self) -> u32 {
        self.closed_issue_days.unwrap_or(DEFAULT_CLOSED_DAYS)
    }

    /// The seconds between delta syncs: the setting, or 30.
    pub fn sync_interval(&self) -> u32 {
        self.sync_interval_seconds.unwrap_or(DEFAULT_SYNC_INTERVAL)
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("site", &self.site)
            .field("email", &self.email)
            .field("projects", &self.projects)
            .field("token_command", &self.token_command.is_some())
            .field("start_date_field", &self.start_date_field)
            .field("sync_interval_seconds", &self.sync_interval_seconds)
            .field("closed_issue_days", &self.closed_issue_days)
            .finish()
    }
}

/// What kind of problem the file has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigErrorKind {
    /// There is no file.
    NotFound,
    /// The file exists, but proji cannot read it.
    Unreadable,
    /// The file is read, but its content is wrong.
    Invalid,
}

/// A problem with the settings. `fix` is one sentence that says what to do.
/// It names settings, never their values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// The kind of problem.
    pub kind: ConfigErrorKind,
    /// The setting it is about, if one.
    pub setting: Option<String>,
    /// How to fix it.
    pub fix: String,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.fix)
    }
}

impl std::error::Error for ConfigError {}

fn invalid(setting: Option<&str>, fix: String) -> ConfigError {
    ConfigError {
        kind: ConfigErrorKind::Invalid,
        setting: setting.map(str::to_owned),
        fix,
    }
}

/// Reads and checks `config.toml` in `dir`. `allow_http` is true only when a
/// local test server replaces Jira (`JIRA_API_BASE`).
pub fn load(dir: &Path, allow_http: bool) -> Result<Config, ConfigError> {
    let path = dir.join(FILE_NAME);
    let unreadable = |reason: &str| ConfigError {
        kind: ConfigErrorKind::Unreadable,
        setting: None,
        fix: format!(
            "Make {} a readable text file. proji cannot read it: {reason}.",
            path.display()
        ),
    };
    let meta = match fs::metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ConfigError {
                kind: ConfigErrorKind::NotFound,
                setting: None,
                fix: format!(
                    "Create {} with the settings site, email and projects.",
                    path.display()
                ),
            });
        }
        Err(error) => return Err(unreadable(&error.kind().to_string())),
    };
    if !meta.is_file() {
        return Err(unreadable("it is not a file"));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(unreadable("it is too large"));
    }
    let text = fs::read_to_string(&path).map_err(|error| unreadable(&error.kind().to_string()))?;
    parse(&text, &path, allow_http)
}

/// Checks the text of a settings file. `path` is only used in messages.
pub fn parse(text: &str, path: &Path, allow_http: bool) -> Result<Config, ConfigError> {
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(error) => {
            let line = error.span().map(|span| {
                let end = span.start.min(text.len());
                1 + text.as_bytes()[..end]
                    .iter()
                    .filter(|b| **b == b'\n')
                    .count()
            });
            let place = line.map_or(String::new(), |line| format!(" near line {line}"));
            return Err(invalid(
                None,
                format!(
                    "Fix the TOML syntax in {}{place}. The file is not valid TOML.",
                    path.display()
                ),
            ));
        }
    };
    // Never repeat a key from the file, except one of our own constants. A pasted
    // token can read as a key (Atlassian tokens contain `=`), also inside a nested
    // table, a dotted key or a quoted key. Only top-level keys are looked at, and
    // only to compare them with our own lists.
    if let Some(constant) = TOKEN_KEYS
        .iter()
        .find(|constant| table.keys().any(|key| key.eq_ignore_ascii_case(constant)))
    {
        return Err(invalid(
            Some(*constant),
            format!(
                "Remove `{constant}` from the config file. The file must not hold a token: \
                 use JIRA_API_TOKEN, token_command or credentials.json."
            ),
        ));
    }
    if table.keys().any(|key| !KNOWN_KEYS.contains(&key.as_str())) {
        return Err(invalid(
            None,
            format!(
                "Remove the setting that proji does not know. The settings are: {}.",
                KNOWN_KEYS.join(", ")
            ),
        ));
    }
    let site = site_of(&table, allow_http)?;
    let email = email_of(&table)?;
    let projects = projects_of(&table)?;
    let token_command = token_command_of(&table)?;
    let start_date_field = start_field_of(&table)?;
    let sync_interval_seconds = interval_of(&table)?;
    let closed_issue_days = closed_days_of(&table)?;
    Ok(Config {
        site,
        email,
        projects,
        token_command,
        start_date_field,
        sync_interval_seconds,
        closed_issue_days,
    })
}

fn missing(setting: &str) -> ConfigError {
    invalid(
        Some(setting),
        format!("Add the setting `{setting}` to the config file."),
    )
}

fn wrong_type(setting: &str, expected: &str) -> ConfigError {
    invalid(Some(setting), format!("Make `{setting}` {expected}."))
}

fn text_of<'a>(table: &'a toml::Table, setting: &str) -> Result<Option<&'a str>, ConfigError> {
    match table.get(setting) {
        None => Ok(None),
        Some(toml::Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(wrong_type(setting, "text in quotes")),
    }
}

fn list_of<'a>(table: &'a toml::Table, setting: &str) -> Result<Option<Vec<&'a str>>, ConfigError> {
    let Some(value) = table.get(setting) else {
        return Ok(None);
    };
    let toml::Value::Array(items) = value else {
        return Err(wrong_type(setting, "a list of texts in quotes"));
    };
    items
        .iter()
        .map(|item| match item {
            toml::Value::String(text) => Ok(text.as_str()),
            _ => Err(wrong_type(setting, "a list of texts in quotes")),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

/// The site as `scheme://host[:port]`, or why it is not accepted. `credentials.json` uses the
/// same rules, so that both files name the site in the same way.
pub(crate) fn normalize_site(text: &str, allow_http: bool) -> Result<String, &'static str> {
    let url = reqwest::Url::parse(text.trim()).map_err(|_| "It is not a web address.")?;
    match url.scheme() {
        "https" => {}
        "http" if allow_http => {}
        _ => return Err("It must start with https://."),
    }
    if url.host_str().is_none() {
        return Err("It has no host name.");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("It must not hold a user name or password.");
    }
    if !(url.path().is_empty() || url.path() == "/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("It must be only the site, with no path or query.");
    }
    Ok(url.origin().ascii_serialization())
}

fn site_of(table: &toml::Table, allow_http: bool) -> Result<String, ConfigError> {
    let text = text_of(table, "site")?.ok_or_else(|| missing("site"))?;
    normalize_site(text, allow_http).map_err(|why| {
        invalid(
            Some("site"),
            format!(
                "Set `site` to your Jira address, such as https://example.atlassian.net. {why}"
            ),
        )
    })
}

/// True for an email that proji accepts. `credentials.json` uses the same rule.
pub(crate) fn is_valid_email(text: &str) -> bool {
    let has_at = text
        .find('@')
        .is_some_and(|at| at > 0 && at + 1 < text.len());
    let clean = !text
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == ':');
    !text.is_empty() && has_at && clean
}

fn email_of(table: &toml::Table) -> Result<String, ConfigError> {
    let text = text_of(table, "email")?.ok_or_else(|| missing("email"))?;
    if !is_valid_email(text) {
        return Err(invalid(
            Some("email"),
            "Set `email` to the email address of your Jira account.".to_owned(),
        ));
    }
    Ok(text.to_owned())
}

/// True for a valid project key: letters, digits and underscores, starting with
/// a letter.
pub(crate) fn is_project_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn projects_of(table: &toml::Table) -> Result<Vec<String>, ConfigError> {
    let items = list_of(table, "projects")?.ok_or_else(|| missing("projects"))?;
    if items.is_empty() {
        return Err(invalid(
            Some("projects"),
            "Add at least one project key to `projects`.".to_owned(),
        ));
    }
    if items.len() > MAX_PROJECTS {
        return Err(invalid(
            Some("projects"),
            format!("Remove project keys from `projects`. proji checks at most {MAX_PROJECTS}."),
        ));
    }
    let mut keys: Vec<String> = Vec::new();
    for (index, key) in items.iter().enumerate() {
        let place = index + 1;
        if key.is_empty() {
            return Err(invalid(
                Some("projects"),
                format!("Remove the empty project key at position {place} of `projects`."),
            ));
        }
        if !is_project_key(key) {
            return Err(invalid(
                Some("projects"),
                format!(
                    "Fix the project key at position {place} of `projects`. \
                     A key has letters, digits and underscores, and starts with a letter."
                ),
            ));
        }
        if keys.iter().any(|seen| seen.eq_ignore_ascii_case(key)) {
            return Err(invalid(
                Some("projects"),
                format!("Remove the duplicate project key at position {place} of `projects`."),
            ));
        }
        keys.push((*key).to_owned());
    }
    Ok(keys)
}

fn token_command_of(table: &toml::Table) -> Result<Option<Vec<String>>, ConfigError> {
    let Some(items) = list_of(table, "token_command")? else {
        return Ok(None);
    };
    let bad = || {
        invalid(
            Some("token_command"),
            "Make `token_command` a list with the program first, then its arguments. \
             The program must not be empty."
                .to_owned(),
        )
    };
    if items.first().is_none_or(|program| program.is_empty())
        || items.iter().any(|item| item.contains('\0'))
    {
        return Err(bad());
    }
    Ok(Some(items.into_iter().map(str::to_owned).collect()))
}

fn start_field_of(table: &toml::Table) -> Result<Option<String>, ConfigError> {
    let Some(text) = text_of(table, "start_date_field")? else {
        return Ok(None);
    };
    let digits = text.strip_prefix("customfield_").unwrap_or("");
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid(
            Some("start_date_field"),
            "Set `start_date_field` to a field ID such as customfield_10015, \
             or remove it."
                .to_owned(),
        ));
    }
    Ok(Some(text.to_owned()))
}

fn interval_of(table: &toml::Table) -> Result<Option<u32>, ConfigError> {
    let Some(value) = table.get("sync_interval_seconds") else {
        return Ok(None);
    };
    let seconds = match value {
        toml::Value::Integer(number) => u32::try_from(*number)
            .ok()
            .filter(|seconds| SYNC_INTERVAL_RANGE.contains(seconds)),
        _ => None,
    };
    seconds.map(Some).ok_or_else(|| {
        invalid(
            Some("sync_interval_seconds"),
            "Set `sync_interval_seconds` to a whole number from 10 to 3600, or remove it."
                .to_owned(),
        )
    })
}

fn closed_days_of(table: &toml::Table) -> Result<Option<u32>, ConfigError> {
    let Some(value) = table.get("closed_issue_days") else {
        return Ok(None);
    };
    let days = match value {
        toml::Value::Integer(number) => u32::try_from(*number)
            .ok()
            .filter(|days| CLOSED_DAYS_RANGE.contains(days)),
        _ => None,
    };
    days.map(Some).ok_or_else(|| {
        invalid(
            Some("closed_issue_days"),
            "Set `closed_issue_days` to a whole number from 7 to 365, or remove it.".to_owned(),
        )
    })
}

/// The path of the settings file in `dir`.
pub fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}
