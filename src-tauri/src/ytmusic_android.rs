//! YouTube Music sign-in borrows the cookie jar of a second webview window,
//! and the Android app has exactly one. Music's YouTube connector still works
//! signed out; signing in reports itself unavailable here.

use tauri::AppHandle;

/// A cookie borrowed from the signed-in YouTube Music webview.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AccountCookie {
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub name: String,
    pub value: String,
}

pub async fn account_cookies(_app: &AppHandle) -> Result<Vec<AccountCookie>, String> {
    Err("YouTube Music sign-in is not available on Android".into())
}
