// One owner, no callbacks. Each transaction has a finite timeout. The climate
// conversion runs across display frames so the UI never waits for conversion.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include "driver/i2c_master.h"
#include "esp_timer.h"
#ifdef PFD_FRAME_TRACE
#include "frame_trace.h"
#endif
#include "sensor_data.h"

static i2c_master_dev_handle_t imu, compass, climate, touch;
static i2c_master_bus_handle_t bus;
static int64_t next_init, next_climate, climate_until, mag_until, next_log;
static int16_t mag_x, mag_y;
static uint16_t temp, humidity;
static unsigned phase;
static bool imu_ok, mag_ok;

static bool read_regs(i2c_master_dev_handle_t dev, uint8_t reg, uint8_t *buf, size_t len)
{
    return dev && i2c_master_transmit_receive(dev, &reg, 1, buf, len, 8) == ESP_OK;
}

static bool write_pair(i2c_master_dev_handle_t dev, uint8_t reg, uint8_t val)
{
    const uint8_t pair[] = {reg, val};
    return dev && i2c_master_transmit(dev, pair, 2, 8) == ESP_OK;
}

static i2c_master_dev_handle_t attach(i2c_master_bus_handle_t bus, uint8_t address)
{
    const i2c_device_config_t cfg = {
        .dev_addr_length = I2C_ADDR_BIT_LEN_7,
        .device_address = address,
        .scl_speed_hz = 400000,
    };
    i2c_master_dev_handle_t dev = NULL;
    return i2c_master_bus_add_device(bus, &cfg, &dev) == ESP_OK ? dev : NULL;
}

static void configure(int64_t now)
{

    next_init = now + 2000000;
    if (!bus) {
        const i2c_master_bus_config_t cfg = {
            .i2c_port = I2C_NUM_0, .sda_io_num = GPIO_NUM_0, .scl_io_num = GPIO_NUM_1,
            .clk_source = I2C_CLK_SRC_DEFAULT, .glitch_ignore_cnt = 7,
            .flags.enable_internal_pullup = true,
        };
        if (i2c_new_master_bus(&cfg, &bus) != ESP_OK) return;
    }
    if (!imu) imu = attach(bus, 0x6a);
    if (!compass) compass = attach(bus, 0x0d);
    if (!climate) climate = attach(bus, 0x70);
    uint8_t id;
    // QMI8658C, incrementing register reads, +/-4 g, +/-512 deg/s.
    if (!imu_ok) {
        uint8_t ctrl[2];
        imu_ok = read_regs(imu, 0, &id, 1) && id == 5 &&
            write_pair(imu, 8, 0) && write_pair(imu, 2, 0x40) &&
            write_pair(imu, 3, QMI_ACCEL) && write_pair(imu, 4, QMI_GYRO) &&
            read_regs(imu, 3, ctrl, sizeof(ctrl)) &&
            ctrl[0] == QMI_ACCEL && ctrl[1] == QMI_GYRO &&
            write_pair(imu, 8, 3);
    }
    if (!mag_ok) {
        mag_ok = read_regs(compass, 13, &id, 1) && id == 0xff &&
            write_pair(compass, 11, 1) && write_pair(compass, 9, 5);
    }
}

static void environment(int64_t now)
{
    if (!climate || now < next_climate) return;
    uint8_t data[6];
    if (phase == 0 && write_pair(climate, 0x35, 0x17)) {
        phase = 1;
        next_climate = now + 1000;
        return;
    }
    if (phase == 1 && write_pair(climate, 0x7c, 0xa2)) {
        phase = 2;
        next_climate = now + 20000;
        return;
    }
    climate_until = 0;
    if (phase == 2 && i2c_master_receive(climate, data, sizeof(data), 8) == ESP_OK) {
        if (climate_pair(data, &temp, &humidity)) {
            climate_until = now + 2500000;
        }
    }
    if (phase) write_pair(climate, 0xb0, 0x98);
    phase = 0;
    next_climate = now + 1000000;
}

// Caller supplies ten i32 slots. Flags are IMU, horizontal field, climate.
void pfd_snapshot(int32_t out[10])
{
    int64_t now = esp_timer_get_time();
    if (now >= next_init) configure(now);
    uint8_t data[12], status;
    out[0] = 0;
    if (imu_ok) {
        if (!read_regs(imu, 46, &status, 1)) imu_ok = false;
        else if ((status & 3) == 3) {
            imu_ok = read_regs(imu, 53, data, 12);
            if (imu_ok) {
                for (int i = 0; i < 3; ++i) out[i+1] = sensor_word(data+2*i);
                out[4] = sensor_word(data+10);
                out[0] |= 1;
            }
        }
    }
    if (mag_ok) {
        if (!read_regs(compass, 6, &status, 1)) mag_ok = false;
        else if (status & 3) {
            mag_ok = read_regs(compass, 0, data, 6);
            if (mag_ok && !(status & 2)) {
                mag_x = sensor_word(data);
                mag_y = sensor_word(data+2);
                mag_until = now + 150000;
            } else mag_until = 0;
        }
    }
    if (mag_ok && now < mag_until && (mag_x || mag_y)) {
        out[0] |= 2;
        out[5] = mag_x;
        out[6] = mag_y;
    }
    environment(now);
    if (now < climate_until) {
        out[0] |= 4;
        out[7] = temp;
        out[8] = humidity;
    }
    out[9] = (int32_t)(esp_timer_get_time() - now);
    // Each snapshot follows the previous frame's drain and pacing delay.
    static int64_t start;
    static unsigned frames, incomplete;
    ++frames;
    if (out[0] != 7) ++incomplete;
    if (now >= next_log) {
        printf("PFD_SENSORS valid=%d acc=%d,%d,%d gz=%d mag=%d,%d rawTH=%d,%d us=%d frames=%u elapsed_us=%lld incomplete=%u\n",
               (int)out[0],(int)out[1],(int)out[2],(int)out[3],(int)out[4],
               (int)out[5],(int)out[6],(int)out[7],(int)out[8],(int)out[9],
               frames - 1, start ? (long long)(now - start) : 0, incomplete);
        start = now;
        frames = 1;
        incomplete = 0;
        next_log = now + 2000000;
    }
#ifdef PFD_FRAME_TRACE
    // Substitute the app input only after reporting the physical sample.
    trace_input(out);
#endif
}

// Share the existing bus on the UI owner. Touch is optional and read-only.
int32_t gallery_contact(void)
{
    int64_t now = esp_timer_get_time();
    static int64_t retry;
    if (now < retry) return -1;
    if (!bus && now >= next_init) configure(now);
    if (!bus) return -1;
    if (!touch) touch = attach(bus, 0x38);
    uint8_t data[5];
    if (!read_regs(touch, 2, data, sizeof(data))) {
        retry = now + 2000000;
        return -1;
    }
    return touch_position(data);
}
