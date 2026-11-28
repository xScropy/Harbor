#!/usr/bin/env bash
# Builds the ffmpeg and ffprobe command-line tools for Android arm64.
#
# Thumbnails, subtitle extraction, autosync, trailers, GIF export and cast
# transcoding all drive the ffmpeg CLI as a child process. Android only lets an
# app execute files from its native library directory, so both tools ship as
# libffmpeg.so / libffprobe.so in the harbor-android plugin's jniLibs and are
# found there by transcode::locate_ffmpeg. (They are executables, not
# libraries; the name is what makes the installer extract them.)
#
# Sources are pinned: git commits for FFmpeg and x264, SHA-256 for mbedtls.
# Requires NDK_HOME, git, cmake, make and pkg-config. With --enable-gpl and
# libx264 the result is GPL, like the mpv-android libraries beside it.
set -euo pipefail

: "${NDK_HOME:?set NDK_HOME to an Android NDK}"

FFMPEG_COMMIT=db69d06eeeab4f46da15030a80d539efb4503ca8 # n7.1.1
X264_COMMIT=31e19f92f00c7003fa115047ce50978bc98c3a0d   # stable
MBEDTLS_VERSION=3.6.4
MBEDTLS_SHA256=ec35b18a6c593cf98c3e30db8b98ff93e8940a8c4e690e66b41dfc011d678110

API=24
ABI=arm64-v8a
TRIPLE=aarch64-linux-android

ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=${HARBOR_FFMPEG_WORK:-$ROOT/src-tauri/target/ffmpeg-android}
PREFIX=$WORK/prefix
OUT=$ROOT/src-tauri/plugins/harbor-android/android/src/main/jniLibs/$ABI
STAMP=$OUT/.ffmpeg-build
WANT="ffmpeg=$FFMPEG_COMMIT x264=$X264_COMMIT mbedtls=$MBEDTLS_VERSION api=$API"

if [[ -f $STAMP && $(cat "$STAMP") == "$WANT" && -f $OUT/libffmpeg.so && -f $OUT/libffprobe.so ]]; then
  echo "[ffmpeg-android] already built ($WANT)"
  exit 0
fi

TC=$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64
CC=$TC/bin/${TRIPLE}${API}-clang
CXX=$TC/bin/${TRIPLE}${API}-clang++
JOBS=$(nproc)
mkdir -p "$WORK" "$PREFIX" "$OUT"

# Shallow-fetches one commit; git's object hashes make the commit id the checksum.
fetch_commit() {
  local dir=$1 url=$2 commit=$3
  rm -rf "$dir"
  git init -q "$dir"
  git -C "$dir" fetch -q --depth 1 "$url" "$commit"
  git -C "$dir" checkout -q FETCH_HEAD
  [[ $(git -C "$dir" rev-parse HEAD) == "$commit" ]] || {
    echo "[ffmpeg-android] $url: expected $commit" >&2
    exit 1
  }
}

echo "[ffmpeg-android] mbedtls $MBEDTLS_VERSION"
tarball=$WORK/mbedtls.tar.bz2
curl -fsSL -o "$tarball" \
  "https://github.com/Mbed-TLS/mbedtls/releases/download/mbedtls-$MBEDTLS_VERSION/mbedtls-$MBEDTLS_VERSION.tar.bz2"
echo "$MBEDTLS_SHA256  $tarball" | sha256sum -c -
rm -rf "$WORK/mbedtls-$MBEDTLS_VERSION" "$WORK/mbedtls-build"
tar -xjf "$tarball" -C "$WORK"
cmake -S "$WORK/mbedtls-$MBEDTLS_VERSION" -B "$WORK/mbedtls-build" \
  -DCMAKE_TOOLCHAIN_FILE="$NDK_HOME/build/cmake/android.toolchain.cmake" \
  -DANDROID_ABI=$ABI -DANDROID_PLATFORM=android-$API \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" \
  -DENABLE_TESTING=OFF -DENABLE_PROGRAMS=OFF \
  -DUSE_STATIC_MBEDTLS_LIBRARY=ON -DUSE_SHARED_MBEDTLS_LIBRARY=OFF
cmake --build "$WORK/mbedtls-build" -j "$JOBS"
cmake --install "$WORK/mbedtls-build"

echo "[ffmpeg-android] x264 $X264_COMMIT"
fetch_commit "$WORK/x264" https://github.com/mirror/x264 "$X264_COMMIT"
(
  cd "$WORK/x264"
  CC=$CC AS=$CC ./configure \
    --host=$TRIPLE --cross-prefix="$TC/bin/llvm-" --sysroot="$TC/sysroot" \
    --prefix="$PREFIX" --enable-static --enable-pic --disable-cli
  make -j "$JOBS"
  make install
)

echo "[ffmpeg-android] FFmpeg $FFMPEG_COMMIT"
fetch_commit "$WORK/ffmpeg" https://github.com/FFmpeg/FFmpeg "$FFMPEG_COMMIT"
(
  cd "$WORK/ffmpeg"
  PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig" ./configure \
    --prefix="$PREFIX" \
    --target-os=android --arch=aarch64 --cpu=armv8-a --enable-cross-compile \
    --cc="$CC" --cxx="$CXX" --ar="$TC/bin/llvm-ar" --ranlib="$TC/bin/llvm-ranlib" \
    --nm="$TC/bin/llvm-nm" --strip="$TC/bin/llvm-strip" --sysroot="$TC/sysroot" \
    --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="-I$PREFIX/include" --extra-ldflags="-L$PREFIX/lib" \
    --disable-shared --enable-static --enable-pic \
    --disable-doc --disable-debug --disable-ffplay \
    --enable-gpl --enable-version3 --enable-libx264 --enable-mbedtls
  make -j "$JOBS"
)

"$TC/bin/llvm-strip" -o "$OUT/libffmpeg.so" "$WORK/ffmpeg/ffmpeg"
"$TC/bin/llvm-strip" -o "$OUT/libffprobe.so" "$WORK/ffmpeg/ffprobe"
echo "$WANT" >"$STAMP"
ls -la "$OUT/libffmpeg.so" "$OUT/libffprobe.so"
