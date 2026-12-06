#include "bench_common.h"

#include <dlfcn.h>

#include <arkode/arkode.h>
#include <arkode/arkode_arkstep.h>
#include <arkode/arkode_butcher_dirk.h>
#include <arkode/arkode_butcher_erk.h>
#include <cvode/cvode.h>
#include <cvode/cvode_bandpre.h>
#include <ida/ida.h>
#include <nvector/nvector_serial.h>
#include <sundials/sundials_context.h>
#include <sundials/sundials_linearsolver.h>
#include <sundials/sundials_nonlinearsolver.h>
#include <sunlinsol/sunlinsol_band.h>
#include <sunlinsol/sunlinsol_dense.h>
#include <sunlinsol/sunlinsol_klu.h>
#include <sunlinsol/sunlinsol_spgmr.h>
#include <sunnonlinsol/sunnonlinsol_fixedpoint.h>

/* ---------------- LD_PRELOAD Allocation Counter Hooks ---------------- */

typedef void (*alloc_reset_fn_t)(void);
typedef void (*alloc_set_active_fn_t)(int);
typedef uint64_t (*alloc_get_u64_fn_t)(void);

static alloc_reset_fn_t g_alloc_reset = NULL;
static alloc_set_active_fn_t g_alloc_set_active = NULL;
static alloc_get_u64_fn_t g_alloc_get_calls = NULL;
static alloc_get_u64_fn_t g_alloc_get_bytes = NULL;
static int g_alloc_ok = 0;

void bench_alloc_init_syms(void) {
    void *r = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_reset");
    void *a = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_set_active");
    void *c = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_get_calls");
    void *b = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_get_bytes");
    if (r && a && c && b) {
        memcpy(&g_alloc_reset, &r, sizeof(r));
        memcpy(&g_alloc_set_active, &a, sizeof(a));
        memcpy(&g_alloc_get_calls, &c, sizeof(c));
        memcpy(&g_alloc_get_bytes, &b, sizeof(b));
        g_alloc_ok = 1;
    }
}

int bench_alloc_is_preloaded(void) { return g_alloc_ok; }
void bench_alloc_reset(void) { if (g_alloc_ok) g_alloc_reset(); }
void bench_alloc_set_active(int active) { if (g_alloc_ok) g_alloc_set_active(active); }
uint64_t bench_alloc_get_calls(void) { return g_alloc_ok ? g_alloc_get_calls() : 0u; }
uint64_t bench_alloc_get_bytes(void) { return g_alloc_ok ? g_alloc_get_bytes() : 0u; }

int bench_alloc_positive_control(uint64_t *out_calls, uint64_t *out_bytes) {
    if (!g_alloc_ok) {
        if (out_calls) *out_calls = 0;
        if (out_bytes) *out_bytes = 0;
        return 0;
    }
    g_alloc_reset();
    g_alloc_set_active(1);
    void *p = malloc(128u);
    __asm__ volatile("" : "+r"(p) : : "memory");
    if (p) {
        ((volatile unsigned char *)p)[0] = 0x5au;
        ((volatile unsigned char *)p)[127] = 0xa5u;
    }
    free(p);
    g_alloc_set_active(0);
    uint64_t c = g_alloc_get_calls();
    uint64_t b = g_alloc_get_bytes();
    if (out_calls) *out_calls = c;
    if (out_bytes) *out_bytes = b;
    return (c >= 1u && b >= 128u) ? 1 : 0;
}

/* ---------------- Arm Metadata & Validation ---------------- */

ArmKind parse_arm(const char *name) {
    if (!name) return ARM_UNKNOWN;
    if (strcmp(name, "cvode_adams") == 0) return ARM_CVODE_ADAMS;
    if (strcmp(name, "cvode_bdf_dense") == 0) return ARM_CVODE_BDF_DENSE;
    if (strcmp(name, "cvode_bdf_band") == 0) return ARM_CVODE_BDF_BAND;
    if (strcmp(name, "cvode_bdf_klu") == 0) return ARM_CVODE_BDF_KLU;
    if (strcmp(name, "cvode_bdf_klu_reuse") == 0) return ARM_CVODE_BDF_KLU_REUSE;
    if (strcmp(name, "cvode_bdf_spgmr") == 0) return ARM_CVODE_BDF_SPGMR;
    if (strcmp(name, "cvode_bdf_spgmr_bandpre") == 0) return ARM_CVODE_BDF_SPGMR_BANDPRE;
    if (strcmp(name, "cvode_root") == 0) return ARM_CVODE_ROOT;
    if (strcmp(name, "arkode_imex_klu") == 0) return ARM_ARKODE_IMEX_KLU;
    if (strcmp(name, "arkode_imex_spgmr") == 0) return ARM_ARKODE_IMEX_SPGMR;
    if (strcmp(name, "arkode_imex_fftw") == 0) return ARM_ARKODE_IMEX_FFTW;
    if (strcmp(name, "ida_dense") == 0) return ARM_IDA_DENSE;
    return ARM_UNKNOWN;
}

const char *arm_name(ArmKind arm) {
    switch (arm) {
        case ARM_CVODE_ADAMS: return "cvode_adams";
        case ARM_CVODE_BDF_DENSE: return "cvode_bdf_dense";
        case ARM_CVODE_BDF_BAND: return "cvode_bdf_band";
        case ARM_CVODE_BDF_KLU: return "cvode_bdf_klu";
        case ARM_CVODE_BDF_KLU_REUSE: return "cvode_bdf_klu_reuse";
        case ARM_CVODE_BDF_SPGMR: return "cvode_bdf_spgmr";
        case ARM_CVODE_BDF_SPGMR_BANDPRE: return "cvode_bdf_spgmr_bandpre";
        case ARM_CVODE_ROOT: return "cvode_root";
        case ARM_ARKODE_IMEX_KLU: return "arkode_imex_klu";
        case ARM_ARKODE_IMEX_SPGMR: return "arkode_imex_spgmr";
        case ARM_ARKODE_IMEX_FFTW: return "arkode_imex_fftw";
        case ARM_IDA_DENSE: return "ida_dense";
        default: return "unknown";
    }
}

const char *arm_league(ArmKind arm, const CaseSpec *c) {
    if (c && c->is_mol) return "L2_structured";
    switch (arm) {
        case ARM_CVODE_BDF_KLU_REUSE:
        case ARM_CVODE_BDF_SPGMR_BANDPRE:
        case ARM_ARKODE_IMEX_KLU:
        case ARM_ARKODE_IMEX_SPGMR:
        case ARM_ARKODE_IMEX_FFTW:
            return "L2_structured";
        default:
            return "L1_blackbox";
    }
}

int arm_supports_case(ArmKind arm, const CaseSpec *c, char *reason_buf, size_t reason_sz) {
    if (!c || c->n <= 0) {
        snprintf(reason_buf, reason_sz, "invalid or unloaded case (Suite D MOL cases require --mol-dir and mol_id)");
        return 0;
    }
    if (arm == ARM_IDA_DENSE) {
        if (!c->is_dae) {
            snprintf(reason_buf, reason_sz, "ida_dense is only for Suite E DAE cases");
            return 0;
        }
        return 1;
    }
    if (c->is_dae) {
        snprintf(reason_buf, reason_sz, "DAE case '%s' requires ida_dense", c->id);
        return 0;
    }
    switch (arm) {
        case ARM_CVODE_ADAMS:
            return 1;
        case ARM_CVODE_BDF_DENSE:
            if (c->n > 2048) {
                snprintf(reason_buf, reason_sz, "cvode_bdf_dense unsupported for n=%lld > 2048", (long long)c->n);
                return 0;
            }
            return 1;
        case ARM_CVODE_BDF_BAND:
            if (!c->has_band) {
                snprintf(reason_buf, reason_sz, "case '%s' does not have banded Jacobian metadata (ml, mu)", c->id);
                return 0;
            }
            return 1;
        case ARM_CVODE_BDF_KLU:
        case ARM_CVODE_BDF_KLU_REUSE:
            if (!c->has_jac_csc) {
                snprintf(reason_buf, reason_sz, "case '%s' does not have CSC Jacobian pattern", c->id);
                return 0;
            }
            return 1;
        case ARM_CVODE_BDF_SPGMR:
            return 1;
        case ARM_CVODE_BDF_SPGMR_BANDPRE:
            if (!c->has_band) {
                snprintf(reason_buf, reason_sz, "cvode_bdf_spgmr_bandpre requires banded (ml, mu) case");
                return 0;
            }
            return 1;
        case ARM_CVODE_ROOT:
            if (!c->has_events) {
                snprintf(reason_buf, reason_sz, "cvode_root requires an event case (E4 or E5)");
                return 0;
            }
            return 1;
        case ARM_ARKODE_IMEX_KLU:
            if (!c->has_imex_split || !c->has_imex_csc) {
                snprintf(reason_buf, reason_sz, "arkode_imex_klu requires IMEX split + CSC L operator (C1..C3, MOL D1..D5)");
                return 0;
            }
            return 1;
        case ARM_ARKODE_IMEX_SPGMR:
            if (!c->has_imex_split) {
                snprintf(reason_buf, reason_sz, "arkode_imex_spgmr requires IMEX split case (C1..C3, MOL D1..D5)");
                return 0;
            }
            return 1;
        case ARM_ARKODE_IMEX_FFTW:
            if (!c->has_periodic_fft) {
                snprintf(reason_buf, reason_sz, "arkode_imex_fftw requires periodic constant-coeff case (C3)");
                return 0;
            }
            return 1;
        default:
            snprintf(reason_buf, reason_sz, "unknown arm");
            return 0;
    }
}

/* ---------------- Wall-Clock Guard & Quiet Error Handler ---------------- */

static void quiet_err_handler(int error_code, const char *module, const char *function,
                              char *msg, void *user_data) {
    (void)error_code; (void)module; (void)function; (void)msg; (void)user_data;
}

static int check_wall_guard(CaseSpec *c) {
    if (c->wall_hit) return 1;
    c->cb_calls++;
    if ((c->cb_calls & 31) == 0) {
        if ((mono_sec() - c->wall_start_s) > c->active_wall_cap_s) {
            c->wall_hit = 1;
            return 1;
        }
    }
    return 0;
}

static int check_vec_finite(const double *v, int64_t n) {
    for (int64_t i = 0; i < n; i++) {
        if (!isfinite(v[i])) return 0;
    }
    return 1;
}

/* ---------------- SUNDIALS Callbacks ---------------- */

static int cb_cv_rhs(realtype t, N_Vector y, N_Vector ydot, void *ud) {
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_rhs_calls++;
    eval_rhs(c, (double)t, N_VGetArrayPointer_Serial(y), N_VGetArrayPointer_Serial(ydot));
    return 0;
}

static int cb_cv_jac_dense(realtype t, N_Vector y, N_Vector fy, SUNMatrix J,
                           void *ud, N_Vector tmp1, N_Vector tmp2, N_Vector tmp3) {
    (void)fy; (void)tmp1; (void)tmp2; (void)tmp3;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jac_calls++;
    eval_jac_dense(c, (double)t, N_VGetArrayPointer_Serial(y), J);
    return 0;
}

static int cb_cv_jac_band(realtype t, N_Vector y, N_Vector fy, SUNMatrix J,
                          void *ud, N_Vector tmp1, N_Vector tmp2, N_Vector tmp3) {
    (void)fy; (void)tmp1; (void)tmp2; (void)tmp3;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jac_calls++;
    eval_jac_band(c, (double)t, N_VGetArrayPointer_Serial(y), J);
    return 0;
}

static int cb_cv_jac_csc(realtype t, N_Vector y, N_Vector fy, SUNMatrix J,
                         void *ud, N_Vector tmp1, N_Vector tmp2, N_Vector tmp3) {
    (void)fy; (void)tmp1; (void)tmp2; (void)tmp3;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jac_calls++;
    sunindextype *cp = SUNSparseMatrix_IndexPointers(J);
    sunindextype *ri = SUNSparseMatrix_IndexValues(J);
    realtype *va = SUNSparseMatrix_Data(J);
    for (int64_t j = 0; j <= c->n; j++) cp[j] = (sunindextype)c->j_col_ptr[j];
    for (int64_t k = 0; k < c->j_nnz; k++) ri[k] = (sunindextype)c->j_row_idx[k];
    eval_jac_csc_vals(c, (double)t, N_VGetArrayPointer_Serial(y), va);
    return 0;
}

static int cb_cv_jtv(N_Vector v, N_Vector Jv, realtype t, N_Vector y, N_Vector fy,
                     void *ud, N_Vector tmp) {
    (void)fy; (void)tmp;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jvp_calls++;
    eval_jvp(c, (double)t, N_VGetArrayPointer_Serial(y),
             N_VGetArrayPointer_Serial(v), N_VGetArrayPointer_Serial(Jv));
    return 0;
}

static int cb_cv_root(realtype t, N_Vector y, realtype *gout, void *ud) {
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    eval_events_g(c, (double)t, N_VGetArrayPointer_Serial(y), gout);
    return 0;
}

static int cb_ark_fe(realtype t, N_Vector y, N_Vector ydot, void *ud) {
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_fe_calls++;
    eval_imex_N(c, (double)t, N_VGetArrayPointer_Serial(y), N_VGetArrayPointer_Serial(ydot));
    return 0;
}

static int cb_ark_fi(realtype t, N_Vector y, N_Vector ydot, void *ud) {
    (void)t;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_fi_calls++;
    eval_imex_L(c, N_VGetArrayPointer_Serial(y), N_VGetArrayPointer_Serial(ydot));
    return 0;
}

static int cb_ark_jac_L_csc(realtype t, N_Vector y, N_Vector fy, SUNMatrix J,
                            void *ud, N_Vector tmp1, N_Vector tmp2, N_Vector tmp3) {
    (void)t; (void)y; (void)fy; (void)tmp1; (void)tmp2; (void)tmp3;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jac_calls++;
    sunindextype *cp = SUNSparseMatrix_IndexPointers(J);
    sunindextype *ri = SUNSparseMatrix_IndexValues(J);
    realtype *va = SUNSparseMatrix_Data(J);
    for (int64_t j = 0; j <= c->n; j++) cp[j] = (sunindextype)c->li_col_ptr[j];
    for (int64_t k = 0; k < c->li_nnz; k++) {
        ri[k] = (sunindextype)c->li_row_idx[k];
        va[k] = c->li_values[k];
    }
    return 0;
}

static int cb_ark_jtv_L(N_Vector v, N_Vector Jv, realtype t, N_Vector y, N_Vector fy,
                        void *ud, N_Vector tmp) {
    (void)t; (void)y; (void)fy; (void)tmp;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jvp_calls++;
    eval_imex_L_jvp(c, N_VGetArrayPointer_Serial(v), N_VGetArrayPointer_Serial(Jv));
    return 0;
}

static int cb_ida_res(realtype tt, N_Vector yy, N_Vector yp, N_Vector rr, void *ud) {
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_res_calls++;
    eval_dae_res(c, (double)tt, N_VGetArrayPointer_Serial(yy),
                 N_VGetArrayPointer_Serial(yp), N_VGetArrayPointer_Serial(rr));
    return 0;
}

static int cb_ida_jac_dense(realtype tt, realtype cj, N_Vector yy, N_Vector yp,
                            N_Vector rr, SUNMatrix J, void *ud,
                            N_Vector tmp1, N_Vector tmp2, N_Vector tmp3) {
    (void)rr; (void)tmp1; (void)tmp2; (void)tmp3;
    CaseSpec *c = (CaseSpec *)ud;
    if (check_wall_guard(c)) return -1;
    c->cb_jac_calls++;
    eval_dae_jac_dense(c, (double)tt, (double)cj,
                       N_VGetArrayPointer_Serial(yy),
                       N_VGetArrayPointer_Serial(yp), J);
    return 0;
}

/* ---------------- FFTW3 Matrix-Embedded Dynamic-Gamma Linear Solver ---------------- */

typedef struct {
    int n;
    int nmodes;
    double *lam;
    double *r_buf;
    fftw_complex *c_buf;
    fftw_plan p_r2c;
    fftw_plan p_c2r;

    void *ark_mem;
    int (*get_gamma)(void *, realtype *);

    double gamma;
    int has_gamma;
    long solve_calls;
    int gamma_samples;
    int distinct_gammas;
    double last_gamma;
    double gamma_min;
    double gamma_max;
} FftLsContent;

static SUNLinearSolver_Type fft_ls_get_type(SUNLinearSolver S) {
    (void)S;
    return SUNLINEARSOLVER_MATRIX_EMBEDDED;
}

static int fft_ls_query_gamma(FftLsContent *ct) {
    realtype gam = NAN;
    if (!ct || !ct->ark_mem || !ct->get_gamma) return SUNLS_PACKAGE_FAIL_UNREC;
    if (ct->get_gamma(ct->ark_mem, &gam) != ARK_SUCCESS || !isfinite(gam)) {
        return SUNLS_PACKAGE_FAIL_UNREC;
    }
    double g = (double)gam;
    ct->gamma = g;
    if (!ct->has_gamma) {
        ct->has_gamma = 1;
        ct->gamma_min = g;
        ct->gamma_max = g;
        ct->last_gamma = g;
        ct->distinct_gammas = 1;
    } else {
        if (g < ct->gamma_min) ct->gamma_min = g;
        if (g > ct->gamma_max) ct->gamma_max = g;
        if (fabs(g - ct->last_gamma) > 1e-13 * fmax(1.0, fabs(g))) {
            ct->distinct_gammas++;
            ct->last_gamma = g;
        }
    }
    ct->gamma_samples++;
    return SUNLS_SUCCESS;
}

static int fft_ls_setup(SUNLinearSolver S, SUNMatrix A) {
    (void)A;
    return fft_ls_query_gamma((FftLsContent *)S->content);
}

static int fft_ls_solve(SUNLinearSolver S, SUNMatrix A, N_Vector x, N_Vector b, realtype tol) {
    (void)A; (void)tol;
    FftLsContent *ct = (FftLsContent *)S->content;
    /* CRITICAL: Always query ARKStepGetCurrentGamma inside EVERY linear solve!
     * MATRIX_EMBEDDED setup is NOT guaranteed at every changed stage shift. */
    int flag = fft_ls_query_gamma(ct);
    if (flag != SUNLS_SUCCESS) return flag;

    const double *bv = N_VGetArrayPointer_Serial(b);
    double *xv = N_VGetArrayPointer_Serial(x);
    if (!bv || !xv || ct->n <= 0) return SUNLS_ILL_INPUT;

    double inv_n = 1.0 / (double)ct->n;
    memcpy(ct->r_buf, bv, (size_t)ct->n * sizeof(double));
    fftw_execute(ct->p_r2c);
    for (int m = 0; m < ct->nmodes; m++) {
        double den = 1.0 - ct->gamma * ct->lam[m];
        if (!isfinite(den) || den == 0.0) return SUNLS_PACKAGE_FAIL_UNREC;
        double sc = inv_n / den;
        ct->c_buf[m][0] *= sc;
        ct->c_buf[m][1] *= sc;
    }
    fftw_execute(ct->p_c2r);
    memcpy(xv, ct->r_buf, (size_t)ct->n * sizeof(double));
    for (int i = 0; i < ct->n; i++) {
        if (!isfinite(xv[i])) return SUNLS_PACKAGE_FAIL_UNREC;
    }
    ct->solve_calls++;
    return SUNLS_SUCCESS;
}

static int fft_ls_free(SUNLinearSolver S) {
    if (!S) return SUNLS_SUCCESS;
    FftLsContent *ct = (FftLsContent *)S->content;
    if (ct) {
        if (ct->p_r2c) fftw_destroy_plan(ct->p_r2c);
        if (ct->p_c2r) fftw_destroy_plan(ct->p_c2r);
        if (ct->r_buf) fftw_free(ct->r_buf);
        if (ct->c_buf) fftw_free(ct->c_buf);
        free(ct->lam);
        free(ct);
    }
    SUNLinSolFreeEmpty(S);
    return SUNLS_SUCCESS;
}

static SUNLinearSolver make_fft_1d_ls(SUNContext sunctx, int n, double nu, double length, void *ark_mem) {
    SUNLinearSolver S = SUNLinSolNewEmpty(sunctx);
    if (!S) return NULL;
    FftLsContent *ct = (FftLsContent *)xcalloc(1, sizeof(FftLsContent));
    ct->n = n;
    ct->nmodes = n / 2 + 1;
    ct->r_buf = fftw_alloc_real((size_t)n);
    ct->c_buf = fftw_alloc_complex((size_t)ct->nmodes);
    ct->lam = (double *)xcalloc((size_t)ct->nmodes, sizeof(double));
    if (!ct->r_buf || !ct->c_buf || !ct->lam) {
        if (ct->r_buf) fftw_free(ct->r_buf);
        if (ct->c_buf) fftw_free(ct->c_buf);
        free(ct->lam);
        free(ct);
        SUNLinSolFreeEmpty(S);
        return NULL;
    }
    ct->p_r2c = fftw_plan_dft_r2c_1d(n, ct->r_buf, ct->c_buf, FFTW_ESTIMATE);
    ct->p_c2r = fftw_plan_dft_c2r_1d(n, ct->c_buf, ct->r_buf, FFTW_ESTIMATE);
    double dx = length / (double)n;
    double scale = -4.0 * nu / (dx * dx);
    for (int m = 0; m < ct->nmodes; m++) {
        double s = sin(BENCH_PI * (double)m / (double)n);
        ct->lam[m] = scale * s * s;
    }
    ct->ark_mem = ark_mem;
    ct->get_gamma = ARKStepGetCurrentGamma;

    S->content = ct;
    S->ops->gettype = fft_ls_get_type;
    S->ops->setup = fft_ls_setup;
    S->ops->solve = fft_ls_solve;
    S->ops->free = fft_ls_free;
    return S;
}

/* ---------------- Terminal State Classification (Fail-Closed) ---------------- */

static void classify_terminal_state(int is_ark, int is_ida, int is_krylov,
                                    int flg, int wall_hit, int reached_end,
                                    int all_finite, long lin_conv_fails,
                                    char out_state[32]) {
    if (wall_hit) {
        snprintf(out_state, 32, "TIMEOUT_INCOMPLETE");
        return;
    }
    if (flg >= 0 && reached_end && all_finite) {
        snprintf(out_state, 32, "COMPLETE_OK");
        return;
    }
    if (is_ark) {
        if (flg == ARK_TOO_MUCH_WORK) { snprintf(out_state, 32, "STEP_LIMIT_EXCEEDED"); return; }
        if (flg == ARK_TOO_MUCH_ACC)  { snprintf(out_state, 32, "ACCURACY_REJECTED"); return; }
        if (flg == ARK_LSOLVE_FAIL || flg == ARK_LSETUP_FAIL ||
            (is_krylov && flg == ARK_CONV_FAILURE && lin_conv_fails > 0)) {
            snprintf(out_state, 32, "KRYLOV_EXHAUSTED"); return;
        }
    } else if (is_ida) {
        if (flg == IDA_TOO_MUCH_WORK) { snprintf(out_state, 32, "STEP_LIMIT_EXCEEDED"); return; }
        if (flg == IDA_TOO_MUCH_ACC)  { snprintf(out_state, 32, "ACCURACY_REJECTED"); return; }
        if (flg == IDA_LSOLVE_FAIL || flg == IDA_LSETUP_FAIL) {
            snprintf(out_state, 32, "KRYLOV_EXHAUSTED"); return;
        }
    } else {
        if (flg == CV_TOO_MUCH_WORK) { snprintf(out_state, 32, "STEP_LIMIT_EXCEEDED"); return; }
        if (flg == CV_TOO_MUCH_ACC)  { snprintf(out_state, 32, "ACCURACY_REJECTED"); return; }
        if (flg == CV_LSOLVE_FAIL || flg == CV_LSETUP_FAIL ||
            (is_krylov && flg == CV_CONV_FAILURE && lin_conv_fails > 0)) {
            snprintf(out_state, 32, "KRYLOV_EXHAUSTED"); return;
        }
    }
    snprintf(out_state, 32, "STAGNATION");
}

/* ---------------- Single Solve (Full Reset, ONE_STEP + GetDky) ---------------- */

static int run_cvode_one_step_loop(void *mem, CaseSpec *c, N_Vector y, N_Vector y_tmp,
                                   double *states, int is_root,
                                   int *out_filled, double *out_treached,
                                   EventRec *ev_buf, int *out_nevents) {
    int64_t n = c->n;
    int n_eval = c->n_eval;
    double eps_t = 64.0 * DBL_EPSILON * fmax(1.0, fmax(fabs(c->t0), fabs(c->t1)));
    int k = 0;
    int nev = 0;
    int flg = CV_SUCCESS;
    realtype tret = c->t0;

    while (k < n_eval && c->t_eval[k] <= c->t0 + eps_t) {
        memcpy(states + (size_t)k * (size_t)n, c->y0, (size_t)n * sizeof(double));
        k++;
    }

    if (c->t1 > c->t0 + eps_t) {
        int root_guard = 0;
        while (1) {
            flg = CVode(mem, c->t1, y, &tret, CV_ONE_STEP);
            if (flg < 0) break;

            while (k < n_eval &&
                   (c->t_eval[k] <= (double)tret ||
                    (flg == CV_TSTOP_RETURN && fabs(c->t_eval[k] - (double)tret) <= eps_t))) {
                if (fabs(c->t_eval[k] - (double)tret) <= eps_t) {
                    memcpy(states + (size_t)k * (size_t)n, N_VGetArrayPointer_Serial(y), (size_t)n * sizeof(double));
                } else {
                    int dflg = CVodeGetDky(mem, c->t_eval[k], 0, y_tmp);
                    if (dflg != CV_SUCCESS) { flg = dflg; goto loop_done; }
                    memcpy(states + (size_t)k * (size_t)n, N_VGetArrayPointer_Serial(y_tmp), (size_t)n * sizeof(double));
                }
                k++;
            }

            if (is_root && flg == CV_ROOT_RETURN) {
                int rf[4] = {0, 0, 0, 0};
                if (CVodeGetRootInfo(mem, rf) == CV_SUCCESS) {
                    const double *yv = N_VGetArrayPointer_Serial(y);
                    for (int r = 0; r < c->n_root_fns; r++) {
                        if (rf[r] != 0 && nev < BENCH_MAX_EVENTS) {
                            ev_buf[nev].root_index = r;
                            ev_buf[nev].direction = rf[r];
                            ev_buf[nev].t = (double)tret;
                            ev_buf[nev].y0 = (n > 0) ? yv[0] : 0.0;
                            ev_buf[nev].y1 = (n > 1) ? yv[1] : 0.0;
                            snprintf(ev_buf[nev].label, sizeof(ev_buf[nev].label), "%s", event_label(c, r));
                            nev++;
                        }
                    }
                }
                if (++root_guard > BENCH_MAX_EVENTS) { flg = CV_TOO_MUCH_WORK; break; }
                if ((double)tret >= c->t1 - eps_t) { flg = CV_TSTOP_RETURN; break; }
                continue;
            }

            if (flg == CV_TSTOP_RETURN || (double)tret >= c->t1 - eps_t) {
                break;
            }
            {
                long cur_steps = 0;
                (void)CVodeGetNumSteps(mem, &cur_steps);
                if (cur_steps >= BENCH_MAX_STEPS) {
                    flg = CV_TOO_MUCH_WORK;
                    break;
                }
            }
            if (check_wall_guard(c)) {
                flg = -9999;
                break;
            }
        }
    }

loop_done:
    *out_filled = k;
    *out_treached = (double)tret;
    if (out_nevents) *out_nevents = nev;
    return flg;
}

static void collect_cvode_work(void *mem, CaseSpec *c, ArmKind arm, WorkStats *w, long *out_lcf) {
    long nsteps = 0, netf = 0, nssf = 0, nfe = 0, nje = 0, njtv = 0, nsetups = 0;
    long nniters = 0, nliters = 0, nlcf = 0, npe = 0, nps = 0, nfe_bp = 0, nge = 0;
    (void)CVodeGetNumSteps(mem, &nsteps);
    (void)CVodeGetNumErrTestFails(mem, &netf);
    (void)CVodeGetNumStepSolveFails(mem, &nssf);
    (void)CVodeGetNumRhsEvals(mem, &nfe);
    (void)CVodeGetNumLinSolvSetups(mem, &nsetups);
    (void)CVodeGetNumNonlinSolvIters(mem, &nniters);
    if (arm == ARM_CVODE_BDF_DENSE || arm == ARM_CVODE_BDF_BAND ||
        arm == ARM_CVODE_BDF_KLU || arm == ARM_CVODE_BDF_KLU_REUSE || arm == ARM_CVODE_ROOT) {
        (void)CVodeGetNumJacEvals(mem, &nje);
    }
    if (arm == ARM_CVODE_BDF_SPGMR || arm == ARM_CVODE_BDF_SPGMR_BANDPRE) {
        (void)CVodeGetNumJtimesEvals(mem, &njtv);
        (void)CVodeGetNumLinIters(mem, &nliters);
        (void)CVodeGetNumLinConvFails(mem, &nlcf);
    }
    if (arm == ARM_CVODE_BDF_SPGMR_BANDPRE) {
        (void)CVodeGetNumPrecEvals(mem, &npe);
        (void)CVodeGetNumPrecSolves(mem, &nps);
        (void)CVBandPrecGetNumRhsEvals(mem, &nfe_bp);
    }
    if (arm == ARM_CVODE_ROOT) {
        (void)CVodeGetNumGEvals(mem, &nge);
    }

    w->accepted_steps = nsteps;
    w->err_test_fails = netf;
    w->step_solve_fails = nssf;
    w->rejected_steps = netf + nssf;
    w->rhs_evals = (c->cb_rhs_calls > nfe + nfe_bp) ? c->cb_rhs_calls : (nfe + nfe_bp);
    w->bandpre_rhs_evals = nfe_bp;
    w->jac_evals = nje;
    w->jvp_evals = njtv;
    if (arm == ARM_CVODE_ADAMS) {
        w->factorizations = 0;
        w->linear_solves = 0;
    } else if (arm == ARM_CVODE_BDF_SPGMR) {
        w->factorizations = 0;
        w->linear_solves = nniters;
    } else if (arm == ARM_CVODE_BDF_SPGMR_BANDPRE) {
        w->factorizations = npe;
        w->linear_solves = nniters;
    } else {
        w->factorizations = nsetups;
        w->linear_solves = nniters;
    }
    w->linear_iters = nliters;
    w->prec_evals = npe;
    w->prec_solves = nps;
    w->gevals = nge;
    w->output_clipped_steps = 0;
    if (out_lcf) *out_lcf = nlcf;
}

SolveOutcome solve_case_once(CaseSpec *c, ArmKind arm, double rtol, double atol,
                             double wall_cap, int measure_alloc) {
    SolveOutcome res;
    memset(&res, 0, sizeof(res));
    snprintf(res.terminal_state, sizeof(res.terminal_state), "STAGNATION");
    res.t_reached = c->t0;

    int64_t n = c->n;
    int n_eval = c->n_eval;
    res.states = (double *)xcalloc((size_t)n_eval * (size_t)n, sizeof(double));
    if (arm == ARM_CVODE_ROOT) {
        res.events = (EventRec *)xcalloc(BENCH_MAX_EVENTS, sizeof(EventRec));
    }

    c->cb_calls = 0;
    c->cb_rhs_calls = 0;
    c->cb_fe_calls = 0;
    c->cb_fi_calls = 0;
    c->cb_jac_calls = 0;
    c->cb_jvp_calls = 0;
    c->cb_res_calls = 0;
    c->wall_hit = 0;
    c->active_wall_cap_s = wall_cap;

    int is_ark = (arm == ARM_ARKODE_IMEX_KLU || arm == ARM_ARKODE_IMEX_SPGMR || arm == ARM_ARKODE_IMEX_FFTW);
    int is_ida = (arm == ARM_IDA_DENSE);
    int is_krylov = (arm == ARM_CVODE_BDF_SPGMR || arm == ARM_CVODE_BDF_SPGMR_BANDPRE || arm == ARM_ARKODE_IMEX_SPGMR);

    SUNContext sunctx = NULL;
    N_Vector y = NULL, yp = NULL, y_tmp = NULL;
    SUNMatrix A = NULL;
    SUNLinearSolver LS = NULL;
    SUNNonlinearSolver NLS = NULL;
    void *mem = NULL;
    int flg = 0;
    long lin_conv_fails = 0;
    int setup_alloc_active = 0;
    int hot_alloc_active = 0;

#define CHECK_API(call) do { flg = (call); if (flg != 0) goto cleanup; } while (0)
#define CHECK_PTR(ptr)  do { if (!(ptr)) { flg = -1000; goto cleanup; } } while (0)

    if (measure_alloc && g_alloc_ok) {
        g_alloc_reset();
        g_alloc_set_active(1);
        setup_alloc_active = 1;
    }

    /* Timer strictly wraps: solver_setup + integration + requested_output */
    double t_start = mono_sec();
    c->wall_start_s = t_start;

    CHECK_API(SUNContext_Create(NULL, &sunctx));
    y = N_VNew_Serial((sunindextype)n, sunctx); CHECK_PTR(y);
    y_tmp = N_VNew_Serial((sunindextype)n, sunctx); CHECK_PTR(y_tmp);
    memcpy(N_VGetArrayPointer_Serial(y), c->y0, (size_t)n * sizeof(double));

    if (!is_ark && !is_ida) {
        /* ---------------- CVODE Arms ---------------- */
        int lmm = (arm == ARM_CVODE_ADAMS) ? CV_ADAMS : CV_BDF;
        mem = CVodeCreate(lmm, sunctx); CHECK_PTR(mem);
        CHECK_API(CVodeSetErrHandlerFn(mem, quiet_err_handler, NULL));
        CHECK_API(CVodeInit(mem, cb_cv_rhs, c->t0, y));
        CHECK_API(CVodeSetUserData(mem, c));
        CHECK_API(CVodeSStolerances(mem, rtol, atol));
        CHECK_API(CVodeSetMaxNumSteps(mem, BENCH_MAX_STEPS));
        CHECK_API(CVodeSetStopTime(mem, c->t1));

        if (arm == ARM_CVODE_ADAMS) {
            NLS = SUNNonlinSol_FixedPoint(y, 0, sunctx); CHECK_PTR(NLS);
            CHECK_API(CVodeSetNonlinearSolver(mem, NLS));
        } else if (arm == ARM_CVODE_BDF_DENSE || arm == ARM_CVODE_ROOT) {
            A = SUNDenseMatrix((sunindextype)n, (sunindextype)n, sunctx); CHECK_PTR(A);
            LS = SUNLinSol_Dense(y, A, sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem, LS, A));
            CHECK_API(CVodeSetJacFn(mem, cb_cv_jac_dense));
            if (arm == ARM_CVODE_ROOT) {
                CHECK_API(CVodeRootInit(mem, c->n_root_fns, cb_cv_root));
                CHECK_API(CVodeSetNoInactiveRootWarn(mem));
            }
        } else if (arm == ARM_CVODE_BDF_BAND) {
            A = SUNBandMatrix((sunindextype)n, (sunindextype)c->mu, (sunindextype)c->ml, sunctx); CHECK_PTR(A);
            LS = SUNLinSol_Band(y, A, sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem, LS, A));
            CHECK_API(CVodeSetJacFn(mem, cb_cv_jac_band));
        } else if (arm == ARM_CVODE_BDF_KLU || arm == ARM_CVODE_BDF_KLU_REUSE) {
            A = SUNSparseMatrix((sunindextype)n, (sunindextype)n, (sunindextype)(c->j_nnz > 0 ? c->j_nnz : 1),
                                CSC_MAT, sunctx); CHECK_PTR(A);
            LS = SUNLinSol_KLU(y, A, sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem, LS, A));
            CHECK_API(CVodeSetJacFn(mem, cb_cv_jac_csc));
        } else if (arm == ARM_CVODE_BDF_SPGMR) {
            LS = SUNLinSol_SPGMR(y, SUN_PREC_NONE, BENCH_SPGMR_MAXL, sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem, LS, NULL));
            CHECK_API(CVodeSetJacTimes(mem, NULL, cb_cv_jtv));
        } else if (arm == ARM_CVODE_BDF_SPGMR_BANDPRE) {
            LS = SUNLinSol_SPGMR(y, SUN_PREC_RIGHT, BENCH_SPGMR_MAXL, sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem, LS, NULL));
            CHECK_API(CVBandPrecInit(mem, (sunindextype)n, (sunindextype)c->mu, (sunindextype)c->ml));
            CHECK_API(CVodeSetJacTimes(mem, NULL, cb_cv_jtv));
        }

        if (setup_alloc_active) {
            g_alloc_set_active(0);
            res.setup_alloc_calls = g_alloc_get_calls();
            res.setup_alloc_bytes = g_alloc_get_bytes();
            setup_alloc_active = 0;
            g_alloc_reset();
            g_alloc_set_active(1);
            hot_alloc_active = 1;
        }

        flg = run_cvode_one_step_loop(mem, c, y, y_tmp, res.states,
                                      (arm == ARM_CVODE_ROOT),
                                      &res.n_eval_filled, &res.t_reached,
                                      res.events, &res.n_events);
    } else if (is_ark) {
        /* ---------------- ARKODE IMEX Arms: ARK4(3)6L[2]SA ---------------- */
        mem = ARKStepCreate(cb_ark_fe, cb_ark_fi, c->t0, y, sunctx); CHECK_PTR(mem);
        CHECK_API(ARKStepSetErrHandlerFn(mem, quiet_err_handler, NULL));
        CHECK_API(ARKStepSetUserData(mem, c));
        CHECK_API(ARKStepSStolerances(mem, rtol, atol));
        CHECK_API(ARKStepSetMaxNumSteps(mem, BENCH_MAX_STEPS));
        CHECK_API(ARKStepSetStopTime(mem, c->t1));
        CHECK_API(ARKStepSetLinear(mem, 0));
        CHECK_API(ARKStepSetTableNum(mem, ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4));

        if (arm == ARM_ARKODE_IMEX_KLU) {
            A = SUNSparseMatrix((sunindextype)n, (sunindextype)n, (sunindextype)(c->li_nnz > 0 ? c->li_nnz : 1),
                                CSC_MAT, sunctx); CHECK_PTR(A);
            LS = SUNLinSol_KLU(y, A, sunctx); CHECK_PTR(LS);
            CHECK_API(ARKStepSetLinearSolver(mem, LS, A));
            CHECK_API(ARKStepSetJacFn(mem, cb_ark_jac_L_csc));
        } else if (arm == ARM_ARKODE_IMEX_SPGMR) {
            LS = SUNLinSol_SPGMR(y, SUN_PREC_NONE, BENCH_SPGMR_MAXL, sunctx); CHECK_PTR(LS);
            CHECK_API(ARKStepSetLinearSolver(mem, LS, NULL));
            CHECK_API(ARKStepSetJacTimes(mem, NULL, cb_ark_jtv_L));
        } else if (arm == ARM_ARKODE_IMEX_FFTW) {
            LS = make_fft_1d_ls(sunctx, (int)n, c->p_nu, c->p_length, mem); CHECK_PTR(LS);
            CHECK_API(ARKStepSetLinearSolver(mem, LS, NULL));
        }

        if (setup_alloc_active) {
            g_alloc_set_active(0);
            res.setup_alloc_calls = g_alloc_get_calls();
            res.setup_alloc_bytes = g_alloc_get_bytes();
            setup_alloc_active = 0;
            g_alloc_reset();
            g_alloc_set_active(1);
            hot_alloc_active = 1;
        }

        double eps_t = 64.0 * DBL_EPSILON * fmax(1.0, fmax(fabs(c->t0), fabs(c->t1)));
        int k = 0;
        realtype tret = c->t0;
        while (k < n_eval && c->t_eval[k] <= c->t0 + eps_t) {
            memcpy(res.states + (size_t)k * (size_t)n, c->y0, (size_t)n * sizeof(double));
            k++;
        }
        if (c->t1 > c->t0 + eps_t) {
            while (1) {
                flg = ARKStepEvolve(mem, c->t1, y, &tret, ARK_ONE_STEP);
                if (flg < 0) break;

                while (k < n_eval &&
                       (c->t_eval[k] <= (double)tret ||
                        (flg == ARK_TSTOP_RETURN && fabs(c->t_eval[k] - (double)tret) <= eps_t))) {
                    if (fabs(c->t_eval[k] - (double)tret) <= eps_t) {
                        memcpy(res.states + (size_t)k * (size_t)n, N_VGetArrayPointer_Serial(y), (size_t)n * sizeof(double));
                    } else {
                        int dflg = ARKStepGetDky(mem, c->t_eval[k], 0, y_tmp);
                        if (dflg != ARK_SUCCESS) { flg = dflg; break; }
                        memcpy(res.states + (size_t)k * (size_t)n, N_VGetArrayPointer_Serial(y_tmp), (size_t)n * sizeof(double));
                    }
                    k++;
                }
                if (flg < 0) break;
                if (flg == ARK_TSTOP_RETURN || (double)tret >= c->t1 - eps_t) break;
                {
                    long cur_steps = 0;
                    (void)ARKStepGetNumSteps(mem, &cur_steps);
                    if (cur_steps >= BENCH_MAX_STEPS) {
                        flg = ARK_TOO_MUCH_WORK;
                        break;
                    }
                }
                if (check_wall_guard(c)) { flg = -9999; break; }
            }
        }
        res.n_eval_filled = k;
        res.t_reached = (double)tret;
    } else {
        /* ---------------- IDA Dense Arm (Suite E DAEs) ---------------- */
        yp = N_VNew_Serial((sunindextype)n, sunctx); CHECK_PTR(yp);
        double *ypv = N_VGetArrayPointer_Serial(yp);
        compute_dae_consistent_yp0(c, ypv);
        snprintf(res.ic_method, sizeof(res.ic_method), "exact_consistent_yp0_inside_setup_timer");

        /* Check initial residual consistency ||F(t0, y0, yp0)||_inf */
        double *r0 = (double *)xcalloc((size_t)n, sizeof(double));
        eval_dae_res(c, c->t0, c->y0, ypv, r0);
        double rmax = 0.0;
        for (int64_t i = 0; i < n; i++) rmax = fmax(rmax, fabs(r0[i]));
        free(r0);
        res.dae_res0_max_abs = rmax;

        mem = IDACreate(sunctx); CHECK_PTR(mem);
        CHECK_API(IDASetErrHandlerFn(mem, quiet_err_handler, NULL));
        CHECK_API(IDASetUserData(mem, c));
        CHECK_API(IDAInit(mem, cb_ida_res, c->t0, y, yp));
        CHECK_API(IDASStolerances(mem, rtol, atol));
        CHECK_API(IDASetMaxNumSteps(mem, BENCH_MAX_STEPS));
        CHECK_API(IDASetStopTime(mem, c->t1));

        A = SUNDenseMatrix((sunindextype)n, (sunindextype)n, sunctx); CHECK_PTR(A);
        LS = SUNLinSol_Dense(y, A, sunctx); CHECK_PTR(LS);
        CHECK_API(IDASetLinearSolver(mem, LS, A));
        CHECK_API(IDASetJacFn(mem, cb_ida_jac_dense));

        if (setup_alloc_active) {
            g_alloc_set_active(0);
            res.setup_alloc_calls = g_alloc_get_calls();
            res.setup_alloc_bytes = g_alloc_get_bytes();
            setup_alloc_active = 0;
            g_alloc_reset();
            g_alloc_set_active(1);
            hot_alloc_active = 1;
        }

        double eps_t = 64.0 * DBL_EPSILON * fmax(1.0, fmax(fabs(c->t0), fabs(c->t1)));
        int k = 0;
        realtype tret = c->t0;
        while (k < n_eval && c->t_eval[k] <= c->t0 + eps_t) {
            memcpy(res.states + (size_t)k * (size_t)n, c->y0, (size_t)n * sizeof(double));
            k++;
        }
        if (c->t1 > c->t0 + eps_t) {
            while (1) {
                flg = IDASolve(mem, c->t1, &tret, y, yp, IDA_ONE_STEP);
                if (flg < 0) break;

                while (k < n_eval &&
                       (c->t_eval[k] <= (double)tret ||
                        (flg == IDA_TSTOP_RETURN && fabs(c->t_eval[k] - (double)tret) <= eps_t))) {
                    if (fabs(c->t_eval[k] - (double)tret) <= eps_t) {
                        memcpy(res.states + (size_t)k * (size_t)n, N_VGetArrayPointer_Serial(y), (size_t)n * sizeof(double));
                    } else {
                        int dflg = IDAGetDky(mem, c->t_eval[k], 0, y_tmp);
                        if (dflg != IDA_SUCCESS) { flg = dflg; break; }
                        memcpy(res.states + (size_t)k * (size_t)n, N_VGetArrayPointer_Serial(y_tmp), (size_t)n * sizeof(double));
                    }
                    k++;
                }
                if (flg < 0) break;
                if (flg == IDA_TSTOP_RETURN || (double)tret >= c->t1 - eps_t) break;
                {
                    long cur_steps = 0;
                    (void)IDAGetNumSteps(mem, &cur_steps);
                    if (cur_steps >= BENCH_MAX_STEPS) {
                        flg = IDA_TOO_MUCH_WORK;
                        break;
                    }
                }
                if (check_wall_guard(c)) { flg = -9999; break; }
            }
        }
        res.n_eval_filled = k;
        res.t_reached = (double)tret;
    }

cleanup:
    if (setup_alloc_active) {
        g_alloc_set_active(0);
        res.setup_alloc_calls = g_alloc_get_calls();
        res.setup_alloc_bytes = g_alloc_get_bytes();
    }
    if (hot_alloc_active) {
        g_alloc_set_active(0);
        res.alloc_calls = g_alloc_get_calls();
        res.alloc_bytes = g_alloc_get_bytes();
        res.alloc_measured = 1;
    }
    res.wall_seconds = mono_sec() - t_start;
    res.sundials_flag = flg;
    res.wall_hit = c->wall_hit || (res.wall_seconds > wall_cap);

    /* Collect work counters before freeing solver memory */
    if (mem) {
        if (!is_ark && !is_ida) {
            collect_cvode_work(mem, c, arm, &res.work, &lin_conv_fails);
        } else if (is_ark) {
            long nsteps = 0, natt = 0, netf = 0, nssf = 0, nfe = 0, nfi = 0;
            long nje = 0, njtv = 0, nsetups = 0, nniters = 0, nliters = 0, nlcf = 0;
            (void)ARKStepGetNumSteps(mem, &nsteps);
            (void)ARKStepGetNumStepAttempts(mem, &natt);
            (void)ARKStepGetNumErrTestFails(mem, &netf);
            (void)ARKStepGetNumStepSolveFails(mem, &nssf);
            (void)ARKStepGetNumRhsEvals(mem, &nfe, &nfi);
            (void)ARKStepGetNumLinSolvSetups(mem, &nsetups);
            (void)ARKStepGetNumNonlinSolvIters(mem, &nniters);
            if (arm == ARM_ARKODE_IMEX_KLU) {
                (void)ARKStepGetNumJacEvals(mem, &nje);
            } else if (arm == ARM_ARKODE_IMEX_SPGMR) {
                (void)ARKStepGetNumJtimesEvals(mem, &njtv);
                (void)ARKStepGetNumLinIters(mem, &nliters);
                (void)ARKStepGetNumLinConvFails(mem, &nlcf);
            } else if (arm == ARM_ARKODE_IMEX_FFTW && LS) {
                FftLsContent *ct = (FftLsContent *)LS->content;
                res.fft_gamma_samples = ct->gamma_samples;
                res.fft_distinct_gammas = ct->distinct_gammas;
                res.fft_gamma_min = ct->gamma_min;
                res.fft_gamma_max = ct->gamma_max;
                res.work.linear_solves = ct->solve_calls;
            }
            lin_conv_fails = nlcf;
            res.work.accepted_steps = nsteps;
            res.work.err_test_fails = netf;
            res.work.step_solve_fails = nssf;
            res.work.rejected_steps = (natt >= nsteps) ? (natt - nsteps) : (netf + nssf);
            res.work.rhs_explicit_evals = nfe;
            res.work.rhs_implicit_evals = nfi;
            res.work.rhs_evals = nfe + nfi;
            res.work.jac_evals = nje;
            res.work.jvp_evals = njtv;
            res.work.factorizations = (arm == ARM_ARKODE_IMEX_KLU) ? nsetups : 0;
            if (arm != ARM_ARKODE_IMEX_FFTW) {
                res.work.linear_solves = nniters;
            }
            res.work.linear_iters = nliters;
            res.work.output_clipped_steps = 0;
        } else if (is_ida) {
            long nsteps = 0, netf = 0, nssf = 0, nre = 0, nje = 0, nsetups = 0, nniters = 0;
            (void)IDAGetNumSteps(mem, &nsteps);
            (void)IDAGetNumErrTestFails(mem, &netf);
            (void)IDAGetNumStepSolveFails(mem, &nssf);
            (void)IDAGetNumResEvals(mem, &nre);
            (void)IDAGetNumJacEvals(mem, &nje);
            (void)IDAGetNumLinSolvSetups(mem, &nsetups);
            (void)IDAGetNumNonlinSolvIters(mem, &nniters);
            res.work.accepted_steps = nsteps;
            res.work.err_test_fails = netf;
            res.work.step_solve_fails = nssf;
            res.work.rejected_steps = netf + nssf;
            res.work.rhs_evals = nre;
            res.work.jac_evals = nje;
            res.work.jvp_evals = 0;
            res.work.factorizations = nsetups;
            res.work.linear_solves = nniters;
            res.work.linear_iters = 0;
            res.work.output_clipped_steps = 0;
        }
    }

    double eps_end = 64.0 * DBL_EPSILON * fmax(1.0, fabs(c->t1));
    int reached = (flg >= 0 && res.n_eval_filled == n_eval && fabs(res.t_reached - c->t1) <= eps_end);
    int all_fin = reached ? check_vec_finite(res.states, (int64_t)n_eval * n) : 0;
    classify_terminal_state(is_ark, is_ida, is_krylov, flg, res.wall_hit, reached, all_fin,
                            lin_conv_fails, res.terminal_state);
    res.reached_t_end = (strcmp(res.terminal_state, "COMPLETE_OK") == 0) ? 1 : 0;

    if (mem) {
        if (!is_ark && !is_ida) CVodeFree(&mem);
        else if (is_ark) ARKStepFree(&mem);
        else IDAFree(&mem);
    }
    if (NLS) SUNNonlinSolFree(NLS);
    if (LS) SUNLinSolFree(LS);
    if (A) SUNMatDestroy(A);
    if (y_tmp) N_VDestroy(y_tmp);
    if (yp) N_VDestroy(yp);
    if (y) N_VDestroy(y);
    if (sunctx) SUNContext_Free(&sunctx);

#undef CHECK_API
#undef CHECK_PTR
    return res;
}

void free_solve_outcome(SolveOutcome *o) {
    if (!o) return;
    free(o->states);
    free(o->events);
    memset(o, 0, sizeof(*o));
}

/* ---------------- Workspace & KLU Symbolic Reuse Arm (C4/C5/C6) ---------------- */

static int cmp_dbl_asc(const void *a, const void *b) {
    double da = *(const double *)a, db = *(const double *)b;
    return (da > db) - (da < db);
}

static double compute_median(const double *arr, int n) {
    if (n <= 0) return NAN;
    double *tmp = (double *)xmalloc((size_t)n * sizeof(double));
    memcpy(tmp, arr, (size_t)n * sizeof(double));
    qsort(tmp, (size_t)n, sizeof(double), cmp_dbl_asc);
    double m = (n & 1) ? tmp[n / 2] : 0.5 * (tmp[n / 2 - 1] + tmp[n / 2]);
    free(tmp);
    return m;
}

ReuseOutcome solve_klu_reuse(CaseSpec *c, double rtol, double atol,
                             int warmups, int repeats, double wall_cap, int measure_alloc) {
    ReuseOutcome r;
    memset(&r, 0, sizeof(r));
    snprintf(r.terminal_state, sizeof(r.terminal_state), "STAGNATION");
    r.t_reached = c->t0;

    int nb = (c->n_b_reuse > 0) ? c->n_b_reuse : 1;
    r.n_b_values = nb;
    if (c->n_b_reuse > 0) {
        for (int i = 0; i < nb; i++) r.b_values[i] = c->b_reuse_seq[i];
    } else {
        r.b_values[0] = c->p_b;
    }

    int nominal_idx = 0;
    for (int i = 0; i < nb; i++) {
        if (fabs(r.b_values[i] - c->p_b) < 1e-12) { nominal_idx = i; break; }
    }

    int64_t n = c->n;
    int n_eval = c->n_eval;
    r.nominal_states = (double *)xcalloc((size_t)n_eval * (size_t)n, sizeof(double));
    double *tmp_states = (double *)xcalloc((size_t)n_eval * (size_t)n, sizeof(double));
    if (repeats < 1) repeats = 1;
    r.timed_samples_seconds = (double *)xcalloc((size_t)repeats, sizeof(double));
    r.b3_samples_seconds = (double *)xcalloc((size_t)repeats, sizeof(double));

    SUNContext sunctx = NULL;
    N_Vector y = NULL, y_tmp = NULL;
    SUNMatrix A = NULL;
    SUNLinearSolver LS = NULL;
    void *mem = NULL;
    int flg = 0;
    int all_ok = 1;
    int sym_preserved = 1;
    void *sym_ptr0 = NULL;
    double saved_b = c->active_b;

#define CHECK_API(call) do { flg = (call); if (flg != 0) { all_ok = 0; goto cleanup; } } while (0)
#define CHECK_PTR(ptr)  do { if (!(ptr)) { flg = -1000; all_ok = 0; goto cleanup; } } while (0)

    if (measure_alloc && g_alloc_ok) {
        g_alloc_reset();
        g_alloc_set_active(1);
    }

    double t_warm0 = mono_sec();
    CHECK_API(SUNContext_Create(NULL, &sunctx));
    y = N_VNew_Serial((sunindextype)n, sunctx); CHECK_PTR(y);
    y_tmp = N_VNew_Serial((sunindextype)n, sunctx); CHECK_PTR(y_tmp);
    memcpy(N_VGetArrayPointer_Serial(y), c->y0, (size_t)n * sizeof(double));

    mem = CVodeCreate(CV_BDF, sunctx); CHECK_PTR(mem);
    CHECK_API(CVodeSetErrHandlerFn(mem, quiet_err_handler, NULL));
    CHECK_API(CVodeInit(mem, cb_cv_rhs, c->t0, y));
    CHECK_API(CVodeSetUserData(mem, c));
    CHECK_API(CVodeSStolerances(mem, rtol, atol));
    CHECK_API(CVodeSetMaxNumSteps(mem, BENCH_MAX_STEPS));
    CHECK_API(CVodeSetStopTime(mem, c->t1));

    A = SUNSparseMatrix((sunindextype)n, (sunindextype)n, (sunindextype)(c->j_nnz > 0 ? c->j_nnz : 1),
                        CSC_MAT, sunctx); CHECK_PTR(A);
    LS = SUNLinSol_KLU(y, A, sunctx); CHECK_PTR(LS);
    CHECK_API(CVodeSetLinearSolver(mem, LS, A));
    CHECK_API(CVodeSetJacFn(mem, cb_cv_jac_csc));

    /* First solve initializes KLU symbolic factorization! */
    c->active_b = r.b_values[0];
    c->cb_calls = 0; c->cb_rhs_calls = 0; c->wall_hit = 0;
    c->active_wall_cap_s = wall_cap; c->wall_start_s = mono_sec();
    int filled = 0;
    double treached = c->t0;
    flg = run_cvode_one_step_loop(mem, c, y, y_tmp, tmp_states, 0, &filled, &treached, NULL, NULL);
    if (flg < 0 || filled != n_eval || c->wall_hit) { all_ok = 0; goto cleanup; }

    sym_ptr0 = (void *)SUNLinSol_KLUGetSymbolic(LS);
    if (!sym_ptr0) sym_preserved = 0;

    if (measure_alloc && g_alloc_ok) {
        g_alloc_set_active(0);
        r.setup_alloc_calls = g_alloc_get_calls();
        r.setup_alloc_bytes = g_alloc_get_bytes();
    }

    /* Additional warmup reuse sweeps (at least 1 warmup solve if warmups > 0) */
    for (int w = 0; w < warmups; w++) {
        for (int bi = 0; bi < nb; bi++) {
            c->active_b = r.b_values[bi];
            c->cb_calls = 0; c->cb_rhs_calls = 0; c->wall_hit = 0;
            c->active_wall_cap_s = wall_cap; c->wall_start_s = mono_sec();
            memcpy(N_VGetArrayPointer_Serial(y), c->y0, (size_t)n * sizeof(double));
            CHECK_API(CVodeReInit(mem, c->t0, y));
            CHECK_API(CVodeSetStopTime(mem, c->t1));
            CHECK_API(SUNLinSol_KLUReInit(LS, A, (sunindextype)c->j_nnz, SUNKLU_REINIT_PARTIAL));
            flg = run_cvode_one_step_loop(mem, c, y, y_tmp, tmp_states, 0, &filled, &treached, NULL, NULL);
            if (flg < 0 || filled != n_eval || c->wall_hit) { all_ok = 0; goto cleanup; }
            if ((void *)SUNLinSol_KLUGetSymbolic(LS) != sym_ptr0) sym_preserved = 0;
        }
    }
    r.warmup_wall_seconds = mono_sec() - t_warm0;

    /* Retained timed reuse sweeps across b_reuse_seq */
    for (int rep = 0; rep < repeats; rep++) {
        double sweep_sum = 0.0;
        for (int bi = 0; bi < nb; bi++) {
            c->active_b = r.b_values[bi];
            c->cb_calls = 0; c->cb_rhs_calls = 0; c->wall_hit = 0;
            c->active_wall_cap_s = wall_cap;
            memcpy(N_VGetArrayPointer_Serial(y), c->y0, (size_t)n * sizeof(double));

            int do_alloc_this = (measure_alloc && g_alloc_ok && rep == 0 && bi == nominal_idx);
            if (do_alloc_this) {
                g_alloc_reset();
                g_alloc_set_active(1);
            }

            double ts = mono_sec();
            c->wall_start_s = ts;
            flg = CVodeReInit(mem, c->t0, y);
            if (flg == CV_SUCCESS) flg = CVodeSetStopTime(mem, c->t1);
            if (flg == CV_SUCCESS) flg = SUNLinSol_KLUReInit(LS, A, (sunindextype)c->j_nnz, SUNKLU_REINIT_PARTIAL);
            if (flg == CV_SUCCESS) {
                flg = run_cvode_one_step_loop(mem, c, y, y_tmp, tmp_states, 0, &filled, &treached, NULL, NULL);
            }
            double dt = mono_sec() - ts;

            if (do_alloc_this) {
                g_alloc_set_active(0);
                r.alloc_calls = g_alloc_get_calls();
                r.alloc_bytes = g_alloc_get_bytes();
                r.alloc_measured = 1;
            }

            if (flg < 0 || filled != n_eval || c->wall_hit || dt > wall_cap) {
                all_ok = 0;
                r.t_reached = treached;
                goto cleanup;
            }
            if ((void *)SUNLinSol_KLUGetSymbolic(LS) != sym_ptr0) sym_preserved = 0;

            sweep_sum += dt;
            r.last_b_times[bi] = dt;
            if (bi == nominal_idx) {
                r.b3_samples_seconds[rep] = dt;
                if (rep == repeats - 1) {
                    memcpy(r.nominal_states, tmp_states, (size_t)n_eval * (size_t)n * sizeof(double));
                    r.t_reached = treached;
                    long lcf_unused = 0;
                    collect_cvode_work(mem, c, ARM_CVODE_BDF_KLU_REUSE, &r.nominal_work, &lcf_unused);
                }
            }
        }
        r.timed_samples_seconds[rep] = sweep_sum / (double)nb;
        r.n_samples = rep + 1;
    }

cleanup:
    c->active_b = saved_b;
    r.symbolic_ptr_preserved = sym_preserved;
    if (all_ok && r.n_samples == repeats && check_vec_finite(r.nominal_states, (int64_t)n_eval * n)) {
        snprintf(r.terminal_state, sizeof(r.terminal_state), "COMPLETE_OK");
        r.reached_t_end = 1;
        r.workspace_reuse_solve_seconds = compute_median(r.timed_samples_seconds, r.n_samples);
        r.warm_single_solve_seconds = compute_median(r.b3_samples_seconds, r.n_samples);
    } else {
        classify_terminal_state(0, 0, 0, flg, c->wall_hit, 0, 0, 0, r.terminal_state);
        r.reached_t_end = 0;
    }

    if (mem) CVodeFree(&mem);
    if (LS) SUNLinSolFree(LS);
    if (A) SUNMatDestroy(A);
    if (y_tmp) N_VDestroy(y_tmp);
    if (y) N_VDestroy(y);
    if (sunctx) SUNContext_Free(&sunctx);
    free(tmp_states);
#undef CHECK_API
#undef CHECK_PTR
    return r;
}

void free_reuse_outcome(ReuseOutcome *r) {
    if (!r) return;
    free(r->timed_samples_seconds);
    free(r->b3_samples_seconds);
    free(r->nominal_states);
    memset(r, 0, sizeof(*r));
}

/* ---------------- Selftests ---------------- */

typedef struct {
    double gamma;
    int fail;
} MockGammaProbe;

static int mock_get_gamma(void *ptr, realtype *g) {
    MockGammaProbe *p = (MockGammaProbe *)ptr;
    if (p->fail) return ARK_MEM_NULL;
    *g = (realtype)p->gamma;
    return ARK_SUCCESS;
}

int run_selftest_arkode_gamma(const char *fixtures_path, FILE *out_fp) {
    int overall_pass = 1;
    SUNContext ctx = NULL;
    if (SUNContext_Create(NULL, &ctx) != 0) return 2;

    /* Part 1: Direct unit test of MATRIX_EMBEDDED solve querying gamma WITHOUT setup */
    int n_unit = 16;
    double nu_u = 0.05, len_u = 2.0 * BENCH_PI;
    double dx_u = len_u / (double)n_unit;
    double coeff_u = nu_u / (dx_u * dx_u);

    MockGammaProbe probe = {0.0, 0};
    SUNLinearSolver ls = make_fft_1d_ls(ctx, n_unit, nu_u, len_u, &probe);
    ((FftLsContent *)ls->content)->get_gamma = mock_get_gamma;

    N_Vector b = N_VNew_Serial(n_unit, ctx);
    N_Vector x = N_VNew_Serial(n_unit, ctx);
    double *bv = N_VGetArrayPointer_Serial(b);
    double *xv = N_VGetArrayPointer_Serial(x);
    for (int i = 0; i < n_unit; i++) bv[i] = 0.7 + sin(0.3 + 1.17 * (double)i);

    const double shifts[4] = {0.0025, 0.17, 0.011, 0.95};
    fprintf(out_fp, "{\n  \"selftest\": \"arkode-gamma\",\n  \"unit_shift_checks\": [\n");
    for (int s = 0; s < 4; s++) {
        probe.gamma = shifts[s];
        /* Deliberately do NOT call setup; solve MUST query get_gamma every time */
        int flag = fft_ls_solve(ls, NULL, x, b, 1e-13);
        double err = 0.0, bnorm = 1.0;
        for (int i = 0; i < n_unit; i++) {
            double lx = coeff_u * (xv[(i + n_unit - 1) % n_unit] - 2.0 * xv[i] + xv[(i + 1) % n_unit]);
            double res = bv[i] - (xv[i] - probe.gamma * lx);
            err = fmax(err, fabs(res));
            bnorm = fmax(bnorm, fabs(bv[i]));
        }
        double rel = err / bnorm;
        int ok = (flag == SUNLS_SUCCESS && isfinite(rel) && rel < 1e-12);
        overall_pass &= ok;
        fprintf(out_fp, "    {\"gamma\": %.17g, \"relative_true_residual\": %.17g, \"pass\": %s}%s\n",
                probe.gamma, rel, ok ? "true" : "false", (s < 3) ? "," : "");
    }
    probe.fail = 1;
    int err_rejected = (fft_ls_solve(ls, NULL, x, b, 1e-13) != SUNLS_SUCCESS);
    overall_pass &= err_rejected;
    int unit_distinct = ((FftLsContent *)ls->content)->distinct_gammas;
    overall_pass &= (unit_distinct == 4);

    SUNLinSolFree(ls);
    N_VDestroy(x);
    N_VDestroy(b);
    SUNContext_Free(&ctx);

    /* Part 2: End-to-end C3 ARKODE adaptive solve verifying dynamic gamma updates & KLU parity */
    CaseSpec c3;
    memset(&c3, 0, sizeof(c3));
    int loaded_from_fixtures = 0;
    if (fixtures_path) {
        CaseSpec *all = NULL;
        int ncases = 0;
        if (load_fixture_cases(fixtures_path, &all, &ncases) == 0) {
            for (int i = 0; i < ncases; i++) {
                if (strcmp(all[i].id, "C3_periodic_burgers_react_n256") == 0) {
                    c3 = all[i];
                    memset(&all[i], 0, sizeof(all[i]));
                    loaded_from_fixtures = 1;
                    break;
                }
            }
            for (int i = 0; i < ncases; i++) free_case_spec(&all[i]);
            free(all);
        }
    }
    if (!loaded_from_fixtures) {
        snprintf(c3.id, sizeof(c3.id), "C3_periodic_burgers_react_n256");
        c3.prob = PROB_C3_PERIODIC_BURGERS;
        c3.n = 256; c3.t0 = 0.0; c3.t1 = 1.0; c3.n_eval = 12;
        c3.t_eval = (double *)xcalloc(12, sizeof(double));
        for (int k = 0; k < 12; k++) c3.t_eval[k] = (double)k / 11.0;
        c3.y0 = (double *)xcalloc(256, sizeof(double));
        double dx = 2.0 * BENCH_PI / 256.0;
        for (int i = 0; i < 256; i++) {
            c3.y0[i] = 0.5 + 0.4 * sin((double)i * dx) + 0.15 * cos(2.0 * (double)i * dx);
        }
        c3.p_nu = 0.05; c3.p_react = 4.0; c3.p_length = 2.0 * BENCH_PI;
        c3.atol_factor = 1e-2; c3.atol_floor = 1e-12; c3.wall_cap_s = 20.0;
        c3.has_imex_split = 1; c3.has_periodic_fft = 1;
    }
    prepare_case_math(&c3);

    double rtol = 1e-6;
    double atol = fmax(c3.atol_floor, rtol * c3.atol_factor);
    SolveOutcome r_fft = solve_case_once(&c3, ARM_ARKODE_IMEX_FFTW, rtol, atol, 20.0, 0);
    SolveOutcome r_klu = solve_case_once(&c3, ARM_ARKODE_IMEX_KLU, rtol, atol, 20.0, 0);

    double max_rel_diff = 0.0;
    if (r_fft.reached_t_end && r_klu.reached_t_end) {
        int64_t tot = (int64_t)c3.n_eval * c3.n;
        for (int64_t i = 0; i < tot; i++) {
            double d = fabs(r_fft.states[i] - r_klu.states[i]) / (1.0 + fabs(r_klu.states[i]));
            if (d > max_rel_diff) max_rel_diff = d;
        }
    } else {
        max_rel_diff = NAN;
    }

    int e2e_ok = (r_fft.reached_t_end && r_klu.reached_t_end &&
                  r_fft.fft_distinct_gammas >= 2 &&
                  isfinite(max_rel_diff) && max_rel_diff < 1e-8);
    overall_pass &= e2e_ok;

    fprintf(out_fp,
            "  ],\n"
            "  \"unit_distinct_gammas\": %d,\n"
            "  \"gamma_api_error_rejected\": %s,\n"
            "  \"c3_e2e_check\": {\n"
            "    \"fftw_terminal_state\": \"%s\",\n"
            "    \"klu_terminal_state\": \"%s\",\n"
            "    \"fftw_steps\": %ld,\n"
            "    \"fftw_linear_solves\": %ld,\n"
            "    \"fftw_gamma_samples\": %d,\n"
            "    \"fftw_distinct_gammas\": %d,\n"
            "    \"fftw_gamma_min\": %.17g,\n"
            "    \"fftw_gamma_max\": %.17g,\n"
            "    \"fftw_vs_klu_max_rel_diff\": ",
            unit_distinct, err_rejected ? "true" : "false",
            r_fft.terminal_state, r_klu.terminal_state,
            r_fft.work.accepted_steps, r_fft.work.linear_solves,
            r_fft.fft_gamma_samples, r_fft.fft_distinct_gammas,
            r_fft.fft_gamma_min, r_fft.fft_gamma_max);
    json_write_double(out_fp, max_rel_diff);
    fprintf(out_fp,
            ",\n    \"pass\": %s\n  },\n"
            "  \"pass\": %s\n}\n",
            e2e_ok ? "true" : "false",
            overall_pass ? "true" : "false");

    free_solve_outcome(&r_fft);
    free_solve_outcome(&r_klu);
    free_case_spec(&c3);
    return overall_pass ? 0 : 2;
}

int run_selftest_alloc_positive(FILE *out_fp) {
    uint64_t calls = 0, bytes = 0;
    uint64_t neg_calls = 999999, neg_bytes = 999999;
    int preloaded = bench_alloc_is_preloaded();
    int pos_pass = preloaded ? bench_alloc_positive_control(&calls, &bytes) : 0;
    int neg_pass = 0;
    if (preloaded && g_alloc_ok) {
        double buf[64];
        for (int i = 0; i < 64; i++) buf[i] = (double)i * 0.25;
        g_alloc_reset();
        g_alloc_set_active(1);
        volatile double acc = 0.0;
        for (int i = 0; i < 64; i++) acc += buf[i] * buf[i];
        (void)acc;
        g_alloc_set_active(0);
        neg_calls = g_alloc_get_calls();
        neg_bytes = g_alloc_get_bytes();
        neg_pass = (neg_calls == 0 && neg_bytes == 0);
    }
    int pass = pos_pass && neg_pass;
    fprintf(out_fp,
            "{\n"
            "  \"selftest\": \"alloc-positive\",\n"
            "  \"preload_active\": %s,\n"
            "  \"observed_calls\": %llu,\n"
            "  \"observed_bytes\": %llu,\n"
            "  \"expected_min_calls\": 1,\n"
            "  \"expected_min_bytes\": 128,\n"
            "  \"negative_control_calls\": %llu,\n"
            "  \"negative_control_bytes\": %llu,\n"
            "  \"negative_control_pass\": %s,\n"
            "  \"pass\": %s\n"
            "}\n",
            preloaded ? "true" : "false",
            (unsigned long long)calls,
            (unsigned long long)bytes,
            (unsigned long long)neg_calls,
            (unsigned long long)neg_bytes,
            neg_pass ? "true" : "false",
            pass ? "true" : "false");
    return pass ? 0 : 2;
}
