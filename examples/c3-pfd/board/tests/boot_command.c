#include "../main/boot_command.h"
#include <assert.h>

static boot_result_t send_line(boot_command_t *s, const char *text, int64_t t)
{
    while (*text) assert(boot_feed(s, (uint8_t)*text++, t) == BOOT_NONE);
    return boot_feed(s, '\n', t);
}

int main(void)
{
    boot_command_t s = {0};
    const char *ask = "PFD/1 BOOT?";
    const char *enter = "PFD/1 ENTER 000000ab";
    assert(send_line(&s, enter, 1) == BOOT_NONE);
    assert(send_line(&s, "noise PFD/1 BOOT?", 2) == BOOT_NONE);
    assert(send_line(&s, ask, 0xab) == BOOT_READY);
    assert(send_line(&s, "PFD/1 ENTER 000000ac", 200) == BOOT_NONE);
    assert(send_line(&s, enter, 201) == BOOT_NONE);
    assert(send_line(&s, ask, 0xab) == BOOT_READY);
    assert(send_line(&s, enter, 0xab + 3000000) == BOOT_NONE);
    assert(send_line(&s, ask, 0xab) == BOOT_READY);
    assert(boot_feed(&s, 0, 180) == BOOT_NONE);
    assert(send_line(&s, enter, 200) == BOOT_NONE);
    for (int i = 0; i < 256; ++i) assert(boot_feed(&s, 'a', 300) == BOOT_NONE);
    assert(send_line(&s, ask, 500) == BOOT_NONE);
    assert(send_line(&s, ask, 0x1000000abLL) == BOOT_READY);
    assert(send_line(&s, enter, 0x1000000acLL) == BOOT_ENTER);
    assert(send_line(&s, enter, 0x1000000adLL) == BOOT_NONE);
    assert(send_line(&s, ask, 0xab) == BOOT_READY);
    assert(send_line(&s, "PFD/1 PAGE 0", 180) == BOOT_PAGE);
    assert(send_line(&s, enter, 200) == BOOT_NONE);
    assert(send_line(&s, "PFD/1 PAGE 5", 202) == BOOT_PAGE);
    assert(send_line(&s, "PFD/1 PAGE AUTO", 203) == BOOT_PAGE);
    assert(send_line(&s, "PFD/1 PAGE 6", 204) == BOOT_NONE);
    assert(send_line(&s, "PFD/1 PAGE 50", 205) == BOOT_NONE);
    assert(send_line(&s, "PFD/1 PAGE ", 206) == BOOT_NONE);
    puts("PFD boot handshake passed");
}
