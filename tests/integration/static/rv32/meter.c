/* Shared HTIF and memory accounting for the Rust and C meter hosts. */
#include "support.h"

#ifdef METER_FREESTANDING
extern int main(void);
size_t meter_live(void) { return live; }
static void meter_test(void) { CHECK(main() == 0); }
#else
extern void meter_test(void);
#endif
void meter_log(const uint8_t *bytes, size_t len) {
    write_bytes(bytes, len);
    SAY("\n");
}

void firmware(void) {
    meter_test();
    CHECK(peak && !live);
    size_t stack = stack_watermark();
    SAY("meter peak="); decimal(peak);
    SAY(" live="); decimal(live);
    SAY(" arena_watermark="); decimal(arena_peak);
    SAY(" stack_watermark="); decimal(stack);
    SAY("\n");
    finish(0);
}
