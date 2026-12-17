/* RV32IMAC + Spike. No libc, loader, syscall runtime, OS, display or serial.
 * HTIF is used only for the acceptance receipt and exit status. */
#include "embedts_app.h"
#include "support.h"

typedef struct { uint64_t now; unsigned pressed, pulses, lines; } Board;
static uint64_t clock_ms(void *p) { return ((Board *)p)->now; }
static int32_t button(void *p, uint32_t key) {
    CHECK(key == 0);
    return ((Board *)p)->pressed;
}
static int32_t pulse(void *p) { ++((Board *)p)->pulses; return 1; }
static void log_line(void *p, const uint8_t *s, size_t n, uint32_t error) {
    Board *b = p;
    const char *expected = b->pressed ? "elapsed=25 pressed=true" : "elapsed=25 pressed=false";
    CHECK(!error);
    for (size_t i = 0; i < n; ++i) CHECK(expected[i] && s[i] == expected[i]);
    CHECK(!expected[n]);
    ++b->lines;
    write_bytes(s, n);
    SAY("\n");
}
void firmware(void) {
    Board b = {0};
    embedts_host host = {EMBEDTS_APP_ABI, sizeof host, &b, clock_ms, log_line, button, pulse};
    uint32_t wait = 0;
    CHECK(embedts_app_start(&host, &wait) == EMBEDTS_PENDING && live);
    CHECK(embedts_app_stop() == EMBEDTS_COMPLETE && !live);
    for (b.pressed = 0; b.pressed <= 1; ++b.pressed) {
        CHECK(embedts_app_start(&host, &wait) == EMBEDTS_PENDING && wait == 25);
        b.now += wait;
        CHECK(embedts_app_poll(&wait) == EMBEDTS_COMPLETE);
        CHECK(embedts_app_stop() == EMBEDTS_COMPLETE && !live);
        CHECK(b.pulses == b.pressed && b.lines == b.pressed + 1);
    }
    size_t stack = stack_watermark();
    SAY("rv32 peak="); decimal(peak);
    SAY(" live="); decimal(live);
    SAY(" stack_watermark="); decimal(stack);
    SAY("\n");
    finish(0);
}
