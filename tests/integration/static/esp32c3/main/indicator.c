/* LCKFB SZPI ESP32-C3: native feedback indicator, not a TS display service. */
#include "indicator.h"
#include "driver/gpio.h"
#include "esp_attr.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_panel_st7789.h"

static esp_lcd_panel_io_handle_t io;
static esp_lcd_panel_handle_t panel;

/* Draw solid rectangles in <= 4-row strips. Drain the SPI queue before
 * repainting the shared buffer or reporting a completed feedback change. */
static void fill(int x, int y, int width, int height, uint16_t rgb565) {
    static DMA_ATTR uint16_t pixels[240 * 4];
    for (int i = 0; i < width * 4; ++i) pixels[i] = __builtin_bswap16(rgb565);
    for (int end = y + height; y < end; y += 4) {
        int next = y + 4 < end ? y + 4 : end;
        ESP_ERROR_CHECK(esp_lcd_panel_draw_bitmap(panel, x, y, x + width, next, pixels));
    }
    ESP_ERROR_CHECK(esp_lcd_panel_io_tx_param(io, -1, NULL, 0));
}

void indicator_set(bool active) {
    fill(54, 220, 132, 12, active ? 0x5ff6 : 0x29aa);
}

void indicator_init(void) {
    const gpio_num_t backlight = GPIO_NUM_2; // active low
    ESP_ERROR_CHECK(gpio_set_level(backlight, 1));
    const gpio_config_t light = {.pin_bit_mask = 1ULL << backlight, .mode = GPIO_MODE_OUTPUT};
    ESP_ERROR_CHECK(gpio_config(&light));
    const spi_bus_config_t bus = {
        .sclk_io_num = 3, .mosi_io_num = 5, .miso_io_num = -1,
        .quadwp_io_num = -1, .quadhd_io_num = -1,
    };
    ESP_ERROR_CHECK(spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO));
    const esp_lcd_panel_io_spi_config_t spi = {
        .cs_gpio_num = GPIO_NUM_4, .dc_gpio_num = GPIO_NUM_6, .pclk_hz = 20000000,
        .trans_queue_depth = 1, .lcd_cmd_bits = 8, .lcd_param_bits = 8,
    };
    ESP_ERROR_CHECK(esp_lcd_new_panel_io_spi(SPI2_HOST, &spi, &io));
    const esp_lcd_panel_dev_config_t config = {
        .reset_gpio_num = -1, .rgb_ele_order = LCD_RGB_ELEMENT_ORDER_RGB, .bits_per_pixel = 16,
    };
    ESP_ERROR_CHECK(esp_lcd_new_panel_st7789(io, &config, &panel));
    ESP_ERROR_CHECK(esp_lcd_panel_reset(panel));
    ESP_ERROR_CHECK(esp_lcd_panel_init(panel));
    ESP_ERROR_CHECK(esp_lcd_panel_invert_color(panel, true));
    fill(0, 0, 240, 320, 0x08a3);
    static const char mark[7][12] = {
        "##### .###.", "..#.. #...#", "..#.. #....", "..#.. .###.",
        "..#.. ....#", "..#.. #...#", "..#.. .###.",
    };
    for (int y = 0; y < 7; ++y)
        for (int x = 0; x < 11; ++x)
            if (mark[y][x] == '#') fill(54 + x * 12, 104 + y * 12, 12, 12, 0xffff);
    indicator_set(false);
    ESP_ERROR_CHECK(esp_lcd_panel_disp_on_off(panel, true));
    ESP_ERROR_CHECK(gpio_set_level(backlight, 0));
}
