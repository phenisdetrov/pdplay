// The text of the subtitles that a file has.
#include "inside.h"

#include <string.h>

static int is_text(const AVStream *stream) {
    enum AVCodecID codec = stream->codecpar->codec_id;
    return codec == AV_CODEC_ID_SUBRIP || codec == AV_CODEC_ID_MOV_TEXT;
}

int pd_text_stream(const PdInput *input) {
    int found = -1;
    for (unsigned i = 0; i < input->format->nb_streams; i++) {
        const AVStream *stream = input->format->streams[i];
        if (is_text(stream) && stream->disposition & AV_DISPOSITION_DEFAULT)
            return i;
        if (is_text(stream) && found < 0)
            found = i;
    }
    return found;
}

int pd_text_is_of_mp4(const PdInput *input, int stream) {
    return input->format->streams[stream]->codecpar->codec_id == AV_CODEC_ID_MOV_TEXT;
}

void pd_text_only(PdInput *input, int stream) {
    // These have a list of what is where. Elsewhere it would be passed over inside of a single call.
    if (strncmp(input->format->iformat->name, "mov,", 4))
        return;
    for (unsigned i = 0; i < input->format->nb_streams; i++)
        if ((int)i != stream)
            input->format->streams[i]->discard = AVDISCARD_ALL;
}

const uint8_t *pd_packet_data(const AVPacket *packet, int *size) {
    *size = packet->size;
    return packet->data;
}
