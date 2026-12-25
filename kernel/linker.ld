ENTRY(_start)
SECTIONS {
    . = 0x0;
    .text : { *(.text._start) . = ALIGN(4096); *(.text.mem_words) *(.text .text.*) } /* mem_words within one page (000-KRN-0445) */
    .rodata : { *(.rodata .rodata.*) }
    .data : { *(.data .data.*) }
    .bss : { *(.bss .bss.*) }
    __kernel_end = .; /* end of the kernel image (STAT_PHYSMAP) */
    /DISCARD/ : { *(.eh_frame) }
}
