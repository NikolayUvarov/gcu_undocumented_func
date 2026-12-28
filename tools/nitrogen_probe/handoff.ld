ENTRY(_start)
SECTIONS {
    . = 0;
    .text : { KEEP(*(.entry)) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.*) }
    .forbidden : { *(.data .data.* .bss .bss.* .got .got.*) }
    .relocs : { *(.rela.*) }
    ASSERT(SIZEOF(.relocs) == 0, "unresolved runtime relocations")
    ASSERT(SIZEOF(.forbidden) == 0, "handoff must be position independent without static storage")
    .kernel ALIGN(4096) : { KEEP(*(.kernel)) }
    ASSERT(SIZEOF(.kernel) <= 786432, "kernel placement too large")
    .stack : { . = ALIGN(4096); . += 16384; stack_top = .; BYTE(0); . = ALIGN(4096); }
    .scratch : { scratch_start = .; KEEP(*(.scratch)) image_end = .; }
    ASSERT(scratch_start == stack_top + 4096, "missing gap between stack and workspace")
    ASSERT(SIZEOF(.scratch) == 0 || SIZEOF(.scratch) == 65536, "wrong workspace size")
    /DISCARD/ : { *(.comment .note* .eh_frame*) }
}
