// The image of a HEIF file (HEIC, AVIF): one stream of one packet, or a grid of such streams, and maybe another one or
// another grid with its transparency.
#include "inside.h"

#include <libavutil/imgutils.h>
#include <libavutil/pixdesc.h>
#include <string.h>

// What the file shows first, a stream or a group, NULL if nothing.
const void *pd_heif_picture(const AVFormatContext *format) {
    for (unsigned i = 0; i < format->nb_stream_groups; i++) {
        const AVStreamGroup *group = format->stream_groups[i];
        if (group->type == AV_STREAM_GROUP_PARAMS_TILE_GRID && group->disposition & AV_DISPOSITION_DEFAULT)
            return group;
    }
    for (unsigned i = 0; i < format->nb_streams; i++)
        if (format->streams[i]->disposition & AV_DISPOSITION_DEFAULT)
            return format->streams[i];
    return NULL;
}

static const void *picture_of(const AVStreamGroupEntry *entry) {
    if (entry->type == AV_STREAM_GROUP_ENTRY_STREAM_GROUP)
        return entry->stream_group;
    return entry->stream;
}

static const void *alpha_of(const AVFormatContext *format, const void *picture) {
    for (unsigned i = 0; i < format->nb_stream_groups; i++) {
        const AVStreamGroup *group = format->stream_groups[i];
        if (group->type != AV_STREAM_GROUP_PARAMS_ALPHA || group->nb_entries != 2)
            continue;
        unsigned alpha = group->params.layered_video->el_index;
        if (alpha < 2 && picture_of(group->entries[1 - alpha]) == picture)
            return picture_of(group->entries[alpha]);
    }
    return NULL;
}

// NULL when it is a single stream.
static const AVStreamGroup *as_grid(const AVFormatContext *format, const void *picture) {
    for (unsigned i = 0; i < format->nb_stream_groups; i++)
        if (format->stream_groups[i] == picture)
            return picture;
    return NULL;
}

static int count_tiles(const AVFormatContext *format, const void *picture) {
    const AVStreamGroup *grid = as_grid(format, picture);
    return grid ? (int)grid->params.tile_grid->nb_tiles : 1;
}

const AVStream *pd_heif_tile(const AVFormatContext *format, const void *picture, int index) {
    const AVStreamGroup *grid = as_grid(format, picture);
    return grid ? grid->entries[grid->params.tile_grid->offsets[index].idx]->stream : picture;
}

static int create_canvas(AVFrame **out, const AVFrame *tile, const AVStreamGroupTileGrid *grid) {
    AVFrame *canvas = *out = av_frame_alloc();
    canvas->format = tile->format;
    canvas->width = grid->coded_width;
    canvas->height = grid->coded_height;
    int code = av_frame_get_buffer(canvas, 0);
    if (code < 0 || (code = av_frame_copy_props(canvas, tile)) < 0)
        return code;
    ptrdiff_t rows[4];
    for (int p = 0; p < 4; p++)
        rows[p] = canvas->linesize[p];
    return av_image_fill_black(canvas->data, rows, canvas->format, tile->color_range, canvas->width, canvas->height);
}

static int place_tile(AVFrame *canvas, const AVFrame *tile, int x, int y) {
    const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(tile->format);
    int width = FFMIN(tile->width, canvas->width - x), height = FFMIN(tile->height, canvas->height - y);
    if (tile->format != canvas->format || x < 0 || y < 0 || width <= 0 || height <= 0)
        return AVERROR_INVALIDDATA;
    uint8_t *to[4] = {0};
    int steps[4];
    av_image_fill_max_pixsteps(steps, NULL, format);
    for (int p = 0; p < 4 && canvas->data[p]; p++) {
        int is_chroma = p == 1 || p == 2;
        to[p] = canvas->data[p] + (ptrdiff_t)(y >> (is_chroma ? format->log2_chroma_h : 0)) * canvas->linesize[p] +
                (x >> (is_chroma ? format->log2_chroma_w : 0)) * steps[p];
    }
    av_image_copy(to, canvas->linesize, (const uint8_t **)tile->data, tile->linesize, tile->format, width, height);
    return 0;
}

static int are_coded_alike(const AVCodecParameters *a, const AVCodecParameters *b) {
    return a->codec_id == b->codec_id && a->extradata_size == b->extradata_size &&
           (!a->extradata_size || !memcmp(a->extradata, b->extradata, a->extradata_size));
}

typedef struct {
    const AVFormatContext *format;
    AVPacket *const *packets; // of each stream
    const void *picture;
    AVFrame *canvas;
    const char *failed;
} Work;

// Decodes the tiles from `from` to `to`, which are coded alike, with one decoder, which takes several at a time.
static int decode_tiles(Work *work, int from, int to) {
    const AVStreamGroup *grid = as_grid(work->format, work->picture);
    const AVCodecParameters *parameters = pd_heif_tile(work->format, work->picture, from)->codecpar;
    const AVCodec *codec = avcodec_find_decoder(parameters->codec_id);
    work->failed = "avcodec_find_decoder";
    if (!codec)
        return AVERROR_DECODER_NOT_FOUND;
    AVCodecContext *context = avcodec_alloc_context3(codec);
    avcodec_parameters_to_context(context, parameters);
    context->thread_count = 0;
    work->failed = "avcodec_open2";
    int code = avcodec_open2(context, codec, NULL);
    AVFrame *frame = av_frame_alloc();
    for (int done = from, sent = from; code >= 0 && done < to;) {
        work->failed = "avcodec_receive_frame";
        code = avcodec_receive_frame(context, frame);
        if (code == AVERROR(EAGAIN) && sent <= to) {
            const AVStream *tile = sent < to ? pd_heif_tile(work->format, work->picture, sent) : NULL;
            const AVPacket *packet = tile ? work->packets[tile->index] : NULL;
            work->failed = "avcodec_send_packet";
            code = tile && !packet ? AVERROR_INVALIDDATA : avcodec_send_packet(context, packet);
            sent++;
        } else if (code >= 0) {
            work->failed = "av_image_copy";
            if (!grid) {
                work->canvas = av_frame_clone(frame);
            } else if (work->canvas || (code = create_canvas(&work->canvas, frame, grid->params.tile_grid)) >= 0) {
                const AVStreamGroupTileGrid *tiles = grid->params.tile_grid;
                code = place_tile(work->canvas, frame, tiles->offsets[done].horizontal, tiles->offsets[done].vertical);
            }
            av_frame_unref(frame);
            done++;
        }
    }
    av_frame_free(&frame);
    avcodec_free_context(&context);
    return code;
}

static AVFrame *decode_picture(const AVFormatContext *format, AVPacket *const *packets, const void *picture,
                               char **error) {
    Work work = {format, packets, picture, NULL, NULL};
    int count = count_tiles(format, picture), code = 0;
    for (int from = 0, to; from < count && code >= 0; from = to) {
        const AVCodecParameters *first = pd_heif_tile(format, picture, from)->codecpar;
        for (to = from + 1; to < count && are_coded_alike(pd_heif_tile(format, picture, to)->codecpar, first);)
            to++;
        code = decode_tiles(&work, from, to);
    }
    if (code < 0) {
        av_frame_free(&work.canvas);
        pd_fail_with_code(error, work.failed, code);
        return NULL;
    }
    AVFrame *canvas = work.canvas;
    const AVStreamGroup *group = as_grid(format, picture);
    if (group) {
        const AVStreamGroupTileGrid *grid = group->params.tile_grid;
        canvas->crop_left = grid->horizontal_offset;
        canvas->crop_top = grid->vertical_offset;
        canvas->crop_right = grid->coded_width - grid->horizontal_offset - grid->width;
        canvas->crop_bottom = grid->coded_height - grid->vertical_offset - grid->height;
        av_frame_apply_cropping(canvas, AV_FRAME_CROP_UNALIGNED);
    }
    // Only the turn of the container counts: EXIF repeats it, and what is in a tile is not for the whole.
    av_frame_remove_side_data(canvas, AV_FRAME_DATA_DISPLAYMATRIX);
    const AVCodecParameters *parameters = pd_heif_tile(format, picture, 0)->codecpar;
    const AVPacketSideData *matrix = av_packet_side_data_get(
        group ? group->coded_side_data : parameters->coded_side_data,
        group ? group->nb_coded_side_data : parameters->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
    AVFrameSideData *turn = matrix ? av_frame_new_side_data(canvas, AV_FRAME_DATA_DISPLAYMATRIX, matrix->size) : NULL;
    if (turn)
        memcpy(turn->data, matrix->data, matrix->size);
    return canvas;
}

static void want_tiles(const AVFormatContext *format, const void *picture) {
    for (int i = 0; picture && i < count_tiles(format, picture); i++)
        format->streams[pd_heif_tile(format, picture, i)->index]->discard = AVDISCARD_DEFAULT;
}

int pd_heif_decode(PdInput *input, AVFrame **out, AVFrame **out_alpha, char **error) {
    pd_listen();
    AVFormatContext *format = input->format;
    *out = *out_alpha = NULL;
    const void *picture = pd_heif_picture(format);
    if (!picture) {
        pd_fail_with_code(error, "av_find_best_stream", AVERROR_STREAM_NOT_FOUND);
        return PD_ERROR;
    }
    const void *alpha = alpha_of(format, picture);
    for (unsigned i = 0; i < format->nb_streams; i++)
        format->streams[i]->discard = AVDISCARD_ALL;
    want_tiles(format, picture);
    want_tiles(format, alpha);
    AVPacket **packets = av_calloc(format->nb_streams, sizeof(*packets)), *packet = av_packet_alloc();
    while (av_read_frame(format, packet) >= 0) {
        if (!packets[packet->stream_index])
            packets[packet->stream_index] = av_packet_clone(packet);
        av_packet_unref(packet);
    }
    av_packet_free(&packet);
    *out = decode_picture(format, packets, picture, error);
    if (*out && alpha && !(*out_alpha = decode_picture(format, packets, alpha, error)))
        av_frame_free(out);
    for (unsigned i = 0; i < format->nb_streams; i++)
        av_packet_free(&packets[i]);
    av_free(packets);
    if (!*out)
        return PD_ERROR;
    // The format says that this is what is meant when the file does not say it.
    if ((*out)->colorspace == AVCOL_SPC_UNSPECIFIED)
        (*out)->colorspace = AVCOL_SPC_SMPTE170M;
    pd_stop_listening();
    return PD_OK;
}
