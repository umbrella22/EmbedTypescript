/* Native modules use panic=abort and do not unwind. */
SECTIONS {
    /DISCARD/ : { *(.eh_frame .eh_frame.* .eh_frame_hdr) }
}
INSERT AFTER .text;

VERSION {
    {
        global: app_entry;
        local: *;
    };
}
