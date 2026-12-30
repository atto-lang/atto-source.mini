ENTRY(_start)
MEMORY {
  IMAGE (rx) : ORIGIN = 0x80000000, LENGTH = 16K
  RAM (rw) : ORIGIN = 0x80004000, LENGTH = 8K
}
_stack_top = ORIGIN(RAM) + LENGTH(RAM);
_stack_limit = _stack_top - 2048;
__global_pointer$ = ORIGIN(RAM) + 0x800;
SECTIONS {
  .text : { KEEP(*(.text.init)) *(.text*) *(.rodata*) *(.srodata*) . = ALIGN(8); } > IMAGE
  .data : {
    _data_start = .;
    *(.data*) *(.sdata*) *(.got*)
    . = ALIGN(8);
    _data_end = .;
  } > RAM AT> IMAGE
  _data_load = LOADADDR(.data);
  .bss (NOLOAD) : {
    _bss_start = .;
    *(.bss*) *(.sbss*) *(COMMON)
    . = ALIGN(8);
    _bss_end = .;
  } > RAM
  ASSERT(_start == ORIGIN(IMAGE), "invalid boot entry")
  ASSERT(_bss_end <= _stack_limit, "static data overlaps reserved stack")
}
