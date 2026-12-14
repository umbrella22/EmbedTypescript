/* C11 conformance host for typescript/examples/headless. Only the generated
 * header and archive are needed. Drive time deterministically, without an OS timer. */
#include "embedts_app.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static size_t live, peak, allocations;
void *embedts_alloc(size_t size, size_t align) {
    assert(align <= _Alignof(max_align_t));
    void *p = malloc(size);
    assert(p && (uintptr_t)p % align == 0);
    live += size;
    if (live > peak) peak = live;
    ++allocations;
    return p;
}
void embedts_free(void *p, size_t size, size_t align) {
    assert(p && (uintptr_t)p % align == 0 && live >= size);
    live -= size;
    free(p);
}
void embedts_abort(void) { abort(); }

typedef struct {
    uint64_t clock;
    int32_t pressed;
    unsigned reads, pulses, lines, errors;
} Board;

static uint64_t now_ms(void *ctx) { return ((Board *)ctx)->clock; }
static int32_t button(void *ctx, uint32_t key) {
    Board *b = ctx;
    assert(key == 0);
    ++b->reads;
    return b->pressed;
}
static int32_t feedback(void *ctx) {
    ++((Board *)ctx)->pulses;
    return 1;
}
static void message(void *ctx, const uint8_t *text, size_t n, uint32_t error) {
    Board *b = ctx;
    assert(embedts_app_stop() == EMBEDTS_BUSY); /* reject re-entry during poll */
    if (error) {
        assert(n != 0);
        ++b->errors;
        return;
    }
    const char *expected = b->pressed ? "elapsed=25 pressed=true" : "elapsed=25 pressed=false";
    assert(n == strlen(expected) && !memcmp(text, expected, n));
    ++b->lines;
    printf("%.*s\n", (int)n, (const char *)text);
}

int main(void) {
    Board b = {0};
    embedts_host h = {EMBEDTS_APP_ABI, sizeof h, &b, now_ms, message, button, feedback};
    uint32_t wait = 0;
    assert(embedts_app_poll(&wait) == EMBEDTS_STATE);
    assert(embedts_app_start(NULL, &wait) == EMBEDTS_INVALID);
    assert(embedts_app_start(&h, NULL) == EMBEDTS_INVALID);
    embedts_host bad = h;
    bad.abi++;
    assert(embedts_app_start(&bad, &wait) == EMBEDTS_INVALID);
    bad = h;
    bad.size--;
    assert(embedts_app_start(&bad, &wait) == EMBEDTS_INVALID);
    bad = h;
    bad.button = NULL;
    assert(embedts_app_start(&bad, &wait) == EMBEDTS_UNSUPPORTED);
    bad = h;
    bad.log = NULL;
    assert(embedts_app_start(&bad, &wait) == EMBEDTS_UNSUPPORTED);
    bad = h;
    bad.now_ms = NULL;
    assert(embedts_app_start(&bad, &wait) == EMBEDTS_UNSUPPORTED);
    assert(!allocations);

    for (int i = 0; i < 100; ++i) {
        assert(embedts_app_start(&h, &wait) == EMBEDTS_PENDING && wait == 25 && live);
        assert(embedts_app_start(&h, &wait) == EMBEDTS_STATE);
        assert(embedts_app_stop() == EMBEDTS_COMPLETE && !live);
        assert(embedts_app_stop() == EMBEDTS_COMPLETE);
        assert(embedts_app_poll(&wait) == EMBEDTS_STATE && !b.reads);
    }
    /* Pressed with and without feedback, released, and two malformed replies. */
    const int32_t cases[] = {1, 1, 0, -1, 2};
    for (size_t i = 0; i < sizeof cases / sizeof *cases; ++i) {
        b = (Board){.pressed = cases[i], .clock = UINT32_MAX - 8};
        embedts_host table = h;
        if (i == 1) table.feedback = NULL;
        assert(embedts_app_start(&table, &wait) == EMBEDTS_PENDING && wait == 25);
        table = (embedts_host){0}; /* the host table itself was copied */
        b.clock += 9;
        assert(embedts_app_poll(&wait) == EMBEDTS_PENDING && wait == 16 && !b.reads);
        b.clock += wait;
        assert(embedts_app_poll(&wait) == (i < 3 ? EMBEDTS_COMPLETE : EMBEDTS_FAILED));
        assert(b.reads == 1 && b.pulses == (i == 0) && b.lines == (i < 3) && b.errors == (i >= 3));
        assert(embedts_app_poll(&wait) == EMBEDTS_STATE);
        assert(embedts_app_stop() == EMBEDTS_COMPLETE && !live);
    }
    printf("cancel=100 peak=%zu live=%zu\n", peak, live);
    return 0;
}
