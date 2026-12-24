#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <string.h>

// Each arm starts with the same preceding TSX frame and sensor words.
// Keep raw inputs in RAM only. UART output starts after the final arm.
enum { TRACE_CYCLE = 480, TRACE_ARMS = 4, TRACE_ROWS = TRACE_ARMS * TRACE_CYCLE };
typedef struct {
    uint32_t gap, work, prep, plan, hold, pack, submit, wait, tail, check;
    uint32_t pixels, windows, signature;
} trace_row_t;

typedef struct {
    int32_t input[9];
    trace_row_t rows[TRACE_ARMS];
} trace_step_t;

static inline bool trace_split(unsigned arm)
{
    return arm == 1 || arm == 2;
}

// A trial policy for this 20 MHz RGB565 panel. Estimate the remaining
// refresh from clipped strip area and a per-strip CPU allowance. Only
// spend slack before rendering. Never hold DMA storage across a sleep.
static inline unsigned trace_ticks(int64_t due, int64_t now, unsigned area, unsigned strips)
{
    if (!due || !strips) return 0;
    int64_t estimate = (int64_t)area * 4 / 5 + (int64_t)strips * 750;
    int64_t slack = due + 26000 - now - estimate;
    if (slack <= 0) return 0;
    return slack >= 8000 ? 8 : (unsigned)slack / 1000;
}

void trace_request(void);
void trace_input(int32_t *raw);
extern trace_row_t *trace_row;
bool pfd_trace_active(void);
void pfd_trace_plan(unsigned plan, unsigned area, unsigned strips);
void trace_deadline(int64_t deadline);
void trace_complete(int64_t now, unsigned work, unsigned prep, unsigned pixels);
