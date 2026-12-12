#!/bin/sh
# Info-ZIP's UnZip 6.0 for the Miyoo A30, what its .tmp_update/updater unpacks EmellieSlot.zip
# with: built from the upstream tarball with cores/a30's zig, against glibc 2.17. unix/configure
# is left out (it would try the host's compiler); the flags it would find on a Linux are given.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
. "$here/env.sh"

flags="-O2 -I. -DUNIX -DLINUX -DHAVE_DIRENT_H -DHAVE_TERMIOS_H -DNO_LCHMOD -DLARGE_FILE_SUPPORT -DZIP64_SUPPORT -DUNICODE_SUPPORT -DUTF8_MAYBE_NATIVE -DNO_WORKING_ISPRINT -Wno-implicit-function-declaration -Wno-implicit-int -Wno-format-security"

usage() {
	echo "usage: $0 stamp SHA256 | build SHA256 TARBALL WORKDIR OUT" >&2
	exit 2
}

stamp() {
	a30_stamp
	echo "source=https://downloads.sourceforge.net/infozip/unzip60.tar.gz sha256:$1"
	echo "recipe=make -f unix/Makefile unzip CF=$flags"
	echo "script=sha256:$({ sha256sum 2>/dev/null || shasum -a 256; } <"$here/unzip.sh" | cut -d' ' -f1)"
}

build() {
	sha="$1" tarball="$2" work="$3" out="$4"
	a30_check
	echo "$sha  $tarball" | sha256sum -c - >/dev/null
	rm -rf "$work"
	mkdir -p "$work"
	tar -xzf "$tarball" -C "$work"
	src="$work/unzip60"
	# shellcheck disable=SC2086
	make -C "$src" -f unix/Makefile unzip CC="$CC" LD="$CC" AS="$CC" CF="$flags" LF2=-s \
		-j"$(getconf _NPROCESSORS_ONLN)"
	mkdir -p "$(dirname "$out")"
	cp "$src/unzip" "$out"
	cp "$src/LICENSE" "$out-LICENSE"
	stamp "$sha" >"$out.meta"
}

case "${1:-}" in
stamp)
	[ $# -eq 2 ] && [ -n "$2" ] || usage
	stamp "$2"
	;;
build)
	[ $# -eq 5 ] || usage
	build "$2" "$3" "$4" "$5"
	;;
*)
	usage
	;;
esac
