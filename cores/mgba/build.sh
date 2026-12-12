#!/bin/sh
set -eu

here="$(cd "$(dirname "$0")" && pwd)"

device_cflags="-flto=auto"
a30_cmake=
# CORE_TARGET=a30: for the Miyoo A30 instead (cores/a30/env.sh)
if [ "${CORE_TARGET:-}" = a30 ]; then
	. "$here/../a30/env.sh"
	device_cflags="$a30_cflags"
	a30_cmake="-DCMAKE_TOOLCHAIN_FILE=$a30_toolchain"
fi

usage() {
	echo "usage: $0 stamp COMMIT | build COMMIT WORKDIR OUT" >&2
	exit 2
}

sha256() {
	if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi |
		cut -d' ' -f1
}

stamp() {
	if [ "${CORE_TARGET:-}" = a30 ]; then a30_stamp; fi
	echo "commit=$1"
	echo "source=https://github.com/libretro/mgba/tree/$1"
	echo "device_cflags=$device_cflags"
	for p in "$here"/*.patch; do
		echo "patch=$(basename "$p") sha256:$(sha256 "$p")"
	done
}

build() {
	commit="$1" work="$2" out="$3"
	src="$work/mgba"
	obj="$work/build"

	if ! command -v cmake >/dev/null 2>&1; then
		if command -v apt-get >/dev/null 2>&1; then
			sh "$here/../dsperate/apt.sh" cmake
		else
			echo "building mGBA needs cmake: brew install cmake" >&2
			exit 1
		fi
	fi

	mkdir -p "$src"
	# the device build's container runs as root over a checkout handed back to the user after
	# the last build, which git refuses as another's; only that throwaway root is told to trust it
	if [ "$(id -u)" = 0 ] && [ -f /.dockerenv ]; then
		# (from /, as a worktree's checkout names its repository by a path the container lacks)
		git -C / config --global --add safe.directory "$(cd "$src" && pwd)"
	fi
	[ -d "$src/.git" ] || git init -q "$src"
	git -C "$src" cat-file -e "$commit^{commit}" 2>/dev/null ||
		git -C "$src" fetch -q --depth 1 https://github.com/libretro/mgba "$commit"
	git -C "$src" checkout -q --force --detach "$commit"
	git -C "$src" clean -q -fdx
	for p in "$here"/*.patch; do
		git -C "$src" apply "$p"
	done

	cflags=""
	if [ "${CORE_TARGET:-}" = a30 ]; then
		a30_check
		cflags="$device_cflags"
	elif [ "$(uname -s)-$(uname -m)" = "Linux-aarch64" ]; then
		cflags="$device_cflags"
	fi
	# shellcheck disable=SC2086
	cmake -S "$src" -B "$obj" -DLIBMGBA_ONLY=ON -DBUILD_LIBRETRO=ON -DCMAKE_BUILD_TYPE=Release $a30_cmake \
		-DCMAKE_C_FLAGS="$cflags" >/dev/null
	cmake --build "$obj" --target mgba_libretro --parallel "$(getconf _NPROCESSORS_ONLN)" >/dev/null

	for ext in dylib so; do
		if [ -f "$obj/mgba_libretro.$ext" ]; then
			mkdir -p "$(dirname "$out")"
			cp "$obj/mgba_libretro.$ext" "$out"
			stamp "$commit" >"$out.meta"
			return
		fi
	done
	echo "cmake finished without producing mgba_libretro" >&2
	exit 1
}

case "${1:-}" in
stamp)
	[ $# -eq 2 ] && [ -n "$2" ] || usage
	stamp "$2"
	;;
build)
	[ $# -eq 4 ] && [ -n "$2" ] && [ -n "$3" ] && [ -n "$4" ] || usage
	build "$2" "$3" "$4"
	;;
*)
	usage
	;;
esac
