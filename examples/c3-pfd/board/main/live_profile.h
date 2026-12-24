#pragma once

// Only the optional on-board comparison includes this code. The first
// completion anchors the window. Its delay selects the next interval's policy.
enum { LIVE_BATCH = 120, LIVE_BLOCK = 4 };
static unsigned live_group;

static bool relative_delay(void)
{
    // Four 480-step tape cycles in ABBA order, then stay on the new clock.
    return live_group < LIVE_BLOCK || (live_group >= 3 * LIVE_BLOCK && live_group < 4 * LIVE_BLOCK);
}

static void live_profile(int64_t now, unsigned work, unsigned prep, unsigned pixels)
{
    static int64_t previous, start;
    static unsigned frames, total, producer, sent, late, slow, peak, worst;
    static unsigned sorted[LIVE_BATCH];
    if (!previous) {
        start = previous = now;
        return;
    }
    unsigned gap = (unsigned)(now - previous);
    previous = now;
    total += work;
    producer += prep;
    sent += pixels;
    late += work > 33333;
    slow += gap > 35000;
    if (gap > worst) worst = gap;
    if (work > peak) peak = work;
    unsigned i = frames;
    while (i && sorted[i - 1] > work) {
        sorted[i] = sorted[i - 1];
        --i;
    }
    sorted[i] = work;
    if (++frames != LIVE_BATCH) return;
    printf("PFD_RATE %u %c %lld %u %u %u %u %u %u %u %u %u %u\n",
           live_group, relative_delay() ? 'A' : 'B', (long long)(now - start),
           total, producer, sorted[113], peak, late, slow, worst, sent,
           (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
           (unsigned)uxTaskGetStackHighWaterMark(NULL));
    ++live_group;
    start = now;
    frames = total = producer = sent = late = slow = peak = worst = 0;
}
