/* C11 simulator. Link with the generated staticlib, not with engine sources. */
#include "embedts_app.h"
#include "embedts_services.h"
#include <stdio.h>
#include <stdlib.h>

void *embedts_alloc(size_t bytes, size_t align) {
    return align <= _Alignof(max_align_t) ? malloc(bytes) : NULL;
}
void embedts_free(void *ptr, size_t bytes, size_t align) {
    (void)bytes;
    (void)align;
    free(ptr);
}
void embedts_abort(void) { abort(); }

int32_t embedts_call_room_sample_v1(void *ctx, embedts_reply_room_sample_v1 *out) {
    (void)ctx;
    out->f_valid = 1;
    out->f_celsius = 26.5;
    return 0;
}

int32_t embedts_call_room_note_v1(void *ctx, uint8_t warm) {
    *(uint8_t *)ctx = warm;
    return 0;
}

static void message(void *ctx, const uint8_t *bytes, size_t n, uint32_t error) {
    (void)ctx;
    FILE *stream = error ? stderr : stdout;
    fwrite(bytes, 1, n, stream);
    fputc('\n', stream);
}

int main(void) {
    uint8_t recorded = 2;
    embedts_host host = {.abi = EMBEDTS_APP_ABI, .size = sizeof host,
                         .context = &recorded, .log = message};
    uint32_t wait;
    int32_t result = embedts_app_start(&host, &wait);
    if (result == EMBEDTS_FAILED || result == EMBEDTS_PENDING || result == EMBEDTS_COMPLETE)
        embedts_app_stop();
    return result == EMBEDTS_COMPLETE && recorded <= 1 ? 0 : 1;
}
