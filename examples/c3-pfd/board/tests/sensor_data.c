#include <assert.h>
#include "../main/sensor_data.h"

int main(void)
{
    uint8_t contact[5] = {1,0,239,1,63};
    assert(touch_position(contact)==(239 | (319 << 16)));
    contact[4]++;
    assert(touch_position(contact)==-1);
    contact[4]=0; contact[2]=240;
    assert(touch_position(contact)==-1);
    contact[2]=0; contact[1]=0x40;
    assert(touch_position(contact)==-1);
    contact[1]=0; contact[0]=2;
    assert(touch_position(contact)==-1);
    uint8_t data[6] = {0xbe, 0xef, 0x92, 0, 0, 0x81};
    uint16_t temp = 0, rh = 0;
    assert(sensor_word(data) == -4162);
    assert(climate_pair(data, &temp, &rh));
    assert(temp == 0xbeef && rh == 0);
    for (int i = 0; i < 48; ++i) {
        data[i/8] ^= 1u << (i%8);
        temp = rh = 99;
        assert(!climate_pair(data, &temp, &rh));
        assert(temp == 99 && rh == 99);
        data[i/8] ^= 1u << (i%8);
    }
}
