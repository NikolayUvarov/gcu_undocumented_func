ENTRY(_start)
PHDRS {
    stack PT_GNU_STACK FLAGS(6);
    text PT_LOAD FLAGS(5);
    rodata PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
    dynamic PT_DYNAMIC FLAGS(6);
    request PT_NOTE FLAGS(4);
}
SECTIONS {
    . = 0;
    .text : { *(.text._start) *(.text .text.*) } :text
    . = ALIGN(4096);
    .rodata : { *(.rodata .rodata.*) } :rodata
    .mind_request : ALIGN(4) { KEEP(*(.mind_request .note.mind.request)) } :rodata :request
    .mind_about : { KEEP(*(.mind_about)) } :rodata
    .dynsym : { *(.dynsym) } :rodata
    .gnu.hash : { *(.gnu.hash) } :rodata
    .hash : { *(.hash) } :rodata
    .dynstr : { *(.dynstr) } :rodata
    .rela.dyn : { *(.rela.dyn) } :rodata
    . = ALIGN(4096);
    .data : { *(.data .data.*) *(.got .got.*) } :data
    .dynamic : { *(.dynamic) } :data :dynamic
    .bss (NOLOAD) : { *(.bss .bss.*) } :data
    /* The stack the program asks for, 512 KiB: a PDF file's page is drawn by parts within one another (266-APP-0329); no memory of the image. */
    .stack (NOLOAD) : { . = . + 0x80000; } :stack
    /DISCARD/ : { *(.eh_frame) }
}
