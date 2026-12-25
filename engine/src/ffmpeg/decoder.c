// Decoding of a stream on the graphics card or on the processor, and of a picture together with its transparency.
#include "inside.h"

#include <libavutil/intreadwrite.h>
#include <stdio.h>
#include <string.h>

// ---- opening

// A decoder that is not open yet, NULL without a codec.
static AVCodecContext *prepare(const AVStream *stream, const AVCodec *codec) {
    if (!codec)
        return NULL;
    AVCodecContext *context = avcodec_alloc_context3(codec);
    avcodec_parameters_to_context(context, stream->codecpar);
    context->pkt_timebase = stream->time_base;
    return context;
}

AVCodecContext *pd_open_codec(const AVStream *stream) {
    AVCodecContext *context = prepare(stream, avcodec_find_decoder(stream->codecpar->codec_id));
    if (context && avcodec_open2(context, NULL, NULL) < 0)
        avcodec_free_context(&context);
    return context;
}

static int is_worth_card(const AVCodecParameters *parameters, int smallest) {
    enum AVCodecID codec = parameters->codec_id;
    return (int64_t)parameters->width * parameters->height >= smallest &&
           (codec == AV_CODEC_ID_H264 || codec == AV_CODEC_ID_HEVC || codec == AV_CODEC_ID_VP9 ||
            codec == AV_CODEC_ID_AV1);
}

static enum AVPixelFormat choose_card(AVCodecContext *context, const enum AVPixelFormat *formats) {
    (void)context;
    while (*formats != AV_PIX_FMT_NONE && *formats != AV_PIX_FMT_VULKAN)
        formats++;
    return *formats;
}

static AVCodecContext *open_on_card(const AVStream *stream, const PdCard *card) {
    // The decoder that is preferred for AV1 knows nothing about cards.
    const AVCodec *codec = stream->codecpar->codec_id == AV_CODEC_ID_AV1
                               ? avcodec_find_decoder_by_name("av1")
                               : avcodec_find_decoder(stream->codecpar->codec_id);
    AVCodecContext *context = prepare(stream, codec);
    if (!context)
        return NULL;
    context->thread_count = 1;
    context->hw_device_ctx = av_buffer_ref(pd_card_context(card));
    context->get_format = choose_card;
    if (avcodec_open2(context, NULL, NULL) < 0)
        avcodec_free_context(&context);
    return context;
}

static AVCodecContext *open_on_processor(const AVStream *stream, char **error) {
    AVCodecContext *context = prepare(stream, avcodec_find_decoder(stream->codecpar->codec_id));
    if (!context) {
        char returned[128];
        snprintf(returned, sizeof(returned), "NULL for %s", avcodec_get_name(stream->codecpar->codec_id));
        pd_fail(error, "avcodec_find_decoder", returned);
        return NULL;
    }
    context->thread_count = 0;
    int code = avcodec_open2(context, NULL, NULL);
    if (code < 0) {
        pd_fail_with_code(error, "avcodec_open2", code);
        avcodec_free_context(&context);
    }
    return context;
}

static int has_alpha_in_packets(const AVStream *stream) {
    enum AVCodecID codec = stream->codecpar->codec_id;
    return (codec == AV_CODEC_ID_VP8 || codec == AV_CODEC_ID_VP9) &&
           av_dict_get(stream->metadata, "alpha_mode", NULL, 0);
}

PdDecoder *pd_decoder_open(PdInput *input, int kind, const PdCard *card, int smallest, char **error) {
    pd_listen();
    // The file may have been changed since it was looked at.
    if (input->streams[kind] < 0) {
        pd_fail(error, "avformat_find_stream_info", "nothing of this kind is there");
        return NULL;
    }
    AVStream *stream = input->format->streams[input->streams[kind]], *alpha = NULL;
    int alpha_stream = kind == PD_PICTURES ? input->alpha : -1;
    if (alpha_stream >= 0)
        alpha = input->format->streams[alpha_stream];
    else if (kind == PD_PICTURES && has_alpha_in_packets(stream))
        alpha = stream;
    AVCodecContext *context = NULL;
    if (card && kind == PD_PICTURES && !alpha && is_worth_card(stream->codecpar, smallest))
        context = open_on_card(stream, card);
    if (!context && !(context = open_on_processor(stream, error)))
        return NULL;
    PdDecoder *decoder = av_mallocz(sizeof(*decoder));
    decoder->context = context;
    decoder->time_base = stream->time_base;
    decoder->pixel_aspect = av_guess_sample_aspect_ratio(input->format, stream, NULL);
    decoder->start = input->start;
    decoder->alpha_stream = alpha_stream;
    if (alpha && (decoder->alpha = pd_open_codec(alpha))) {
        decoder->alpha_time_base = alpha->time_base;
        decoder->frames = av_fifo_alloc2(8, sizeof(AVFrame *), AV_FIFO_FLAG_AUTO_GROW);
        decoder->alphas = av_fifo_alloc2(8, sizeof(AVFrame *), AV_FIFO_FLAG_AUTO_GROW);
    }
    pd_stop_listening();
    return decoder;
}

static void forget(AVFifo *frames) {
    AVFrame *frame;
    while (av_fifo_read(frames, &frame, 1) >= 0)
        av_frame_free(&frame);
}

void pd_decoder_close(PdDecoder *decoder) {
    if (decoder->alpha) {
        forget(decoder->frames);
        forget(decoder->alphas);
        av_fifo_freep2(&decoder->frames);
        av_fifo_freep2(&decoder->alphas);
        avcodec_free_context(&decoder->alpha);
    }
    avcodec_free_context(&decoder->context);
    av_free(decoder);
}

int pd_decoder_is_on_card(const PdDecoder *decoder) { return !!decoder->context->hw_device_ctx; }

// ---- decoding a picture together with its transparency

// Sends a packet and takes everything that comes out.
static int decode_into(AVFifo *frames, AVCodecContext *context, const AVPacket *packet) {
    int code = avcodec_send_packet(context, packet);
    int result = code < 0 && code != AVERROR_EOF ? PD_ERROR : PD_OK;
    for (;;) {
        AVFrame *frame = av_frame_alloc();
        code = avcodec_receive_frame(context, frame);
        if (code < 0) {
            av_frame_free(&frame);
            return code == AVERROR(EAGAIN) || code == AVERROR_EOF ? result : PD_ERROR;
        }
        av_fifo_write(frames, &frame, 1);
    }
}

// The packet of the transparency that WebM keeps next to the one of the picture.
static AVPacket *alpha_packet(const AVPacket *packet) {
    size_t size;
    const uint8_t *data = av_packet_get_side_data(packet, AV_PKT_DATA_MATROSKA_BLOCKADDITIONAL, &size);
    if (!data || size <= 8 || AV_RB64(data) != 1)
        return NULL;
    AVPacket *alpha = av_packet_alloc();
    if (av_new_packet(alpha, size - 8) < 0) {
        av_packet_free(&alpha);
        return NULL;
    }
    memcpy(alpha->data, data + 8, size - 8);
    alpha->pts = packet->pts;
    alpha->dts = packet->dts;
    alpha->duration = packet->duration;
    alpha->flags = packet->flags;
    return alpha;
}

static int send_both(PdDecoder *decoder, const AVPacket *packet) {
    if (packet && packet->stream_index == decoder->alpha_stream)
        return decode_into(decoder->alphas, decoder->alpha, packet);
    decoder->has_ended = !packet;
    int alpha = PD_OK;
    AVPacket *beside = packet && decoder->alpha_stream < 0 ? alpha_packet(packet) : NULL;
    if (beside || !packet)
        alpha = decode_into(decoder->alphas, decoder->alpha, beside);
    av_packet_free(&beside);
    int picture = decode_into(decoder->frames, decoder->context, packet);
    return picture == PD_OK ? alpha : picture;
}

static int receive_both(PdDecoder *decoder, AVFrame **out, AVFrame **out_alpha) {
    AVFrame *frame, *alpha;
    if (av_fifo_peek(decoder->frames, &frame, 1, 0) < 0)
        return decoder->has_ended ? PD_END : PD_NONE;
    for (;;) {
        if (av_fifo_peek(decoder->alphas, &alpha, 1, 0) < 0) {
            // In a stream of its own it may still come.
            if (decoder->alpha_stream >= 0 && !decoder->has_ended)
                return PD_NONE;
            alpha = NULL;
            break;
        }
        int order = av_compare_ts(alpha->pts, decoder->alpha_time_base, frame->pts, decoder->time_base);
        if (order > 0) {
            alpha = NULL;
            break;
        }
        av_fifo_drain2(decoder->alphas, 1);
        if (!order)
            break;
        av_frame_free(&alpha);
    }
    av_fifo_drain2(decoder->frames, 1);
    *out = frame;
    *out_alpha = alpha;
    return PD_OK;
}

// ---- decoding

int pd_decoder_send(PdDecoder *decoder, const AVPacket *packet) {
    if (decoder->alpha)
        return send_both(decoder, packet);
    int code = avcodec_send_packet(decoder->context, packet);
    return code < 0 && code != AVERROR_EOF ? PD_ERROR : PD_OK;
}

int pd_decoder_receive(PdDecoder *decoder, AVFrame **out, AVFrame **out_alpha) {
    *out_alpha = NULL;
    if (decoder->alpha)
        return receive_both(decoder, out, out_alpha);
    AVFrame *frame = av_frame_alloc();
    int code = avcodec_receive_frame(decoder->context, frame);
    if (code >= 0) {
        *out = frame;
        return PD_OK;
    }
    av_frame_free(&frame);
    return code == AVERROR(EAGAIN) ? PD_NONE : code == AVERROR_EOF ? PD_END : PD_ERROR;
}

void pd_decoder_flush(PdDecoder *decoder) {
    avcodec_flush_buffers(decoder->context);
    if (decoder->alpha) {
        avcodec_flush_buffers(decoder->alpha);
        forget(decoder->frames);
        forget(decoder->alphas);
        decoder->has_ended = 0;
    }
}

void pd_decoder_leave_out(PdDecoder *decoder, int leave_out) {
    decoder->context->skip_frame = leave_out ? AVDISCARD_NONREF : AVDISCARD_DEFAULT;
    if (decoder->alpha)
        decoder->alpha->skip_frame = decoder->context->skip_frame;
}

void pd_frame_free(AVFrame *frame) { av_frame_free(&frame); }
