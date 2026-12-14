ENTRY(_start)
MEMORY { ram (rwx) : ORIGIN = 0x80000000, LENGTH = 128K }
PHDRS { code PT_LOAD FLAGS(5); rw PT_LOAD FLAGS(6); }
SECTIONS {
    .text : { KEEP(*(.text.start)) *(.text .text.*) } >ram :code
    .rodata : { *(.srodata* .rodata*) } >ram
    .data : { *(.sdata* .data*) } >ram :rw
    .bss (NOLOAD) : {
        . = ALIGN(16); __bss_start = .;
        *(.sbss* .bss* COMMON)
        . = ALIGN(16); __bss_end = .;
    } >ram
    .stack (NOLOAD) : {
        __stack_base = .; . += 8192; __stack_top = .;
    } >ram
}
