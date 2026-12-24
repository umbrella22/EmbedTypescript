#include "../main/frame_trace.h"
#include "../main/boot_command.h"
#include <assert.h>

int main(void)
{
    int64_t due = 4294967296LL;
    assert(trace_ticks(0, due, 0, 1) == 0);
    assert(trace_ticks(due, due + 12000, 0, 0) == 0);
    assert(trace_ticks(due, due + 12000, 10, 1) == 8);
    assert(trace_ticks(due, due + 12000, 5000, 8) == 4);
    assert(trace_ticks(due, due + 12001, 5000, 8) == 3);
    assert(trace_ticks(due, due + 12000, 76800, 20) == 0);
    assert(trace_ticks(due, due + 34000, 10, 1) == 0);
    assert(!trace_split(0) && trace_split(1) && trace_split(2) && !trace_split(3));
    boot_command_t state = {0};
    for (const char *s = "PFD/1 TRACE"; *s; ++s)
        assert(boot_feed(&state, *s, 0) == BOOT_NONE);
#ifdef PFD_FRAME_TRACE
    assert(boot_feed(&state, '\n', 0) == BOOT_TRACE);
#else
    assert(boot_feed(&state, '\n', 0) == BOOT_NONE);
#endif
}
