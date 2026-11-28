//! Android video output for the shared mpv session.
//!
//! mpv renders straight into an Android `Surface` passed as its `wid`, the
//! contract mpv-android's BaseMPVView follows. The surface belongs to a
//! `SurfaceView` that the harbor-android plugin keeps under the transparent
//! webview for the life of the activity, so a session normally finds it already
//! there. The activity can still destroy it at any time (backgrounding, rotation
//! on some devices), and the session has to survive that: the VO is switched to
//! `null` before the surface goes, and back on when a new one arrives.
//!
//! The callbacks run on the Android UI thread and must not wait on the tokio
//! session lock, which `mpv_start` holds across the whole of mpv init. They work
//! from a weak handle to the live session instead.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, Weak};

use jni::objects::{GlobalRef, JClass, JObject};
use jni::sys::{jboolean, jint};
use jni::JNIEnv;
use libmpv2::Mpv;
use tauri::{AppHandle, Emitter};

struct SurfaceState {
    surface: Option<GlobalRef>,
    size: Option<(i32, i32)>,
}

static SURFACE: Mutex<SurfaceState> = Mutex::new(SurfaceState {
    surface: None,
    size: None,
});
static SESSION: Mutex<Option<Weak<Mpv>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn live_session() -> Option<Arc<Mpv>> {
    lock(&SESSION).as_ref().and_then(Weak::upgrade)
}

fn surface_wid(state: &SurfaceState) -> Option<i64> {
    state.surface.as_ref().map(|s| s.as_obj().as_raw() as i64)
}

/// The VO this build asks for when a surface exists. gpu-next works under the
/// Android GL context too, but plain gpu is what mpv-android ships by default
/// and is the safer floor across the GPU drivers phones carry.
fn video_output(renderer: Option<&str>) -> &'static str {
    match renderer {
        Some("gpu-next") => "gpu-next",
        _ => "gpu",
    }
}

static RENDERER: Mutex<&'static str> = Mutex::new("gpu");

/// Pre-init options for an Android session. Runs inside `apply_pre_init`, after
/// the shared options, so these win over the desktop defaults set there.
pub(crate) fn apply_pre_init(
    set: &dyn Fn(&str, &str),
    init_wid: &dyn Fn(i64) -> Result<(), String>,
    renderer: Option<&str>,
) {
    let vo = video_output(renderer);
    *lock(&RENDERER) = vo;
    set("gpu-context", "android");
    set("opengl-es", "yes");
    // MediaCodec first, the copy path for formats the direct path rejects, and
    // software decoding after both.
    set("hwdec", "mediacodec,mediacodec-copy");
    set("hwdec-codecs", "h264,hevc,mpeg4,mpeg2video,vp8,vp9,av1");
    set("ao", "audiotrack,opensles");
    set("profile", "fast");
    let state = lock(&SURFACE);
    match surface_wid(&state) {
        Some(wid) => {
            if let Err(e) = init_wid(wid) {
                eprintln!("[harbor::mpv] android: {e}");
            }
            set("vo", vo);
            set("force-window", "yes");
            if let Some((w, h)) = state.size {
                set("android-surface-size", &format!("{w}x{h}"));
            }
        }
        None => {
            // No surface yet: start with video off. surfaceCreated turns it on.
            set("vo", "null");
            set("force-window", "no");
        }
    }
}

/// Make `mpv` the session that surface callbacks drive.
pub(crate) fn attach_session(mpv: &Arc<Mpv>) {
    *lock(&SESSION) = Some(Arc::downgrade(mpv));
}

fn on_surface_created(surface: GlobalRef) {
    let wid = surface.as_obj().as_raw() as i64;
    let mut state = lock(&SURFACE);
    state.surface = Some(surface);
    let size = state.size;
    drop(state);
    let Some(mpv) = live_session() else {
        return;
    };
    let vo = *lock(&RENDERER);
    if let Err(e) = mpv.set_property("wid", wid) {
        eprintln!("[harbor::mpv] android: set wid failed: {e}");
    }
    if let Some((w, h)) = size {
        let _ = mpv.set_property("android-surface-size", format!("{w}x{h}"));
    }
    let _ = mpv.set_property("force-window", "yes");
    let _ = mpv.set_property("vo", vo);
}

fn on_surface_changed(width: i32, height: i32) {
    lock(&SURFACE).size = Some((width, height));
    if let Some(mpv) = live_session() {
        let _ = mpv.set_property("android-surface-size", format!("{width}x{height}"));
    }
}

fn on_surface_destroyed() {
    if let Some(mpv) = live_session() {
        // Order matters: mpv must stop drawing before the reference it draws
        // through is released below.
        let _ = mpv.set_property("vo", "null");
        let _ = mpv.set_property("force-window", "no");
        let _ = mpv.set_property("wid", 0i64);
    }
    let mut state = lock(&SURFACE);
    state.surface = None;
    state.size = None;
}

/// FFmpeg's MediaCodec wrapper calls back into Java and has no way to find the
/// VM on its own. Resolved at run time so a libavcodec without the newer
/// app-context hook still loads.
fn register_java_vm(vm: *mut c_void, app_context: *mut c_void) {
    type SetVm = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
    unsafe {
        let lib = libc::dlopen(
            c"libavcodec.so".as_ptr(),
            libc::RTLD_NOW | libc::RTLD_NOLOAD,
        );
        let lib = if lib.is_null() {
            libc::dlopen(c"libavcodec.so".as_ptr(), libc::RTLD_NOW)
        } else {
            lib
        };
        if lib.is_null() {
            eprintln!("[harbor::mpv] android: libavcodec.so not loadable; MediaCodec disabled");
            return;
        }
        let set_vm = libc::dlsym(lib, c"av_jni_set_java_vm".as_ptr());
        if !set_vm.is_null() {
            let set_vm: SetVm = std::mem::transmute(set_vm);
            set_vm(vm, std::ptr::null_mut());
        }
        let set_ctx = libc::dlsym(lib, c"av_jni_set_android_app_ctx".as_ptr());
        if !set_ctx.is_null() && !app_context.is_null() {
            let set_ctx: SetVm = std::mem::transmute(set_ctx);
            set_ctx(app_context, std::ptr::null_mut());
        }
    }
}

static APP_CONTEXT: Mutex<Option<GlobalRef>> = Mutex::new(None);
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// Lets activity callbacks reach the webview. Called once from setup.
pub(crate) fn set_app_handle(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// The player listens for the same events desktop PiP emits.
#[no_mangle]
pub extern "system" fn Java_app_harbor_android_VideoSurface_nativePipChanged(
    _env: JNIEnv,
    _class: JClass,
    active: jboolean,
) {
    if let Some(app) = APP.get() {
        let event = if active != 0 {
            "pip://entered"
        } else {
            "pip://exited"
        };
        let _ = app.emit(event, ());
    }
}

#[no_mangle]
pub extern "system" fn Java_app_harbor_android_VideoSurface_nativeInit(
    env: JNIEnv,
    _class: JClass,
    context: JObject,
) {
    let Ok(vm) = env.get_java_vm() else {
        eprintln!("[harbor::mpv] android: no JavaVM");
        return;
    };
    let context = env.new_global_ref(context).ok();
    let raw_context = context
        .as_ref()
        .map(|c| c.as_obj().as_raw() as *mut c_void)
        .unwrap_or(std::ptr::null_mut());
    // Kept alive for the process: FFmpeg holds the raw reference.
    *lock(&APP_CONTEXT) = context;
    register_java_vm(vm.get_java_vm_pointer() as *mut c_void, raw_context);
}

#[no_mangle]
pub extern "system" fn Java_app_harbor_android_VideoSurface_nativeSurfaceCreated(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
) {
    match env.new_global_ref(surface) {
        Ok(surface) => on_surface_created(surface),
        Err(e) => eprintln!("[harbor::mpv] android: surface reference failed: {e}"),
    }
}

#[no_mangle]
pub extern "system" fn Java_app_harbor_android_VideoSurface_nativeSurfaceChanged(
    _env: JNIEnv,
    _class: JClass,
    width: jint,
    height: jint,
) {
    on_surface_changed(width, height);
}

#[no_mangle]
pub extern "system" fn Java_app_harbor_android_VideoSurface_nativeSurfaceDestroyed(
    _env: JNIEnv,
    _class: JClass,
) {
    on_surface_destroyed();
}
