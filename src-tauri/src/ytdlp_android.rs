//! yt-dlp is a Python program with no Android build, so on Android every
//! extraction reports itself unavailable. Music's YouTube connector keeps its
//! catalog and search through the InnerTube API and loses only the paths that
//! need yt-dlp (stream extraction fallbacks, video search, interviews).

use std::time::Duration;

const UNAVAILABLE: &str = "yt-dlp is not available on Android";

#[allow(dead_code)]
pub(crate) struct YtDlpOutput {
    pub(crate) success: bool,
    pub(crate) exit_code: Option<i32>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
}

pub async fn run(
    _app: &tauri::AppHandle,
    _args: Vec<String>,
    _timeout: Duration,
    _label: &str,
) -> Result<YtDlpOutput, String> {
    Err(UNAVAILABLE.into())
}

pub(crate) async fn run_validated<T, Validate, Validated>(
    _app: &tauri::AppHandle,
    _args: Vec<String>,
    _timeout: Duration,
    _label: &str,
    _validate: Validate,
) -> Result<T, String>
where
    Validate: Fn(YtDlpOutput) -> Validated,
    Validated: std::future::Future<Output = Result<T, String>>,
{
    Err(UNAVAILABLE.into())
}
