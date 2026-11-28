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

const TAG = process.env.HARBOR_LIBMPV_ANDROID_TAG ?? "2026-09-17";
// SHA-256 of the release APK. Required unless HARBOR_LIBMPV_ANDROID_SHA256 is set.
const SHA256 = process.env.HARBOR_LIBMPV_ANDROID_SHA256 ?? "";
const ABIS = (process.env.HARBOR_ANDROID_ABIS ?? "arm64-v8a").split(",").filter(Boolean);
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

async function resolveApkUrl() {
  if (process.env.HARBOR_LIBMPV_ANDROID_URL) return process.env.HARBOR_LIBMPV_ANDROID_URL;
  const headers = { Accept: "application/vnd.github+json" };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const res = await fetch(
    `https://api.github.com/repos/mpv-android/mpv-android/releases/tags/${TAG}`,
    { headers },
  );
  if (!res.ok) throw new Error(`release lookup failed (${res.status} ${res.statusText})`);
  const release = await res.json();
  const apks = (release.assets ?? []).filter((a) => a.name.endsWith(".apk"));
  // One APK that carries every ABI is preferred; fall back to a per-ABI build
  // when only one ABI is wanted.
  const pick =
    apks.find((a) => /universal/i.test(a.name)) ??
    (ABIS.length === 1 ? apks.find((a) => a.name.includes(ABIS[0])) : undefined);
  if (!pick) {
    throw new Error(`no usable APK in release ${TAG}: ${apks.map((a) => a.name).join(", ")}`);
  }
  log(`release asset ${pick.name}`);
  return pick.browser_download_url;
}

try {
  const url = await resolveApkUrl();
  log(`fetching ${url}`);
  const res = await fetch(url, { redirect: "follow" });
  if (!res.ok) throw new Error(`download failed (${res.status} ${res.statusText})`);
  const apk = Buffer.from(await res.arrayBuffer());
  const got = digest(apk);
  if (!SHA256) {
    throw new Error(
      `no checksum pinned for ${TAG}. Verify the download, then set HARBOR_LIBMPV_ANDROID_SHA256=${got}`,
    );
  }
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
