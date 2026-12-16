/* MIND 178-DRV-0158: galcore's PPU flop reset as gckHARDWARE_ResetFlopWithPPU calls it (64x6 u8 image, one shader core,
 * four pixels a thread), printed: the instruction words with SH_END_OF_BB on and off, then the command words. */
static void run(int end_of_bb, int commands) {
   gcsFEATURE_DATABASE db = { 1, end_of_bb };
   struct { void *kernel; void *os; int wlFE; void *featureDatabase; } hw = { 0, 0, 0, &db };
   gckHARDWARE H = (gckHARDWARE)&hw;
   gcsFUNCTION_EXECUTION_DATA d[3] = {0}; gcsFUNCTION_COMMAND c = {0}; gcePOOL pool = 0; gctUINT32 ic = 0, rc = 0;
   nmem = 0; memset(mem, 0, sizeof mem);
   _ProgramPPUInput(H, 64, 6, 0, &pool, &d[0]);
   _ProgramPPUOutput(H, 64, 6, 0, &pool, &d[1]);
   _ProgramPPUInstruction(H, 0x7, 1, 0, &pool, &ic, &rc, &d[2]);
   printf("instructions end_of_bb=%d words=%u registers=%u\n", end_of_bb, ic, rc);
   for (unsigned i = 0; i < ic; i++) printf("%08x%s", ((uint32_t *)d[2].logical)[i], i % 4 == 3 ? "\n" : " ");
   if (!commands) return;
   gctUINT32 threads = (1 * 1 + 1 * 4 - 1) / (1 * 4);
   _ProgramPPUCommand(H, 64, 64, 6, 0x2, 0x2, 1, 1, 0, 4, 1, 0, 0, 0, 0, threads, d[0].address, d[1].address, d[2].address, ic, rc, 0, &pool, &c);
   printf("commands words=%u input=%08llx output=%08llx shader=%08llx\n", c.bytes / 4, (unsigned long long)d[0].address, (unsigned long long)d[1].address, (unsigned long long)d[2].address);
   for (unsigned i = 0; i < c.bytes / 4; i++) printf("%08x%s", ((uint32_t *)c.logical)[i], i % 8 == 7 || i + 1 == c.bytes / 4 ? "\n" : " ");
}
int main(void) { run(1, 1); run(0, 0); return 0; }
