#!/usr/bin/env bash
# Bygger Nuvio TV-APK'en til Android TV (arm64) uden Gradle og uden cargo-apk2.
#
# Kræver:
#   - JAVA_HOME: JDK 17+ (javac, keytool, jar og java i PATH under $JAVA_HOME/bin)
#   - ANDROID_HOME: Android SDK med platforms/android-35, build-tools/35.x,
#     ndk/29.x og cmake 3.22.1 (cmake skal være i PATH for aws-lc-sys)
#   - rustup target add aarch64-linux-android
#
# Scriptet bygger:
#   1. libnuvio_desktop_lib.so med cargo (release)
#   2. Java-kilderne (MainActivity, PlayerActivity) + R.java med javac og d8
#   3. ressourcer og manifest med aapt2
#   4. pakker, zipaligner og signerer APK'en med en lokal debug-nøgle
#
# Resultat: target/nuvio-tv-<version>.apk (i repo-roden).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
app_dir="$(cd "$here/.." && pwd)"
repo_dir="$(cd "$app_dir/../.." && pwd)"
target_dir="$repo_dir/target"
work="$target_dir/apk-tv"
# Signeringsnøglen ligger fast i android-tv/debug.keystore (kan overstyres med
# NUVIO_TV_KEYSTORE), så samme nøgle bruges ved hvert byg, og en ny APK kan
# opdatere en ældre installation på TV'et.
keystore="${NUVIO_TV_KEYSTORE:-$here/debug.keystore}"

if [ -z "${JAVA_HOME:-}" ]; then
    echo "Fejl: sæt JAVA_HOME til en JDK 17 eller nyere." >&2
    exit 1
fi
if [ -z "${ANDROID_HOME:-}" ]; then
    echo "Fejl: sæt ANDROID_HOME til Android SDK." >&2
    exit 1
fi
if [ ! -f "$keystore" ]; then
    echo "Fejl: signeringsnøglen mangler: $keystore" >&2
    exit 1
fi

if command -v cygpath >/dev/null 2>&1; then
    # Windows-stier til native værktøjer (clang, javac, aapt2 osv.).
    native() { cygpath -m "$1"; }
else
    native() { printf '%s' "$1"; }
fi

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) host_tag="windows-x86_64"; exe=".exe"; clang_ext=".cmd" ;;
    Darwin*) host_tag="darwin-x86_64"; exe=""; clang_ext="" ;;
    *) host_tag="linux-x86_64"; exe=""; clang_ext="" ;;
esac

if [ -n "${ANDROID_NDK_ROOT:-}" ]; then
    ndk="$ANDROID_NDK_ROOT"
elif [ -n "${ANDROID_NDK_HOME:-}" ]; then
    ndk="$ANDROID_NDK_HOME"
else
    ndk="$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1 || true)"
fi
if [ -z "$ndk" ] || [ ! -d "$ndk" ]; then
    echo "Fejl: fandt ingen Android NDK under $ANDROID_HOME/ndk." >&2
    exit 1
fi

prebuilt="$ndk/toolchains/llvm/prebuilt/$host_tag"
if [ ! -d "$prebuilt" ]; then
    echo "Fejl: NDK-værktøjskæden findes ikke: $prebuilt" >&2
    exit 1
fi
clang_ver="$(ls "$prebuilt/lib/clang" | sort -V | tail -1)"
clang="$prebuilt/bin/aarch64-linux-android24-clang$clang_ext"
clangxx="$prebuilt/bin/aarch64-linux-android24-clang++$clang_ext"
ar="$prebuilt/bin/llvm-ar$exe"

export PATH="$JAVA_HOME/bin:$prebuilt/bin:$ANDROID_HOME/cmake/3.22.1/bin:$ANDROID_HOME/platform-tools:$HOME/.cargo/bin:$PATH"
if [ -f "$prebuilt/bin/libclang.dll" ]; then
    libclang_dir="$prebuilt/bin"
else
    libclang_dir="$(dirname "$(find "$prebuilt" -name 'libclang.so*' -print -quit)")"
fi
export LIBCLANG_PATH="$(native "$libclang_dir")"
export CC_aarch64_linux_android="$(native "$clang")"
export CXX_aarch64_linux_android="$(native "$clangxx")"
export AR_aarch64_linux_android="$(native "$ar")"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$(native "$clang")"
export BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$(native "$prebuilt/sysroot") -isystem $(native "$prebuilt/lib/clang/$clang_ver/include") -isystem $(native "$prebuilt/sysroot/usr/include") -isystem $(native "$prebuilt/sysroot/usr/include/aarch64-linux-android")"

platform_dir="$ANDROID_HOME/platforms/android-35"
if [ ! -f "$platform_dir/android.jar" ]; then
    platform_dir="$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)"
fi
android_jar="$platform_dir/android.jar"
if [ ! -f "$android_jar" ]; then
    echo "Fejl: fandt ikke android.jar under $ANDROID_HOME/platforms." >&2
    exit 1
fi

build_tools="$(ls -d "$ANDROID_HOME"/build-tools/*/ 2>/dev/null | sort -V | tail -1)"
build_tools="${build_tools%/}"
aapt2="$build_tools/aapt2$exe"
zipalign="$build_tools/zipalign$exe"
d8_jar="$build_tools/lib/d8.jar"
apksigner_jar="$build_tools/lib/apksigner.jar"
if [ ! -x "$aapt2" ] || [ ! -f "$d8_jar" ] || [ ! -f "$apksigner_jar" ]; then
    echo "Fejl: mangler aapt2, d8.jar eller apksigner.jar i $build_tools." >&2
    exit 1
fi

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo_dir/Cargo.toml" | head -1)"
if [ -z "$version" ]; then
    version="0.0.0"
fi
# versionCode: 2026.12.8 -> 20261208 (år, måned, patch).
IFS=. read -r v_year v_month v_patch _ <<< "$version"
version_code=$((10#$v_year * 10000 + 10#$v_month * 100 + 10#$v_patch))

echo "==> Bygger libnuvio_desktop_lib.so (release, aarch64-linux-android)"
( cd "$repo_dir" && cargo build --release --target aarch64-linux-android -p nuvio-desktop --lib )
so="$target_dir/aarch64-linux-android/release/libnuvio_desktop_lib.so"
if [ ! -f "$so" ]; then
    echo "Fejl: $so blev ikke bygget." >&2
    exit 1
fi

echo "==> Kompilerer ressourcer og manifest med aapt2"
rm -rf "$work"
mkdir -p "$work/gen" "$work/classes" "$work/dex" "$work/stage/lib/arm64-v8a"
"$aapt2" compile --dir "$here/res" -o "$(native "$work/res.zip")"
"$aapt2" link \
    -o "$(native "$work/base.apk")" \
    -I "$(native "$android_jar")" \
    --manifest "$(native "$here/AndroidManifest.xml")" \
    --java "$(native "$work/gen")" \
    --version-code "$version_code" \
    --version-name "$version" \
    "$(native "$work/res.zip")" \
    --auto-add-overlay

echo "==> Kompilerer Java-kilderne med javac"
mapfile -t java_files < <(find "$here/java" "$work/gen" -name '*.java' | sort)
"$JAVA_HOME/bin/javac" -encoding UTF-8 --release 8 -Xlint:-options \
    -cp "$(native "$android_jar")" \
    -d "$(native "$work/classes")" \
    "${java_files[@]}"

echo "==> Laver classes.dex med d8"
"$JAVA_HOME/bin/jar" --create --file "$(native "$work/classes.jar")" \
    -C "$(native "$work/classes")" .
"$JAVA_HOME/bin/java" -cp "$(native "$d8_jar")" com.android.tools.r8.D8 \
    --release --lib "$(native "$android_jar")" --min-api 24 \
    --output "$(native "$work/dex")" "$(native "$work/classes.jar")"

echo "==> Pakker APK'en"
cp "$work/base.apk" "$work/unsigned.apk"
cp "$so" "$work/stage/lib/arm64-v8a/libnuvio_desktop_lib.so"
"$JAVA_HOME/bin/jar" --update --no-manifest --file "$(native "$work/unsigned.apk")" \
    -C "$(native "$work/dex")" classes.dex \
    -C "$(native "$work/stage")" lib/arm64-v8a/libnuvio_desktop_lib.so

echo "==> Zipaligner og signerer (debug-nøgle)"
"$zipalign" -f -p 4 "$(native "$work/unsigned.apk")" "$(native "$work/aligned.apk")"
out_apk="$target_dir/nuvio-tv-$version.apk"
"$JAVA_HOME/bin/java" -cp "$(native "$apksigner_jar")" com.android.apksigner.ApkSignerTool \
    sign --ks "$(native "$keystore")" --ks-pass pass:android --key-pass pass:android \
    --out "$(native "$out_apk")" "$(native "$work/aligned.apk")"

# Den signerede APK skal være apksigner-verificeret og zipaligneret; tjek det.
"$JAVA_HOME/bin/java" -cp "$(native "$apksigner_jar")" com.android.apksigner.ApkSignerTool \
    verify --verbose "$(native "$out_apk")" >/dev/null

size="$(wc -c < "$out_apk" | tr -d ' ')"
echo "Færdig: $out_apk ($((size / 1024 / 1024)) MB)"
