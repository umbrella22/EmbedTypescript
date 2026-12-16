#ifndef EMBEDTS_APP_H
#define EMBEDTS_APP_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif

#define EMBEDTS_APP_ABI 1u
#define EMBEDTS_COMPLETE 0
#define EMBEDTS_PENDING 1
#define EMBEDTS_INVALID (-1)
#define EMBEDTS_STATE (-2)
#define EMBEDTS_UNSUPPORTED (-3)
#define EMBEDTS_FAILED (-4)
#define EMBEDTS_BUSY (-5)

/* One app, one owner task. Never enter from another thread or ISR. Initialize
 * unused slots to NULL. The table is copied at start; context and callbacks
 * must stay valid through stop. No callback may unwind or longjmp across Rust. */
typedef struct embedts_host {
    uint32_t abi;
    uint32_t size; /* sizeof(embedts_host) */
    void *context;
    uint64_t (*now_ms)(void *context); /* monotonic, extend hardware wraps */
    /* UTF-8, not NUL terminated, borrowed only for the call. error: 0 or 1. */
    void (*log)(void *context, const uint8_t *text, size_t len, uint32_t error);
    /* Return 0/1 (false/true), anything else fails the request. */
    int32_t (*button)(void *context, uint32_t key); /* primary, secondary, left, right = 0..3 */
    int32_t (*feedback)(void *context);
} embedts_host;

/* Host-defined allocator (power-of-two alignment, exact size/align on free).
 * NULL on exhaustion is fatal. embedts_abort must not return. */
void *embedts_alloc(size_t size, size_t align);
void embedts_free(void *ptr, size_t size, size_t align);
void embedts_abort(void);

/* start polls once. On PENDING schedule poll after *wait_ms (0 = yield);
 * early polls are safe. Cancel any scheduled poll before stop. Always stop
 * after COMPLETE, FAILED or cancellation. Repeated stop is harmless. */
int32_t embedts_app_start(const embedts_host *host, uint32_t *wait_ms);
int32_t embedts_app_poll(uint32_t *wait_ms);
int32_t embedts_app_stop(void);

#ifdef __cplusplus
}
#endif
#endif
