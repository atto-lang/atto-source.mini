/* Host-side driver for the ATmega328P arithmetic fixture. */
#include <simavr/sim_avr.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>

int main(int argc, char **argv) {
    if (argc != 4) return 2;
    avr_t *cpu = avr_make_mcu_by_name("atmega328p");
    if (!cpu || avr_init(cpu)) return 3;
    uint8_t text[0x4000];
    FILE *fp = fopen(argv[1], "rb");
    if (!fp) return 4;
    size_t size = fread(text, 1, sizeof text, fp);
    if (!size || ferror(fp) || fgetc(fp) != EOF) return 5;
    fclose(fp);
    avr_loadcode(cpu, text, size, 0x4000);
    cpu->pc = strtoul(argv[2], NULL, 0);
    uint32_t stop = strtoul(argv[3], NULL, 0);
    if (fread(cpu->data + 0x200, 1, 41, stdin) != 41) return 6;
    while (cpu->pc != stop) {
        if (cpu->cycle > 500000 || cpu->pc < 0x4000 || cpu->pc >= 0x4000 + size) return 7;
        int state = avr_run(cpu);
        if (state == cpu_Done || state == cpu_Crashed) return 8;
    }
    if (fwrite(cpu->data + 0x200, 1, 41, stdout) != 41) return 9;
    avr_terminate(cpu);
    return 0;
}
