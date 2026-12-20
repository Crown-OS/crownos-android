use serde::{Deserialize, Serialize};

/// Format version of [`SetupStatus`]. Bumped only for changes an older reader
/// cannot ignore.
pub const FORMAT: u32 = 1;

/// Setup stages. Setup reports them in this order: `Queued`, `Probing`,
/// `WaitingForNetwork`, `Downloading`, `Verifying`, `Initializing`,
/// `InstallingBundle`, then `Ready` or `Failed`. The variants keep their
/// frozen order, because postcard sends a stage by its index in the
/// `SetupProgress` event of contract 4. JSON sends its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Queued,
    WaitingForNetwork,
    Probing,
    Downloading,
    Verifying,
    Initializing,
    InstallingBundle,
    /// The root part is done. `crown-androidd` runs the first boot next.
    Ready,
    Failed,
}

impl Stage {
    /// Whether the service has stopped working on its own.
    pub const fn is_final(self) -> bool {
        matches!(self, Self::Ready | Self::Failed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCode {
    NoBinder,
    UnsupportedPageSize,
    NotEnoughDisk,
    Network,
    Checksum,
    Signature,
    Init,
    Bundle,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: FailureCode,
    /// One sentence for the notification body.
    pub detail: String,
    /// Whether starting the service again can succeed without changing the machine.
    pub retryable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupStatus {
    pub format: u32,
    pub stage: Stage,
    /// Progress over the whole setup. `None` means the loader spins.
    pub percent: Option<u8>,
    /// One short line for the notification.
    pub message: String,
    pub failure: Option<Failure>,
    /// When [`crate::store`] wrote the record. Appended to format 1, so a
    /// file without it loads as `None`.
    #[serde(default)]
    pub updated_unix_ms: Option<u64>,
}

impl SetupStatus {
    pub fn new(stage: Stage, percent: Option<u8>, message: impl Into<String>) -> Self {
        Self {
            format: FORMAT,
            stage,
            percent: percent.map(|value| value.min(100)),
            message: message.into(),
            failure: None,
            updated_unix_ms: None,
        }
    }

    pub fn failed(failure: Failure) -> Self {
        Self {
            format: FORMAT,
            stage: Stage::Failed,
            percent: None,
            message: failure.detail.clone(),
            failure: Some(failure),
            updated_unix_ms: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = r#"{
  "format": 1,
  "stage": "downloading",
  "percent": 42,
  "message": "Downloading Android",
  "failure": null,
  "updated_unix_ms": 1764950400000
}"#;

    /// A record written before `updated_unix_ms` was appended.
    const GOLDEN_WITHOUT_TIME: &str = r#"{
  "format": 1,
  "stage": "downloading",
  "percent": 42,
  "message": "Downloading Android",
  "failure": null
}"#;

    #[test]
    fn matches_the_golden_record() -> Result<(), serde_json::Error> {
        let status = SetupStatus {
            updated_unix_ms: Some(1_764_950_400_000),
            ..SetupStatus::new(Stage::Downloading, Some(42), "Downloading Android")
        };
        assert_eq!(serde_json::to_string_pretty(&status)?, GOLDEN);
        assert_eq!(serde_json::from_str::<SetupStatus>(GOLDEN)?, status);
        Ok(())
    }

    #[test]
    fn a_record_without_a_time_still_loads() -> Result<(), serde_json::Error> {
        assert_eq!(
            serde_json::from_str::<SetupStatus>(GOLDEN_WITHOUT_TIME)?,
            SetupStatus::new(Stage::Downloading, Some(42), "Downloading Android")
        );
        Ok(())
    }

    #[test]
    fn percent_never_exceeds_one_hundred() {
        assert_eq!(
            SetupStatus::new(Stage::Verifying, Some(250), "").percent,
            Some(100)
        );
    }

    #[test]
    fn a_failure_ends_setup() {
        let status = SetupStatus::failed(Failure {
            code: FailureCode::Network,
            detail: "The download stopped.".into(),
            retryable: true,
        });
        assert!(status.stage.is_final());
        assert_eq!(status.message, "The download stopped.");
    }
}
