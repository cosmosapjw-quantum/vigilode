/* Repair copy of tools/benchmarks/imex_adversarial/farkode_linsol_bridge.c.
 * Historical bytes preserved separately under repro/historical_sources/. */
#define _GNU_SOURCE
#include <arkode/arkode.h>
#include <arkode/arkode_arkstep.h>
#include <dlfcn.h>
#include <math.h>
#include <nvector/nvector_serial.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sundials/sundials_context.h>
#include <sundials/sundials_linearsolver.h>
#include <sundials/sundials_types.h>
#include <sunmatrix/sunmatrix_sparse.h>
#include <time.h>

/* --------------------------------------------------------------------------
 * Monotonic high-resolution clock (matches sundials_arkode_bench.c)
 * -------------------------------------------------------------------------- */
double c_monotonic_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + 1.0e-9 * (double)ts.tv_nsec;
}

/* --------------------------------------------------------------------------
 * Optional LD_PRELOAD malloc_counter_preload.c bridge
 * -------------------------------------------------------------------------- */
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

/* --------------------------------------------------------------------------
 * Quiet SUNDIALS error handler & thin pointer helpers for Fortran 2003
 * -------------------------------------------------------------------------- */
static void quiet_err_handler(int error_code, const char *module,
                              const char *function, char *msg, void *user_data) {
    (void)error_code;
    (void)module;
    (void)function;
    (void)msg;
    (void)user_data;
}

int c_farkode_set_quiet_err_handler(void *arkode_mem) {
    return ARKStepSetErrHandlerFn(arkode_mem, quiet_err_handler, NULL);
}

int c_farkode_set_linear_solver_null_mat(void *arkode_mem, SUNLinearSolver LS) {
    return ARKStepSetLinearSolver(arkode_mem, LS, NULL);
}

int c_farkode_set_jactimes_null_setup(void *arkode_mem, ARKLsJacTimesVecFn jtimes) {
    return ARKStepSetJacTimes(arkode_mem, NULL, jtimes);
}

double *c_nvec_get_data_ptr(N_Vector v) {
    return (double *)N_VGetArrayPointer_Serial(v);
}

void c_sunsparse_get_ptrs(SUNMatrix A, double **data_out,
                          int64_t **colptr_out, int64_t **rowidx_out) {
    if (data_out)   *data_out   = (double *)SUNSparseMatrix_Data(A);
    if (colptr_out) *colptr_out = (int64_t *)SUNSparseMatrix_IndexPointers(A);
    if (rowidx_out) *rowidx_out = (int64_t *)SUNSparseMatrix_IndexValues(A);
}

/* --------------------------------------------------------------------------
 * Custom SUNLINEARSOLVER_MATRIX_EMBEDDED bridge invoking Fortran FFTW/Thomas
 * Zero heap allocations inside setup/solve hot loops.
 * -------------------------------------------------------------------------- */
typedef void (*fortran_setup_cb_t)(void *user_ctx, double gamma);
typedef void (*fortran_solve_cb_t)(void *user_ctx, const double *b_ptr, double *x_ptr);

typedef struct {
    void *arkode_mem;
    fortran_setup_cb_t setup_cb;
    fortran_solve_cb_t solve_cb;
    void *user_ctx;
    double current_gamma;
    int has_gamma;
    long solve_calls;
    int last_flag;
    int (*get_gamma)(void *, realtype *);
} FortranEmbeddedContent;

static SUNLinearSolver_Type fe_ls_gettype(SUNLinearSolver S) {
    (void)S;
    return SUNLINEARSOLVER_MATRIX_EMBEDDED;
}

static SUNLinearSolver_ID fe_ls_getid(SUNLinearSolver S) {
    (void)S;
    return SUNLINEARSOLVER_CUSTOM;
}

static int fe_ls_initialize(SUNLinearSolver S) {
    FortranEmbeddedContent *c = (FortranEmbeddedContent *)S->content;
    c->has_gamma = 0;
    return SUNLS_SUCCESS;
}

static int fe_ls_update_gamma(FortranEmbeddedContent *c) {
    realtype gamma = NAN;
    if (!c || !c->arkode_mem || !c->get_gamma ||
        c->get_gamma(c->arkode_mem,&gamma) != ARK_SUCCESS || !isfinite(gamma))
        return SUNLS_PACKAGE_FAIL_UNREC;
#ifdef RDI_MUTATE_STALE_GAMMA
    if (c->has_gamma) return SUNLS_SUCCESS;
#endif
    if (!c->has_gamma || gamma != c->current_gamma) {
        c->setup_cb(c->user_ctx,gamma);
        c->current_gamma=gamma;c->has_gamma=1;
    }
    return SUNLS_SUCCESS;
}
static int fe_ls_setup(SUNLinearSolver S, SUNMatrix A) {
    (void)A;
    FortranEmbeddedContent *c=S->content;
    return c->last_flag=fe_ls_update_gamma(c);
}
static int fe_ls_solve(SUNLinearSolver S, SUNMatrix A, N_Vector x, N_Vector b, realtype tol) {
    (void)A;(void)tol;
    FortranEmbeddedContent *c=S->content;
    c->last_flag=fe_ls_update_gamma(c);
    if(c->last_flag != SUNLS_SUCCESS)return c->last_flag;
    const double *bp=N_VGetArrayPointer_Serial(b);
    double *xp=N_VGetArrayPointer_Serial(x);
    if(!bp || !xp)return c->last_flag=SUNLS_ILL_INPUT;
    c->solve_cb(c->user_ctx,bp,xp);
    for(sunindextype i=0;i<N_VGetLength_Serial(x);i++)
        if(!isfinite(xp[i]))return c->last_flag=SUNLS_PACKAGE_FAIL_UNREC;
    c->solve_calls++;
    return c->last_flag=SUNLS_SUCCESS;
}

static int fe_ls_numiters(SUNLinearSolver S) {
    (void)S;
    return 0; /* direct embedded solve, not one Krylov iteration */
}

static realtype fe_ls_resnorm(SUNLinearSolver S) {
    (void)S;
    return NAN; /* no residual estimator exported; independent tests verify it */
}

static sunindextype fe_ls_lastflag(SUNLinearSolver S) {
    return ((FortranEmbeddedContent *)S->content)->last_flag;
}

static int fe_ls_space(SUNLinearSolver S, long int *lenrwLS, long int *leniwLS) {
    (void)S;
    if (lenrwLS) *lenrwLS = 0;
    if (leniwLS) *leniwLS = 0;
    return SUNLS_SUCCESS;
}

static int fe_ls_free(SUNLinearSolver S) {
    if (!S) return SUNLS_SUCCESS;
    if (S->content) {
        free(S->content);
        S->content = NULL;
    }
    SUNLinSolFreeEmpty(S);
    return SUNLS_SUCCESS;
}

SUNLinearSolver c_make_fortran_embedded_linsol(
    void *arkode_mem,
    SUNContext sunctx,
    fortran_setup_cb_t setup_cb,
    fortran_solve_cb_t solve_cb,
    void *user_ctx
) {
    SUNLinearSolver S = SUNLinSolNewEmpty(sunctx);
    if (!S) {
        fprintf(stderr, "FATAL: SUNLinSolNewEmpty failed\n");
        exit(2);
    }
    FortranEmbeddedContent *c = (FortranEmbeddedContent *)calloc(1, sizeof(FortranEmbeddedContent));
    if (!c) {
        fprintf(stderr, "FATAL: calloc failed\n");
        exit(2);
    }
    c->arkode_mem = arkode_mem;
    c->get_gamma = ARKStepGetCurrentGamma;
    c->setup_cb   = setup_cb;
    c->solve_cb   = solve_cb;
    c->user_ctx   = user_ctx;
    S->content         = c;
    S->ops->gettype    = fe_ls_gettype;
    S->ops->getid      = fe_ls_getid;
    S->ops->initialize = fe_ls_initialize;
    S->ops->setup      = fe_ls_setup;
    S->ops->solve      = fe_ls_solve;
    S->ops->numiters   = fe_ls_numiters;
    S->ops->resnorm    = fe_ls_resnorm;
    S->ops->lastflag   = fe_ls_lastflag;
    S->ops->space      = fe_ls_space;
    S->ops->free       = fe_ls_free;
    return S;
}


long c_fortran_embedded_solve_calls(SUNLinearSolver S) {
    return S ? ((FortranEmbeddedContent*)S->content)->solve_calls : -1;
}
int c_free_fortran_embedded_linsol(SUNLinearSolver S) { return SUNLinSolFree(S); }
