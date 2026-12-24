// Linked only by the optional C3 frame trace build. One display task
// owns the samples, the recorder and the UART command state.
#include "frame_trace.h"
#include <stdio.h>
#include <stdlib.h>
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

enum { CHUNK = 30, CHUNKS = TRACE_CYCLE / CHUNK };
_Static_assert(TRACE_CYCLE % CHUNK == 0, "whole trace chunks");
static trace_step_t *pages[CHUNKS];
static enum { IDLE, RECORD, PLAY, REPORT } mode;
static unsigned sequence;
static int64_t previous, due;
static bool requested, available;
trace_row_t *trace_row;

void trace_request(void)
{
    if (mode == IDLE && available) requested = true;
}

static trace_step_t *step(void)
{
    unsigned i = sequence % TRACE_CYCLE;
    return &pages[i / CHUNK][i % CHUNK];
}

static void release_pages(void)
{
    for (unsigned i = 0; i < CHUNKS; ++i) {
        free(pages[i]);
        pages[i] = NULL;
    }
    mode = IDLE;
    sequence = 0;
}

void trace_input(int32_t *raw)
{
    if (mode == RECORD) memcpy(step()->input, raw, sizeof(step()->input));
    if (mode == PLAY) memcpy(raw, step()->input, sizeof(step()->input));
}

bool pfd_trace_active(void)
{
    // Only a sensor export compiled with the Rust trace hook can arm.
    available = true;
    return mode == PLAY;
}

void pfd_trace_plan(unsigned plan, unsigned area, unsigned strips)
{
    trace_row->plan = plan;
    if (!trace_split(sequence / TRACE_CYCLE)) return;
    int64_t start = esp_timer_get_time();
    unsigned ticks = trace_ticks(due, start, area, strips);
    if (ticks) {
        vTaskDelay(ticks);
        trace_row->hold = (uint32_t)(esp_timer_get_time() - start);
    }
}

void trace_deadline(int64_t deadline)
{
    due = deadline;
}

void trace_complete(int64_t now, unsigned work, unsigned prep, unsigned pixels)
{
    if (mode == IDLE) {
        if (!requested) return;
        requested = false;
        for (unsigned i = 0; i < CHUNKS; ++i) {
            pages[i] = calloc(CHUNK, sizeof(trace_step_t));
            if (!pages[i]) {
                release_pages();
                puts("PFD_TRACE no-memory");
                return;
            }
        }
        mode = RECORD;
        puts("PFD_TRACE record");
        return;
    }
    if (mode == REPORT) {
        // Return to real inputs before printing one row per live frame.
        const trace_row_t *r = &step()->rows[sequence / TRACE_CYCLE];
        printf("PFD_STEP %u %c %u %u %u %u %u %u %u %u %u %u %u %u %u\n",
               sequence, trace_split(sequence / TRACE_CYCLE) ? 'B' : 'A',
               (unsigned)r->gap, (unsigned)r->work, (unsigned)r->prep,
               (unsigned)r->plan, (unsigned)r->hold, (unsigned)r->pack,
               (unsigned)r->submit, (unsigned)r->wait, (unsigned)r->tail,
               (unsigned)r->check, (unsigned)r->pixels, (unsigned)r->windows,
               (unsigned)r->signature);
        if (++sequence == TRACE_ROWS) {
            release_pages();
            puts("PFD_TRACE done");
        }
        return;
    }
    if (mode == RECORD) {
        if (++sequence < TRACE_CYCLE) return;
        sequence = 0;
        mode = PLAY;
        puts("PFD_TRACE replay");
    } else {
        trace_row->gap = (uint32_t)(now - previous);
        trace_row->work = work;
        trace_row->prep = prep;
        trace_row->pixels = pixels;
        if (++sequence == TRACE_ROWS) {
            trace_row = NULL;
            sequence = 0;
            mode = REPORT;
            puts("PFD_TRACE live");
            return;
        }
    }
    previous = now;
    trace_row = &step()->rows[sequence / TRACE_CYCLE];
}
