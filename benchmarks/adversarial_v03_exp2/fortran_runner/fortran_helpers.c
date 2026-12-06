/* Shared C runtime helpers for VIGILODE-ADV-BENCH-20261206 Fortran runner:
 *   1. CLOCK_MONOTONIC high-resolution timer
 *   2. LD_PRELOAD malloc_counter_preload.c bridge
 *   3. ABI-safe POSIX sigsetjmp/siglongjmp guard (wall_cap / NaN / unit-6 quiet)
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

double c_monotonic_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + 1.0e-9 * (double)ts.tv_nsec;
}

typedef void (*alloc_reset_fn_t)(void);
typedef void (*alloc_set_active_fn_t)(int);
typedef uint64_t (*alloc_get_u64_fn_t)(void);

static alloc_reset_fn_t g_alloc_reset = NULL;
static alloc_set_active_fn_t g_alloc_set_active = NULL;
static alloc_get_u64_fn_t g_alloc_get_calls = NULL;
static alloc_get_u64_fn_t g_alloc_get_bytes = NULL;
static int g_alloc_preload_ok = 0;

int c_alloc_counter_init(void) {
    void *s_reset = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_reset");
    void *s_act   = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_set_active");
    void *s_calls = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_get_calls");
    void *s_bytes = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_get_bytes");
    if (s_reset && s_act && s_calls && s_bytes) {
        memcpy(&g_alloc_reset, &s_reset, sizeof(g_alloc_reset));
        memcpy(&g_alloc_set_active, &s_act, sizeof(g_alloc_set_active));
        memcpy(&g_alloc_get_calls, &s_calls, sizeof(g_alloc_get_calls));
        memcpy(&g_alloc_get_bytes, &s_bytes, sizeof(g_alloc_get_bytes));
        g_alloc_preload_ok = 1;
    } else {
        g_alloc_preload_ok = 0;
    }
    return g_alloc_preload_ok;
}

void c_alloc_counter_start(void) {
    if (g_alloc_preload_ok) {
        g_alloc_reset();
        g_alloc_set_active(1);
    }
}

void c_alloc_counter_stop(int64_t *calls_out, int64_t *bytes_out) {
    if (g_alloc_preload_ok) {
        g_alloc_set_active(0);
        if (calls_out) *calls_out = (int64_t)g_alloc_get_calls();
        if (bytes_out) *bytes_out = (int64_t)g_alloc_get_bytes();
    } else {
        if (calls_out) *calls_out = -1;
        if (bytes_out) *bytes_out = -1;
    }
}

void c_alloc_positive_control(int64_t *calls_out, int64_t *bytes_out) {
    if (!g_alloc_preload_ok) {
        if (calls_out) *calls_out = 0;
        if (bytes_out) *bytes_out = 0;
        return;
    }
    g_alloc_reset();
    g_alloc_set_active(1);
    void *p = malloc(64);
    __asm__ volatile("" : "+r"(p) : : "memory");
    if (p) {
        ((volatile unsigned char *)p)[0] = 0x5a;
    }
    free(p);
    g_alloc_set_active(0);
    if (calls_out) *calls_out = (int64_t)g_alloc_get_calls();
    if (bytes_out) *bytes_out = (int64_t)g_alloc_get_bytes();
}

static sigjmp_buf g_guard_jmp;
static volatile int g_guard_active = 0;
static volatile int g_guard_code = 0;

int c_run_guarded_trampoline(void (*fn)(void)) {
    fflush(stdout);
    int saved_stdout = dup(STDOUT_FILENO);
    int devnull = open("/dev/null", O_WRONLY);
    if (devnull >= 0) {
        (void)dup2(devnull, STDOUT_FILENO);
        close(devnull);
    }
    g_guard_code = 0;
    g_guard_active = 1;
    if (sigsetjmp(g_guard_jmp, 1) == 0) {
        fn();
    }
    g_guard_active = 0;
    fflush(stdout);
    if (saved_stdout >= 0) {
        (void)dup2(saved_stdout, STDOUT_FILENO);
        close(saved_stdout);
    }
    return g_guard_code;
}

void c_abort_guarded(int code) {
    if (g_guard_active) {
        g_guard_code = code;
        g_guard_active = 0;
        siglongjmp(g_guard_jmp, 1);
    }
}
