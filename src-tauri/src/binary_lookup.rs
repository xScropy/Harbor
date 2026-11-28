use std::path::PathBuf;

/// Common locations for command-line media tools on a Linux desktop. The
/// caller should add app-bundled paths first, then use these candidates.
pub(crate) fn linux_binary_candidates(binary: &str) -> Vec<PathBuf> {
    let mut candidates = vec![PathBuf::from(binary)];

    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/bin").join(binary));
    }

    candidates.extend([
        PathBuf::from("/usr/local/bin").join(binary),
        PathBuf::from("/usr/bin").join(binary),
        PathBuf::from("/snap/bin").join(binary),
    ]);

    candidates
}

/// An executable shipped in the APK's native library directory, such as
/// libffmpeg.so. That directory is the only place Android lets an app execute
/// files from, and it is where libharbor_lib.so itself was loaded from, so it
/// is found from this library's own address rather than through JNI.
#[cfg(target_os = "android")]
pub(crate) fn android_native_binary(file: &str) -> Option<PathBuf> {
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
    let here = android_native_binary as *const libc::c_void;
    if unsafe { libc::dladdr(here, &mut info) } == 0 || info.dli_fname.is_null() {
        return None;
    }
    let library = unsafe { std::ffi::CStr::from_ptr(info.dli_fname) };
    let candidate = std::path::Path::new(library.to_str().ok()?)
        .parent()?
        .join(file);
    candidate.is_file().then_some(candidate)
}
