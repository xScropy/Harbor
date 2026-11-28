use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Branch on the *target* OS, not the host. In a build script `cfg!(target_os)`
    // reflects the machine running the build, which breaks cross-compilation
    // (e.g. Linux -> Windows would take the Linux branch and fail to find libmpv).
    // `CARGO_CFG_TARGET_OS` is the platform we're actually building for.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    if target_os == "windows" {
        let libmpv = manifest.join("libmpv");
        let import_lib = libmpv.join("mpv.lib");
        let runtime_dll = libmpv.join("libmpv-2.dll");
        // Track these unconditionally. `rerun-if-changed` used to be emitted only
        // when `mpv.lib` already existed, so a build script run with libmpv
        // missing was cached forever: restoring the files afterwards did not
        // invalidate it and the link still failed with LNK1181 (no link search
        // path). Watching the directory also catches a file being added back.
        println!("cargo:rerun-if-changed={}", libmpv.display());
        println!("cargo:rerun-if-changed={}", import_lib.display());
        println!("cargo:rerun-if-changed={}", runtime_dll.display());
        if import_lib.exists() {
            println!("cargo:rustc-link-search=native={}", libmpv.display());
        }
        if std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "msvc" {
            // Only the app binary gets tauri_build's Common-Controls v6 manifest, so a
            // statically bound comctl32 leaves every cargo test binary unable to start.
            println!("cargo:rustc-link-arg=delayimp.lib");
            println!("cargo:rustc-link-arg=/DELAYLOAD:comctl32.dll");
            // The main thread runs the window event loop, and WebView2 nests that loop
            // while a second window is created. On the default 1 MB reserve that nesting
            // overflowed the stack and took the process down with no panic to catch.
            println!("cargo:rustc-link-arg=/STACK:16777216,1048576");
        }
        if !import_lib.exists() {
            println!(
                "cargo:warning=mpv.lib is missing from {}. It is checked in; restore it from git (Harbor cannot link on Windows without it).",
                libmpv.display()
            );
        } else if !runtime_dll.exists() {
            println!(
                "cargo:warning=libmpv-2.dll not found in {}. Run `pnpm run setup:libmpv` to fetch it (needed to run and bundle Harbor on Windows).",
                libmpv.display()
            );
        }
    }

    if target_os == "macos" {
        // Release builds must link the closure staged by
        // `python3 scripts/macos-bundle-libmpv.py prepare`, whose libmpv already
        // carries the @rpath install name. Linking a local Homebrew copy instead
        // records this machine's absolute Homebrew path in the executable, which
        // launched on the build machine and crashed on every Mac without mpv
        // (0.9.132, issue #1533), because the post-link rewrite that used to
        // correct it could be skipped without failing the build.
        println!("cargo:rerun-if-env-changed=HARBOR_MACOS_LIB_DIR");
        println!("cargo:rerun-if-env-changed=HARBOR_MACOS_FRAMEWORKS_DIR");
        let staged = std::env::var("HARBOR_MACOS_LIB_DIR")
            .ok()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("HARBOR_MACOS_FRAMEWORKS_DIR")
                    .ok()
                    .filter(|value| !value.is_empty())
                    .map(|value| PathBuf::from(value).join("link"))
            });
        if let Some(dir) = staged {
            if !dir.join("libmpv.dylib").exists() {
                panic!(
                    "no staged libmpv.dylib under {}. Run `python3 scripts/macos-bundle-libmpv.py \
                     prepare --frameworks <dir> --config <file> --target <triple>` and point \
                     HARBOR_MACOS_LIB_DIR at the link directory it reports.",
                    dir.display()
                );
            }
            println!("cargo:rustc-link-search=native={}", dir.display());
        } else if std::env::var("PROFILE").map_or(false, |profile| profile == "release") {
            panic!(
                "macOS release builds must link the staged libmpv closure. Run `python3 \
                 scripts/macos-bundle-libmpv.py prepare --frameworks <dir> --config <file> \
                 --target <triple>` first and set HARBOR_MACOS_LIB_DIR to the link directory it \
                 reports, or let HARBOR_MACOS_FRAMEWORKS_DIR point at the frameworks directory. \
                 Debug builds may still link a locally installed mpv."
            );
        } else {
            // Developer builds (`tauri dev`) may link a locally installed mpv.
            let mut prefixes: Vec<String> = Vec::new();
            if let Ok(p) = std::env::var("HOMEBREW_PREFIX") {
                if !p.is_empty() {
                    prefixes.push(p);
                }
            }
            for p in ["/opt/homebrew", "/usr/local", "/opt/local"] {
                prefixes.push(p.to_string());
            }
            for prefix in &prefixes {
                for sub in ["lib", "opt/mpv/lib", "opt/libmpv/lib"] {
                    let dir = std::path::Path::new(prefix).join(sub);
                    if dir.exists() {
                        println!("cargo:rustc-link-search=native={}", dir.display());
                    }
                }
            }
        }
        println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
        println!("cargo:rustc-link-arg=-Wl,-rpath,@loader_path/../Frameworks");
    }

    if target_os == "linux" {
        println!("cargo:rerun-if-env-changed=HARBOR_LINUX_HDR_LIBDIR");
        // Release packaging supplies a private, pinned MPV runtime. Resolve
        // that ABI before system libraries, including transitive dependencies.
        if let Some(dir) = std::env::var_os("HARBOR_LINUX_HDR_LIBDIR") {
            let dir = PathBuf::from(dir);
            assert!(
                dir.is_absolute() && dir.join("libmpv.so").is_file(),
                "invalid HARBOR_LINUX_HDR_LIBDIR"
            );
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-arg=-Wl,--disable-new-dtags");
            println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib/harbor-hdr");
            // Portable bundlers may place the executable in a different bin directory.
            println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/harbor-hdr");
            println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../../lib/harbor-hdr");
        }
        let mut found = false;
        if let Ok(out) = std::process::Command::new("pkg-config")
            .args(["--variable=libdir", "mpv"])
            .output()
        {
            if out.status.success() {
                let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !dir.is_empty() && std::path::Path::new(&dir).exists() {
                    println!("cargo:rustc-link-search=native={}", dir);
                    found = true;
                }
            }
        }
        if !found {
            for dir in [
                "/usr/lib/x86_64-linux-gnu",
                "/usr/lib/aarch64-linux-gnu",
                "/usr/lib",
                "/usr/lib64",
                "/usr/local/lib",
            ] {
                let p = std::path::Path::new(dir);
                if p.join("libmpv.so").exists()
                    || p.join("libmpv.so.2").exists()
                    || p.join("libmpv.so.1").exists()
                {
                    println!("cargo:rustc-link-search=native={}", dir);
                    found = true;
                    break;
                }
            }
        }
        if !found {
            panic!("libmpv not found. Install it: apt install libmpv-dev (Debian/Ubuntu), dnf install mpv-libs-devel (Fedora), or pacman -S mpv (Arch).");
        }
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/lib");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib");
    }

    if target_os == "android" {
        // The mpv-android runtime lives in the harbor-android plugin's jniLibs,
        // which Gradle merges into the APK, so the libraries this links against
        // are the same files that ship.
        let abi = match std::env::var("CARGO_CFG_TARGET_ARCH")
            .unwrap_or_default()
            .as_str()
        {
            "aarch64" => "arm64-v8a",
            "arm" => "armeabi-v7a",
            "x86_64" => "x86_64",
            "x86" => "x86",
            other => panic!("unsupported Android architecture {other}"),
        };
        let libs = manifest
            .join("plugins/harbor-android/android/src/main/jniLibs")
            .join(abi);
        println!("cargo:rerun-if-changed={}", libs.display());
        if !libs.join("libmpv.so").is_file() {
            println!(
                "cargo:warning=libmpv.so is missing from {}. Run `pnpm setup:libmpv-android` before building the Android app.",
                libs.display()
            );
        }
        println!("cargo:rustc-link-search=native={}", libs.display());
    }

    let _ = manifest;
    tauri_build::build()
}
