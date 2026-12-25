# Gotchas

Non-obvious facts that cannot be seen in the code. One line each.
Add only with the user's approval. Delete what is no longer true.

- GPUI's own `surface` element (video frames) works only on macOS/iOS; on Linux video frames are drawn only thanks to our patch, `third_party/gpui-video.patch`
- wgpu waits for the whole Vulkan device whenever a window surface is set up or let go, and meanwhile nobody may use any queue of it: one lock in `third_party/gpui_renderer_wgpu/src/video_device.rs` covers that and every use of a queue
- The NVIDIA driver crashes the process when a thread still uses it while the process exits: everything a decoder does on the card goes through `with_driver` in `engine/src/ffmpeg/card.rs`
- ffmpeg crashes on a Vulkan device that is given to it without a compute queue; when the decoded frames are copied on another queue than that one, H.264 4K60 falls from 200 to 130 frames a second
- On the card ffmpeg does not notice that a picture is damaged, so the damaged part looks different from what the processor makes of it
