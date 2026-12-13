OUTPUT_FORMAT(elf64-x86-64)
OUTPUT_ARCH(i386:x86-64)
ENTRY(_start)

PHDRS
{
    text   PT_LOAD FLAGS(0x05);
    rodata PT_LOAD FLAGS(0x04);
    data   PT_LOAD FLAGS(0x06);
}

SECTIONS
{
    . = 0x400000;

    .text : {
        *(.text .text.*)
    } :text
    . = ALIGN(4096);

    .rodata : {
        *(.rodata .rodata.* .srodata .srodata.*)
    } :rodata
    . = ALIGN(4096);

    .data : {
        *(.data .data.* .sdata .sdata.*)
    } :data

    .bss : {
        *(.bss .bss.* .sbss .sbss.*)
        *(COMMON)
    } :data
    . = ALIGN(4096);

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note .note.*)
        *(.interp)
        *(.dynamic)
        *(.dynsym)
        *(.dynstr)
        *(.rela*)
    }
}
