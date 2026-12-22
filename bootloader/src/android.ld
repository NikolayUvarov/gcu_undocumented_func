ENTRY(_start)
SECTIONS {
    . = 0;
    .text : { KEEP(*(.entry)) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.*) }
    .dynsym : { *(.dynsym) }
    .dynstr : { *(.dynstr) }
    .gnu.hash : { *(.gnu.hash) }
    .hash : { *(.hash) }
    .dynamic : { *(.dynamic) }
    .rela.dyn ALIGN(8) : { HIDDEN(relas = .); *(.rela.*) HIDDEN(relas_end = .); }
    .pointers ALIGN(8) : { HIDDEN(ptrs = .); *(.data.rel.ro .data.rel.ro.* .got .got.*) HIDDEN(ptrs_end = .); }
    .forbidden : { *(.data .data.* .bss .bss.* .plt .plt.*) }
    ASSERT(SIZEOF(.forbidden) == 0 && SIZEOF(.rela.dyn) % 24 == 0, "unexpected loader data")
    ASSERT(. < 1M, "Image entry references out of reach")
    .kernel ALIGN(4096) : { KEEP(*(.kernel)) }
    .workspace ALIGN(4096) : {
        . += 256K;
        record = .;
        . += 8192;
        copied_fdt = .;
        . += 2M;
        heap = .;
        . += 16M;
        frames = .;
        . += 16M - 1;
        BYTE(0)
        image_end = .;
    }
    ASSERT(image_end < 64M, "unexpected trial Image size")
    /DISCARD/ : { *(.comment .note* .eh_frame*) }
}
