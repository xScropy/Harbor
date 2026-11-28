//! Harbor's Android activity layer.
//!
//! The Kotlin half owns two things the Rust half cannot reach on its own: the
//! `SurfaceView` mpv renders into, which sits under a transparent webview, and
//! the activity-level switches a phone player needs (immersive fullscreen,
//! orientation lock, keep-screen-on, picture-in-picture, the Wi-Fi multicast
//! lock that mDNS discovery needs). Surface lifecycle reaches Rust over JNI,
//! not through this crate, because the mpv session lives in the app crate.

use serde::Serialize;
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    AppHandle, Manager, Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "app.harbor.android";

pub struct HarborAndroid<R: Runtime>(#[allow(dead_code)] Option<PluginHandle<R>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Flag {
    enabled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Multicast<'a> {
    enabled: bool,
    holder: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Orientation<'a> {
    mode: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PipArgs {
    width: u32,
    height: u32,
}

impl<R: Runtime> HarborAndroid<R> {
    fn call<T: Serialize>(&self, method: &str, payload: T) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            let Some(handle) = &self.0 else {
                return Err("harbor-android plugin is not registered".into());
            };
            handle
                .run_mobile_plugin::<serde::de::IgnoredAny>(method, payload)
                .map(|_| ())
                .map_err(|e| format!("{method}: {e}"))
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (method, payload);
            Ok(())
        }
    }

    /// Hide or restore the status and navigation bars.
    pub fn set_fullscreen(&self, enabled: bool) -> Result<(), String> {
        self.call("setFullscreen", Flag { enabled })
    }

    /// `landscape`, `portrait`, or `auto` to follow the sensor and user setting.
    pub fn set_orientation(&self, mode: &str) -> Result<(), String> {
        self.call("setOrientation", Orientation { mode })
    }

    pub fn keep_screen_on(&self, enabled: bool) -> Result<(), String> {
        self.call("keepScreenOn", Flag { enabled })
    }

    /// Shrink the activity into a picture-in-picture window with this aspect.
    pub fn enter_pip(&self, width: u32, height: u32) -> Result<(), String> {
        self.call("enterPip", PipArgs { width, height })
    }

    /// Android drops inbound multicast on Wi-Fi unless a lock is held, which
    /// silently empties every mDNS and SSDP discovery result. The lock stays
    /// held while any `holder` has it enabled.
    pub fn set_multicast_lock(&self, holder: &str, enabled: bool) -> Result<(), String> {
        self.call("setMulticastLock", Multicast { enabled, holder })
    }
}

pub trait HarborAndroidExt<R: Runtime> {
    fn harbor_android(&self) -> &HarborAndroid<R>;
}

impl<R: Runtime, T: Manager<R>> HarborAndroidExt<R> for T {
    fn harbor_android(&self) -> &HarborAndroid<R> {
        self.state::<HarborAndroid<R>>().inner()
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("harbor-android")
        .setup(|app: &AppHandle<R>, api| {
            #[cfg(target_os = "android")]
            let handle = Some(api.register_android_plugin(PLUGIN_IDENTIFIER, "HarborPlugin")?);
            #[cfg(not(target_os = "android"))]
            let handle = {
                let _ = api;
                None
            };
            app.manage(HarborAndroid(handle));
            Ok(())
        })
        .build()
}
