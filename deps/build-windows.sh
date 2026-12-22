#!/usr/bin/env bash
# Cross-build the shared FFmpeg, libmpv, ffprobe.exe and ffmpeg.exe for Windows x64 with
# mingw-w64, on macOS (brew install mingw-w64 meson ninja) or Linux (apt install
# mingw-w64 meson ninja-build cmake). Output: target/deps/windows-x64/{bin,lib,include}.
# bin has the .exe files and every DLL (Windows loads DLLs from the exe's directory);
# lib has the import libraries that the MSVC Rust target links (mpv.lib, raw_r.lib, heif.lib);
# include has the LibRaw and libheif headers for the photo crate.
# Versions and flags come from deps/versions.toml. Each component leaves a stamp, so a rerun resumes.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
VERSIONS="$HERE/versions.toml"
SRC_CACHE="$TARGET/deps-src"
WORK="$TARGET/deps-build/windows-x64"
PREFIX="$WORK/prefix"
OUT="$TARGET/deps/windows-x64"
TRIPLE=x86_64-w64-mingw32
# shellcheck source=common.sh
source "$HERE/common.sh"

case "$(uname -s)" in
  Darwin) JOBS="$(sysctl -n hw.ncpu)"; export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" ;;
  Linux) JOBS="$(nproc)" ;;
  *) echo "build-windows.sh cross-builds from macOS or Linux. On Windows run: cargo xtask deps"; exit 1 ;;
esac

for tool in "$TRIPLE-gcc" "$TRIPLE-g++" "$TRIPLE-ar" "$TRIPLE-strip" "$TRIPLE-windres" \
  "$TRIPLE-dlltool" "$TRIPLE-objdump" meson ninja cmake pkg-config python3 curl make git nasm; do
  command -v "$tool" >/dev/null || { echo "missing build tool: $tool"; exit 1; }
done

mkdir -p "$SRC_CACHE" "$WORK/src" "$PREFIX/lib/pkgconfig"

# Homebrew or distro pkg-config files must not leak in.
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
export PKG_CONFIG_PATH=""
export CC="$TRIPLE-gcc" CXX="$TRIPLE-g++" AR="$TRIPLE-ar" RANLIB="$TRIPLE-ranlib" \
  STRIP="$TRIPLE-strip" WINDRES="$TRIPLE-windres" DLLTOOL="$TRIPLE-dlltool"
# -static keeps libgcc, libstdc++ and winpthread inside the DLLs. The imports are
# checked by the xtask tests: only Windows system DLLs and our own may appear.
export CFLAGS="-O2" CXXFLAGS="-O2" LDFLAGS="-static"

# libplacebo's meson looks for a plain `dlltool` when it targets mingw. dlltool must also
# assemble with the mingw `as`: a bare `as` on macOS is Apple's and rejects the PE directives.
mkdir -p "$WORK/tools"
rm -f "$WORK/tools/dlltool"
cat >"$WORK/tools/dlltool" <<EOF
#!/bin/sh
exec "$(command -v "$TRIPLE-dlltool")" --as "$(command -v "$TRIPLE-as")" "\$@"
EOF
chmod +x "$WORK/tools/dlltool"
export PATH="$WORK/tools:$PATH"

# Static libraries need their Requires.private chain on the link line.
cat >"$WORK/pkg-config-static" <<EOF
#!/bin/sh
exec "$(command -v pkg-config)" --static "\$@"
EOF
chmod +x "$WORK/pkg-config-static"

cat >"$WORK/cross.ini" <<EOF
[binaries]
c = '$TRIPLE-gcc'
cpp = '$TRIPLE-g++'
ar = '$TRIPLE-ar'
strip = '$TRIPLE-strip'
windres = '$TRIPLE-windres'
pkg-config = '$WORK/pkg-config-static'
[built-in options]
c_link_args = ['-static']
cpp_link_args = ['-static']
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
EOF

meson_static() { # name extra-args...
  local name="$1"; shift
  local src="$WORK/src/$name" bld="$WORK/build/$name"
  rm -rf "$bld"
  meson setup "$bld" "$src" --cross-file "$WORK/cross.ini" --prefix "$PREFIX" --libdir lib \
    --buildtype=release --default-library=static -Db_ndebug=true "$@"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}

build_zlib() {
  fetch zlib
  local src="$WORK/src/zlib"
  (cd "$src" && CHOST="$TRIPLE" ./configure --static --prefix="$PREFIX" && make -j "$JOBS" && make install)
}
build_freetype() {
  fetch freetype
  meson_static freetype -Dzlib=disabled -Dbzip2=disabled -Dpng=disabled -Dbrotli=disabled -Dharfbuzz=disabled
}
build_harfbuzz() {
  fetch harfbuzz
  meson_static harfbuzz -Dfreetype=disabled -Dglib=disabled -Dgobject=disabled -Dcairo=disabled \
    -Dicu=disabled -Dgdi=disabled -Ddirectwrite=disabled -Dtests=disabled -Ddocs=disabled \
    -Dbenchmark=disabled -Dutilities=disabled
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
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" --host="$TRIPLE" \
    $(toml libass.configure | tr '\n' ' ') $(toml_opt libass.configure_windows | tr '\n' ' ') \
    && make -j "$JOBS" && make install)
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
    -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
    -DCMAKE_C_COMPILER="$TRIPLE-gcc" -DCMAKE_CXX_COMPILER="$TRIPLE-g++" \
    -DCMAKE_RC_COMPILER="$TRIPLE-windres" -DCMAKE_FIND_ROOT_PATH="$PREFIX" \
    -DCMAKE_FIND_ROOT_PATH_MODE_PROGRAM=NEVER -DCMAKE_FIND_ROOT_PATH_MODE_LIBRARY=ONLY \
    -DCMAKE_FIND_ROOT_PATH_MODE_INCLUDE=ONLY "$@"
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
  # Under LDFLAGS=-static, ld maps -lsrt to libsrt.a only; -l: names the import library and
  # keeps it a library flag, which FFmpeg's configure puts after the test object.
  python3 -I - "$PREFIX/lib/pkgconfig/srt.pc" <<'PY'
import sys
p = sys.argv[1]
text = open(p).read()
assert " -lsrt" in text, "srt.pc has no -lsrt"
open(p, "w").write(text.replace(" -lsrt", " -l:libsrt.dll.a"))
PY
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
  while IFS= read -r f; do flags+=("$f"); done < <(toml ffmpeg.configure; toml_opt ffmpeg.configure_windows)
  (cd "$bld" && "$src/configure" --prefix="$PREFIX" --arch=x86_64 --target-os=mingw32 \
    --enable-cross-compile --cross-prefix="$TRIPLE-" --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="-I$PREFIX/include" --extra-ldflags="-L$PREFIX/lib -static-libgcc" "${flags[@]}" \
    && make -j "$JOBS" && make install)
}

# libplacebo's C++ number conversion needs libstdc++, but its .pc file does not list it and
# mpv links with the C driver. The static archives keep libstdc-6.dll and libwinpthread-1.dll
# out of libmpv; a bare -lstdc++ would pick the import library. Runs on every start, so a rebuilt libplacebo is fixed too.
fix_libplacebo_pc() {
  python3 -I - "$PREFIX/lib/pkgconfig/libplacebo.pc" <<'PY'
import sys
p = sys.argv[1]
lines = open(p).read().split("\n")
extra = " -l:libstdc++.a -l:libwinpthread.a"
lines = [l.replace(" -lstdc++", "") + extra if l.startswith("Libs:") and extra not in l else l for l in lines]
open(p, "w").write("\n".join(lines))
PY
}

build_mpv() {
  fetch mpv
  fix_libplacebo_pc
  local src="$WORK/src/mpv" bld="$WORK/build/mpv"
  rm -rf "$bld"
  patch_mpv "$src"
  local -a flags
  while IFS= read -r f; do flags+=("$f"); done < <(toml mpv.meson; toml_opt mpv.meson_windows)
  meson setup "$bld" "$src" --cross-file "$WORK/cross.ini" --prefix "$PREFIX" --libdir lib \
    --buildtype=release -Db_ndebug=true -Ddefault_library=shared "${flags[@]}"
  ninja -C "$bld" -j "$JOBS"
  ninja -C "$bld" install
}

# LibRaw for camera RAW photos (LGPL-2.1). libtool links libstdc++-6.dll in, so LibRaw is
# built static and its DLL linked here with -static, which keeps the C++ runtime inside.
build_libraw() {
  fetch libraw
  local src="$WORK/src/libraw" bld="$WORK/build/libraw"
  rm -rf "$bld"; mkdir -p "$bld"
  # shellcheck disable=SC2046
  (cd "$bld" && CPPFLAGS="-I$PREFIX/include" LDFLAGS="-L$PREFIX/lib" "$src/configure" \
    --prefix="$PREFIX" --host="$TRIPLE" $(toml libraw.configure_windows | tr '\n' ' ') \
    && make -j "$JOBS" && make install)
  mkdir -p "$PREFIX/bin"
  "$TRIPLE-g++" -shared -o "$PREFIX/bin/libraw_r.dll" -Wl,--whole-archive "$PREFIX/lib/libraw_r.a" \
    -Wl,--no-whole-archive -static -L"$PREFIX/lib" -lz -lws2_32
}
# libheif for HEIC and AVIF (LGPL-3.0). Its FFmpeg plugin decodes HEVC and AV1 with the
# libavcodec above (AV1 through its libdav1d), so it carries no codec of its own. Needs FFmpeg first.
build_libheif() {
  fetch libheif
  # shellcheck disable=SC2046
  cmake_build libheif $(toml libheif.cmake | tr '\n' ' ') "-DCMAKE_SHARED_LINKER_FLAGS=-static"
}

# Writes lib/<base>.lib from the DLL's export table. The MSVC linker reads this import library
# (dlltool writes the standard COFF import format). `symbol` must be among the exports.
make_import_lib() { # dll lib_dir base symbol
  local dll="$1" lib_dir="$2" base="$3" symbol="$4" name
  name="$(basename "$dll")"
  # Reads the PE export table itself: objdump's text layout differs between binutils builds.
  python3 -I - "$dll" "$lib_dir/$base.def" "$symbol" <<'PY'
import struct, sys
dll, out, symbol = sys.argv[1:]
data = open(dll, "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
assert data[pe:pe + 4] == b"PE\0\0", "not a PE file"
nsec, opt_size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
opt = pe + 24
assert struct.unpack_from("<H", data, opt)[0] == 0x20B, "not PE32+"
export_rva = struct.unpack_from("<I", data, opt + 112)[0]
sections = [struct.unpack_from("<IIII", data, opt + opt_size + 40 * i + 8) for i in range(nsec)]
def off(rva):
    for vsize, va, rawsize, raw in sections:
        if va <= rva < va + max(vsize, rawsize):
            return rva - va + raw
    raise ValueError("RVA %x outside every section" % rva)
e = off(export_rva)
count, names_rva = struct.unpack_from("<I", data, e + 24)[0], struct.unpack_from("<I", data, e + 32)[0]
names = []
for i in range(count):
    n = off(struct.unpack_from("<I", data, off(names_rva) + 4 * i)[0])
    names.append(data[n:data.index(b"\0", n)].decode())
assert symbol in names, "%s is not exported by %s" % (symbol, dll)
with open(out, "w") as f:
    f.write("LIBRARY %s\nEXPORTS\n" % dll.rsplit("/", 1)[-1])
    f.write("\n".join(names) + "\n")
PY
  # Relative paths keep the build directory out of the member names inside mpv.lib.
  (cd "$lib_dir" && "$WORK/tools/dlltool" -m i386:x86-64 -d "$base.def" -D "$name" -l "$base.lib")
}

install_output() {
  log "install to $OUT"
  rm -rf "$OUT"; mkdir -p "$OUT/bin" "$OUT/lib"
  cp "$PREFIX"/bin/av*.dll "$PREFIX"/bin/sw*.dll "$PREFIX/bin/ffmpeg.exe" "$PREFIX/bin/ffprobe.exe" "$OUT/bin/"
  local mpv_dll
  mpv_dll="$(find "$PREFIX" -name 'libmpv-*.dll' | head -1)"
  [ -n "$mpv_dll" ] || { echo "libmpv DLL not found under $PREFIX"; exit 1; }
  cp "$mpv_dll" "$OUT/bin/"
  for f in "$OUT"/bin/*; do "$TRIPLE-strip" --strip-unneeded "$f"; done
  make_import_lib "$OUT/bin/$(basename "$mpv_dll")" "$OUT/lib" mpv mpv_client_api_version
  # The photo crate links LibRaw and libheif and compiles its shim against their headers.
  cp "$PREFIX/bin/libraw_r.dll" "$PREFIX/bin/libheif.dll" "$OUT/bin/"
  "$TRIPLE-strip" --strip-unneeded "$OUT/bin/libraw_r.dll" "$OUT/bin/libheif.dll"
  make_import_lib "$OUT/bin/libraw_r.dll" "$OUT/lib" raw_r libraw_init
  make_import_lib "$OUT/bin/libheif.dll" "$OUT/lib" heif heif_get_version
  mkdir -p "$OUT/include"
  cp -R "$PREFIX/include/libraw" "$PREFIX/include/libheif" "$OUT/include/"
  # The player links libsrt for its own SRT receiver (crates/player/build.rs looks for srt.lib).
  cp "$PREFIX/bin/libsrt.dll" "$OUT/bin/"
  "$TRIPLE-strip" --strip-unneeded "$OUT/bin/libsrt.dll"
  make_import_lib "$OUT/bin/libsrt.dll" "$OUT/lib" srt srt_startup
  python3 -I - "$OUT" "$TARGET/deps/anyplay-deps-windows-x64.zip" <<'PY'
import os, sys, zipfile
root, archive = sys.argv[1:]
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
    for d, _, files in sorted(os.walk(root)):
        for f in sorted(files):
            p = os.path.join(d, f)
            z.write(p, os.path.relpath(p, root).replace(os.sep, "/"))
PY
}

stamped zlib build_zlib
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
install_output
log "done"
du -sk "$OUT" | awk '{printf "output size: %.1f MB\n", $1/1000}'
python3 -I -c 'import hashlib,sys;print("sha256", hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest(), sys.argv[1])' "$TARGET/deps/anyplay-deps-windows-x64.zip"
