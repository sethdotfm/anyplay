# Shared by deps/build-macos.sh, build-windows.sh and build-linux.sh. Callers set VERSIONS, SRC_CACHE,
# WORK and PREFIX before calling these.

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

# Like toml, but a missing key prints nothing.
toml_opt() { toml "$1" 2>/dev/null || true; }

log() { printf '\n== %s ==\n' "$*"; }

fetch() { # name -> extracts into $WORK/src/<name>
  local name="$1" url sha file dir mirror
  url="$(toml "$name.url")"
  sha="$(toml "$name.sha256")"
  file="$SRC_CACHE/$(basename "$url")"
  [ "$name" = mpv ] && file="$SRC_CACHE/mpv-$(toml mpv.version).tar.gz"
  if [ ! -s "$file" ]; then
    log "download $name"
    # A mirror serves the same file, and the sha256 below checks it.
    curl -fsSL -o "$file.part" "$url" ||
      { mirror="$(toml_opt "$name.mirror")"; [ -n "$mirror" ] && curl -fsSL -o "$file.part" "$mirror"; }
    mv "$file.part" "$file"
  fi
  python3 -I -c '
import hashlib, sys
want, path = sys.argv[1:]
got = hashlib.sha256(open(path, "rb").read()).hexdigest()
sys.exit(0 if got == want else "sha256 mismatch for %s: %s" % (path, got))' "$sha" "$file"
  dir="$WORK/src/$name"
  if [ ! -d "$dir" ]; then
    mkdir -p "$dir.tmp"
    tar xf "$file" -C "$dir.tmp" --strip-components=1
    mv "$dir.tmp" "$dir"
  fi
}

fetch_git() { # name -> clones the pinned tag into $WORK/src/<name> and checks its commit
  local name="$1" src="$WORK/src/$1" want
  want="$(toml "$name.commit")"
  if [ ! -d "$src/.git" ] || [ "$(git -C "$src" rev-parse HEAD)" != "$want" ]; then
    rm -rf "$src"
    log "clone $name"
    git clone --quiet --branch "$(toml "$name.tag")" --depth 1 --recurse-submodules \
      --shallow-submodules "$(toml "$name.git")" "$src"
  fi
  [ "$(git -C "$src" rev-parse HEAD)" = "$want" ] || { echo "$name commit mismatch"; exit 1; }
}

patch_mpv() { # source dir : a patch that is in already is skipped, one that does not fit stops the build
  local src="$1" name
  while IFS= read -r name; do
    if patch -p1 -R -s -f --dry-run -d "$src" <"$HERE/patches/$name" >/dev/null 2>&1; then continue; fi
    patch -p1 -N -s -d "$src" <"$HERE/patches/$name"
  done < <(toml mpv.patches)
}

# libsrt is shared and carries mbedTLS inside, so its .pc must not hand the static mbedTLS
# and the C++ runtime to FFmpeg's link (pkg-config --static reads Libs.private).
drop_private_libs() { # name
  python3 -I - "$PREFIX/lib/pkgconfig/$1.pc" <<'PY'
import sys
p = sys.argv[1]
lines = open(p).read().split("\n")
open(p, "w").write("\n".join(l for l in lines if not l.startswith(("Libs.private:", "Requires.private:"))))
PY
}

# The hash in the stamp: the table, and for AJA also the shim that goes into its library.
stamp_hash() { # name
  sect_hash "$1"
  if [ "$1" = ajantv2 ]; then
    cat "$ROOT"/crates/aja/shim/* | cksum | cut -d ' ' -f 1
  fi
}

stamped() { # name command... : skip when the stamp for the pinned version exists
  local name="$1"; shift
  local stamp="$PREFIX/.stamp-$name-$(toml "$name.version")-$(stamp_hash "$name" | paste -s -d - -)"
  [ -f "$stamp" ] && { echo "skip $name (built)"; return; }
  log "build $name"
  "$@"
  touch "$stamp"
}

