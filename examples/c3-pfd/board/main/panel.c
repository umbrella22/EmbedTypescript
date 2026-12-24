// LCKFB ESP32-C3, same pins and panel configuration as EmbedTS indicator.c.
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include <stdint.h>
#include "esp_timer.h"
#ifdef PFD_FRAME_TRACE
#include "frame_trace.h"
#endif
#include "esp_rom_crc.h"
#include "esp_heap_caps.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "driver/gpio.h"
#include "esp_attr.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_panel_st7789.h"
#include "frame_clock.h"
#include "gallery_input.h"
#include <stdatomic.h>
#ifdef PFD_LIVE_COMPARE
#include "live_profile.h"
#endif
_Static_assert(configTICK_RATE_HZ == 1000, "PFD pacing uses millisecond ticks");
static esp_lcd_panel_io_handle_t io;
static esp_lcd_panel_handle_t panel;
static DMA_ATTR uint16_t pixels[2][240*16];
static unsigned staging, in_flight;
static bool dual, leased;
static bool busy;
#ifdef PFD_FRAME_TRACE
static uint32_t pack_start;
#endif
static unsigned live,peak,calls,blocks,tx;
extern void pfd_start(void);
extern void pfd_poll_download(void);
extern char take_page_request(void);
uint32_t clock_us(void){return (uint32_t)esp_timer_get_time();}
void probe_fail(unsigned line){
    printf("PFD_FAIL line=%u live=%u\n",line,live);
    fflush(stdout);
    for(;;) vTaskDelay(1000);
}
void *probe_alloc(size_t size,size_t align){
    void *p=heap_caps_aligned_alloc(align<8?8:align,size,MALLOC_CAP_8BIT|MALLOC_CAP_INTERNAL);
    if(!p)probe_fail(0);
    live+=size;
    calls++;
    blocks++;
    if(live>peak)peak=live;
    return p;
}
void probe_free(void *p,size_t size){
    live-=size;
    blocks--;
    heap_caps_free(p);
}
// At most one transfer is in flight. A second slot overlaps only
// preparation of the next payload, never two panel transactions.
void drain_transfer(void);
void select_staging(bool alternate){
    if(busy || leased)probe_fail(10);
    dual=alternate;
    staging=0;
}
uint16_t *pfd_buffer(void){
    if(leased)probe_fail(11);
    if(!dual)drain_transfer();
    if(busy && staging==in_flight)probe_fail(4);
    leased=true;
#ifdef PFD_FRAME_TRACE
    if(trace_row)pack_start=clock_us();
#endif
    return pixels[staging];
}
static unsigned crc,crc_us,bus_us,record[48][4];
bool pfd_measuring=true;
static unsigned elapsed[16], invocations[16];
void account(unsigned slot, unsigned usec){
    if(pfd_measuring){
        if(slot>=16)probe_fail(7);
        elapsed[slot]+=usec;
        invocations[slot]++;
    }
}
void mark_frame(size_t i,unsigned plan){
    // Exclude the first (forced-full) frame from primitive summaries.
    if(i==0){
        memset(elapsed,0,sizeof(elapsed));
        memset(invocations,0,sizeof(invocations));
    }
    if(!pfd_measuring)return;
    if(i>=48)probe_fail(3);
    record[i][0]=crc;record[i][1]=crc_us;record[i][2]=bus_us;record[i][3]=plan;
    crc=crc_us=bus_us=0;
}
// No pending DMA access may outlive a frame or a staging buffer lease.
void drain_transfer(void){
    if(!busy)return;
    unsigned t=pfd_measuring?clock_us():0;
#ifdef PFD_FRAME_TRACE
    if(trace_row)t=clock_us();
#endif
    ESP_ERROR_CHECK(esp_lcd_panel_io_tx_param(io,-1,NULL,0));
#ifdef PFD_FRAME_TRACE
    if(trace_row){
        // A pending lease means the next payload is ready to send.
        if(leased)trace_row->wait+=clock_us()-t;
        else trace_row->tail+=clock_us()-t;
    }
#endif
    busy=false;
    if(pfd_measuring)bus_us+=clock_us()-t;
}
void transmit(int x,int y,size_t w,size_t h){
    if(!leased || (busy && staging==in_flight))probe_fail(12);
    if(x<0||y<0||w==0||h==0||x+w>240||y+h>320||w*h>3840)probe_fail(1);
    unsigned t=pfd_measuring?clock_us():0;
    if(pfd_measuring){
        crc=esp_rom_crc32_le(crc,(const uint8_t *)pixels[staging],2*w*h);
        crc_us+=clock_us()-t;
    }
#ifdef PFD_FRAME_TRACE
    if(trace_row){
        t=clock_us();
        trace_row->pack+=t-pack_start;
        const uint32_t area[4]={(uint32_t)x,(uint32_t)y,(uint32_t)w,(uint32_t)h};
        uint32_t sig=esp_rom_crc32_le(trace_row->signature,(const uint8_t *)area,sizeof(area));
        trace_row->signature=esp_rom_crc32_le(sig,(const uint8_t *)pixels[staging],2*w*h);
        trace_row->check+=clock_us()-t;
        trace_row->windows++;
    }
#endif
    drain_transfer();
#ifdef PFD_FRAME_TRACE
    if(trace_row)t=clock_us();
#endif
    if(pfd_measuring)t=clock_us();
    ESP_ERROR_CHECK(esp_lcd_panel_draw_bitmap(panel,x,y,x+w,y+h,pixels[staging]));
#ifdef PFD_FRAME_TRACE
    if(trace_row)trace_row->submit+=clock_us()-t;
#endif
    leased=false;
    in_flight=staging;
    if(dual)staging^=1;
    busy=true;
    if(pfd_measuring){bus_us+=clock_us()-t;tx++;}
}
void wait_frame(unsigned elapsed, bool sensors, unsigned prep, unsigned pixels){
    static frame_clock_t clock;
    bool relative = !sensors;
#ifdef PFD_LIVE_COMPARE
    if (sensors) {
        live_profile(esp_timer_get_time(), elapsed, prep, pixels);
        relative = relative_delay();
    }
#else
    (void)prep;
    (void)pixels;
#endif
#ifdef PFD_FRAME_TRACE
    if(sensors)trace_complete(esp_timer_get_time(),elapsed,prep,pixels);
#endif
    pfd_poll_download();
    static bool visible;
    if(!visible){ESP_ERROR_CHECK(gpio_set_level(GPIO_NUM_2,0));visible=true;}
    if (relative) {
        // Preserve the replay timing protocol and the sensor control arm.
        clock = (frame_clock_t){0};
        vTaskDelay(elapsed < 33333 ? (33333 - elapsed + 999) / 1000 : 1);
    } else {
        unsigned ticks=frame_ticks(&clock, esp_timer_get_time(), elapsed);
#ifdef PFD_FRAME_TRACE
        trace_deadline(clock.deadline);
#endif
        vTaskDelay(ticks);
    }
}
typedef struct{unsigned build,render,io,px,flush,loop_us;} sample_t;
// UART data is independently verifiable. Send redundant batches only
// after measurement. Host accepts a complete CRC-valid copy or reports a gap.
static void line(const char *format, ...){
    char text[256];
    va_list args;
    va_start(args,format);
    int n=vsnprintf(text,sizeof(text),format,args);
    va_end(args);
    if(n<=0 || n>=(int)sizeof(text))probe_fail(4);
    uint32_t checksum=esp_rom_crc32_le(0,(const uint8_t *)text,n);
    printf("@%s*%08x\n",text,(unsigned)checksum);
}
// Replay the most recent full-width bottom strip at its original position.
// No conversion, CRC or drawing is included in this isolated bus control.
void measure_bus(void){
    if(busy)probe_fail(6);
    unsigned start=clock_us();
    for(unsigned i=0;i<20;i++){
        ESP_ERROR_CHECK(esp_lcd_panel_draw_bitmap(panel,0,304,240,320,pixels[0]));
        ESP_ERROR_CHECK(esp_lcd_panel_io_tx_param(io,-1,NULL,0));
    }
    unsigned duration=clock_us()-start;
    for(unsigned copy=0;copy<3;copy++)line("S 0 0 20 %u",duration);
}
void summarize(int engine,int k,const sample_t *s,size_t n,unsigned *heap,const unsigned *backend){
    multi_heap_info_t info;
    if(!heap_caps_check_integrity_all(true))probe_fail(2);
    heap_caps_get_info(&info,MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT);
    heap[0]=info.total_free_bytes;heap[1]=info.minimum_free_bytes;heap[2]=info.largest_free_block;
    unsigned stack=(unsigned)uxTaskGetStackHighWaterMark(NULL);
    for(unsigned copy=0;copy<3;copy++){
        line("D %d %d %u %u %u %u %u %u %u",engine,k,backend[0],backend[1],backend[2],
             backend[3],backend[4],backend[5],backend[6]);
        line("B %d %d %u %u %u %u %u %u %u %u %u",engine,k,heap[0],heap[1],heap[2],
            stack,live,peak,blocks,calls,tx);
        for(unsigned a=0;a<(engine>=3 ? 16 : 8);a++)
            line("P %d %d %u %u %u",engine,k,a,elapsed[a],invocations[a]);
        for(size_t i=0;i<n;i++){
            line("F %d %d %u %u %u %u %u %u %u %u %u %u %u",engine,k,(unsigned)i,
              s[i].build,s[i].render,s[i].io,s[i].px,s[i].flush,s[i].loop_us,record[i][0],record[i][1],record[i][2],record[i][3]);
            if(i%8==7)vTaskDelay(4);
        }
        fflush(stdout);
        vTaskDelay(17);
    }
    calls=tx=0;peak=live;
}
void scope_packet(const uint8_t *p,size_t len){
    for(int copy=0;copy<3;copy++){
        printf("SCOPE ");
        for(size_t i=0;i<len;i++)printf("%02x",p[i]);
        printf("\n");
        fflush(stdout);
        vTaskDelay(10);
    }
}
// The payload CRC, software timing hooks and phase stamps are off.
// Emit timing records only after all 48 steps and their drains.
void light_report(int round,int engine,int scene,const sample_t *s){
    if(pfd_measuring || busy || leased || !heap_caps_check_integrity_all(true))probe_fail(13);
    for(unsigned copy=0;copy<3;++copy){
        for(unsigned i=0;i<48;++i){
            line("L %d %d %u %u %u %u %u",round*7+engine,scene,i,
                 s[i].render,s[i].loop_us,s[i].px,s[i].flush);
            if(i%8==7)vTaskDelay(4);
        }
        fflush(stdout);
        vTaskDelay(17);
    }
}
void stop_trace(void){pfd_measuring=false;}
void sample_end(void){
    for(int i=0;i<3;i++){
        printf("PFD_DONE TSX_LIVE\n");
        fflush(stdout);
        vTaskDelay(20);
    }
}
void app_main(void){
    const gpio_num_t backlight = GPIO_NUM_2; // active low
    ESP_ERROR_CHECK(gpio_set_level(backlight, 1));
    const gpio_config_t light = {.pin_bit_mask = 1ULL << backlight, .mode = GPIO_MODE_OUTPUT};
    ESP_ERROR_CHECK(gpio_config(&light));
    const spi_bus_config_t bus = {
        .max_transfer_sz = sizeof(pixels[0]), .sclk_io_num = 3, .mosi_io_num = 5, .miso_io_num = -1,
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
    ESP_ERROR_CHECK(esp_lcd_panel_disp_on_off(panel,true));
    printf("PFD_START RGB565 240x320 SPI=20000000 rows=16 target_us=33333\n");
    pfd_start();
}

// GPIO9 is a boot strap. Start sampling only after normal startup, and
// only for the gallery. A short press can fit entirely inside one slow frame.
static gallery_selection_t selection;
static atomic_uint presses;
static gallery_key_t key;

static void sample_boot(void *arg)
{
    (void)arg;
    if (gallery_sample(&key, gpio_get_level(GPIO_NUM_9) == 0, esp_timer_get_time())) {
        atomic_fetch_add_explicit(&presses, 1, memory_order_relaxed);
    }
}

int gallery_page(void)
{
    static esp_timer_handle_t timer;
    if (!timer) {
        const gpio_config_t input = {
            .pin_bit_mask = 1ULL << GPIO_NUM_9,
            .mode = GPIO_MODE_INPUT,
            .pull_up_en = GPIO_PULLUP_ENABLE,
        };
        ESP_ERROR_CHECK(gpio_config(&input));
        const esp_timer_create_args_t config = {
            .callback = sample_boot, .name = "gallery_boot", .skip_unhandled_events = true,
        };
        key.since = esp_timer_get_time();
        ESP_ERROR_CHECK(esp_timer_create(&config, &timer));
        ESP_ERROR_CHECK(esp_timer_start_periodic(timer, 5000));
    }
    return (int)selection.page;
}

// One gallery page is a 120-frame sample. Log only after the last drain.
// This is firmware work and completion cadence, not optical panel scanout.
bool gallery_complete(int page, unsigned step, unsigned prep, unsigned work,
                      unsigned pixels_sent, unsigned flushes, unsigned commands)
{
    static uint32_t times[120];
    static unsigned begin, build, px, windows, draws, late;
    static bool visible;
    const unsigned budget = page == 0 ? 33333 : 40000;
    const unsigned end = clock_us();
    if (busy || leased || step >= 120) probe_fail(14);
    if (!visible) {
        ESP_ERROR_CHECK(gpio_set_level(GPIO_NUM_2, 0));
        visible = true;
    }
    if (step == 0) {
        build = px = windows = draws = late = 0;
        begin = end; // 119 completion intervals, 120 work samples
        calls = 0; // count allocations after the first presentation
    }
    times[step] = work;
    build += prep;
    px += pixels_sent;
    windows += flushes;
    draws += commands;
    late += work > budget;
    if (step == 119) {
        if (!heap_caps_check_integrity_all(true)) probe_fail(15);
        for (unsigned i = 1; i < 120; ++i) {
            uint32_t v = times[i];
            unsigned j = i;
            while (j > 0 && times[j-1] > v) {
                times[j] = times[j-1];
                --j;
            }
            times[j] = v;
        }
        line("G %d 120 %u %u %u %u %u %u %u %u %u %u %u %u", page, end-begin,
             times[113], times[118], times[119], late, build, draws, px, windows,
             (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT),
             (unsigned)uxTaskGetStackHighWaterMark(NULL), calls);
        fflush(stdout);
    }
    pfd_poll_download();
    const char request = take_page_request();
    const unsigned count = atomic_exchange_explicit(&presses, 0, memory_order_relaxed);
    const bool restart = gallery_advance(&selection, step == 119, count, request);
    const unsigned elapsed_us = work + clock_us() - end;
    vTaskDelay(elapsed_us < budget ? (budget - elapsed_us + 999) / 1000 : 1);
    return restart;
}

// Called synchronously from the gallery service on the display task.
bool gallery_automatic(void) { return selection.automatic; }
