/* ABI-safe POSIX sigsetjmp/siglongjmp guard for Fortran F77 pirock().
 * Keeps upstream pirock.f 100% unmodified while enforcing exact wall_cap_s,
 * NaN/Inf detection, and eval caps without leaking Fortran allocatables
 * (all allocatables live in run_pirock() above this C frame). Also suppresses
 * upstream pirock.f unit-6 warning spam during guarded execution.
 */
#define _POSIX_C_SOURCE 200809L
#include <fcntl.h>
#include <setjmp.h>
#include <stdio.h>
#include <unistd.h>

static sigjmp_buf g_pirock_jmp;
static volatile int g_pirock_active = 0;
static volatile int g_pirock_code = 0;

int c_run_guarded_trampoline(void (*fn)(void)) {
    fflush(stdout);
    int saved_stdout = dup(STDOUT_FILENO);
    int devnull = open("/dev/null", O_WRONLY);
    if (devnull >= 0) {
        (void)dup2(devnull, STDOUT_FILENO);
        close(devnull);
    }
    g_pirock_code = 0;
    g_pirock_active = 1;
    if (sigsetjmp(g_pirock_jmp, 1) == 0) {
        fn();
    }
    g_pirock_active = 0;
    fflush(stdout);
    if (saved_stdout >= 0) {
        (void)dup2(saved_stdout, STDOUT_FILENO);
        close(saved_stdout);
    }
    return g_pirock_code;
}

void c_abort_guarded(int code) {
    if (g_pirock_active) {
        g_pirock_code = code;
        g_pirock_active = 0;
        siglongjmp(g_pirock_jmp, 1);
    }
}
