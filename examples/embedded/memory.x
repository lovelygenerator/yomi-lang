/* MPS2 AN386: 4 MB of code memory at 0, 4 MB of data memory at 0x2000_0000 */
MEMORY
{
  FLASH : ORIGIN = 0x00000000, LENGTH = 4M
  RAM : ORIGIN = 0x20000000, LENGTH = 4M
}
