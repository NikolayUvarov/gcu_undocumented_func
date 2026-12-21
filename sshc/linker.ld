ENTRY(_start)
PHDRS {
    text PT_LOAD FLAGS(5);
    rodata PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
    dynamic PT_DYNAMIC FLAGS(6);
    request PT_NOTE FLAGS(4);
    stack PT_GNU_STACK FLAGS(6);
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
    /* sshc's stack, PT_GNU_STACK's size (262-KRN-0164): 256 KiB, as ssh.wit's receive answer holds 16 KiB of data
       and its decode, receive and the session's loop copy it, past the 64 KiB a program gets otherwise (265-APP-0169). */
    .stack (NOLOAD) : { . = . + 0x40000; } :stack
    /DISCARD/ : { *(.eh_frame) }
}
