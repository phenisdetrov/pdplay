// What the C files share with each other.
#pragma once
#include "ffmpeg.h"

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/fifo.h>

struct PdInput {
    AVFormatContext *format;
    int streams[2]; // by PD_PICTURES and PD_SOUND, -1 for none
    int alpha; // the stream that holds the transparency of the pictures, -1 for none
    double start; // the time that the streams have at the moment 0
    int64_t delay; // from the time that the file lists a keyframe with to the one that it is shown at
    int is_whole; // no keyframe comes after those that are listed
};

struct PdDecoder {
    AVCodecContext *context;
    AVRational time_base;
    AVRational pixel_aspect;
    double start; // as in PdInput
    // The transparency when it is a picture of its own: its decoder, otherwise NULL, and what is decoded and waits for
    // its other half. Its packets come from a stream of its own or, when this is -1, with those of the picture.
    AVCodecContext *alpha;
    AVRational alpha_time_base;
    int alpha_stream;
    AVFifo *frames, *alphas;
    int has_ended;
};

// From pd_listen on, what ffmpeg logs in this thread becomes a part of the error.
void pd_listen(void);
void pd_stop_listening(void);
void pd_fail(char **error, const char *function, const char *returned);
void pd_fail_with_code(char **error, const char *function, int code);

int pd_is_cover(const AVStream *stream);
// Fills in how the file says to turn a picture, if it does.
void pd_turn_of(const AVPacketSideData *data, int count, float *out);
void pd_read_turn(const int32_t *matrix, float *out);
// A decoder with nothing but the parameters of its stream, NULL when it does not open.
AVCodecContext *pd_open_codec(const AVStream *stream);

// A HEIF file has groups of streams: an image is one stream or a grid of them.
const void *pd_heif_picture(const AVFormatContext *format);
const AVStream *pd_heif_tile(const AVFormatContext *format, const void *picture, int index);

AVBufferRef *pd_card_context(const PdCard *card);
