#!/bin/sh
# Checks a core (or a program) built for the Miyoo A30: 32-bit ARM, hard-float, and asking the A30 for nothing
# newer than glibc 2.17 and for no libstdc++ at all (zig's libc++ is inside the core).
set -eu
so="$1"
file "$so" | grep -q "ELF 32-bit LSB .*ARM, EABI5" ||
	{ echo "$so: not 32-bit ARM EABI5: $(file -b "$so")" >&2; exit 1; }
readelf -h "$so" | grep -q "hard-float ABI" ||
	{ echo "$so: not hard-float" >&2; exit 1; }
needed="$(readelf -d "$so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' ')"
case " $needed" in
*" libstdc++"* | *" libc++"* | *" libgcc_s"*) echo "$so: needs $needed" >&2; exit 1 ;;
esac
newest="$(readelf -V "$so" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 1)"
too_new="$(printf '%s\nGLIBC_2.17\n' "$newest" | sort -V | tail -n 1)"
[ -z "$newest" ] || [ "$too_new" = GLIBC_2.17 ] ||
	{ echo "$so: needs $newest, the A30 has glibc 2.17" >&2; exit 1; }
# zig's 32-bit stat stubs: every call fails on the A30 (cores/a30/zcc builds with 64-bit offsets)
if readelf -W --dyn-syms "$so" | grep -q -E ' UND (__xstat|__fxstat|__lxstat|__fxstatat)@'; then
	echo "$so: calls glibc's 32-bit stat (__xstat), which zig's stubs reach with the wrong version" >&2
	exit 1
fi
if readelf -V "$so" | grep -q -E 'GLIBCXX|CXXABI'; then
	echo "$so: asks for a libstdc++ symbol version" >&2
	exit 1
fi
echo "$so: ARM EABI5 hard-float, needs ${needed:-nothing}(${newest:-no glibc version})"
