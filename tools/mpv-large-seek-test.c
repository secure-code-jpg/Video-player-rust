#include <fcntl.h>
#include <stdio.h>
#include <sys/stat.h>
#include <unistd.h>

#include <mpv/client.h>

static int seek_to_sample(mpv_handle *client, int media)
{
    char uri[32];
    int length = snprintf(uri, sizeof(uri), "fd://%d", media);
    if (length < 0 || (size_t)length >= sizeof(uri))
        return 1;

    const char *load[] = {"loadfile", uri, NULL};
    if (mpv_command(client, load) < 0)
        return 2;

    for (;;) {
        const mpv_event *event = mpv_wait_event(client, 2.0);
        if (event->event_id == MPV_EVENT_FILE_LOADED)
            break;
        if (event->event_id == MPV_EVENT_NONE || event->event_id == MPV_EVENT_END_FILE ||
            event->event_id == MPV_EVENT_SHUTDOWN)
            return 3;
    }

    const char *seek[] = {"seek", "1.4", "absolute+exact", NULL};
    if (mpv_command(client, seek) < 0)
        return 4;

    for (;;) {
        const mpv_event *event = mpv_wait_event(client, 2.0);
        if (event->event_id == MPV_EVENT_NONE || event->event_id == MPV_EVENT_END_FILE ||
            event->event_id == MPV_EVENT_SHUTDOWN)
            return 5;
        if (event->event_id == MPV_EVENT_PLAYBACK_RESTART) {
            double position;
            if (mpv_get_property(client, "time-pos", MPV_FORMAT_DOUBLE, &position) >= 0 &&
                position >= 1.2 && position < 2.0)
                return 0;
        }
    }
}

int main(void)
{
    int media = open("/app/large-offset.mp4", O_RDONLY);
    if (media < 0)
        return 6;

    struct stat status;
    if (fstat(media, &status) < 0 || status.st_size <= 2147483648LL) {
        close(media);
        return 7;
    }

    mpv_handle *client = mpv_create();
    if (!client) {
        close(media);
        return 8;
    }

    int result = 9;
    if (mpv_set_option_string(client, "config", "no") >= 0 &&
        mpv_set_option_string(client, "vo", "null") >= 0 &&
        mpv_set_option_string(client, "ao", "null") >= 0 &&
        mpv_set_option_string(client, "pause", "yes") >= 0 &&
        mpv_initialize(client) >= 0)
        result = seek_to_sample(client, media);
    mpv_terminate_destroy(client);
    close(media);

    if (result)
        fprintf(stderr, "Large descriptor seek failed at check %d\n", result);
    else
        puts("Large descriptor seek passed");
    return result;
}
