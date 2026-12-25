// An open file: what of it is played, its packets one after another, and going to a place in it.
#include "inside.h"

#include <libavutil/bprint.h>
#include <libavutil/pixdesc.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

// ---- errors

static _Thread_local AVBPrint said;
static _Thread_local int is_listening;

static void hear(void *object, int level, const char *format, va_list arguments) {
    if (!is_listening || level > AV_LOG_ERROR)
        return;
    const AVClass *class = object ? *(const AVClass **)object : NULL;
    if (class)
        av_bprintf(&said, "[%s]\n", class->item_name(object));
    av_vbprintf(&said, format, arguments);
}

void pd_listen(void) {
    av_log_set_callback(hear);
    av_bprint_init(&said, 0, AV_BPRINT_SIZE_UNLIMITED);
    is_listening = 1;
}

void pd_stop_listening(void) {
    is_listening = 0;
    av_bprint_finalize(&said, NULL);
    memset(&said, 0, sizeof(said));
}

void pd_fail(char **error, const char *function, const char *returned) {
    AVBPrint text;
    av_bprint_init(&text, 0, AV_BPRINT_SIZE_UNLIMITED);
    av_bprintf(&text, "%s\n%s", function, returned);
    if (said.len)
        av_bprintf(&text, "\n%s", said.str);
    av_bprint_finalize(&text, error);
    pd_stop_listening();
}

void pd_fail_with_code(char **error, const char *function, int code) {
    char returned[AV_ERROR_MAX_STRING_SIZE];
    av_strerror(code, returned, sizeof(returned));
    pd_fail(error, function, returned);
}

void pd_error_free(char *error) { av_free(error); }

// ---- a part of a file that is read as a file of its own

typedef struct {
    AVIOContext *file;
    int64_t from, to;
} Part;

static int read_part(void *opaque, uint8_t *out, int size) {
    Part *part = opaque;
    int64_t left = part->to - avio_tell(part->file);
    int read = left > 0 ? avio_read_partial(part->file, out, FFMIN(size, left)) : 0;
    return read ? read : AVERROR_EOF;
}

static int64_t seek_part(void *opaque, int64_t offset, int whence) {
    Part *part = opaque;
    if (whence & AVSEEK_SIZE)
        return part->to - part->from;
    int64_t place = avio_seek(part->file, part->from + offset, SEEK_SET);
    return place < 0 ? place : place - part->from;
}

static AVIOContext *open_part(AVIOContext *file, int64_t from, int64_t to) {
    enum { BUFFER = 32768 };
    Part *part = av_malloc(sizeof(*part));
    *part = (Part){file, from, to};
    avio_seek(file, from, SEEK_SET);
    return avio_alloc_context(av_malloc(BUFFER), BUFFER, 0, part, read_part, NULL, seek_part);
}

static void close_file(AVIOContext *file) {
    if (file->read_packet != read_part) {
        avio_closep(&file);
        return;
    }
    Part *part = file->opaque;
    avio_closep(&part->file);
    av_free(part);
    av_freep(&file->buffer);
    avio_context_free(&file);
}

static void close_format(AVFormatContext *format) {
    AVIOContext *file = format->pb;
    avformat_close_input(&format);
    close_file(file);
}

// ---- which streams are played

int pd_is_cover(const AVStream *stream) { return !!(stream->disposition & AV_DISPOSITION_ATTACHED_PIC); }

static int choose_stream(AVFormatContext *format, enum AVMediaType type) {
    int best = av_find_best_stream(format, type, -1, -1, NULL, 0);
    if (best >= 0 && !pd_is_cover(format->streams[best]))
        return best;
    for (unsigned i = 0; i < format->nb_streams; i++)
        if (format->streams[i]->codecpar->codec_type == type && !pd_is_cover(format->streams[i]))
            return i;
    return -1;
}

static int is_heif(const AVFormatContext *format) {
    static const char *const brands[] = {"avif", "avis", "heic", "heix", "heim", "heis",
                                         "hevc", "hevx", "mif1", "mif2", "msf1"};
    const AVDictionaryEntry *brand = av_dict_get(format->metadata, "major_brand", NULL, 0);
    for (size_t i = 0; brand && i < FF_ARRAY_ELEMS(brands); i++)
        if (!strcmp(brand->value, brands[i]))
            return 1;
    return 0;
}

// Of a HEIF file: an animation is a track, which has a handler, an image is not.
static int is_track(const AVStream *stream) { return !!av_dict_get(stream->metadata, "handler_name", NULL, 0); }

static int count_tracks(const AVFormatContext *format) {
    int count = 0;
    for (unsigned i = 0; i < format->nb_streams; i++)
        count += is_track(format->streams[i]);
    return count;
}

// The track with the transparency of this one in an animated HEIF file: gray, and as long.
static int alpha_track(const AVFormatContext *format, int pictures) {
    for (unsigned i = pictures + 1; i < format->nb_streams; i++) {
        const AVStream *stream = format->streams[i];
        const AVPixFmtDescriptor *pixels = av_pix_fmt_desc_get(stream->codecpar->format);
        if (stream->codecpar->codec_type == AVMEDIA_TYPE_VIDEO && is_track(stream) && pixels &&
            pixels->nb_components == 1 && stream->nb_frames == format->streams[pictures]->nb_frames)
            return i;
    }
    return -1;
}

// ---- opening

// ffmpeg guesses by the content alone, and by chance a program can look a little like sound. A guess that ffmpeg
// itself does not trust counts only when the file also starts as such files do.
static int is_chance(const AVFormatContext *format) {
    static const struct {
        const char *format;
        int length;
        uint8_t start[3], mask[3];
    } marks[] = {
        {"mp3", 3, {'I', 'D', '3'}, {255, 255, 255}}, {"mp3", 2, {0xff, 0xe0}, {0xff, 0xe0}},
        {"ac3", 2, {0x0b, 0x77}, {255, 255}},         {"eac3", 2, {0x0b, 0x77}, {255, 255}},
        {"mpegts", 1, {0x47}, {255}},                 {"mpeg", 3, {0, 0, 1}, {255, 255, 255}},
        {"mpegvideo", 3, {0, 0, 1}, {255, 255, 255}},
    };
    const char *name = format->iformat->name;
    // Of all that it trusts, only this one is found in programs.
    if (format->probe_score > AVPROBE_SCORE_RETRY && strcmp(name, "mpegvideo"))
        return 0;
    uint8_t start[3] = {0};
    int64_t position = avio_tell(format->pb);
    if (avio_seek(format->pb, 0, SEEK_SET) < 0 || avio_read(format->pb, start, 3) < 3 ||
        avio_seek(format->pb, position, SEEK_SET) < 0)
        return 1;
    for (size_t i = 0; i < FF_ARRAY_ELEMS(marks); i++) {
        int is_same = !strcmp(name, marks[i].format);
        for (int k = 0; k < marks[i].length; k++)
            is_same &= (start[k] & marks[i].mask[k]) == marks[i].start[k];
        if (is_same)
            return 0;
    }
    return 1;
}

// Whether the duration that ffmpeg gives counts from 0 and not from the first moment.
static int counts_from_0(const PdInput *input) {
    const char *name = input->format->iformat->name;
    int sound = input->streams[PD_SOUND];
    return !strcmp(name, "matroska,webm") || !strcmp(name, "asf") ||
           (!strcmp(name, "ogg") && sound >= 0 &&
            input->format->streams[sound]->codecpar->codec_id == AV_CODEC_ID_OPUS);
}

// How long what is played lasts.
static double duration_of(const PdInput *input, double start) {
    if (input->format->duration <= 0)
        return -1;
    double duration = input->format->duration / (double)AV_TIME_BASE;
    if (!counts_from_0(input))
        return duration;
    if (start > 0)
        return duration > start ? duration - start : duration;
    // Subtitles may go on after the end. Only the tags of a Matroska tell how long each stream is.
    double longest = 0;
    for (int kind = PD_PICTURES; kind <= PD_SOUND; kind++) {
        if (input->streams[kind] < 0)
            continue;
        const AVDictionaryEntry *tag =
            av_dict_get(input->format->streams[input->streams[kind]]->metadata, "DURATION", NULL, 0);
        int hours, minutes;
        double seconds;
        if (!tag || sscanf(tag->value, "%d:%d:%lf", &hours, &minutes, &seconds) != 3)
            return duration;
        longest = fmax(longest, hours * 3600.0 + minutes * 60.0 + seconds);
    }
    return longest > 0 ? fmin(duration, longest) : duration;
}

static int is_stopped(void *stop) { return atomic_load((atomic_int *)stop); }

static AVFormatContext *open_format(const char *path, int64_t from, int64_t to, atomic_int *stop, char **error) {
    // Looking for the next piece in a damaged file may take minutes.
    AVIOInterruptCB interrupt = {is_stopped, stop};
    // Otherwise the start of a name like `12:30.mp4` would be a protocol.
    char *url = av_asprintf("file:%s", path);
    AVIOContext *file = NULL;
    int code = avio_open2(&file, url, AVIO_FLAG_READ, &interrupt, NULL);
    av_free(url);
    if (code < 0) {
        pd_fail_with_code(error, "avio_open2", code);
        return NULL;
    }
    if (to > 0)
        file = open_part(file, from, to);
    AVFormatContext *format = avformat_alloc_context();
    format->pb = file;
    // Without the name ffmpeg has only the content to go by.
    code = avformat_open_input(&format, "", NULL, NULL);
    if (code < 0) {
        pd_fail_with_code(error, "avformat_open_input", code);
        close_file(file);
        return NULL;
    }
    if (is_chance(format)) {
        pd_fail_with_code(error, "avformat_open_input", AVERROR_INVALIDDATA);
        close_format(format);
        return NULL;
    }
    return format;
}

// Some decoders tell the format of the pixels only after a whole picture, which takes long when it is large. Nothing
// but a description needs it, so for playing these leave the picture out.
static int find_streams(AVFormatContext *format, int is_thorough) {
    unsigned count = format->nb_streams;
    AVDictionary **options = av_calloc(count + 1, sizeof(*options));
    // Only the container can tell the time of decoding instead of the decoder.
    int tells_time = !strncmp(format->iformat->name, "mov,", 4);
    for (unsigned i = 0; i < count && !is_thorough; i++) {
        enum AVCodecID codec = format->streams[i]->codecpar->codec_id;
        if (codec == AV_CODEC_ID_H264 && tells_time)
            av_dict_set(&options[i], "skip_frame", "all", 0);
        if (codec == AV_CODEC_ID_VP9)
            av_dict_set(&options[i], "codec_whitelist", "none", 0);
    }
    int code = avformat_find_stream_info(format, options);
    for (unsigned i = 0; i < count; i++)
        av_dict_free(&options[i]);
    av_free(options);
    return code;
}

PdInput *pd_input_open(const char *path, int64_t from, int64_t to, double shift, int is_thorough, atomic_int *stop,
                       PdInfo *info, char **error) {
    pd_listen();
    AVFormatContext *format = open_format(path, from, to, stop, error);
    if (!format)
        return NULL;
    memset(info, 0, sizeof(*info));
    int heif = is_heif(format), tracks = heif ? count_tracks(format) : 0;
    PdInput *input = av_mallocz(sizeof(*input));
    input->format = format;
    input->streams[PD_PICTURES] = input->streams[PD_SOUND] = input->alpha = -1;
    if (heif && !tracks && (format->nb_streams || format->nb_stream_groups)) {
        info->duration = -1;
        info->is_heif_image = 1;
        pd_stop_listening();
        return input;
    }
    // The image next to the tracks stands for the animation where only an image can be shown.
    for (unsigned i = 0; tracks && i < format->nb_streams; i++)
        if (!is_track(format->streams[i]))
            format->streams[i]->disposition |= AV_DISPOSITION_ATTACHED_PIC;
    int code = find_streams(format, is_thorough);
    if (code < 0) {
        pd_fail_with_code(error, "avformat_find_stream_info", code);
        pd_input_close(input);
        return NULL;
    }
    int pictures = input->streams[PD_PICTURES] = choose_stream(format, AVMEDIA_TYPE_VIDEO);
    int sound = input->streams[PD_SOUND] = choose_stream(format, AVMEDIA_TYPE_AUDIO);
    if (pictures < 0 && sound < 0) {
        pd_fail_with_code(error, "av_find_best_stream", AVERROR_STREAM_NOT_FOUND);
        pd_input_close(input);
        return NULL;
    }
    for (unsigned i = 0; i < format->nb_streams; i++)
        if (pd_is_cover(format->streams[i]))
            format->streams[i]->discard = AVDISCARD_ALL;
    double start = format->start_time == AV_NOPTS_VALUE ? 0 : format->start_time / (double)AV_TIME_BASE;
    input->start = start - shift;
    info->duration = duration_of(input, start);
    if (pictures >= 0) {
        info->has_pictures = 1;
        AVRational rate = av_guess_frame_rate(format, format->streams[pictures], NULL);
        info->picture_duration = rate.num > 0 ? av_q2d(av_inv_q(rate)) : 0;
        input->alpha = tracks ? alpha_track(format, pictures) : -1;
    }
    if (sound >= 0) {
        const AVCodecParameters *parameters = format->streams[sound]->codecpar;
        info->has_sound = 1;
        info->sample_rate = parameters->sample_rate;
        info->channels = parameters->ch_layout.nb_channels;
    }
    pd_stop_listening();
    return input;
}

void pd_input_close(PdInput *input) {
    close_format(input->format);
    av_free(input);
}

static int has_decoder(const AVStream *stream) { return !!avcodec_find_decoder(stream->codecpar->codec_id); }

int pd_input_has_decoders(const PdInput *input) {
    AVFormatContext *format = input->format;
    // To ffmpeg every text that starts with `#define` is an XBM image, but it finds no size in it.
    if (!strcmp(format->iformat->name, "xbm_pipe") && format->streams[0]->codecpar->width <= 0)
        return 0;
    if (input->streams[PD_PICTURES] < 0 && input->streams[PD_SOUND] < 0) {
        const void *picture = pd_heif_picture(format);
        return picture && has_decoder(pd_heif_tile(format, picture, 0));
    }
    for (int kind = PD_PICTURES; kind <= PD_SOUND; kind++)
        if (input->streams[kind] >= 0 && !has_decoder(format->streams[input->streams[kind]]))
            return 0;
    return 1;
}

// ---- reading

static int kind_of(const PdInput *input, int stream) {
    if (stream == input->streams[PD_SOUND])
        return PD_SOUND;
    return stream == input->streams[PD_PICTURES] || stream == input->alpha ? PD_PICTURES : PD_OTHER;
}

int pd_input_read(PdInput *input, AVPacket **out, PdPacket *info, char **error) {
    AVPacket *packet = av_packet_alloc();
    int code;
    do {
        av_packet_unref(packet);
        // It says EAGAIN when it has passed over something damaged. A cover comes with the first packets, whatever is
        // to be discarded.
    } while ((code = av_read_frame(input->format, packet)) == AVERROR(EAGAIN) ||
             (code >= 0 && pd_is_cover(input->format->streams[packet->stream_index])));
    if (code < 0) {
        av_packet_free(&packet);
        if (code == AVERROR_EOF)
            return PD_END;
        pd_fail_with_code(error, "av_read_frame", code);
        return PD_ERROR;
    }
    AVStream *stream = input->format->streams[packet->stream_index];
    if (packet->stream_index == input->streams[PD_PICTURES] && packet->flags & AV_PKT_FLAG_KEY &&
        packet->pts != AV_NOPTS_VALUE) {
        // Some formats list them by the time of decoding.
        const AVIndexEntry *listed = avformat_index_get_entry_from_timestamp(stream, packet->dts, AVSEEK_FLAG_BACKWARD);
        input->delay = listed && listed->timestamp == packet->dts ? packet->pts - packet->dts : 0;
    }
    double base = av_q2d(stream->time_base);
    int64_t time = packet->dts == AV_NOPTS_VALUE ? packet->pts : packet->dts;
    *info = (PdPacket){
        .time = time == AV_NOPTS_VALUE ? NAN : time * base - input->start,
        .pts = packet->pts == AV_NOPTS_VALUE ? NAN : packet->pts * base - input->start,
        .duration = packet->duration * base,
        .place = packet->pos,
        .stream = packet->stream_index,
        .kind = kind_of(input, packet->stream_index),
        .is_key = packet->flags & AV_PKT_FLAG_KEY && packet->stream_index != input->alpha,
        .size = packet->size,
    };
    *out = packet;
    return PD_OK;
}

// MPEG-TS and MPEG-PS have no list of keyframes. They are searched by the time of decoding, and ffmpeg takes whatever
// it meets on the way for a keyframe.
static int is_searched(const PdInput *input) {
    const char *name = input->format->iformat->name;
    return !strcmp(name, "mpegts") || !strcmp(name, "mpeg");
}

static int seek(const PdInput *input, double seconds) {
    AVFormatContext *format = input->format;
    int64_t target = llrint((seconds + input->start) * AV_TIME_BASE);
    int64_t first = format->start_time == AV_NOPTS_VALUE ? 0 : format->start_time;
    int is_first = target <= first;
    // The search leads past the first keyframe.
    if (is_first && is_searched(input))
        return av_seek_frame(format, -1, 0, AVSEEK_FLAG_BYTE);
    int code = avformat_seek_file(format, -1, INT64_MIN, target, target, 0);
    if (code < 0)
        code = av_seek_frame(format, -1, target, AVSEEK_FLAG_BACKWARD);
    if (code < 0)
        code = avformat_seek_file(format, -1, INT64_MIN, target, INT64_MAX, AVSEEK_FLAG_ANY);
    if (code < 0 && is_first)
        code = av_seek_frame(format, -1, 0, AVSEEK_FLAG_BYTE);
    return code;
}

static AVStream *pictures_of(const PdInput *input) { return input->format->streams[input->streams[PD_PICTURES]]; }

// The last moment up to there, which a rounding error does not make the one before.
static int64_t time_in_list(const PdInput *input, double seconds) {
    return floor((seconds + input->start) / av_q2d(pictures_of(input)->time_base) + 0.01) - input->delay;
}

// From the last keyframe of the list to there, below 0 when the list goes further.
static int64_t beyond_list(const PdInput *input, double seconds) {
    AVStream *stream = pictures_of(input);
    const AVIndexEntry *last = avformat_index_get_entry(stream, avformat_index_get_entries_count(stream) - 1);
    return last ? time_in_list(input, seconds) - last->timestamp : INT64_MAX;
}

int pd_input_seek(PdInput *input, double seconds) {
    // Where to go depends only on what is played.
    AVFormatContext *format = input->format;
    enum AVDiscard kept[format->nb_streams + 1];
    unsigned count = format->nb_streams;
    for (unsigned i = 0; i < count; i++) {
        kept[i] = format->streams[i]->discard;
        if (kind_of(input, i) == PD_OTHER)
            format->streams[i]->discard = AVDISCARD_ALL;
    }
    int code = seek(input, seconds);
    for (unsigned i = 0; i < count; i++)
        format->streams[i]->discard = kept[i];
    // From the last keyframe of the list on, ffmpeg has looked for another one.
    if (code >= 0 && input->streams[PD_PICTURES] >= 0 && beyond_list(input, seconds) >= 0)
        input->is_whole = 1;
    return code < 0 ? PD_ERROR : PD_OK;
}

int pd_input_keyframe(const PdInput *input, double seconds) {
    if (input->streams[PD_PICTURES] < 0 || is_searched(input))
        return -1;
    // Some formats list a keyframe only when they come to it, and Matroska all of them only with the first seek.
    if (!input->is_whole && beyond_list(input, seconds) > 0)
        return -1;
    return av_index_search_timestamp(pictures_of(input), time_in_list(input, seconds), AVSEEK_FLAG_BACKWARD);
}

void pd_packet_free(AVPacket *packet) { av_packet_free(&packet); }
