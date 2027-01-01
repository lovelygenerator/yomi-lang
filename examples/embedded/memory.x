/* MPS2 AN386: 4 MB of code memory at 0, 4 MB of data memory at 0x2000_0000 and 16 MB of external memory at 0x2100_0000 */
MEMORY
{
  FLASH : ORIGIN = 0x00000000, LENGTH = 4M
  RAM : ORIGIN = 0x20000000, LENGTH = 4M
  EXTERNAL : ORIGIN = 0x21000000, LENGTH = 16M
}

/* With the compiler, the code and the constants together are more than 4 MB: the constants go to the external memory */
SECTIONS
{
  .rodata_external : ALIGN(4)
  {
    *(.rodata .rodata.*);
    . = ALIGN(4);
  } > EXTERNAL
}
