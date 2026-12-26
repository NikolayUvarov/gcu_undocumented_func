// lxprobe (000-LNK-0064): a static-pie Linux x86-64 program with no libc, built by gcc, that linuxrt's suite runs on
// every machine; its output is the same on Linux and under linuxrt. Usage: lxprobe [all|code|ud|cost|hold] [words...]
typedef unsigned long u64;
typedef long i64;

#ifdef WORKER_NOTE
// A MIND request note (libmind/src/elf_note.rs) that asks for 96 MiB and one worker (more::WORKER, 000-KRN-0448).
__asm__(".pushsection .note.mind, \"a\", @note\n .balign 4\n .long 5, 20, 1\n .asciz \"MIND\"\n .balign 4\n .ascii \"MINDREQ2\"\n .long 0, 96, 4\n .popsection\n");
#endif

static i64 sys6(i64 n, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f) {
    register i64 r10 __asm__("r10") = d; register i64 r8 __asm__("r8") = e; register i64 r9 __asm__("r9") = f;
    i64 r;
    __asm__ volatile("syscall" : "=a"(r) : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9) : "rcx", "r11", "memory");
    return r;
}
#define sys(n, a, b, c) sys6(n, (i64)(a), (i64)(b), (i64)(c), 0, 0, 0)

static void out(const char *s) { u64 n = 0; while (s[n]) n++; while (n) { i64 w = sys(1, 1, s, n); if (w <= 0) return; s += w; n -= w; } }
static void num(u64 v) { char b[24]; int i = 23; b[i] = 0; do { b[--i] = '0' + v % 10; v /= 10; } while (v); out(b + i); }
static void hex(u64 v) { char b[20]; int i = 19; b[i] = 0; do { b[--i] = "0123456789abcdef"[v & 15]; v >>= 4; } while (v); out(b + i); }
static void yes(const char *name, int ok) { out(" "); out(name); out(ok ? "=yes" : "=NO"); }
static int same(const char *a, const char *b) { while (*a && *a == *b) { a++; b++; } return *a == *b; }

// The initial stack as Linux builds it: argc, argv, envp, auxv.
static int stack_check(u64 *sp, void *entry) {
    u64 argc = sp[0]; char **argv = (char **)(sp + 1); char **envp = argv + argc + 1;
    while (*envp) envp++;
    u64 *aux = (u64 *)(envp + 1);
    u64 page = 0, random = 0, at_entry = 0, phnum = 0, phdr = 0;
    for (; aux[0]; aux += 2) {
        if (aux[0] == 6) page = aux[1]; else if (aux[0] == 25) random = aux[1]; else if (aux[0] == 9) at_entry = aux[1];
        else if (aux[0] == 5) phnum = aux[1]; else if (aux[0] == 3) phdr = aux[1];
    }
    int phdr_ok = phdr && phnum > 0 && *(unsigned *)phdr <= 7;  // the first header's p_type is a known one (PT_PHDR or PT_LOAD)
    out("STACK argc="); num(argc);
    for (u64 i = 1; i < argc; i++) { out(" "); out(argv[i]); }
    yes("aligned", ((u64)sp & 15) == 0); yes("pagesz", page == 4096); yes("random", random != 0);
    yes("entry", at_entry == (u64)entry); yes("phdr", phdr_ok); out("\n");
    return argc;
}

// fd 0 to its end: its size and FNV-1a.
static void read_check(void) {
    static unsigned char buf[3000];
    u64 total = 0, h = 0xcbf29ce484222325UL;
    for (;;) { i64 n = sys(0, 0, buf, sizeof buf); if (n <= 0) break; for (i64 i = 0; i < n; i++) h = (h ^ buf[i]) * 0x100000001b3UL; total += n; }
    out("READ bytes="); num(total); out(" fnv="); hex(h); out("\n");
}

// Anonymous mappings: mmap, mremap that moves, madvise(DONTNEED), munmap.
static void mem_check(void) {
    u64 small = 1 << 20, large = 4 << 20;
    unsigned char *a = (unsigned char *)sys6(9, 0, small, 3, 0x22, -1, 0);
    int ok = (i64)a > 0;
    if (ok) { for (u64 i = 0; i < small; i += 4096) a[i] = (unsigned char)(i >> 12); }
    unsigned char *b = ok ? (unsigned char *)sys6(25, (i64)a, small, large, 1, 0, 0) : 0;
    int moved = (i64)b > 0, kept = moved, zero = moved;
    for (u64 i = 0; moved && i < small; i += 4096) kept &= b[i] == (unsigned char)(i >> 12);
    for (u64 i = small; moved && i < large; i += 4096) zero &= b[i] == 0;
    int advised = moved && sys(28, b, 4096, 4) == 0 && b[0] == 0 && b[4096] == 1;
    int unmapped = moved && sys(11, b, large, 0) == 0;
    out("MEM"); yes("mmap", ok); yes("mremap", moved && kept && zero); yes("madvise", advised); yes("munmap", unmapped); out("\n");
}

// A large .bss (lazy pages under MIND, 000-KRN-0431): zero where untouched, kept where written.
static unsigned char big[64 << 20];
static void bss_check(void) {
    int zero = 1, kept = 1; u64 pages = 0;
    for (u64 i = 0; i < sizeof big; i += 64 * 4096) { zero &= big[i] == 0; big[i] = (unsigned char)(i >> 18); pages++; }
    for (u64 i = 0; i < sizeof big; i += 64 * 4096) kept &= big[i] == (unsigned char)(i >> 18);
    out("BSS mib=64 touched="); num(pages); yes("zero", zero); yes("kept", kept); out("\n");
}

// Threads by clone(CLONE_VM | CLONE_THREAD ...), joined by CLONE_CHILD_CLEARTID's futex word.
static volatile u64 sums[4];
static volatile int tids[4];
static void work(u64 index) { u64 s = 0; for (u64 i = index * 1000000; i < (index + 1) * 1000000; i++) s += i; sums[index] = s; }
// clone with the child's function and argument on its stack; the child calls it and exits its thread.
static i64 spawn(u64 index, unsigned char *stack_top, volatile int *tid) {
    u64 *sp = (u64 *)stack_top; *--sp = index; *--sp = (u64)work;
    i64 flags = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x100000 | 0x200000;  // VM FS FILES SIGHAND THREAD SYSVSEM PARENT_SETTID CHILD_CLEARTID
    register i64 r10 __asm__("r10") = (i64)tid; register i64 r8 __asm__("r8") = 0;
    i64 r;
    __asm__ volatile(
        "syscall\n"
        "test %%rax, %%rax\n"
        "jnz 1f\n"
        "pop %%rax\n"
        "pop %%rdi\n"
        "call *%%rax\n"
        "mov $60, %%eax\n"
        "xor %%edi, %%edi\n"
        "syscall\n"
        "ud2\n"
        "1:\n"
        : "=a"(r) : "a"(56), "D"(flags), "S"(sp), "d"(tid), "r"(r10), "r"(r8) : "rcx", "r11", "memory");
    return r;
}
static void threads_check(void) {
    unsigned char *stacks = (unsigned char *)sys6(9, 0, 4 * 65536, 3, 0x22, -1, 0);
    int started = (i64)stacks > 0;
    for (u64 i = 0; started && i < 4; i++) { tids[i] = -1; started &= spawn(i, stacks + (i + 1) * 65536, &tids[i]) > 0; }
    for (u64 i = 0; started && i < 4; i++) { int t; while ((t = tids[i]) != 0) sys6(202, (i64)&tids[i], 0, t, 0, 0, 0); }
    u64 total = 0; for (int i = 0; i < 4; i++) total += sums[i];
    out("THREADS"); yes("started", started); out(" total="); num(total); out("\n");
}

// CLOCK_MONOTONIC moves forward and stays in range.
static void clock_check(void) {
    u64 t[2][2]; volatile u64 spin = 0;
    i64 a = sys(228, 1, t[0], 0);
    for (int i = 0; i < 2000000; i++) spin += i;
    i64 b = sys(228, 1, t[1], 0);
    int ok = a == 0 && b == 0 && t[0][1] < 1000000000 && t[1][1] < 1000000000 && (t[1][0] > t[0][0] || (t[1][0] == t[0][0] && t[1][1] > t[0][1]));
    out("CLOCK"); yes("monotonic", ok); out("\n");
}

// What Linux answers to empty, misaligned, unreadable, changed and timed-out calls.
static void errno_check(void) {
    static int cell[2]; u64 ms[2] = {0, 1000000};
    out("ERRNO"); yes("read0", sys(0, 0, cell, 0) == 0); yes("write0", sys(1, 1, cell, 0) == 0); yes("write_fault", sys(1, 1, 8, 4) == -14);
    yes("futex_misaligned", sys6(202, (i64)cell + 1, 0, 0, 0, 0, 0) == -22); yes("futex_fault", sys6(202, 8, 0, 0, 0, 0, 0) == -14);
    yes("futex_changed", sys6(202, (i64)cell, 0, 1, 0, 0, 0) == -11); yes("futex_timeout", sys6(202, (i64)cell, 0, 0, (i64)ms, 0, 0) == -110); out("\n");
}

__attribute__((used)) void start(u64 *sp) {
    extern char _start[];
    int argc = stack_check(sp, _start);
    char *mode = argc > 1 ? ((char **)(sp + 1))[1] : "all";
    if (same(mode, "ud")) { out("UD next\n"); __asm__ volatile("ud2"); }
    if (same(mode, "code")) { out("CODE 42\n"); sys(231, 42, 0, 0); }
    if (same(mode, "hold")) { static int cell; u64 minute[2] = {60, 0}; out("HOLD\n"); sys6(202, (i64)&cell, 0, 0, (i64)minute, 0, 0); sys(231, 0, 0, 0); }
    if (same(mode, "cost")) {  // what one translated call costs: 100 000 clock_gettime, timed by the clock itself
        u64 t[2][2], spare[2];
        sys(228, 1, t[0], 0);
        for (int i = 0; i < 100000; i++) sys(228, 1, spare, 0);
        sys(228, 1, t[1], 0);
        u64 ns = (t[1][0] - t[0][0]) * 1000000000 + t[1][1] - t[0][1];
        out("COST calls=100000 ns="); num(ns); out(" per_call="); num(ns / 100000); out("\n");
        sys(231, 0, 0, 0);
    }
    read_check(); mem_check(); bss_check(); threads_check(); clock_check(); errno_check();
    out("DONE\n");
    sys(231, 0, 0, 0);
}

__asm__(".global _start\n_start:\n mov %rsp, %rdi\n and $-16, %rsp\n call start\n ud2\n");
