#!/usr/bin/env bash
# Build the shared FFmpeg, libmpv, ffprobe and ffmpeg for Linux x86_64 into
# target/deps/linux-x64. Versions and flags come from deps/versions.toml. Linux is
# experimental: agents and CI use it, and no package ships from it.
# Usage: deps/build-linux.sh
# Each component leaves a stamp in the work prefix, so a rerun resumes.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
VERSIONS="$HERE/versions.toml"
SRC_CACHE="$TARGET/deps-src"
WORK="$TARGET/deps-build/linux-x64"
PREFIX="$WORK/prefix"
OUT="$TARGET/deps/linux-x64"
JOBS="$(nproc)"
# shellcheck source=common.sh
source "$HERE/common.sh"

[ "$(uname -sm)" = "Linux x86_64" ] || { echo "build-linux.sh builds on Linux x86_64 only"; exit 1; }
SYSTEM_PC=(libpulse alsa fontconfig expat zlib)
missing=()
for tool in meson ninja cmake pkg-config python3 curl git nasm patchelf patch make c++; do
  command -v "$tool" >/dev/null || missing+=("$tool")
done
for pc in "${SYSTEM_PC[@]}"; do
  pkg-config --exists "$pc" || missing+=("$pc.pc")
done
if [ "${#missing[@]}" -gt 0 ]; then
  echo "missing: ${missing[*]}"
  echo "sudo apt-get install -y meson ninja-build cmake pkg-config nasm patchelf patch make g++ git curl python3 xz-utils libpulse-dev libasound2-dev libfontconfig-dev zlib1g-dev"
  exit 1
fi

mkdir -p "$SRC_CACHE" "$WORK/src" "$PREFIX/lib/pkgconfig" "$WORK/system-pc"
# Only these system libraries may be found, so no other one of the machine leaks in.
for pc in "${SYSTEM_PC[@]}"; do
  ln -sf "$(pkg-config --variable=pcfiledir "$pc")/$pc.pc" "$WORK/system-pc/$pc.pc"
done
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig:$WORK/system-pc"
export PKG_CONFIG_PATH=""
export CFLAGS="-O2 -fPIC" CXXFLAGS="-O2 -fPIC"
# GTK brings its own freetype and harfbuzz into the process. ELF would bind our static copies
# to those, so the symbols of every static library stay hidden.
export LDFLAGS="-Wl,--exclude-libs,ALL"

# pkg-config wrapper: static libraries need their Requires.private chain on the link line.
printf '#!/bin/sh\nexec %s --static "$@"\n' "$(command -v pkg-config)" >"$WORK/pkg-config-static"
chmod +x "$WORK/pkg-config-static"
printf "[binaries]\npkg-config = '%s'\n" "$WORK/pkg-config-static" >"$WORK/native.ini"

meson_static() { # name extra-args...
  local name="$1"; shift
  local src="$WORK/src/$name" bld="$WORK/build/$name"
  rm -rf "$bld"
  meson setup "$bld" "$src" --native-file "$WORK/native.ini" --prefix "$PREFIX" --libdir lib \
    --buildtype=release --default-library=static -Db_ndebug=true "$@"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}
cmake_build() { # name extra-args...
  local name="$1"; shift
  local src="$WORK/src/$name" bld="$WORK/build/$name"
  rm -rf "$bld"
  cmake -S "$src" -B "$bld" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
    -DCMAKE_PREFIX_PATH="$PREFIX" "$@"
  cmake --build "$bld" -j "$JOBS"
  cmake --install "$bld"
}

build_freetype() {
  fetch freetype
  meson_static freetype -Dzlib=disabled -Dbzip2=disabled -Dpng=disabled -Dbrotli=disabled -Dharfbuzz=disabled
}
build_harfbuzz() {
  fetch harfbuzz
  meson_static harfbuzz -Dfreetype=disabled -Dglib=disabled -Dgobject=disabled -Dcairo=disabled \
    -Dicu=disabled -Dtests=disabled -Ddocs=disabled -Dbenchmark=disabled -Dutilities=disabled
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
  # The last flag wins, so configure_linux turns fontconfig back on: it is the only font
  # provider that libass has here.
  # shellcheck disable=SC2046
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" \
    $(toml libass.configure | tr '\n' ' ') $(toml_opt libass.configure_linux | tr '\n' ' ') \
    && make -j "$JOBS" && make install)
}
build_dav1d() {
  fetch dav1d
  # shellcheck disable=SC2046
  meson_static dav1d $(toml dav1d.meson | tr '\n' ' ')
}
build_mbedtls() {
  fetch_git mbedtls
  # shellcheck disable=SC2046
  cmake_build mbedtls $(toml mbedtls.cmake | tr '\n' ' ')
}
build_srt() {
  fetch_git srt
  # shellcheck disable=SC2046
  cmake_build srt $(toml srt.cmake | tr '\n' ' ') \
    -DSSL_INCLUDE_DIRS="$PREFIX/include" -DSSL_LIBRARY_DIRS="$PREFIX/lib" \
    -DSSL_LIBRARIES="$PREFIX/lib/libmbedcrypto.a"
  drop_private_libs srt
}
build_libplacebo() {
  fetch_git libplacebo
  # shellcheck disable=SC2046
  meson_static libplacebo $(toml libplacebo.meson | tr '\n' ' ')
}
build_ffmpeg() {
  fetch ffmpeg
  local src="$WORK/src/ffmpeg" bld="$WORK/build/ffmpeg"
  rm -rf "$bld"; mkdir -p "$bld"
  local -a flags
  while IFS= read -r f; do flags+=("$f"); done < <(toml ffmpeg.configure; toml_opt ffmpeg.configure_linux)
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" --enable-pic --pkg-config-flags=--static \
    --extra-cflags="-I$PREFIX/include" --extra-ldflags="-L$PREFIX/lib $LDFLAGS" "${flags[@]}" \
    && make -j "$JOBS" && make install)
}
build_mpv() {
  fetch mpv
  local src="$WORK/src/mpv" bld="$WORK/build/mpv"
  rm -rf "$bld"
  patch_mpv "$src"
  local -a flags
  while IFS= read -r f; do flags+=("$f"); done < <(toml mpv.meson; toml_opt mpv.meson_linux)
  meson setup "$bld" "$src" --native-file "$WORK/native.ini" --prefix "$PREFIX" --libdir lib \
    --buildtype=release -Db_ndebug=true -Ddefault_library=shared "${flags[@]}"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}
build_libraw() {
  fetch libraw
  local src="$WORK/src/libraw" bld="$WORK/build/libraw"
  rm -rf "$bld"; mkdir -p "$bld"
  # shellcheck disable=SC2046
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" \
    $(toml libraw.configure | tr '\n' ' ') && make -j "$JOBS" && make install)
}
build_libheif() {
  fetch libheif
  # shellcheck disable=SC2046
  cmake_build libheif $(toml libheif.cmake | tr '\n' ' ')
}

install_output() {
  log "install to $OUT"
  rm -rf "${OUT:?}"; mkdir -p "$OUT/bin" "$OUT/lib" "$OUT/include"
  # cp -a keeps the version symlinks. Only runtime files go in: no .a.
  cp -a "$PREFIX"/lib/libav*.so* "$PREFIX"/lib/libsw*.so* "$PREFIX"/lib/libmpv.so* \
    "$PREFIX"/lib/libraw_r.so* "$PREFIX"/lib/libheif.so* "$PREFIX"/lib/libsrt.so* "$OUT/lib/"
  # The photo crate compiles its LibRaw shim and checks libheif against these headers.
  cp -R "$PREFIX/include/libraw" "$PREFIX/include/libheif" "$OUT/include/"
  cp "$PREFIX/bin/ffmpeg" "$PREFIX/bin/ffprobe" "$OUT/bin/"
  local f
  for f in "$OUT"/lib/*.so*; do
    [ -L "$f" ] && continue
    strip --strip-unneeded "$f"
    # shellcheck disable=SC2016
    patchelf --set-rpath '$ORIGIN' "$f"
  done
  for f in "$OUT"/bin/*; do
    strip "$f"
    # shellcheck disable=SC2016
    patchelf --set-rpath '$ORIGIN/../lib' "$f"
  done
}

# Builds components that do not need each other at the same time. The full log of each one is
# in $WORK/<name>.log; a failure prints its end and stops the build.
together() {
  local name entry failed=0
  local -a pids=()
  for name in "$@"; do
    stamped "$name" "build_$name" >"$WORK/$name.log" 2>&1 &
    pids+=("$!:$name")
  done
  for entry in "${pids[@]}"; do
    if wait "${entry%%:*}"; then
      echo "ok ${entry#*:}"
    else
      echo "FAILED ${entry#*:}"
      tail -n 60 "$WORK/${entry#*:}.log"
      failed=1
    fi
  done
  [ "$failed" = 0 ] || exit 1
}

together freetype harfbuzz fribidi lcms2 dav1d mbedtls libraw
together libass libplacebo srt
together ffmpeg
together mpv libheif
install_output
du -sk "$OUT" | awk '{printf "output size: %.1f MB\n", $1/1000}'
