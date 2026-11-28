//! Wi-Fi multicast for mDNS and SSDP. Android drops inbound multicast unless
//! the app holds a lock, which costs battery, so callers hold it only while
//! they scan or advertise. Every other platform receives multicast already.

/// Take or release this `holder`'s claim on the lock; it stays held while any holder has one.
pub(crate) fn hold(app: &tauri::AppHandle, holder: &str, on: bool) {
    #[cfg(target_os = "android")]
    {
        use tauri_plugin_harbor_android::HarborAndroidExt;
        if let Err(error) = app.harbor_android().set_multicast_lock(holder, on) {
            eprintln!("[harbor::multicast] {holder}: {error}");
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = (app, holder, on);
}
