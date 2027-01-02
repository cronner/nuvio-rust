#!/usr/bin/env bash
# Bygger Nuvio TV-APK'en til Android TV (arm64-v8a og 32-bit armeabi-v7a)
# uden Gradle og uden cargo-apk2. Den samme APK virker på Android 8 og nyere.
#
# Kræver:
#   - JAVA_HOME: JDK 17+ (javac, keytool, jar og java i PATH under $JAVA_HOME/bin)
#   - ANDROID_HOME: Android SDK med platforms/android-35, build-tools/35.x,
#     ndk/29.x og cmake 3.22.1 (cmake skal være i PATH for aws-lc-sys)
#   - rustup target add aarch64-linux-android armv7-linux-androideabi
#
# Scriptet bygger:
#   1. libnuvio_desktop_lib.so med cargo (release, arm64-v8a og armeabi-v7a)
#   2. Java-kilderne (MainActivity, PlayerActivity m.fl.) + R.java med javac og d8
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
ar="$prebuilt/bin/llvm-ar$exe"

export PATH="$JAVA_HOME/bin:$prebuilt/bin:$ANDROID_HOME/cmake/3.22.1/bin:$ANDROID_HOME/platform-tools:$HOME/.cargo/bin:$PATH"
if [ -f "$prebuilt/bin/libclang.dll" ]; then
    libclang_dir="$prebuilt/bin"
else
    libclang_dir="$(dirname "$(find "$prebuilt" -name 'libclang.so*' -print -quit)")"
fi
export LIBCLANG_PATH="$(native "$libclang_dir")"

# Bygger libnuvio_desktop_lib.so for ét Android-mål. Hvert mål får sine egne
# CC/CXX/AR/linker-variabler i en subshell, så arm64 og 32-bit arm ikke deler
# hinandens clang og sysroot.
build_so() {
    local triple="$1" clang_name="$2" sysroot_triple="$3"
    local cc="$prebuilt/bin/${clang_name}24-clang$clang_ext"
    local cxx="$prebuilt/bin/${clang_name}24-clang++$clang_ext"
    if [ ! -f "$cc" ] || [ ! -f "$cxx" ]; then
        echo "Fejl: NDK-clang til $triple mangler ($cc)." >&2
        exit 1
    fi
    local key upper bindgen_args
    key="$(printf '%s' "$triple" | tr '-' '_')"
    upper="$(printf '%s' "$triple" | tr 'a-z-' 'A-Z_')"
    # libc++-headere skal ligge før C-headerne, ellers fejler Skia-bindgen på
    # 32-bit arm (rust-skia har ingen forbyggede binærer til armv7).
    bindgen_args="--sysroot=$(native "$prebuilt/sysroot") -isystem $(native "$prebuilt/sysroot/usr/include/c++/v1") -isystem $(native "$prebuilt/lib/clang/$clang_ver/include") -isystem $(native "$prebuilt/sysroot/usr/include/$sysroot_triple") -isystem $(native "$prebuilt/sysroot/usr/include")"
    echo "==> Bygger libnuvio_desktop_lib.so (release, $triple)"
    (
        export "CC_${key}=$(native "$cc")"
        export "CXX_${key}=$(native "$cxx")"
        export "AR_${key}=$(native "$ar")"
        export "CARGO_TARGET_${upper}_LINKER=$(native "$cc")"
        export BINDGEN_EXTRA_CLANG_ARGS="$bindgen_args"
        cd "$repo_dir" && cargo build --release --target "$triple" -p nuvio-desktop --lib
    )
    local output="$target_dir/$triple/release/libnuvio_desktop_lib.so"
    if [ ! -f "$output" ]; then
        echo "Fejl: $output blev ikke bygget." >&2
        exit 1
    fi
}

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

echo "==> Bygger de delte biblioteker til arm64-v8a og armeabi-v7a"
build_so aarch64-linux-android aarch64-linux-android aarch64-linux-android
build_so armv7-linux-androideabi armv7a-linux-androideabi arm-linux-androideabi
so_arm64="$target_dir/aarch64-linux-android/release/libnuvio_desktop_lib.so"
so_armv7="$target_dir/armv7-linux-androideabi/release/libnuvio_desktop_lib.so"

echo "==> Kompilerer ressourcer og manifest med aapt2"
rm -rf "$work"
mkdir -p "$work/gen" "$work/classes" "$work/dex" "$work/stage/lib/arm64-v8a" "$work/stage/lib/armeabi-v7a"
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

echo "==> Pakker APK'en (arm64-v8a + armeabi-v7a)"
cp "$work/base.apk" "$work/unsigned.apk"
cp "$so_arm64" "$work/stage/lib/arm64-v8a/libnuvio_desktop_lib.so"
cp "$so_armv7" "$work/stage/lib/armeabi-v7a/libnuvio_desktop_lib.so"
"$JAVA_HOME/bin/jar" --update --no-manifest --file "$(native "$work/unsigned.apk")" \
    -C "$(native "$work/dex")" classes.dex \
    -C "$(native "$work/stage")" lib/arm64-v8a/libnuvio_desktop_lib.so \
    -C "$(native "$work/stage")" lib/armeabi-v7a/libnuvio_desktop_lib.so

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
