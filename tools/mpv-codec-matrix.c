#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>

#include <libavcodec/avcodec.h>
#include <mpv/client.h>

static int play(const char *filename, const char *property, int allowed)
{
    int media = open(filename, O_RDONLY);
    if (media < 0)
        return 1;
    mpv_handle *client = mpv_create();
    int result = 1;
    if (!client)
        goto close_media;

    if (mpv_set_option_string(client, "config", "no") < 0 ||
        mpv_set_option_string(client, "access-references", "no") < 0 ||
        mpv_set_option_string(client, "demuxer", "lavf") < 0 ||
        mpv_set_option_string(client, "demuxer-lavf-o", "format_whitelist=[mov,matroska]") < 0 ||
        mpv_set_option_string(client, "vo", "null") < 0 ||
        mpv_set_option_string(client, "ao", "null") < 0 ||
        mpv_set_option_string(client, "pause", "yes") < 0 ||
        mpv_initialize(client) < 0)
        goto destroy_client;

    char uri[32];
    int length = snprintf(uri, sizeof(uri), "fd://%d", media);
    if (length < 0 || (size_t)length >= sizeof(uri))
        goto destroy_client;
    const char *load[] = {"loadfile", uri, NULL};
    if (mpv_command(client, load) < 0)
        goto destroy_client;

    for (;;) {
        const mpv_event *event = mpv_wait_event(client, 3.0);
        if (event->event_id == MPV_EVENT_PLAYBACK_RESTART) {
            int64_t value;
            if (allowed && mpv_get_property(client, property, MPV_FORMAT_INT64, &value) >= 0 &&
                value > 0)
                result = 0;
            break;
        }
        if (event->event_id == MPV_EVENT_END_FILE) {
            const mpv_event_end_file *end = event->data;
            if (!allowed && end && end->reason == MPV_END_FILE_REASON_ERROR)
                result = 0;
            break;
        }
        if (event->event_id == MPV_EVENT_NONE || event->event_id == MPV_EVENT_SHUTDOWN)
            break;
    }

destroy_client:
    mpv_terminate_destroy(client);
close_media:
    close(media);
    printf("%s %s\n", result ? "FAIL" : "PASS", filename);
    return result;
}

int main(void)
{
    const enum AVCodecID forbidden[] = {
        AV_CODEC_ID_H264, AV_CODEC_ID_VP9, AV_CODEC_ID_MPEG2VIDEO,
        AV_CODEC_ID_MPEG4, AV_CODEC_ID_EAC3, AV_CODEC_ID_DTS,
    };
    for (size_t index = 0; index < sizeof(forbidden) / sizeof(forbidden[0]); ++index) {
        if (avcodec_find_decoder(forbidden[index])) {
            fprintf(stderr, "Unexpected registered decoder: %s\n", avcodec_get_name(forbidden[index]));
            return 1;
        }
    }

    const char *const containers[] = {"mkv", "mp4"};
    const char *const codecs[] = {"hevc", "av1", "aac", "mp3", "opus", "flac", "ac3"};
    for (size_t container = 0; container < sizeof(containers) / sizeof(containers[0]); ++container) {
        for (size_t codec = 0; codec < sizeof(codecs) / sizeof(codecs[0]); ++codec) {
            char filename[128];
            int length = snprintf(filename, sizeof(filename), "/app/codec-matrix/%s.%s",
                                  codecs[codec], containers[container]);
            if (length < 0 || (size_t)length >= sizeof(filename))
                return 1;
            if (play(filename, codec < 2 ? "video-params/w" : "audio-params/samplerate", 1))
                return 1;
        }
    }
    return play("/app/codec-matrix/disallowed-h264.mkv", NULL, 0) ||
           play("/app/codec-matrix/disallowed-container.mkv", NULL, 0);
}
