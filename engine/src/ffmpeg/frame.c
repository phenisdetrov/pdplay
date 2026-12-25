// What a decoded frame holds: planes of a picture, or sound.
#include "inside.h"

#include <libavutil/pixdesc.h>
#include <math.h>
#include <string.h>

static double seconds(const PdDecoder *decoder, int64_t timestamp) {
    return timestamp == AV_NOPTS_VALUE ? NAN : timestamp * av_q2d(decoder->time_base) - decoder->start;
}

// Whether the samples of a component lie in its plane one after another.
static int is_plain(const AVPixFmtDescriptor *format, int c, int bytes_per_row) {
    const AVComponentDescriptor *component = &format->comp[c];
    return !(format->flags & (AV_PIX_FMT_FLAG_PAL | AV_PIX_FMT_FLAG_BITSTREAM | AV_PIX_FMT_FLAG_BE)) &&
           !component->offset && component->step == (component->depth + component->shift > 8 ? 2 : 1) &&
           bytes_per_row > 0;
}

static PdSamples samples_of(const AVPixFmtDescriptor *format, int c) {
    return (PdSamples){format->comp[c].depth, format->comp[c].shift, 1};
}

static void describe_alpha(const AVFrame *frame, int c, PdPicture *out) {
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(frame->format);
    out->is_palette = !!(format->flags & AV_PIX_FMT_FLAG_PAL);
    int described = out->is_palette ? 0 : c, plane = format->comp[described].plane;
    out->has_alpha = 1;
    out->is_premultiplied = frame->alpha_mode == AVALPHA_MODE_PREMULTIPLIED;
    out->alpha_component = c;
    out->alpha = (PdPlane){frame->data[plane], frame->linesize[plane], frame->width, frame->height};
    out->alpha_samples = samples_of(format, described);
    out->alpha_samples.is_plain = is_plain(format, described, out->alpha.bytes_per_row);
}

// AVI has the fourth byte of such pixels, but not what it means; most programs leave it at zero.
static int has_meaningless_alpha(const PdDecoder *decoder) {
    return decoder && decoder->context->codec_id == AV_CODEC_ID_RAWVIDEO && !decoder->context->codec_tag;
}

static int has_full_range(const AVFrame *frame) {
    switch (frame->format) {
    case AV_PIX_FMT_YUVJ420P:
    case AV_PIX_FMT_YUVJ422P:
    case AV_PIX_FMT_YUVJ444P:
    case AV_PIX_FMT_YUVJ440P:
    case AV_PIX_FMT_YUVJ411P: return 1;
    default: return frame->color_range == AVCOL_RANGE_JPEG;
    }
}

int pd_picture_describe(const PdDecoder *decoder, const AVFrame *frame, const AVFrame *alpha, PdPicture *out) {
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(frame->format);
    if (!format || format->flags & (AV_PIX_FMT_FLAG_HWACCEL | AV_PIX_FMT_FLAG_FLOAT | AV_PIX_FMT_FLAG_BAYER))
        return PD_ERROR;
    memset(out, 0, sizeof(*out));
    int palette = !!(format->flags & AV_PIX_FMT_FLAG_PAL);
    out->time = decoder ? seconds(decoder, frame->best_effort_timestamp) : 0;
    out->duration = decoder && frame->duration > 0 ? frame->duration * av_q2d(decoder->time_base) : 0;
    out->width = frame->width;
    out->height = frame->height;
    AVRational aspect = frame->sample_aspect_ratio;
    if (aspect.num <= 0 && decoder)
        aspect = decoder->pixel_aspect;
    out->pixel_aspect = aspect.num > 0 && aspect.den > 0 ? av_q2d(aspect) : 1;
    // The decoder passes on what the file says.
    const AVFrameSideData *turn = av_frame_get_side_data(frame, AV_FRAME_DATA_DISPLAYMATRIX);
    if (turn && turn->size >= 9 * sizeof(int32_t))
        pd_read_turn((const int32_t *)turn->data, out->turn);
    out->is_rgb = palette || format->flags & AV_PIX_FMT_FLAG_RGB;
    out->is_gray = !palette && format->nb_components < 3;
    out->is_bgr = palette;
    out->full_range = out->is_rgb || has_full_range(frame);
    out->matrix = frame->colorspace;

    out->samples = samples_of(format, 0);
    for (int c = 0; c < (out->is_gray ? 1 : 3); c++) {
        const AVComponentDescriptor *component = &format->comp[c];
        int is_chroma = c > 0 && !out->is_rgb;
        PdPlane *plane = &out->planes[c];
        plane->width = is_chroma ? AV_CEIL_RSHIFT(frame->width, format->log2_chroma_w) : frame->width;
        plane->height = is_chroma ? AV_CEIL_RSHIFT(frame->height, format->log2_chroma_h) : frame->height;
        plane->data = frame->data[component->plane];
        plane->bytes_per_row = frame->linesize[component->plane];
        out->samples.is_plain &= is_plain(format, c, plane->bytes_per_row) &&
                                 component->depth == out->samples.depth && component->shift == out->samples.shift;
    }
    if (alpha)
        describe_alpha(alpha, 0, out);
    else if (format->flags & AV_PIX_FMT_FLAG_ALPHA && !has_meaningless_alpha(decoder))
        describe_alpha(frame, palette ? 3 : format->nb_components - 1, out);
    return PD_OK;
}

void pd_plane_unpack(const AVFrame *frame, int c, uint16_t *out) {
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(frame->format);
    if (format->flags & AV_PIX_FMT_FLAG_PAL) {
        // The only such format has a byte for each pixel and four for each color.
        for (int y = 0; y < frame->height; y++)
            for (int x = 0; x < frame->width; x++)
                *out++ = frame->data[1][4 * frame->data[0][(ptrdiff_t)y * frame->linesize[0] + x] + c];
        return;
    }
    int is_chroma = (c == 1 || c == 2) && format->nb_components > 2 && !(format->flags & AV_PIX_FMT_FLAG_RGB);
    int width = is_chroma ? AV_CEIL_RSHIFT(frame->width, format->log2_chroma_w) : frame->width;
    int height = is_chroma ? AV_CEIL_RSHIFT(frame->height, format->log2_chroma_h) : frame->height;
    for (int y = 0; y < height; y++)
        av_read_image_line2(out + (size_t)y * width, (const uint8_t **)frame->data, frame->linesize, format, 0, y, c,
                            width, 0, 2);
}

void pd_sound_describe(const PdDecoder *decoder, const AVFrame *frame, PdSound *out) {
    out->time = seconds(decoder, frame->best_effort_timestamp);
    out->sample_rate = frame->sample_rate;
    out->channels = frame->ch_layout.nb_channels;
    out->samples = frame->nb_samples;
}

#define CONVERT(TYPE, EXPRESSION)                                                \
    for (int c = 0; c < channels; c++) {                                         \
        const TYPE *in = (const TYPE *)frame->extended_data[is_planar ? c : 0];  \
        for (int i = 0; i < samples; i++) {                                      \
            TYPE v = is_planar ? in[i] : in[i * channels + c];                   \
            out[i * channels + c] = (EXPRESSION);                                \
        }                                                                        \
    }                                                                            \
    return PD_OK

int pd_sound_samples(const AVFrame *frame, float *out) {
    int channels = frame->ch_layout.nb_channels, samples = frame->nb_samples;
    int is_planar = av_sample_fmt_is_planar(frame->format);
    switch (av_get_packed_sample_fmt(frame->format)) {
    case AV_SAMPLE_FMT_U8: CONVERT(uint8_t, (v - 128) / 128.0f);
    case AV_SAMPLE_FMT_S16: CONVERT(int16_t, v / 32768.0f);
    case AV_SAMPLE_FMT_S32: CONVERT(int32_t, v / 2147483648.0f);
    case AV_SAMPLE_FMT_S64: CONVERT(int64_t, v / 9223372036854775808.0f);
    case AV_SAMPLE_FMT_FLT: CONVERT(float, v);
    case AV_SAMPLE_FMT_DBL: CONVERT(double, (float)v);
    default: return PD_ERROR;
    }
}
