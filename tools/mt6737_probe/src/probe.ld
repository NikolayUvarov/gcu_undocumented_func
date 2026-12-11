/* One layout for every variant: code at LOAD_ADDR, bss and stack well apart from it. */
ENTRY(_start)
SECTIONS
{
	. = LOAD_ADDR;
	.text : { KEEP(*(.text.head)) *(.text*) }
	.rodata : { *(.rodata*) }
	.data : { *(.data*) }
	. = ALIGN(4);
	_image_end = .;
	.bss BSS_ADDR (NOLOAD) : { __bss_start = .; *(.bss*) *(COMMON) . = ALIGN(4); __bss_end = .; }
	/DISCARD/ : { *(.ARM.exidx*) *(.ARM.attributes) *(.comment) *(.note*) *(.eh_frame*) }
}
