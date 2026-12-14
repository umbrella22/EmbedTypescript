/* RV32IMAC + Spike. No libc, loader, syscall runtime, OS, display or serial.
 * HTIF is used only for the acceptance receipt and exit status. */
#include "embedts_app.h"

volatile uint64_t tohost, fromhost;
static _Noreturn void finish(uint32_t code) {
    tohost = (code << 1) | 1;
    for (;;) {}
}
#define CHECK(expr) do { if (!(expr)) finish(__LINE__); } while (0)
static void write_bytes(const void *p, size_t n) {
    volatile uint64_t request[8] = {64, 1, (uintptr_t)p, n};
    __asm__ volatile ("fence" ::: "memory");
    tohost = (uintptr_t)request;
    while (!fromhost) {}
    fromhost = 0;
    __asm__ volatile ("fence" ::: "memory");
}
#define SAY(s) write_bytes(s, sizeof(s) - 1)
static void decimal(size_t n) {
    char buf[10];
    size_t pos = sizeof buf;
    do { buf[--pos] = '0' + n % 10; n /= 10; } while (n);
    write_bytes(buf + pos, sizeof buf - pos);
}

/* Bounded demo arena for one short task. Rewind only at zero live bytes. */
static _Alignas(16) uint8_t heap[2048];
static size_t used, peak, live;
void *embedts_alloc(size_t n, size_t align) {
    if (align > 16) return NULL;
    size_t base = (used + align - 1) & ~(align - 1);
    if (n > sizeof heap - base) return NULL;
    used = base + n;
    live += n;
    if (live > peak) peak = live;
    return heap + base;
}
void embedts_free(void *ptr, size_t n, size_t align) {
    CHECK((uintptr_t)ptr % align == 0 && n <= live);
    live -= n;
    if (!live) used = 0;
}
void embedts_abort(void) { finish(127); }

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
extern uint8_t __stack_base[], __stack_top[];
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
    uintptr_t cursor = (uintptr_t)__stack_base;
    while (cursor < (uintptr_t)__stack_top && *(volatile uint8_t *)cursor == 0xa5) ++cursor;
    CHECK(cursor > (uintptr_t)__stack_base);
    SAY("rv32 peak="); decimal(peak);
    SAY(" live="); decimal(live);
    SAY(" stack_watermark="); decimal((uintptr_t)__stack_top - cursor);
    SAY("\n");
    finish(0);
}
