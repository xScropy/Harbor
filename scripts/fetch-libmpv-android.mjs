// Stages the Android mpv runtime for the harbor-android plugin.
//
// mpv-android publishes no bare libraries, only APKs, so the pinned release's
// APK is downloaded and its lib/<abi>/*.so extracted: libmpv.so, the FFmpeg
// libraries it links, and libc++_shared.so. Its own JNI wrapper (libplayer.so)
// is left out; Harbor drives libmpv from Rust (src-tauri/src/mpv_android.rs).
// The files land in the plugin's jniLibs, which Gradle merges into the APK and
// build.rs links against, so what links is what ships.
//
// The libraries are built with --enable-gpl --enable-version3: an APK carrying
// them is distributed under GPLv3 terms.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { unzipSync } from "fflate";

const TAG = "2026-09-17";
// Release assets, pinned by SHA-256. The arm64-only APK is a quarter the size of
// the universal one, so it is used whenever arm64 is the only ABI wanted.
const ASSETS = {
  arm64: {
    name: "app-default-arm64-v8a-release.apk",
    sha256: "0b0e0a534dd6b8d2b117f06952e0600064ad97702e48bff02543e3e32107803d",
  },
  universal: {
    name: "app-default-universal-release.apk",
    sha256: "c3b505e45b919b767b9867e7f0d16fd823d77bc7c9a6e6b181b80ea60c018a70",
  },
};
const ABIS = (process.env.HARBOR_ANDROID_ABIS ?? "arm64-v8a").split(",").filter(Boolean);
const asset = ABIS.length === 1 && ABIS[0] === "arm64-v8a" ? ASSETS.arm64 : ASSETS.universal;
const APK_URL =
  process.env.HARBOR_LIBMPV_ANDROID_URL ??
  `https://github.com/mpv-android/mpv-android/releases/download/${TAG}/${asset.name}`;
const SHA256 = process.env.HARBOR_LIBMPV_ANDROID_SHA256 ?? asset.sha256;
const SKIP = new Set(["libplayer.so"]);
const KEEP = new Set(["libffmpeg.so", "libffprobe.so"]);

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const jniLibs = join(
  root,
  "src-tauri",
  "plugins",
  "harbor-android",
  "android",
  "src",
  "main",
  "jniLibs",
);
const stamp = join(jniLibs, ".mpv-android-release");
const digest = (buf) => createHash("sha256").update(buf).digest("hex");
const log = (msg) => console.log(`[libmpv-android] ${msg}`);

const wanted = `${TAG} ${ABIS.join(",")}`;
if (
  existsSync(stamp) &&
  readFileSync(stamp, "utf8").trim() === wanted &&
  ABIS.every((abi) => existsSync(join(jniLibs, abi, "libmpv.so")))
) {
  log(`mpv-android ${TAG} already staged for ${ABIS.join(", ")}`);
  process.exit(0);
}

try {
  log(`fetching ${APK_URL}`);
  const res = await fetch(APK_URL, { redirect: "follow" });
  if (!res.ok) throw new Error(`download failed (${res.status} ${res.statusText})`);
  const apk = Buffer.from(await res.arrayBuffer());
  const got = digest(apk);
  if (got !== SHA256) throw new Error(`checksum mismatch (expected ${SHA256}, got ${got})`);

  const entries = unzipSync(new Uint8Array(apk), {
    filter: (file) => ABIS.some((abi) => file.name.startsWith(`lib/${abi}/`)),
  });
  for (const abi of ABIS) {
    const dir = join(jniLibs, abi);
    mkdirSync(dir, { recursive: true });
    // Replace a previous release's libraries, but keep the ffmpeg executables
    // scripts/build-ffmpeg-android.sh puts in the same directory.
    for (const file of readdirSync(dir)) {
      if (file.endsWith(".so") && !KEEP.has(file)) rmSync(join(dir, file), { force: true });
    }
    let count = 0;
    for (const [name, data] of Object.entries(entries)) {
      if (!name.startsWith(`lib/${abi}/`)) continue;
      const file = name.slice(`lib/${abi}/`.length);
      if (!file.endsWith(".so") || file.includes("/") || SKIP.has(file)) continue;
      writeFileSync(join(dir, file), data);
      count++;
    }
    if (!existsSync(join(dir, "libmpv.so"))) {
      throw new Error(`APK has no lib/${abi}/libmpv.so`);
    }
    log(`${abi}: ${count} libraries (${readdirSync(dir).join(", ")})`);
  }
  writeFileSync(stamp, `${wanted}\n`);
} catch (error) {
  console.error(`[libmpv-android] ${error.message}`);
  console.error(
    "[libmpv-android] set HARBOR_LIBMPV_ANDROID_URL to a mirror of the APK, or copy its lib/<abi>/*.so into",
  );
  console.error(`[libmpv-android]   ${jniLibs}/<abi>/ by hand`);
  process.exit(1);
}
