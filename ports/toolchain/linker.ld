/* Linker script for ported C11/C++23/Rust static PIE binaries on MIND Core ABI 54+ (650-DEV-0002, 650-DEV-0003, 650-DEV-0018, 650-DEV-0020). */
ENTRY(_start)
PHDRS {
    text PT_LOAD FLAGS(5);
    rodata PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
    dynamic PT_DYNAMIC FLAGS(6);
    request PT_NOTE FLAGS(4);
    tls PT_TLS FLAGS(4);
    eh_frame PT_GNU_EH_FRAME FLAGS(4);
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
    .mind_request : ALIGN(4) {
        KEEP(*(.note.mind.request .mind_request))
    } :rodata :request
    .mind_about : {
        KEEP(*(.mind_about))
    } :rodata
    .eh_frame_hdr : ALIGN(4) {
        PROVIDE_HIDDEN(__eh_frame_hdr_start = .);
        *(.eh_frame_hdr)
        PROVIDE_HIDDEN(__eh_frame_hdr_end = .);
    } :rodata :eh_frame
    .eh_frame : ALIGN(8) {
        PROVIDE_HIDDEN(__eh_frame_start = .);
        *(.eh_frame .eh_frame.*)
        PROVIDE_HIDDEN(__eh_frame_end = .);
    } :rodata
    .gcc_except_table : ALIGN(4) {
        *(.gcc_except_table .gcc_except_table.*)
    } :rodata
    .dynsym : { *(.dynsym) } :rodata
    .gnu.hash : { *(.gnu.hash) } :rodata
    .hash : { *(.hash) } :rodata
    .dynstr : { *(.dynstr) } :rodata
    .rela.dyn : { *(.rela.dyn .rela.*) } :rodata
    .tdata : ALIGN(64) {
        *(.tdata .tdata.* .gnu.linkonce.td.*)
    } :rodata :tls
    .tbss (NOLOAD) : {
        *(.tbss .tbss.* .gnu.linkonce.tb.*)
        *(.tcommon)
    } :tls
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
        *(.comment*)
        *(.note.GNU-stack)
        *(.note.gnu.*)
        *(.note.ABI-tag)
    }
}
