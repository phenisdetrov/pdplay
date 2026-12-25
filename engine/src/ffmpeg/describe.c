// What a file says about itself and its streams.
#include "inside.h"

#include <libavutil/pixdesc.h>
#include <stdio.h>
#include <string.h>

const char *pd_format_name(const PdInput *input, int is_long) {
    const AVInputFormat *format = input->format->iformat;
    return is_long && format->long_name ? format->long_name : format->name;
}

// Of a display matrix, only what turns and mirrors.
void pd_read_turn(const int32_t *matrix, float *out) {
    static const int places[4] = {0, 3, 1, 4};
    for (int i = 0; i < 4; i++)
        out[i] = matrix[places[i]] / 65536.0f;
}

void pd_turn_of(const AVPacketSideData *data, int count, float *out) {
    const AVPacketSideData *matrix = av_packet_side_data_get(data, count, AV_PKT_DATA_DISPLAYMATRIX);
    if (matrix && matrix->size >= 9 * sizeof(int32_t))
        pd_read_turn((const int32_t *)matrix->data, out);
}

static int is_part_of_grid(const AVFormatContext *format, const AVStream *stream) {
    for (unsigned i = 0; i < format->nb_stream_groups; i++) {
        const AVStreamGroup *group = format->stream_groups[i];
        for (unsigned k = 0; group->type == AV_STREAM_GROUP_PARAMS_TILE_GRID && k < group->nb_entries; k++)
            if (group->entries[k]->stream == stream)
                return 1;
    }
    return 0;
}

static int kind_of(enum AVMediaType type) {
    switch (type) {
    case AVMEDIA_TYPE_VIDEO: return PD_IN_VIDEO;
    case AVMEDIA_TYPE_AUDIO: return PD_IN_AUDIO;
    case AVMEDIA_TYPE_SUBTITLE: return PD_IN_SUBTITLES;
    case AVMEDIA_TYPE_ATTACHMENT: return PD_IN_ATTACHMENT;
    default: return PD_IN_DATA;
    }
}

void pd_color_names(int primaries, int transfer, const char **primaries_name, const char **transfer_name) {
    *primaries_name = primaries == AVCOL_PRI_UNSPECIFIED ? NULL : av_color_primaries_name(primaries);
    *transfer_name = transfer == AVCOL_TRC_UNSPECIFIED ? NULL : av_color_transfer_name(transfer);
}

typedef struct {
    int profile, pixels, matrix, primaries, transfer;
} Coding;

// An AV1 image has this in the header of the file, where dav1d does not look.
static void read_av1_header(const AVCodecParameters *parameters, Coding *coding) {
    const uint8_t *header = parameters->extradata;
    if (parameters->codec_id != AV_CODEC_ID_AV1 || parameters->extradata_size < 4 || header[0] != 0x81)
        return;
    int depth = header[2] & 0x40 ? header[2] & 0x20 ? 12 : 10 : 8;
    const char *kind = header[2] & 0x10 ? "gray" : !(header[2] & 8) ? "yuv444p" : header[2] & 4 ? "yuv420p" : "yuv422p";
    char name[32];
    snprintf(name, sizeof(name), depth == 8 ? "%s" : "%s%dle", kind, depth);
    coding->profile = header[1] >> 5;
    coding->pixels = av_get_pix_fmt(name);
}

static Coding coding_of(const AVStream *stream, int is_heif_image) {
    const AVCodecParameters *parameters = stream->codecpar;
    Coding coding = {parameters->profile, parameters->format, parameters->color_space, parameters->color_primaries,
                     parameters->color_trc};
    if (!is_heif_image)
        return coding;
    // Nothing of it has been decoded, but its decoder can tell from the headers.
    AVCodecContext *context = pd_open_codec(stream);
    if (context) {
        coding.profile = context->profile;
        coding.pixels = context->pix_fmt;
        if (coding.matrix == AVCOL_SPC_UNSPECIFIED)
            coding.matrix = context->colorspace;
        if (coding.primaries == AVCOL_PRI_UNSPECIFIED)
            coding.primaries = context->color_primaries;
        if (coding.transfer == AVCOL_TRC_UNSPECIFIED)
            coding.transfer = context->color_trc;
        avcodec_free_context(&context);
    }
    if (coding.pixels == AV_PIX_FMT_NONE)
        read_av1_header(parameters, &coding);
    return coding;
}

// The groups of streams go first, then the streams.
int pd_stream_describe(const PdInput *input, int index, PdStream *out) {
    AVFormatContext *format = input->format;
    int groups = format->nb_stream_groups;
    if (index >= groups + (int)format->nb_streams)
        return PD_END;
    const AVStreamGroup *grid = index < groups ? format->stream_groups[index] : NULL;
    if (grid ? grid->type != AV_STREAM_GROUP_PARAMS_TILE_GRID || !grid->params.tile_grid->nb_tiles
             : is_part_of_grid(format, format->streams[index - groups]))
        return PD_NONE;
    AVStream *stream = grid ? (AVStream *)pd_heif_tile(format, grid, 0) : format->streams[index - groups];
    if (!stream)
        return PD_NONE;
    const AVCodecParameters *parameters = stream->codecpar;
    int is_heif_image = input->streams[PD_PICTURES] < 0 && input->streams[PD_SOUND] < 0;
    int is_cover = pd_is_cover(stream);
    Coding coding = coding_of(stream, is_heif_image);
    memset(out, 0, sizeof(*out));
    out->kind = is_heif_image || is_cover ? PD_IN_IMAGE : kind_of(parameters->codec_type);
    const AVCodecDescriptor *codec = avcodec_descriptor_get(parameters->codec_id);
    if (codec) {
        out->codec = codec->name;
        out->codec_long = codec->long_name;
    }
    out->profile = avcodec_profile_name(parameters->codec_id, coding.profile);
    // This is how MPEG-1 and MPEG-2 say that it varies.
    int is_mpeg = parameters->codec_id == AV_CODEC_ID_MPEG1VIDEO || parameters->codec_id == AV_CODEC_ID_MPEG2VIDEO;
    out->bitrate = is_mpeg && parameters->bit_rate == 0x3ffff * 400 ? 0 : FFMAX(parameters->bit_rate, 0);
    if (is_cover) {
        out->cover = stream->attached_pic.data;
        out->cover_size = stream->attached_pic.size;
    }
    if (parameters->codec_type == AVMEDIA_TYPE_VIDEO) {
        const AVPacketSideData *data = grid ? grid->coded_side_data : parameters->coded_side_data;
        int count = grid ? grid->nb_coded_side_data : parameters->nb_coded_side_data;
        out->width = grid ? grid->params.tile_grid->width : parameters->width;
        out->height = grid ? grid->params.tile_grid->height : parameters->height;
        pd_turn_of(data, count, out->turn);
        AVRational rate = av_guess_frame_rate(format, stream, NULL);
        if (out->kind == PD_IN_VIDEO && rate.num > 0 && rate.den > 0)
            out->frame_rate = av_q2d(rate);
        const AVPixFmtDescriptor *pixels = av_pix_fmt_desc_get(coding.pixels);
        out->pixel_format = pixels ? pixels->name : NULL;
        if (coding.matrix != AVCOL_SPC_UNSPECIFIED && coding.matrix != AVCOL_SPC_RGB)
            out->matrix = av_color_space_name(coding.matrix);
        pd_color_names(coding.primaries, coding.transfer, &out->primaries, &out->transfer);
        const AVPacketSideData *icc = av_packet_side_data_get(data, count, AV_PKT_DATA_ICC_PROFILE);
        // A grid may leave it to its tiles.
        if (!icc)
            icc = av_packet_side_data_get(parameters->coded_side_data, parameters->nb_coded_side_data,
                                          AV_PKT_DATA_ICC_PROFILE);
        if (icc) {
            out->icc = icc->data;
            out->icc_size = icc->size;
        }
    }
    if (parameters->codec_type == AVMEDIA_TYPE_AUDIO) {
        out->sample_rate = parameters->sample_rate;
        if (parameters->ch_layout.nb_channels > 0)
            av_channel_layout_describe(&parameters->ch_layout, out->channels, sizeof(out->channels));
    }
    return PD_OK;
}

const void *pd_next_tag(const PdInput *input, int index, const void *previous, const char **name, const char **value) {
    const AVFormatContext *format = input->format;
    int groups = format->nb_stream_groups;
    const AVDictionary *tags = index < 0        ? format->metadata
                               : index < groups ? format->stream_groups[index]->metadata
                                                : format->streams[index - groups]->metadata;
    const AVDictionaryEntry *tag = av_dict_iterate(tags, previous);
    if (tag) {
        *name = tag->key;
        *value = tag->value;
    }
    return tag;
}
