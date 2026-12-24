// Optional Linux x86-64 self-PC sampler for the single-thread diagnostic.
// Load in that executable only, without gprofng or another SIGUSR2 handler.
// No stack unwinding; libc, worker-thread CPU and device work are not resolved.
#define _GNU_SOURCE
#include <link.h>
#include <stdint.h>
#include <stdatomic.h>
#include <unistd.h>
#include <signal.h>
#include <stdlib.h>
#include <time.h>
#include <stdio.h>
#include <ucontext.h>
#include <sys/syscall.h>

static volatile sig_atomic_t n;
_Static_assert(__atomic_always_lock_free(sizeof(uintptr_t), 0), "signal-safe atomic PCs");
static _Atomic uintptr_t pcs[65536], base;
static timer_t tick;
static FILE *out;

static int main_obj(struct dl_phdr_info *m, size_t sz, void *unused) {
    (void)sz; (void)unused;
    if (m->dlpi_name[0]) return 0;
    base = m->dlpi_addr;
    return 1;
}
static void hit(int sig, siginfo_t *info, void *u) {
    (void)sig; (void)info;
    int i = n;
    if (i < 65536) {
        uintptr_t ip = (uintptr_t)((ucontext_t *)u)->uc_mcontext.gregs[REG_RIP];
        atomic_store_explicit(&pcs[i], ip - atomic_load_explicit(&base, memory_order_relaxed),
                              memory_order_relaxed);
        n = i + 1;
    }
}
__attribute__((constructor)) static void start(void) {
    const char *path = getenv("PC_LOG");
    if (!path || !(out = fopen(path, "wbx"))) abort();
    dl_iterate_phdr(main_obj, NULL);
    struct sigaction sa = {.sa_sigaction=hit, .sa_flags=SA_SIGINFO|SA_RESTART};
    sigemptyset(&sa.sa_mask);
    if (sigaction(SIGUSR2, &sa, NULL)) abort();
    struct sigevent se = {.sigev_notify=SIGEV_THREAD_ID, .sigev_signo=SIGUSR2};
    se._sigev_un._tid = syscall(SYS_gettid);
    if (timer_create(CLOCK_THREAD_CPUTIME_ID, &se, &tick)) abort();
    struct itimerspec t = {{0,481333},{0,81333}};
    if (timer_settime(tick, 0, &t, NULL)) abort();
}
__attribute__((destructor)) static void dump(void) {
    if (timer_delete(tick) || n >= 65536) abort();
    for (int i = 0; i < n; i++) {
        uintptr_t ip = atomic_load_explicit(&pcs[i], memory_order_relaxed);
        if (fwrite(&ip, sizeof(ip), 1, out) != 1) abort();
    }
    if (fclose(out)) abort();
}
