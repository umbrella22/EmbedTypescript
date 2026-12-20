/* Same static app on a desktop and on a freestanding RV32IMAC Spike target.
 * Time/retired instructions include both log checks, start and stop. */
#define _POSIX_C_SOURCE 200809L
#include "embedts_app.h"
#ifdef __riscv
#include "support.h"
#define RUNS 101
static uint32_t stamp(void) {
    uint32_t n;
    __asm__ volatile ("rdinstret %0" : "=r"(n) :: "memory");
    return n;
}
#else
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#define RUNS 1001
#define CHECK(expr) do { if (!(expr)) abort(); } while (0)
static size_t live, peak;
void *embedts_alloc(size_t n, size_t align) {
    CHECK(align <= _Alignof(max_align_t));
    void *ptr = malloc(n);
    CHECK(ptr);
    live += n;
    if (live > peak) peak = live;
    return ptr;
}
void embedts_free(void *ptr, size_t n, size_t align) {
    CHECK((uintptr_t)ptr % align == 0 && live >= n);
    live -= n;
    free(ptr);
}
void embedts_abort(void) { abort(); }
static uint64_t stamp(void) {
    struct timespec t;
    CHECK(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}
#endif

static void log_line(void *p, const uint8_t *s, size_t n, uint32_t error) {
    unsigned *lines = p;
    CHECK(!error && *lines < 2);
    const char *expected = *lines == 0 ? "stale" : "snapshot 3 1 true 1 4 6 6 2";
    for (size_t i = 0; i < n; ++i) CHECK(expected[i] && s[i] == expected[i]);
    CHECK(!expected[n]);
    ++*lines;
}
static size_t samples[RUNS];
static void measure(void) {
    unsigned lines;
    embedts_host host = {.abi = EMBEDTS_APP_ABI, .size = sizeof host,
                         .context = &lines, .log = log_line};
    for (size_t i = 0; i <= RUNS; ++i) {
        uint32_t wait = 0;
        lines = 0;
        const size_t begin = stamp();
        CHECK(embedts_app_start(&host, &wait) == EMBEDTS_COMPLETE);
        CHECK(embedts_app_stop() == EMBEDTS_COMPLETE);
        const size_t elapsed = stamp() - begin;
        CHECK(lines == 2 && !live);
        if (!i) continue; /* warm-up */
        size_t j = i - 1;
        while (j && samples[j-1] > elapsed) {
            samples[j] = samples[j-1];
            --j;
        }
        samples[j] = elapsed;
    }
}
#ifdef __riscv
void firmware(void) {
    measure();
    size_t stack = stack_watermark();
    SAY("rv32 runs="); decimal(RUNS);
    SAY(" heap_peak="); decimal(peak);
    SAY(" arena_peak="); decimal(arena_peak);
    SAY(" live="); decimal(live);
    SAY(" stack_watermark="); decimal(stack);
    SAY(" instret_p50="); decimal(samples[RUNS/2]);
    SAY(" p95="); decimal(samples[RUNS*95/100]);
    SAY(" max="); decimal(samples[RUNS-1]);
    SAY("\n");
    finish(0);
}
#else
int main(void) {
    measure();
    printf("desktop runs=%d heap_peak=%zu live=%zu ns_p50=%zu p95=%zu max=%zu\n",
           RUNS, peak, live, samples[RUNS/2], samples[RUNS*95/100], samples[RUNS-1]);
    return 0;
}
#endif
