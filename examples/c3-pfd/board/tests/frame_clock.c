#include "../main/frame_clock.h"
#include <assert.h>

int main(void)
{
    // Cross the 32-bit microsecond rollover, with varying work, fractional
    // ticks and occasional overruns. Only full completed frames advance time.
    const int64_t start = 4294967296LL - 100000;
    int64_t now = start;
    frame_clock_t clock = {0};
    for (int i = 0; i < 3000; ++i) {
        unsigned work = i % 20 == 7 ? 38000 : 15000 + i % 997;
        now += work;
        unsigned ticks = frame_ticks(&clock, now, work);
        assert(ticks >= 1 && ticks <= 34);
        now = (now / 1000 + ticks) * 1000;
    }
    assert(now >= start + 99999000 && now <= start + 100001000);
    now += 500000;
    assert(frame_ticks(&clock, now, 500000) == 1);
    assert(clock.deadline == now - 8333);
    assert(frame_ticks(&clock, now + 11000, 10000) == 14);
    frame_clock_t cold = {0};
    assert(frame_ticks(&cold, 15000, 15000) == 19);
    assert(frame_ticks(&cold, 50000, 16000) == 17);
    assert(frame_ticks(&cold, 82000, 15000) == 18);
    assert(cold.deadline == 100000);
}
