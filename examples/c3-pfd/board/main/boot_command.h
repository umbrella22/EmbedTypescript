#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

// UART0 development console. This handshake filters stray traffic. It
// does not authenticate the host or grant permission to write flash.
typedef struct {
    char line[32];
    size_t used;
    bool discard;
    bool armed;
    uint32_t ticket;
    int64_t deadline;
} boot_command_t;

typedef enum { BOOT_NONE, BOOT_READY, BOOT_ENTER, BOOT_TRACE, BOOT_PAGE } boot_result_t;

static inline boot_result_t boot_feed(boot_command_t *s, uint8_t byte, int64_t now_us)
{
    if (s->armed && now_us >= s->deadline) {
        s->armed = false;
    }
    if (byte != '\n') {
        if (byte < 0x20 || byte > 0x7e || s->used == sizeof(s->line) - 1) {
            s->discard = true;
            s->armed = false;
        } else if (!s->discard) {
            s->line[s->used++] = (char)byte;
        }
        return BOOT_NONE;
    }

    s->line[s->used] = 0;
    s->used = 0;
    bool armed = s->armed;
    s->armed = false;
    if (s->discard) {
        s->discard = false;
        return BOOT_NONE;
    }
    if (strcmp(s->line, "PFD/1 BOOT?") == 0) {
        s->ticket = (uint32_t)now_us;
        s->deadline = now_us + 3000000;
        s->armed = true;
        return BOOT_READY;
    }
#ifdef PFD_FRAME_TRACE
    if (strcmp(s->line, "PFD/1 TRACE") == 0) return BOOT_TRACE;
#endif
    if (strcmp(s->line, "PFD/1 PAGE AUTO") == 0 ||
        (strncmp(s->line, "PFD/1 PAGE ", 11) == 0 && s->line[11] >= '0' &&
         s->line[11] <= '5' && s->line[12] == 0)) return BOOT_PAGE;
    if (armed) {
        char expected[32];
        snprintf(expected, sizeof(expected), "PFD/1 ENTER %08x", (unsigned)s->ticket);
        if (strcmp(s->line, expected) == 0) {
            return BOOT_ENTER;
        }
    }
    return BOOT_NONE;
}
