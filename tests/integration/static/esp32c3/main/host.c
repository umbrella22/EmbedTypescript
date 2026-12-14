/* Physical conformance host for typescript/examples/headless. app_main is the
 * sole owner. Neither an ISR nor a FreeRTOS timer enters the application. */
#include "embedts_app.h"
#include "indicator.h"
#include "driver/gpio.h"
#include "esp_heap_caps.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(test) do { if (!(test)) { printf("FAIL: %s\n", #test); abort(); } } while (0)

static size_t live, peak;
void *embedts_alloc(size_t size, size_t align) {
    void *p = heap_caps_aligned_alloc(align, size, MALLOC_CAP_8BIT);
    if (!p) return NULL;
    CHECK((uintptr_t)p % align == 0);
    live += size;
    if (live > peak) peak = live;
    return p;
}
void embedts_free(void *p, size_t size, size_t align) {
    CHECK(p && (uintptr_t)p % align == 0 && size <= live);
    live -= size;
    heap_caps_free(p);
}
void embedts_abort(void) { abort(); }

typedef struct {
    uint64_t first_ms, last_ms;
    unsigned clocks, reads, pulses, lines;
    bool pressed;
    char line[48];
} Sample;

static uint64_t now_ms(void *ctx) {
    Sample *s = ctx;
    s->last_ms = esp_timer_get_time() / 1000;
    if (!s->clocks++) s->first_ms = s->last_ms;
    return s->last_ms;
}
static int32_t button(void *ctx, uint32_t key) {
    Sample *s = ctx;
    CHECK(key == 0);
    ++s->reads;
    s->pressed = !gpio_get_level(GPIO_NUM_9);
    return s->pressed;
}
static int32_t feedback(void *ctx) {
    /* Queue one visual change. Keep SPI transfers outside the TS timing window. */
    ++((Sample *)ctx)->pulses;
    return 1;
}
static void message(void *ctx, const uint8_t *text, size_t n, uint32_t error) {
    Sample *s = ctx;
    CHECK(!error && n < sizeof s->line);
    memcpy(s->line, text, n);
    s->line[n] = '\0';
    ++s->lines;
}

void app_main(void) {
    const gpio_config_t boot = {
        .pin_bit_mask = 1ULL << GPIO_NUM_9, .mode = GPIO_MODE_INPUT,
        .pull_up_en = GPIO_PULLUP_ENABLE,
    };
    ESP_ERROR_CHECK(gpio_config(&boot));
    indicator_init();
    Sample s = {0};
    const embedts_host host = {EMBEDTS_APP_ABI, sizeof host, &s, now_ms, message, button, feedback};
    uint32_t wait;
    for (int i = 0; i < 100; ++i) {
        CHECK(embedts_app_start(&host, &wait) == EMBEDTS_PENDING && wait == 25 && live);
        CHECK(embedts_app_stop() == EMBEDTS_COMPLETE && !live);
        CHECK(embedts_app_stop() == EMBEDTS_COMPLETE);
        CHECK(embedts_app_poll(&wait) == EMBEDTS_STATE && !s.reads && !s.pulses && !s.lines);
    }
    printf("GEN018 cancel=100 live=%zu input=GPIO9 feedback=ST7789\n", live);
    bool active = false;
    uint32_t shortest = UINT32_MAX, longest = 0;
    for (uint32_t run = 1; ; ++run) {
        s = (Sample){0};
        int32_t rc = embedts_app_start(&host, &wait);
        CHECK(rc == EMBEDTS_PENDING && wait == 25);
        while (rc == EMBEDTS_PENDING) {
            vTaskDelay(pdMS_TO_TICKS(wait) + 1); // include a possible partial tick
            rc = embedts_app_poll(&wait);
        }
        CHECK(embedts_app_stop() == EMBEDTS_COMPLETE && !live);
        CHECK(rc == EMBEDTS_COMPLETE && s.reads == 1 && s.lines == 1 && s.pulses == s.pressed);
        CHECK(s.clocks >= 2 && s.last_ms - s.first_ms <= UINT32_MAX);
        uint32_t elapsed = (uint32_t)(s.last_ms - s.first_ms);
        char expected[sizeof s.line];
        snprintf(expected, sizeof expected, "elapsed=%" PRIu32 " pressed=%s",
                 elapsed, s.pressed ? "true" : "false");
        CHECK(elapsed >= 25 && !strcmp(s.line, expected));
        if (elapsed < shortest) shortest = elapsed;
        if (elapsed > longest) longest = elapsed;
        bool changed = active != (s.pulses != 0);
        if (changed) {
            active = s.pulses != 0;
            indicator_set(active);
        }
        if (changed || run <= 3 || run % 100 == 0) {
            printf("GEN018 run=%" PRIu32 " %s feedback=%u peak=%zu live=%zu stack_free=%u"
                   " min_ms=%" PRIu32 " max_ms=%" PRIu32 "\n", run, s.line, s.pulses, peak, live,
                   (unsigned)uxTaskGetStackHighWaterMark(NULL), shortest, longest);
        }
    }
}
