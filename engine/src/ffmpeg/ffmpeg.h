// Everything the engine wants from ffmpeg. Mirrored by hand in ffi.rs. All times are seconds.
#pragma once
#include <stdatomic.h>
#include <stdint.h>

typedef struct PdInput PdInput;
typedef struct PdDecoder PdDecoder;
typedef struct PdCard PdCard;
typedef struct PdCopy PdCopy;
typedef struct AVPacket AVPacket;
typedef struct AVFrame AVFrame;

enum { PD_PICTURES = 0, PD_SOUND = 1, PD_OTHER = 2 };
enum { PD_OK = 1, PD_NONE = 0, PD_END = -1, PD_ERROR = -2 };

// Functions with `error` set it when they fail: the name of the ffmpeg function, a line feed and everything it said.
void pd_error_free(char *error);

// ---- input.c: what is in a file

typedef struct {
    double duration; // negative when unknown
    double picture_duration; // 0 when unknown
    int32_t has_pictures, has_sound;
    int32_t sample_rate, channels;
    int32_t is_heif_image; // has nothing to read, pd_heif_decode gives the image
} PdInfo;

typedef struct {
    double time; // when it is decoded, NaN when unknown
    double pts, duration; // of its frame; NaN and 0 when unknown
    int64_t place; // in the file, -1 when unknown
    int32_t stream;
    int32_t kind; // PD_PICTURES, PD_SOUND or PD_OTHER
    int32_t is_key;
    int32_t size;
} PdPacket;

// Reads only the bytes from `from` to `to`, or the whole file when `to` is 0. The first moment has the time `shift`.
// `is_thorough` is for a full description, playing does not need it. Reading fails from the moment on when `stop`,
// which has to outlive the input, is not 0.
PdInput *pd_input_open(const char *path, int64_t from, int64_t to, double shift, int is_thorough, atomic_int *stop,
                       PdInfo *info, char **error);
void pd_input_close(PdInput *input);
// Whether there is a decoder for every stream that is played.
int pd_input_has_decoders(const PdInput *input);
int pd_input_read(PdInput *input, AVPacket **packet, PdPacket *info, char **error);
int pd_input_seek(PdInput *input, double seconds);
// The number of the last keyframe up to there, below 0 when the list of the file does not reach that far.
int pd_input_keyframe(const PdInput *input, double seconds);
void pd_packet_free(AVPacket *packet);

// ---- text.c: the text of the subtitles that a file has

// The one that the file wants to be shown, else the first, below 0 for none.
int pd_text_stream(const PdInput *input);
// Its text is that of an MP4, otherwise that of an SRT.
int pd_text_is_of_mp4(const PdInput *input, int stream);
// Leaves out everything else where that makes reading faster.
void pd_text_only(PdInput *input, int stream);
const uint8_t *pd_packet_data(const AVPacket *packet, int *size);

// ---- describe.c: what a file says about itself

enum { PD_IN_VIDEO = 0, PD_IN_AUDIO, PD_IN_SUBTITLES, PD_IN_ATTACHMENT, PD_IN_DATA, PD_IN_IMAGE };

// What the file does not say is 0 or NULL. What is pointed to lives as long as the input.
typedef struct {
    int32_t kind; // PD_IN_...
    const char *codec, *codec_long, *profile;
    int64_t bitrate; // bits per second
    int32_t width, height;
    float turn[4]; // as in PdPicture
    double frame_rate;
    const char *pixel_format;
    const char *matrix, *primaries, *transfer;
    const uint8_t *icc;
    int64_t icc_size;
    const uint8_t *cover; // an image file
    int64_t cover_size;
    int32_t sample_rate;
    char channels[64];
} PdStream;

const char *pd_format_name(const PdInput *input, int is_long);
// PD_NONE when the stream with this index is only a part of another one, PD_END after the last one.
int pd_stream_describe(const PdInput *input, int index, PdStream *out);
// The tag after `previous`, NULL after the last one. An index below 0 is for the tags of the file itself.
const void *pd_next_tag(const PdInput *input, int index, const void *previous, const char **name, const char **value);
// The names for these numbers of ITU-T H.273, NULL for one that says nothing.
void pd_color_names(int primaries, int transfer, const char **primaries_name, const char **transfer_name);

// ---- decoder.c: from packets to frames

// On the card if `card` is not NULL and the card is worth it: the frames have at least `smallest` pixels.
PdDecoder *pd_decoder_open(PdInput *input, int kind, const PdCard *card, int smallest, char **error);
void pd_decoder_close(PdDecoder *decoder);
int pd_decoder_is_on_card(const PdDecoder *decoder);
// NULL when nothing follows.
int pd_decoder_send(PdDecoder *decoder, const AVPacket *packet);
// `alpha` is set when the transparency is a frame of its own, otherwise NULL.
int pd_decoder_receive(PdDecoder *decoder, AVFrame **frame, AVFrame **alpha);
void pd_decoder_flush(PdDecoder *decoder);
// Whether to leave out frames that no other one needs.
void pd_decoder_leave_out(PdDecoder *decoder, int leave_out);
// The image of a HEIF file, put together from its tiles.
int pd_heif_decode(PdInput *input, AVFrame **frame, AVFrame **alpha, char **error);
void pd_frame_free(AVFrame *frame);

// ---- frame.c: what is in a frame

typedef struct {
    const uint8_t *data;
    int32_t bytes_per_row;
    int32_t width, height;
} PdPlane;

// How samples lie in a plane.
typedef struct {
    int32_t depth, shift; // significant bits, and how far they are shifted up
    int32_t is_plain; // one after another, in one or two bytes each; otherwise pd_plane_unpack has to be used
} PdSamples;

typedef struct {
    double time, duration; // NaN and 0 when unknown
    int32_t width, height;
    double pixel_aspect;
    float turn[4]; // from the picture as it is stored to how it is shown: x = 0 x + 1 y, y = 2 x + 3 y; or zeros
    int32_t is_rgb, is_gray, full_range, is_bgr;
    int32_t matrix; // enum AVColorSpace
    PdSamples samples;
    PdPlane planes[3];
    int32_t has_alpha;
    int32_t is_palette; // then the format has alpha, but maybe not the file
    int32_t is_premultiplied;
    PdSamples alpha_samples;
    PdPlane alpha;
    int32_t alpha_component; // for pd_plane_unpack
} PdPicture;

typedef struct {
    double time; // NaN when unknown
    int32_t sample_rate, channels, samples;
} PdSound;

// `decoder` is NULL for the image of a HEIF file.
int pd_picture_describe(const PdDecoder *decoder, const AVFrame *frame, const AVFrame *alpha, PdPicture *out);
void pd_plane_unpack(const AVFrame *frame, int component, uint16_t *out);
void pd_sound_describe(const PdDecoder *decoder, const AVFrame *frame, PdSound *out);
int pd_sound_samples(const AVFrame *frame, float *out);

// ---- card.c: decoding on the graphics card with Vulkan Video

typedef struct {
    uint32_t index, count, flags; // VkQueueFlags
} PdQueueFamily;

// A Vulkan device that somebody else has made, also for decoding. It has to outlive the card.
typedef struct {
    void *get_instance_proc_addr;
    uint64_t instance, physical_device, device;
    const PdQueueFamily *families; // whose queues nobody else uses
    int32_t family_count;
    const char *const *extensions;
    int32_t extension_count;
    // Held during each use of a queue.
    void (*lock)(void);
    void (*unlock)(void);
} PdDevice;

// The two planes of a picture on the card, both colors in the second one. A sample of two bytes is two channels, the
// low byte first. The images are in the layout for being copied to.
typedef struct {
    uint64_t image[2]; // VkImage
    int32_t width[2], height[2];
    int32_t two_bytes, unused;
} PdImages;

// NULL when the device is of no use.
PdCard *pd_card_open(const PdDevice *device);
void pd_card_close(PdCard *card);
// Whether the decoder knows that a part of the frame is missing.
int pd_frame_is_damaged(const AVFrame *frame);
// Like pd_picture_describe for a frame on the card; the planes have sizes but no data.
int pd_card_describe(const PdDecoder *decoder, const AVFrame *frame, PdPicture *out);
// Images for frames like this one, NULL when the card has no room for them.
PdCopy *pd_copy_create(const PdCard *card, const AVFrame *frame);
int pd_copy_fits(const PdCopy *copy, const AVFrame *frame);
// Has the card copy the frame as soon as it is decoded.
int pd_copy_start(PdCopy *copy, const AVFrame *frame);
// Whether the copy is there. A patient caller waits for it: then 0 means that the card has failed.
int pd_copy_is_done(const PdCopy *copy, int patient);
void pd_copy_images(const PdCopy *copy, PdImages *out);
void pd_copy_free(PdCopy *copy);
