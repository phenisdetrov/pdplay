use std::path::Path;

fn main() {
    let ffmpeg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../third_party/ffmpeg/out");
    println!("cargo:rerun-if-changed={}", ffmpeg.display());
    println!("cargo:rerun-if-changed=src/ffmpeg");
    assert!(ffmpeg.join("lib/libavcodec.a").exists(), "ffmpeg is not built yet, run third_party/ffmpeg/build.sh");
    cc::Build::new()
        .files(
            ["input", "describe", "decoder", "heif", "frame", "card", "text"]
                .map(|name| format!("src/ffmpeg/{name}.c")),
        )
        .include(ffmpeg.join("include"))
        .warnings(true)
        .extra_warnings(true)
        .compile("pdplay_ffmpeg");
    println!("cargo:rustc-link-search=native={}", ffmpeg.join("lib").display());
    for library in ["avformat", "avcodec", "dav1d", "swresample", "avutil"] {
        println!("cargo:rustc-link-lib=static={library}");
    }
    println!("cargo:rustc-link-lib=m");
}
