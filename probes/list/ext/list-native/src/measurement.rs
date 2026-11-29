//! Options and process RSS for the opt-in background measurement, never a gate benchmark.
use nsh_core::prelude::*;

/// Background measurement configuration, read by Rust because the JS environment is restricted.
#[derive(JsObject)]
pub struct BackgroundOptions {
    /// Soak duration in seconds (default ten minutes).
    pub seconds: u32,
    /// Automatic batch interval in milliseconds.
    pub interval: u32,
    /// Number of candidate issues per deterministic batch.
    pub size: u32,
}

fn positive(name: &str, fallback: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(fallback)
}

/// Machine support for background runs, separate from the story 1.1 configuration.
#[module]
pub struct Measurement;

#[module]
impl Measurement {
    /// Reads PROJI_SOAK_SECONDS, PROJI_BATCH_INTERVAL and PROJI_BATCH_SIZE.
    pub fn options() -> BackgroundOptions {
        BackgroundOptions {
            seconds: positive("PROJI_SOAK_SECONDS", 600),
            interval: positive("PROJI_BATCH_INTERVAL", 250),
            size: positive("PROJI_BATCH_SIZE", 100),
        }
    }

    /// Current process resident bytes (ps RSS is KiB), sampled off the engine thread.
    pub async fn resident_bytes() -> Result<f64, String> {
        blocking(|| {
            let output = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .map_err(|e| e.to_string())?;
            if !output.status.success() {
                return Err("ps RSS failed".into());
            }
            String::from_utf8(output.stdout)
                .map_err(|e| e.to_string())?
                .trim()
                .parse::<f64>()
                .map(|n| n * 1024.0)
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}
