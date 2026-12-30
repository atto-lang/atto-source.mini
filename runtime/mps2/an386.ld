/* Restricted test windows within the MPS2 AN386 memory map. */
ENTRY(Reset_Handler)
MEMORY {
  FLASH (rx) : ORIGIN = 0, LENGTH = 16K
  RAM (rw) : ORIGIN = 0x20000000, LENGTH = 8K
}
_stack_top = ORIGIN(RAM) + LENGTH(RAM);
_stack_limit = _stack_top - 2048;
SECTIONS {
  .vectors : { KEEP(*(.vectors)) } > FLASH
  .text : { *(.text*) *(.rodata*) . = ALIGN(4); } > FLASH
  .data : {
    _data_start = .;
    *(.data*)
    . = ALIGN(4);
    _data_end = .;
  } > RAM AT> FLASH
  _data_load = LOADADDR(.data);
  .bss (NOLOAD) : {
    _bss_start = .;
    *(.bss*) *(COMMON)
    . = ALIGN(4);
    _bss_end = .;
  } > RAM
  ASSERT(SIZEOF(.vectors) == 192, "expected 48 exception vectors")
  ASSERT(_bss_end <= _stack_limit, "static data overlaps reserved stack")
}
