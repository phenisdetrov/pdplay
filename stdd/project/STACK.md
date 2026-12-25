# Stack

What the project is built on and why. Technologies belong here, not in the specification.

| Choice | Why | Not allowed |
|--------|-----|-------------|
| Rust | Main language; the playback engine is our own | Wrapping a ready-made player or engine (libmpv, GStreamer, libVLC) |
| ffmpeg, demuxers and decoders only, behind our own interface of a track | No mature pure-Rust H.264/HEVC decoders; the interface lets us replace it with Rust decoders one by one | Using ffmpeg for sync, audio output or rendering; calling it outside of `engine/src/ffmpeg` |
| ffmpeg linked statically, version pinned | One executable; system ffmpeg updates cannot break it | Depending on the system ffmpeg; building in encoders |
| dav1d for AV1, inside ffmpeg, linked statically, version pinned | ffmpeg's own AV1 decoder works only with a graphics card that decodes AV1 | -- |
| Decoding video on the graphics card: Vulkan Video through ffmpeg, on the device that draws the window | H.264, HEVC, VP9 and AV1 in 4K60 take about a tenth of a processor core instead of 1 to 3 cores, and the frames never leave the card. One path for NVIDIA, AMD and Intel; so far only NVIDIA has been tried. NVDEC is as fast but only for NVIDIA; NVIDIA ships no driver for VAAPI | Linking to a driver |
| Decoding on the processor, on all its cores, for everything else | The other formats, videos below 1280x720 pixels, which begin sooner there, computers whose card cannot decode, and the rest of a file on which the card has failed | -- |
| Rust decoders for images: the `image` crate, jxl-oxide for JPEG XL | Mature ones exist, no need for ffmpeg here | -- |
| kamadak-exif for EXIF | Small, pure Rust and maintained; finds EXIF in JPEG, HEIC, AVIF, PNG, WebP and TIFF by itself and reads what is left of a damaged one. For JPEG XL jxl-oxide hands the block over | -- |
| ffmpeg for AVIF and HEIC | They hold AV1 and HEVC pictures, for which there are no mature Rust decoders | -- |
| resvg for SVG | GPUI already brings it | Loading anything from the network or other files |
| GPUI, with our own patch for video on Linux | Window, input and interface in one framework; on Linux it already renders through wgpu. The patch works and is kept in `third_party`; fallback: winit (window) + wgpu (GPU drawing) + egui (interface) | Sending video frames through the CPU as ordinary images; engine code that depends on GPUI |
| cpal | Hands finished audio to the system sound server; GPUI has no audio | -- |
