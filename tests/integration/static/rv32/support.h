/* Common Spike harness. Include once in the firmware translation unit. */
#pragma once
#include <stddef.h>
#include <stdint.h>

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
static size_t used, peak, live, arena_peak;
void *embedts_alloc(size_t n, size_t align) {
    if (align > 16) return NULL;
    size_t base = (used + align - 1) & ~(align - 1);
    if (n > sizeof heap - base) return NULL;
    used = base + n;
    if (used > arena_peak) arena_peak = used;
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

extern uint8_t __stack_base[], __stack_top[];
static size_t stack_watermark(void) {
    uintptr_t cursor = (uintptr_t)__stack_base;
    while (cursor < (uintptr_t)__stack_top && *(volatile uint8_t *)cursor == 0xa5) ++cursor;
    CHECK(cursor > (uintptr_t)__stack_base);
    return (uintptr_t)__stack_top - cursor;
}
