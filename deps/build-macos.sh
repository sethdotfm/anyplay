#!/usr/bin/env bash
# Build the shared FFmpeg, libmpv, ffprobe and ffmpeg for macOS into
# target/deps/macos-<arch>. Versions and flags come from deps/versions.toml.
# Usage: deps/build-macos.sh [arm64|x86_64]   (default arm64)
# Each component leaves a stamp in the work prefix, so a rerun resumes.
set -euo pipefail

ARCH="${1:-arm64}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
VERSIONS="$HERE/versions.toml"
SRC_CACHE="$TARGET/deps-src"
WORK="$TARGET/deps-build/macos-$ARCH"
PREFIX="$WORK/prefix"
OUT="$TARGET/deps/macos-$ARCH"
JOBS="$(sysctl -n hw.ncpu)"
# shellcheck source=common.sh
source "$HERE/common.sh"

# The system pkg-config path stays out so Homebrew libraries cannot leak in.
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
export PKG_CONFIG_PATH=""
DEPLOY="$(toml target.macos_deployment_target)"
export MACOSX_DEPLOYMENT_TARGET="$DEPLOY"
ARCH_FLAGS="-arch $ARCH -mmacosx-version-min=$DEPLOY"
export CFLAGS="$ARCH_FLAGS -O2 -fPIC"
export CXXFLAGS="$ARCH_FLAGS -O2 -fPIC"
export LDFLAGS="$ARCH_FLAGS"
export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"

mkdir -p "$SRC_CACHE" "$WORK/src" "$PREFIX/lib/pkgconfig"

for tool in meson ninja cmake pkg-config python3 curl git; do
  command -v "$tool" >/dev/null || { echo "missing build tool: $tool (brew install $tool)"; exit 1; }
done
if [ "$ARCH" = x86_64 ]; then
  command -v nasm >/dev/null || { echo "missing build tool: nasm (brew install nasm)"; exit 1; }
fi

# pkg-config wrapper: static libraries need their Requires.private chain on the link line.
cat >"$WORK/pkg-config-static" <<EOF
#!/bin/sh
exec /opt/homebrew/bin/pkg-config --static "\$@"
EOF
chmod +x "$WORK/pkg-config-static"

cat >"$WORK/native.ini" <<EOF
[binaries]
pkg-config = '$WORK/pkg-config-static'
[built-in options]
c_args = ['-arch', '$ARCH', '-mmacosx-version-min=$DEPLOY', '-fPIC']
cpp_args = ['-arch', '$ARCH', '-mmacosx-version-min=$DEPLOY', '-fPIC']
c_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$DEPLOY']
cpp_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$DEPLOY']
objc_args = ['-arch', '$ARCH', '-mmacosx-version-min=$DEPLOY']
objc_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$DEPLOY']
EOF
# Cross builds (x86_64 on an arm64 host) need a cross file, not a native one.
if [ "$ARCH" != "$(uname -m | sed 's/aarch64/arm64/')" ]; then
  sed 's/^\[binaries\]/[binaries]\nc = '"'clang'"'\ncpp = '"'clang++'"'\nobjc = '"'clang'"'\nar = '"'ar'"'\nstrip = '"'strip'"'/' \
    "$WORK/native.ini" >"$WORK/cross.ini"
  cat >>"$WORK/cross.ini" <<EOF
[host_machine]
system = 'darwin'
cpu_family = '$ARCH'
cpu = '$ARCH'
endian = 'little'
EOF
  MESON_FILE=(--cross-file "$WORK/cross.ini")
else
  MESON_FILE=(--native-file "$WORK/native.ini")
fi

meson_static() { # name extra-args...
  local name="$1"; shift
  local src="$WORK/src/$name" bld="$WORK/build/$name"
  rm -rf "$bld"
  meson setup "$bld" "$src" "${MESON_FILE[@]}" --prefix "$PREFIX" --libdir lib \
    --buildtype=release --default-library=static -Db_ndebug=true "$@"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}

build_freetype() {
  fetch freetype
  meson_static freetype -Dzlib=disabled -Dbzip2=disabled -Dpng=disabled -Dbrotli=disabled -Dharfbuzz=disabled
}
build_harfbuzz() {
  fetch harfbuzz
  meson_static harfbuzz -Dfreetype=disabled -Dglib=disabled -Dgobject=disabled -Dcairo=disabled \
    -Dicu=disabled -Dcoretext=disabled -Dtests=disabled -Ddocs=disabled -Dbenchmark=disabled \
    -Dutilities=disabled
}
build_fribidi() {
  fetch fribidi
  meson_static fribidi -Ddocs=false -Dbin=false -Dtests=false
}
build_lcms2() {
  fetch lcms2
  meson_static lcms2 -Djpeg=disabled -Dtiff=disabled -Dutils=false -Dtests=disabled
}
build_libass() {
  fetch libass
  local src="$WORK/src/libass" bld="$WORK/build/libass"
  rm -rf "$bld"; mkdir -p "$bld"
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" --host="$ARCH-apple-darwin" \
    $(toml libass.configure | tr '\n' ' ') $(toml_opt libass.configure_macos | tr '\n' ' ') && make -j "$JOBS" && make install)
}
build_dav1d() {
  fetch dav1d
  # shellcheck disable=SC2046
  meson_static dav1d $(toml dav1d.meson | tr '\n' ' ')
}
cmake_build() { # name extra-args...
  local name="$1"; shift
  local src="$WORK/src/$name" bld="$WORK/build/$name"
  rm -rf "$bld"
  cmake -S "$src" -B "$bld" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_OSX_ARCHITECTURES="$ARCH" \
    -DCMAKE_OSX_DEPLOYMENT_TARGET="$DEPLOY" -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
    -DCMAKE_PREFIX_PATH="$PREFIX" -DCMAKE_INSTALL_NAME_DIR=@rpath "$@"
  cmake --build "$bld" -j "$JOBS"
  cmake --install "$bld"
}
build_mbedtls() {
  fetch_git mbedtls
  # shellcheck disable=SC2046
  cmake_build mbedtls $(toml mbedtls.cmake | tr '\n' ' ')
}
build_srt() {
  fetch_git srt
  # The library by its path, so no other mbedTLS can be found instead. SRT needs only the
  # crypto part; on Windows its CMake adds bcrypt for the entropy source.
  # shellcheck disable=SC2046
  cmake_build srt $(toml srt.cmake | tr '\n' ' ') \
    -DSSL_INCLUDE_DIRS="$PREFIX/include" -DSSL_LIBRARY_DIRS="$PREFIX/lib" \
    -DSSL_LIBRARIES="$PREFIX/lib/libmbedcrypto.a"
  drop_private_libs srt
}
build_libplacebo() {
  local src="$WORK/src/libplacebo" want
  want="$(toml libplacebo.commit)"
  if [ ! -d "$src/.git" ] || [ "$(git -C "$src" rev-parse HEAD)" != "$want" ]; then
    rm -rf "$src"
    git clone --quiet --branch "$(toml libplacebo.tag)" --depth 1 --recurse-submodules \
      --shallow-submodules "$(toml libplacebo.git)" "$src"
  fi
  [ "$(git -C "$src" rev-parse HEAD)" = "$want" ] || { echo "libplacebo commit mismatch"; exit 1; }
  # shellcheck disable=SC2046
  meson_static libplacebo $(toml libplacebo.meson | tr '\n' ' ')
}

build_ffmpeg() {
  fetch ffmpeg
  local src="$WORK/src/ffmpeg" bld="$WORK/build/ffmpeg"
  rm -rf "$bld"; mkdir -p "$bld"
  local -a flags
  while IFS= read -r f; do flags+=("$f"); done < <(toml ffmpeg.configure; toml_opt ffmpeg.configure_macos)
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" --arch="$ARCH" --enable-cross-compile \
    --target-os=darwin --cc=clang --install-name-dir=@rpath \
    --extra-cflags="$ARCH_FLAGS" --extra-ldflags="$ARCH_FLAGS" "${flags[@]}" \
    && make -j "$JOBS" && make install)
}

build_mpv() {
  fetch mpv
  local src="$WORK/src/mpv" bld="$WORK/build/mpv" patch_file
  rm -rf "$bld"
  # mpv 0.42 builds its Swift view code only with Vulkan on. See the patch header.
  for patch_file in "$HERE"/patches/mpv-*.patch; do
    patch -p1 -N -s -d "$src" <"$patch_file" || true
  done
  local -a flags
  while IFS= read -r f; do flags+=("$f"); done < <(toml mpv.meson; toml_opt mpv.meson_macos)
  meson setup "$bld" "$src" "${MESON_FILE[@]}" --prefix "$PREFIX" --libdir lib \
    --buildtype=release -Db_ndebug=true -Ddefault_library=shared "${flags[@]}"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}

# LibRaw for camera RAW photos: shared (LGPL-2.1), no OpenMP, zlib from the system for
# deflate DNG. The app links libraw_r, the thread-safe build.
build_libraw() {
  fetch libraw
  local src="$WORK/src/libraw" bld="$WORK/build/libraw"
  rm -rf "$bld"; mkdir -p "$bld"
  # LibRaw's config.sub predates the arm64 name, so give it the GNU one.
  local host="${ARCH/arm64/aarch64}-apple-darwin"
  # shellcheck disable=SC2046
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" --host="$host" \
    $(toml libraw.configure | tr '\n' ' ') && make -j "$JOBS" && make install)
  install_name_tool -id "@rpath/$(basename "$(readlink "$PREFIX/lib/libraw_r.dylib")")" \
    "$PREFIX/lib/libraw_r.dylib"
}
# libheif for HEIC and AVIF: shared (LGPL-3.0). Its FFmpeg plugin decodes HEVC and AV1 with the
# libavcodec above (AV1 through its libdav1d), so it carries no codec of its own. Needs FFmpeg first.
build_libheif() {
  fetch libheif
  # shellcheck disable=SC2046
  cmake_build libheif $(toml libheif.cmake | tr '\n' ' ')
}
# libajantv2 static, then the shim and the library in one dylib that exports only the C ABI.
build_ajantv2() {
  command -v cmake >/dev/null || { echo "missing build tool: cmake (brew install cmake)"; exit 1; }
  fetch_git ajantv2
  local bld="$WORK/build/ajantv2" sdk ver sysroot
  rm -rf "$bld"
  # The SDK's CMake reads the macOS SDK version from the sysroot's folder name
  # (MacOSX<major>.<minor>.sdk). Recent CMake sets no sysroot, so give it a link with that name.
  sdk="$(xcrun --sdk macosx --show-sdk-path)"
  ver="$(xcrun --sdk macosx --show-sdk-version)"
  case "$ver" in *.*) ;; *) ver="$ver.0" ;; esac
  sysroot="$WORK/build/MacOSX$ver.sdk"
  ln -sfn "$sdk" "$sysroot"
  # shellcheck disable=SC2046
  cmake -S "$WORK/src/ajantv2" -B "$bld" -G Ninja $(toml ajantv2.cmake) \
    -DCMAKE_OSX_SYSROOT="$sysroot" \
    -DCMAKE_OSX_ARCHITECTURES="$ARCH" -DCMAKE_OSX_DEPLOYMENT_TARGET="$DEPLOY" \
    -DCMAKE_INSTALL_PREFIX="$PREFIX"
  cmake --build "$bld"
  cmake --install "$bld"
  local inc="$PREFIX/include/libajantv2"
  # shellcheck disable=SC2086
  clang++ $CXXFLAGS -std=c++11 -DAJA_MAC -DAJAMac -D__STDC_CONSTANT_MACROS -DNTV2_USE_CPLUSPLUS11 -fvisibility=hidden \
    -I"$inc" -I"$inc/ajantv2/includes" -I"$inc/ajantv2/src/mac" -I"$inc/ajabase" -I"$ROOT/crates/aja/shim" -dynamiclib -install_name @rpath/libanyplay_aja.dylib \
    "$ROOT/crates/aja/shim/anyplay_aja.cpp" "$PREFIX/lib/libajantv2.a" \
    -framework CoreFoundation -framework Foundation -framework IOKit \
    -o "$PREFIX/lib/libanyplay_aja.dylib"
}

install_output() {
  log "install to $OUT"
  rm -rf "$OUT"; mkdir -p "$OUT/bin" "$OUT/lib"
  # cp -a keeps the version symlinks. Only runtime files go in: no headers, no .a.
  for lib in "$PREFIX"/lib/libav*.dylib "$PREFIX"/lib/libsw*.dylib "$PREFIX"/lib/libmpv*.dylib \
    "$PREFIX"/lib/libraw_r*.dylib "$PREFIX"/lib/libheif*.dylib \
    "$PREFIX/lib/libanyplay_aja.dylib" \
    "$PREFIX"/lib/libsrt*.dylib; do
    cp -a "$lib" "$OUT/lib/"
  done
  # The photo crate compiles its LibRaw shim and checks libheif against these headers.
  mkdir -p "$OUT/include"
  cp -R "$PREFIX/include/libraw" "$PREFIX/include/libheif" "$OUT/include/"
  cp "$PREFIX/bin/ffmpeg" "$PREFIX/bin/ffprobe" "$OUT/bin/"
  # Resolve the real files once (symlinks are left alone).
  for f in "$OUT"/lib/*.dylib; do
    [ -L "$f" ] && continue
    install_name_tool -add_rpath @loader_path "$f" 2>/dev/null || true
    strip -x "$f"
  done
  # meson leaves the absolute build path as libmpv's install name.
  install_name_tool -id @rpath/libmpv.2.dylib "$OUT/lib/libmpv.2.dylib"
  for f in "$OUT"/bin/*; do
    install_name_tool -add_rpath @executable_path/../lib "$f"
    strip -x "$f"
  done
  # install_name_tool and strip invalidate the signature; arm64 refuses unsigned code.
  for f in "$OUT"/lib/*.dylib "$OUT"/bin/*; do
    [ -L "$f" ] || codesign --force -s - "$f"
  done
}

pack_archive() {
  # bin/, lib/ and include/ at the top level, version symlinks kept. `cargo xtask deps` unpacks this.
  tar -czf "$TARGET/deps/anyplay-deps-macos-$ARCH.tar.gz" -C "$OUT" bin lib include
  python3 -I -c 'import hashlib,sys;print("sha256", hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest(), sys.argv[1])' \
    "$TARGET/deps/anyplay-deps-macos-$ARCH.tar.gz"
}

stamped freetype build_freetype
stamped harfbuzz build_harfbuzz
stamped fribidi build_fribidi
stamped libass build_libass
stamped lcms2 build_lcms2
stamped libplacebo build_libplacebo
stamped dav1d build_dav1d
stamped mbedtls build_mbedtls
stamped srt build_srt
stamped ffmpeg build_ffmpeg
stamped mpv build_mpv
stamped libraw build_libraw
stamped libheif build_libheif
stamped ajantv2 build_ajantv2
install_output
pack_archive
log "done"
du -sk "$OUT" | awk '{printf "output size: %.1f MB\n", $1/1000}'
