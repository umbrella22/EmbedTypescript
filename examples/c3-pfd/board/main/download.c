#include "boot_command.h"
#include "esp_system.h"
#include "esp_timer.h"
#ifdef PFD_FRAME_TRACE
#include "frame_trace.h"
#endif
#include "hal/uart_ll.h"
#include "soc/rtc_cntl_reg.h"
#include "soc/soc.h"
#include "sdkconfig.h"

#if !CONFIG_IDF_TARGET_ESP32C3 || !CONFIG_ESP_CONSOLE_UART_DEFAULT || CONFIG_ESP_CONSOLE_UART_NUM != 0
#error "The PFD download command requires the ESP32-C3 UART0 console"
#endif

static char page_request;

char take_page_request(void)
{
    char request = page_request;
    page_request = 0;
    return request;
}

// Only the display owner calls this, between drained frames. No IDF UART
// driver or other input task owns the console RX FIFO in this fixture.
void pfd_poll_download(void)
{
    static boot_command_t state;
    uart_dev_t *uart = UART_LL_GET_HW(UART_NUM_0);
    uint32_t count = uart_ll_get_rxfifo_len(uart);
    if (!count) return;

    // Bound the amount of work per frame, including under continuous RX.
    uint8_t input[128];
    if (count > sizeof(input)) count = sizeof(input);
    uart_ll_read_rxfifo(uart, input, count);
    for (uint32_t i = 0; i < count; i++) {
        boot_result_t result = boot_feed(&state, input[i], esp_timer_get_time());
#ifdef PFD_FRAME_TRACE
        if (result == BOOT_TRACE) trace_request();
#endif
        if (result == BOOT_PAGE) {
            page_request = state.line[11];
        }
        if (result == BOOT_READY) {
            printf("PFD/1 READY %08x\n", (unsigned)state.ticket);
            fflush(stdout);
        } else if (result == BOOT_ENTER) {
            printf("PFD/1 ROM %08x\n", (unsigned)state.ticket);
            fflush(stdout);
            int64_t deadline = esp_timer_get_time() + 100000;
            while (!uart_ll_is_tx_idle(uart)) {
                if (esp_timer_get_time() >= deadline) return;
            }
            // Volatile ROM boot selection only. Leave the other RTC bits intact.
            REG_SET_BIT(RTC_CNTL_OPTION1_REG, RTC_CNTL_FORCE_DOWNLOAD_BOOT);
            esp_restart();
        }
    }
}
