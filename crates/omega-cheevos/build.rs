use std::path::Path;

const SOURCES: &[&str] = &[
    "src/rc_client.c",
    "src/rc_client_external.c",
    "src/rc_compat.c",
    "src/rc_util.c",
    "src/rc_version.c",
    "src/rc_libretro.c",
    "src/rapi/rc_api_common.c",
    "src/rapi/rc_api_info.c",
    "src/rapi/rc_api_runtime.c",
    "src/rapi/rc_api_user.c",
    "src/rhash/cdreader.c",
    "src/rhash/hash.c",
    "src/rhash/hash_disc.c",
    "src/rhash/hash_rom.c",
    "src/rhash/md5.c",
];

fn main() {
    let rc = Path::new("rcheevos");
    let mut build = cc::Build::new();
    build
        .include(rc.join("include"))
        .include(rc.join("src"))
        .include(rc.join("libretro"))
        .define("RC_HASH_NO_ENCRYPTED", None)
        .define("RC_HASH_NO_ZIP", None)
        .warnings(false);
    for src in SOURCES {
        build.file(rc.join(src));
    }
    let engine = std::fs::read_dir(rc.join("src/rcheevos")).expect("vendored rcheevos is missing");
    let mut engine: Vec<_> = engine
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "c"))
        .collect();
    engine.sort();
    build.files(engine);
    build.file("csrc/omega_shim.c");
    build.file("csrc/omega_chd.c");
    build.include("libchdr/include");
    build.compile("rcheevos");
    chdr();
    println!("cargo:rerun-if-changed=rcheevos");
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=libchdr");
}

/// libchdr, which reads the PlayStation discs kept as CHD for their hash (csrc/omega_chd.c), as
/// pcsx_rearmed builds it from the same sources: miniz for zlib, its LZMA and zstd decoders.
/// Its symbols stay inside this program, apart from the core's own copy.
fn chdr() {
    let l = Path::new("libchdr");
    let mut build = cc::Build::new();
    build
        .include(l.join("include"))
        .include(l.join("deps/lzma-26.02/include"))
        .include(l.join("deps/zstd-1.5.7"))
        .include(l.join("deps/miniz-3.1.2"))
        // fseeko/ftello past 2 GB, and on the A30's 32-bit glibc the 64-bit file calls, which
        // zig's stubs answer rightly where the 32-bit ones do not
        .define("_FILE_OFFSET_BITS", "64")
        .define("MINIZ_NO_STDIO", None)
        .define("MINIZ_NO_DEFLATE_APIS", None)
        .define("MINIZ_NO_ARCHIVE_APIS", None)
        .define("USE_MINIZ", None)
        .flag_if_supported("-fvisibility=hidden")
        .warnings(false);
    for src in CHDR_SOURCES {
        build.file(l.join(src));
    }
    build.compile("chdr");
}

const CHDR_SOURCES: &[&str] = &[
    "src/libchdr_bitstream.c",
    "src/libchdr_cdrom.c",
    "src/libchdr_chd.c",
    "src/libchdr_codec_cdfl.c",
    "src/libchdr_codec_cdlz.c",
    "src/libchdr_codec_cdzl.c",
    "src/libchdr_codec_cdzs.c",
    "src/libchdr_codec_flac.c",
    "src/libchdr_codec_huff.c",
    "src/libchdr_codec_lzma.c",
    "src/libchdr_codec_zlib.c",
    "src/libchdr_codec_zstd.c",
    "src/libchdr_flac.c",
    "src/libchdr_huffman.c",
    "deps/lzma-26.02/src/LzmaDec.c",
    "deps/zstd-1.5.7/zstddeclib.c",
    "deps/miniz-3.1.2/miniz.c",
];
