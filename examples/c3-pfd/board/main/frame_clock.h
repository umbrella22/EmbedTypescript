#pragma once

#include <stdbool.h>
#include <stdint.h>

// Keep the 30 Hz phase despite RTOS rounding. Repay at most a quarter
// frame after a stall. Never skip a snapshot or busy-wait for a deadline.
typedef struct {
    int64_t deadline;
    unsigned thirds;
} frame_clock_t;

static inline unsigned frame_ticks(frame_clock_t *clock, int64_t now, unsigned work)
{
    if (!clock->deadline) clock->deadline = now - work;
    clock->deadline += 33333;
    if (++clock->thirds == 3) {
        clock->thirds = 0;
        ++clock->deadline;
    }
    if (clock->deadline <= now) {
        if (now - clock->deadline > 8333) clock->deadline = now - 8333;
        return 1;
    }
    return (unsigned)((clock->deadline - now + 999) / 1000);
}
