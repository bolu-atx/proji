//! What a scripted measurement run needs from the machine. The app reads its settings from
//! environment variables here, in Rust: TSX can read only the variables that `nsh.json` names, and
//! a headless app did not see them in our test.

use std::process::Command;

use nsh_core::prelude::*;

/// The environment variable that turns the scripted run on. Its value says what to run: `all`
/// or one scenario's name.
const RUN: &str = "PROJI_PROBE_RUN";
/// The environment variable with the path of the results file.
const OUT: &str = "PROJI_PROBE_OUT";
/// The environment variable with the number of measured samples to ask for in each scenario. A
/// scenario can take more: `key-repeat` takes at least 60.
const RUNS: &str = "PROJI_PROBE_RUNS";

/// How many measured samples each scenario takes when `PROJI_PROBE_RUNS` is not set.
const DEFAULT_RUNS: u32 = 30;

/// The settings of a scripted run.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct RunConfig {
    /// What to run, from `PROJI_PROBE_RUN`: `all` or a scenario's name. Nothing means that the app
    /// starts for a person and runs nothing.
    pub run: Option<String>,
    /// The path to write the results to, from `PROJI_PROBE_OUT`.
    pub out: Option<String>,
    /// The number of measured samples to ask for in each scenario, from `PROJI_PROBE_RUNS`. The
    /// results file says how many each scenario took.
    pub runs: u32,
}

impl RunConfig {
    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let text = |name: &str| lookup(name).filter(|v| !v.trim().is_empty());
        Self {
            run: text(RUN),
            out: text(OUT),
            runs: text(RUNS)
                .and_then(|v| v.trim().parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(DEFAULT_RUNS),
        }
    }
}

/// The machine a run measured, for the results file.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Machine {
    /// The Mac model, such as `Mac14,2`.
    pub model: String,
    /// The processor's name.
    pub chip: String,
    /// The macOS version.
    pub os_version: String,
    /// Whether the Rust side was built in release mode.
    pub rust_release: bool,
}

/// Runs a command and gives its first line of output, or `unknown`.
fn first_line(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().next().map(|l| l.trim().to_owned()))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// Support for a scripted measurement run.
#[module]
pub struct Probe;

#[module]
impl Probe {
    /// The settings of the run, from the environment variables `PROJI_PROBE_RUN`,
    /// `PROJI_PROBE_OUT` and `PROJI_PROBE_RUNS`.
    pub fn config() -> RunConfig {
        RunConfig::from_lookup(|name| std::env::var(name).ok())
    }

    /// Writes `text` to the file at `path`, and replaces the file if it exists. It rejects with
    /// the error's text when the write fails.
    pub async fn write(path: String, text: String) -> Result<(), String> {
        let wrote =
            blocking(move || std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))).await;
        wrote.map_err(|e| e.to_string())?
    }

    /// The Mac model, the processor and the macOS version.
    pub async fn machine() -> Machine {
        let found = blocking(|| Machine {
            model: first_line("sysctl", &["-n", "hw.model"]),
            chip: first_line("sysctl", &["-n", "machdep.cpu.brand_string"]),
            os_version: first_line("sw_vers", &["-productVersion"]),
            rust_release: !cfg!(debug_assertions),
        })
        .await;
        found.unwrap_or(Machine {
            model: "unknown".into(),
            chip: "unknown".into(),
            os_version: "unknown".into(),
            rust_release: !cfg!(debug_assertions),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(pairs: &'static [(&'static str, &'static str)]) -> RunConfig {
        RunConfig::from_lookup(|name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn runs_nothing_without_the_variable() {
        assert_eq!(
            config(&[]),
            RunConfig {
                run: None,
                out: None,
                runs: 30
            }
        );
        assert_eq!(config(&[(RUN, "  ")]).run, None);
    }

    #[test]
    fn reads_the_run_the_path_and_the_number_of_samples() {
        let c = config(&[(RUN, "all"), (OUT, "/tmp/out.json"), (RUNS, "12")]);
        assert_eq!(
            c,
            RunConfig {
                run: Some("all".into()),
                out: Some("/tmp/out.json".into()),
                runs: 12
            }
        );
    }

    #[test]
    fn a_bad_number_of_samples_falls_back_to_the_default() {
        for bad in ["x", "0", "-3", ""] {
            let pairs: &'static [(&str, &str)] = Box::leak(Box::new([(RUNS, bad)]));
            assert_eq!(config(pairs).runs, DEFAULT_RUNS, "{bad}");
        }
    }
}
