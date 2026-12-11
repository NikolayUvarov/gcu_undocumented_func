/* Linker script for ported C11/C++23 static PIE binaries on MIND Core (650-DEV-0002, 650-DEV-0003). */
ENTRY(_start)
PHDRS {
    text PT_LOAD FLAGS(5);
    rodata PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
    dynamic PT_DYNAMIC FLAGS(6);
}
SECTIONS {
    . = 0;
    .text : {
        KEEP(*(.text._start))
        *(.text .text.*)
    } :text
    . = ALIGN(4096);
    .rodata : {
        *(.rodata .rodata.*)
    } :rodata
    .mind_request : {
        KEEP(*(.mind_request))
    } :rodata
    .mind_about : {
        KEEP(*(.mind_about))
    } :rodata
    .dynsym : { *(.dynsym) } :rodata
    .gnu.hash : { *(.gnu.hash) } :rodata
    .hash : { *(.hash) } :rodata
    .dynstr : { *(.dynstr) } :rodata
    .rela.dyn : { *(.rela.dyn .rela.*) } :rodata
    . = ALIGN(4096);
    .init_array : ALIGN(8) {
        PROVIDE_HIDDEN(__init_array_start = .);
        KEEP(*(SORT_BY_INIT_PRIORITY(.init_array.*) SORT_BY_INIT_PRIORITY(.ctors.*)))
        KEEP(*(.init_array .ctors))
        PROVIDE_HIDDEN(__init_array_end = .);
    } :data
    .data.rel.ro : { *(.data.rel.ro .data.rel.ro.*) } :data
    .data : {
        *(.data .data.*)
        *(.got .got.*)
    } :data
    .dynamic : { *(.dynamic) } :data :dynamic
    .bss (NOLOAD) : {
        *(.bss .bss.*)
        *(COMMON)
    } :data
    /DISCARD/ : {
        *(.eh_frame*)
        *(.gcc_except_table*)
        *(.comment*)
        *(.note*)
    }
}
