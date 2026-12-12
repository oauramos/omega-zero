#!/bin/sh
set -eu

here="$(cd "$(dirname "$0")" && pwd)"

device_cflags="-mcpu=cortex-a53"
# Gambatte is C++. libstdc++ and libgcc go into the core itself, so it never asks BaseOS for a
# libstdc++ as new as the one it was built with; its version script keeps them out of sight.
device_ldflags="-static-libstdc++ -static-libgcc"

platform=unix
a30_make=
# CORE_TARGET=a30: for the Miyoo A30 instead (cores/a30/env.sh)
if [ "${CORE_TARGET:-}" = a30 ]; then
	. "$here/../a30/env.sh"
	device_cflags="$a30_cflags"
fi

usage() {
	echo "usage: $0 stamp COMMIT | build COMMIT TARBALL WORKDIR OUT" >&2
	exit 2
}

sha256() {
	if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi |
		cut -d' ' -f1
}

stamp() {
	if [ "${CORE_TARGET:-}" = a30 ]; then a30_stamp; fi
	echo "commit=$1"
	echo "source=https://github.com/libretro/gambatte-libretro/archive/$1.tar.gz"
	echo "recipe=make -f Makefile.libretro platform=$platform"
	echo "device_cflags=$device_cflags"
	echo "device_ldflags=$device_ldflags"
	for p in "$here"/*.patch; do
		[ -f "$p" ] || continue
		echo "patch=$(basename "$p") sha256:$(sha256 "$p")"
	done
}

# Applies the patches with git kept out of any repository. Left to look, git finds the
# checkout this runs in, and a worktree's checkout names its repository by a path the build
# container does not have.
apply_patches() {
	ceiling="$(cd "$1/.." && pwd)"
	for p in "$here"/*.patch; do
		[ -f "$p" ] || continue
		GIT_CEILING_DIRECTORIES="$ceiling" git -C "$1" apply -p1 "$p"
	done
}

build() {
	commit="$1" tarball="$2" work="$3" out="$4"
	src="$work/gambatte-libretro-$commit"

	rm -rf "$work"
	mkdir -p "$work"
	tar -xzf "$tarball" -C "$work"
	if [ ! -f "$src/Makefile.libretro" ]; then
		echo "$tarball does not hold gambatte-libretro-$commit/Makefile.libretro" >&2
		exit 1
	fi

	apply_patches "$src"

	if [ "${CORE_TARGET:-}" = a30 ]; then a30_check; fi
	# The Makefile asks git for the version, which here would name omega-zero's commit.
	# shellcheck disable=SC2086
	CFLAGS="$device_cflags" CXXFLAGS="$device_cflags" LDFLAGS="$device_ldflags" \
		make -C "$src" -f Makefile.libretro platform="$platform" $a30_make \
		GIT_VERSION="\" $(printf %s "$commit" | cut -c1-7)\"" \
		-j"$(getconf _NPROCESSORS_ONLN)"

	mkdir -p "$(dirname "$out")"
	cp "$src/gambatte_libretro.so" "$out"
	stamp "$commit" >"$out.meta"
}

case "${1:-}" in
stamp)
	[ $# -eq 2 ] && [ -n "$2" ] || usage
	stamp "$2"
	;;
build)
	[ $# -eq 5 ] && [ -n "$2" ] && [ -n "$3" ] && [ -n "$4" ] && [ -n "$5" ] || usage
	build "$2" "$3" "$4" "$5"
	;;
*)
	usage
	;;
esac
