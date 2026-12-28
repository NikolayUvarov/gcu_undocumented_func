ENTRY(_start)
SECTIONS {
    . = 0x40080000;
    .text : { KEEP(*(.entry)) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.*) }
    .data : { *(.data .data.* .got .got.*) }
    .forbidden : { *(.bss .bss.*) }
    .relocs : { *(.rela.*) }
    ASSERT(SIZEOF(.relocs) == 0, "unexpected relocations")
    ASSERT(SIZEOF(.forbidden) == 0, "unexpected dynamic data")
    .kernel ALIGN(4096) : { KEEP(*(.kernel)) }
    .arena ALIGN(4096) : { KEEP(*(.arena)) image_end = .; }
    ASSERT(image_end <= 0x40400000, "Image reaches test heap")
    /DISCARD/ : { *(.comment .note* .eh_frame*) }
}
