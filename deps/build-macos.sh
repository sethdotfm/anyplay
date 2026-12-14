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

# Reads one key (a string, or an array printed one item per line) from versions.toml.
toml() {
  python3 -I -c '
import sys, tomllib
d = tomllib.load(open(sys.argv[1], "rb"))
for k in sys.argv[2].split("."):
    d = d[k]
for x in (d if isinstance(d, list) else [d]):
    print(x)' "$VERSIONS" "$1"
}

# Hash of one table, so a flag change rebuilds that component.
sect_hash() {
  python3 -I -c '
import sys, tomllib, json, hashlib
d = tomllib.load(open(sys.argv[1], "rb"))[sys.argv[2]]
print(hashlib.sha256(json.dumps(d, sort_keys=True).encode()).hexdigest()[:10])' "$VERSIONS" "$1"
}

log() { printf '\n== %s ==\n' "$*"; }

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

for tool in meson ninja pkg-config python3 curl shasum; do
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

fetch() { # name -> extracts into $WORK/src/<name>
  local name="$1" url sha file dir
  url="$(toml "$name.url")"
  sha="$(toml "$name.sha256")"
  file="$SRC_CACHE/$(basename "$url")"
  [ "$name" = mpv ] && file="$SRC_CACHE/mpv-$(toml mpv.version).tar.gz"
  if [ ! -s "$file" ]; then
    log "download $name"
    curl -fsSL -o "$file.part" "$url"
    mv "$file.part" "$file"
  fi
  echo "$sha  $file" | shasum -a 256 -c - >/dev/null || { echo "sha256 mismatch for $file"; exit 1; }
  dir="$WORK/src/$name"
  if [ ! -d "$dir" ]; then
    mkdir -p "$dir.tmp"
    tar xf "$file" -C "$dir.tmp" --strip-components=1
    mv "$dir.tmp" "$dir"
  fi
}

stamped() { # name command... : skip when the stamp for the pinned version exists
  local name="$1"; shift
  local stamp="$PREFIX/.stamp-$name-$(toml "$name.version")-$(sect_hash "$name")"
  [ -f "$stamp" ] && { echo "skip $name (built)"; return; }
  log "build $name"
  "$@"
  touch "$stamp"
}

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
    $(toml libass.configure | tr '\n' ' ') && make -j "$JOBS" && make install)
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
  while IFS= read -r f; do flags+=("$f"); done < <(toml ffmpeg.configure)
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
  while IFS= read -r f; do flags+=("$f"); done < <(toml mpv.meson)
  meson setup "$bld" "$src" "${MESON_FILE[@]}" --prefix "$PREFIX" --libdir lib \
    --buildtype=release -Db_ndebug=true -Ddefault_library=shared "${flags[@]}"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}

install_output() {
  log "install to $OUT"
  rm -rf "$OUT"; mkdir -p "$OUT/bin" "$OUT/lib"
  # cp -a keeps the version symlinks. Only runtime files go in: no headers, no .a.
  for lib in "$PREFIX"/lib/libav*.dylib "$PREFIX"/lib/libsw*.dylib "$PREFIX"/lib/libmpv*.dylib; do
    cp -a "$lib" "$OUT/lib/"
  done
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

stamped freetype build_freetype
stamped harfbuzz build_harfbuzz
stamped fribidi build_fribidi
stamped libass build_libass
stamped lcms2 build_lcms2
stamped libplacebo build_libplacebo
stamped ffmpeg build_ffmpeg
stamped mpv build_mpv
install_output
log "done"
du -sk "$OUT" | awk '{printf "output size: %.1f MB\n", $1/1000}'
