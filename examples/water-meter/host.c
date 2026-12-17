/* Standalone C11 host. Only the in-memory journal is product policy.
 * Build with both generated headers and libembedts_app.a. */
#include "embedts_app.h"
#include "embedts_services.h"

/* Freestanding tests supply the same three allocator hooks, plus output
 * and accounting. The meter itself has no libc or board dependencies. */
#ifdef METER_FREESTANDING
extern size_t meter_live(void);
extern void meter_log(const uint8_t *text, size_t len);
#else
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static size_t live;
void *embedts_alloc(size_t bytes, size_t align) {
    if (align > _Alignof(max_align_t)) return NULL;
    void *block = malloc(bytes);
    if (block) live += bytes;
    return block;
}
void embedts_free(void *block, size_t bytes, size_t align) {
    (void)align;
    assert(live >= bytes);
    live -= bytes;
    free(block);
}
void embedts_abort(void) { abort(); }
static size_t meter_live(void) { return live; }
static void meter_log(const uint8_t *text, size_t len) {
    fwrite(text, 1, len, stdout);
    putchar('\n');
}
#endif

typedef struct {
    double reading;
    uint32_t checkpoint;
    uint32_t pending_litres;
    unsigned errors;
} Meter;

int32_t embedts_call_water_read_v1(void *ctx, embedts_reply_water_read_v1 *out) {
    const Meter *m = ctx;
    out->f_checkpoint = m->checkpoint;
    out->f_total = m->reading;
    return 0;
}

static int counter(double n) {
    /* A C conversion outside the representable range is not a range check. */
    return n >= 0 && n <= UINT32_MAX && (double)(uint32_t)n == n;
}

int32_t embedts_call_water_enqueue_v1(void *ctx, double from, double to,
                                     double litres, embedts_reply_water_enqueue_v1 *out) {
    Meter *m = ctx;
    if (!counter(from) || !counter(to) || !counter(litres) ||
        to <= from || to - from != litres) return -1;
    out->value = !m->pending_litres && m->checkpoint == from;
    if (out->value) {
        /* Simulated atomic commit. Production needs a durable transaction. */
        m->checkpoint = (uint32_t)to;
        m->pending_litres = (uint32_t)litres;
    }
    return 0;
}

static void log_line(void *ctx, const uint8_t *text, size_t len, uint32_t error) {
    if (error) {
        ++((Meter *)ctx)->errors;
        return;
    }
    meter_log(text, len);
}

static int32_t wake(Meter *m, double sample) {
    m->reading = sample;
    embedts_host host = {.abi = EMBEDTS_APP_ABI, .size = sizeof host,
                         .context = m, .log = log_line};
    uint32_t wait;
    int32_t result = embedts_app_start(&host, &wait);
    if (result != EMBEDTS_COMPLETE && result != EMBEDTS_FAILED) embedts_abort();
    if (embedts_app_stop() != EMBEDTS_COMPLETE || meter_live() != 0) embedts_abort();
    return result;
}

int main(void) {
    Meter meter = {.checkpoint = 1000};
    if (wake(&meter, 1012) || meter.checkpoint != 1012 || meter.pending_litres != 12) return 1;
    if (wake(&meter, 1012) || wake(&meter, 1017)) return 2;
    if (meter.checkpoint != 1012 || meter.pending_litres != 12) return 3;
    meter.pending_litres = 0; /* simulated ACK */
    if (wake(&meter, 1020) || meter.checkpoint != 1020 || meter.pending_litres != 8) return 4;
    const double invalid[] = {3, -1, 1020.5, 4294967296.};
    for (unsigned i = 0; i < 4; ++i) {
        if (wake(&meter, invalid[i]) != EMBEDTS_FAILED ||
            meter.checkpoint != 1020 || meter.pending_litres != 8) return 5;
    }
    return meter.errors == 4 ? 0 : 6;
}
