// Applies Harbor's edits to the Gradle project `tauri android init` generates.
//
// src-tauri/gen/ is regenerated from Tauri's template and is not committed, so
// anything Harbor needs inside it is applied here after every init. Each edit
// is idempotent and fails loudly when the template no longer has its anchor,
// rather than producing an APK that silently lacks it.
//
//   1. network_security_config.xml: cleartext HTTP to loopback only. The
//      torrent engine and stream proxy serve http://127.0.0.1; release builds
//      otherwise forbid it and playback dies with nothing in the Rust log.
//      Rationale in docs/android/network_security_config.xml.
//   2. android:supportsPictureInPicture on the main activity, for the player's
//      picture-in-picture button (harbor-android plugin `enterPip`).
//   3. Legacy JNI packaging, so the installer extracts libffmpeg.so and
//      libffprobe.so to disk. They are executables, and Android runs nothing
//      that stays compressed inside the APK.
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const app = join(root, "src-tauri", "gen", "android", "app", "src", "main");
const manifestPath = join(app, "AndroidManifest.xml");

if (!existsSync(manifestPath)) {
  console.error(`[android-gen] ${manifestPath} not found. Run the android init script first.`);
  process.exit(1);
}

const xmlDir = join(app, "res", "xml");
mkdirSync(xmlDir, { recursive: true });
copyFileSync(
  join(root, "docs", "android", "network_security_config.xml"),
  join(xmlDir, "network_security_config.xml"),
);

let manifest = readFileSync(manifestPath, "utf8");

function addAttribute(tagPattern, attribute, label) {
  const match = manifest.match(tagPattern);
  if (!match) {
    console.error(
      `[android-gen] ${label} not found in AndroidManifest.xml; the Tauri template changed`,
    );
    process.exit(1);
  }
  if (match[0].includes(attribute.split("=")[0])) return;
  manifest = manifest.replace(match[0], match[0].replace(/(<\w+)/, `$1 ${attribute}`));
}

addAttribute(
  /<application\b[^>]*>/,
  'android:networkSecurityConfig="@xml/network_security_config"',
  "<application>",
);
addAttribute(
  /<activity\b[^>]*android:name="\.MainActivity"[^>]*>/,
  'android:supportsPictureInPicture="true"',
  "the MainActivity <activity>",
);

writeFileSync(manifestPath, manifest);

const gradlePath = join(root, "src-tauri", "gen", "android", "app", "build.gradle.kts");
const marker = "// harbor: extract native executables";
let gradle = readFileSync(gradlePath, "utf8");
if (!gradle.includes(marker)) {
  gradle += `
${marker}
android {
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}
`;
  writeFileSync(gradlePath, gradle);
}
console.log(
  "[android-gen] network security config, picture-in-picture and native packaging applied",
);
