#pragma once

#include <stdbool.h>
#include <stdint.h>

// QMI8658C CTRL2/3. Bit 7 requests self-test and must stay clear.
// The same ODR code keeps accelerometer and gyro samples synchronized.
enum { QMI_ACCEL = 0x15, QMI_GYRO = 0x55 };
_Static_assert((QMI_ACCEL >> 4) == 1 && (QMI_GYRO >> 4) == 5, "4g and 512 dps, no self-test");

static inline int16_t sensor_word(const uint8_t *p)
{
    return (int16_t)(p[0] | (uint16_t)p[1] << 8);
}

static inline bool climate_pair(const uint8_t data[6], uint16_t *temp, uint16_t *humidity)
{
    for (int i = 0; i < 2; i++) {
        uint8_t crc = 0xff;
        for (int b = 0; b < 2; b++) {
            crc ^= data[3*i+b];
            for (int bit = 0; bit < 8; bit++)
                crc = (crc << 1) ^ ((crc & 0x80) ? 0x31 : 0);
        }
        if (crc != data[3*i+2]) return false;
    }
    *temp = (data[0] << 8) | data[1];
    *humidity = (data[3] << 8) | data[4];
    return true;
}

// FT6336 TD_STATUS followed by the first contact, in panel coordinates.
static inline int32_t touch_position(const uint8_t data[5])
{
    unsigned x = ((data[1] & 15) << 8) | data[2];
    unsigned y = ((data[3] & 15) << 8) | data[4];
    if ((data[0] & 15) != 1 || (data[1] >> 6) == 1 || x >= 240 || y >= 320) return -1;
    return (int32_t)(x + (y << 16));
}
