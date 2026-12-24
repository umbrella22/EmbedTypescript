#pragma once

#include <stdbool.h>
#include <stdint.h>

enum { GALLERY_PAGES = 6, GALLERY_DEBOUNCE_US = 20000 };

typedef struct {
    bool candidate;
    bool released;
    int64_t since;
} gallery_key_t;

// Require a stable release after startup and between presses. Use elapsed
// time, not callback counts, even when a busy frame delays the timer task.
static inline bool gallery_sample(gallery_key_t *k, bool down, int64_t now)
{
    if (k->candidate != down) {
        k->candidate = down;
        k->since = now;
        return false;
    }
    if (now - k->since < GALLERY_DEBOUNCE_US) return false;
    if (!down) k->released = true;
    if (!down || !k->released) return false;
    k->released = false;
    return true;
}

typedef struct {
    unsigned page;
    bool automatic;
} gallery_selection_t;

// Only the display owner changes page state, after the final DMA drain.
// A UART selection takes priority over simultaneous physical presses.
static inline bool gallery_advance(gallery_selection_t *s, bool last, unsigned presses,
                                   char command)
{
    if (command) {
        s->automatic = command == 'A';
        s->page = s->automatic ? 0 : (unsigned)(command - '0');
        return true;
    }
    if (presses) {
        s->automatic = false;
        s->page = (s->page + presses % GALLERY_PAGES) % GALLERY_PAGES;
        return true;
    }
    if (last && s->automatic) {
        s->page = (s->page + 1) % GALLERY_PAGES;
        return true;
    }
    return false;
}
