// Exercise the firmware's batch boundaries and wire format on a host.
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

enum { MALLOC_CAP_INTERNAL = 1, MALLOC_CAP_8BIT = 2 };

static unsigned heap_caps_get_free_size(unsigned caps)
{
    assert(caps == (MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT));
    return 36722;
}

static unsigned uxTaskGetStackHighWaterMark(void *task)
{
    assert(!task);
    return 16384;
}

#include "../main/live_profile.h"

int main(void)
{
    // Exclude the launch frame and seed the first completion timestamp.
    live_profile(1000, 50000, 3500, 76800);
    for (unsigned i = 0; i < 2400; ++i) {
        assert(relative_delay() == (i < 480 || (i >= 1440 && i < 1920)));
        live_profile(1000 + (i + 1) * 34000, 34000 - i % 120, 3000, 15403);
    }
    assert(live_group == 20 && !relative_delay());
}
