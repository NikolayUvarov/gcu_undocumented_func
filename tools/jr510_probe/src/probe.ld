/* Run wherever it is loaded: build.py links it at two bases and requires the same bytes. */
ENTRY(_start)
SECTIONS
{
	. = LOAD_ADDR;
	.text : { KEEP(*(.text.head)) *(.text*) }
	.rodata : { *(.rodata*) }
	.data : { *(.data*) }
	. = ALIGN(16);
	_image_end = .;
	.bss (NOLOAD) : { __bss_start = .; *(.bss*) *(COMMON) . = ALIGN(16); __bss_end = .; }
	. = ALIGN(16);
	. = . + 0x10000;
	__stack_top = .;
	. = ALIGN(4096);
	_end = .;
	/DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) *(.dynamic) *(.dynsym) *(.dynstr) *(.hash) *(.gnu.hash) *(.interp) }
}
