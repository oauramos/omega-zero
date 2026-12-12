# Sourced by cores/<core>/build.sh when CORE_TARGET=a30: builds for the Miyoo A30 (a Cortex-A7,
# hard-float with NEON, glibc 2.17) through zig instead of for the H700. Sets a30_cflags, and
# a30_make: the compilers to hand make on its command line, where a Makefile cannot replace them.
# a30_check, in build, stops where there is no zig (go-task core:<name>:a30 has one).
a30_dir="$(cd "$here/../a30" && pwd)"
a30_cflags="-marm -mcpu=cortex-a7 -mfpu=neon-vfpv4 -mfloat-abi=hard"
a30_toolchain="$a30_dir/toolchain.cmake"
a30_make="CC=$a30_dir/zcc CXX=$a30_dir/zc++ AR=$a30_dir/zar RANLIB=$a30_dir/zranlib"

a30_check() {
	command -v zig >/dev/null 2>&1 || {
		echo "building for the A30 needs zig: go-task core:<name>:a30 builds where there is one" >&2
		exit 1
	}
	export CC="$a30_dir/zcc" CXX="$a30_dir/zc++" AR="$a30_dir/zar" RANLIB="$a30_dir/zranlib"
}

# The stamp's first lines in A30 mode: the target, and these tools, so a change to them rebuilds.
a30_stamp() {
	echo "target=a30"
	echo "tools=sha256:$(cat "$a30_dir/zcc" "$a30_dir/zar" "$a30_dir/zranlib" "$a30_dir/env.sh" \
		"$a30_dir/toolchain.cmake" | { sha256sum 2>/dev/null || shasum -a 256; } | cut -d' ' -f1)"
}
