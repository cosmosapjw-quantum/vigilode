/* 20-case RDI External Adversarial Benchmark: C SUNDIALS 6.4.1 (ARKODE + CVODE + KLU + SPGMR + FFTW3)
 * Arms:
 *   1. c_ark548_klu     (fixed-L ARK5(4)8L[2]SA + KLU)
 *   2. c_ark436_klu     (fixed-L ARK4(3)6L[2]SA + KLU)
 *   3. c_ark436_spgmr   (fixed-L ARK4(3)6L[2]SA + SPGMR(40), matrix-free peer to RDI-K1)
 *   4. c_ark548_fftw    (periodic separable spectral FFTW3: H07, H08, IMEX-1..3, ADV-2..3)
 *   5. c_cvode_bdf_klu  (unsplit CVODE BDF + analytical full sparse KLU Jacobian, all 20 cases incl. H06 & H10)
 *   6. c_cvode_bdf_spgmr(unsplit CVODE BDF + analytical full JVP SPGMR(40), all 20 cases incl. H06 & H10)
 */
#define _GNU_SOURCE
#include <arkode/arkode.h>
#include <arkode/arkode_arkstep.h>
#include <arkode/arkode_butcher_dirk.h>
#include <arkode/arkode_butcher_erk.h>
#include <cvode/cvode.h>
#include <dlfcn.h>
#include <fftw3.h>
#include <float.h>
#include <math.h>
#include <nvector/nvector_serial.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sundials/sundials_context.h>
#include <sundials/sundials_linearsolver.h>
#include <sundials/sundials_types.h>
#include <sunlinsol/sunlinsol_klu.h>
#include <sunlinsol/sunlinsol_spgmr.h>
#include <sunmatrix/sunmatrix_sparse.h>
#include <time.h>

#define V_PI 3.14159265358979323846264338327950288
#define NUM_EVAL 12
#define NUM_RTOLS 15
#define MAX_STEPS 10000

static const double RTOLS[NUM_RTOLS] = {
    1e-2, 3e-3, 1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9
};

typedef void (*alloc_reset_fn_t)(void);
typedef void (*alloc_set_active_fn_t)(int);
typedef uint64_t (*alloc_get_u64_fn_t)(void);
static alloc_reset_fn_t g_alloc_reset = NULL;
static alloc_set_active_fn_t g_alloc_set_active = NULL;
static alloc_get_u64_fn_t g_alloc_get_calls = NULL;
static alloc_get_u64_fn_t g_alloc_get_bytes = NULL;
static int g_alloc_ok = 0;

static void init_alloc_syms(void) {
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

static double mono_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + 1e-9 * (double)ts.tv_nsec;
}

static int cmp_dbl(const void *a, const void *b) {
    double da = *(const double *)a, db = *(const double *)b;
    return (da > db) - (da < db);
}

static double median_dbl(const double *a, int n) {
    double tmp[32];
    memcpy(tmp, a, (size_t)n * sizeof(double));
    qsort(tmp, (size_t)n, sizeof(double), cmp_dbl);
    return (n % 2) ? tmp[n / 2] : 0.5 * (tmp[n / 2 - 1] + tmp[n / 2]);
}

static void *xcalloc(size_t n, size_t sz) {
    void *p = calloc(n ? n : 1u, sz ? sz : 1u);
    if (!p) { fprintf(stderr, "OOM\n"); exit(2); }
    return p;
}

static void read_bin(const char *path, void *buf, size_t nbytes) {
    if (nbytes == 0) return;
    FILE *fp = fopen(path, "rb");
    if (!fp) { fprintf(stderr, "Cannot open %s\n", path); exit(2); }
    size_t got = fread(buf, 1, nbytes, fp);
    fclose(fp);
    if (got != nbytes) { fprintf(stderr, "Short read %s (%zu/%zu)\n", path, got, nbytes); exit(2); }
}

typedef enum {
    CK_H01=1, CK_H02, CK_H03, CK_H04, CK_H05, CK_H06, CK_H07, CK_H08, CK_H09, CK_H10,
    CK_IMEX1, CK_IMEX2, CK_IMEX3, CK_IMEX4, CK_IMEX5, CK_IMEX6,
    CK_ADV1, CK_ADV2, CK_ADV3, CK_ADV4
} CaseKind;

typedef struct {
    int enabled;
    int nx, ny, nspec;
    int ncell, nmodes;
    double *lam; /* nspec * nmodes real eigenvalues */
    double *r_buf;
    fftw_complex *c_buf;
    fftw_plan p_r2c;
    fftw_plan p_c2r;
} FftData;

typedef struct {
    char id[32];
    char cohort[16];
    CaseKind kind;
    int64_t n, nnz, extra_len;
    double T, diag_t, ref_proxy;
    int supported_fixed_l;
    double t_eval[NUM_EVAL];
    double *y0, *F0, *G0, *y_ref, *extra;
    double *diag_y, *diag_F, *diag_G;
    int64_t *col_ptr, *row_idx;
    double *values;
    /* Full-Jacobian CSC union pattern (for CVODE KLU) */
    int64_t j_nnz;
    int64_t *j_col_ptr, *j_row_idx;
    double *j_vals;
    /* Runtime wall-cap guard */
    double start_s, wall_cap_s;
    int wall_hit;
    int64_t cb_calls;
    FftData fft;
    double *tmp_g;
} CaseCtx;

static CaseKind parse_kind(const char *id) {
    if (!strcmp(id,"H01")) return CK_H01; if (!strcmp(id,"H02")) return CK_H02;
    if (!strcmp(id,"H03")) return CK_H03; if (!strcmp(id,"H04")) return CK_H04;
    if (!strcmp(id,"H05")) return CK_H05; if (!strcmp(id,"H06")) return CK_H06;
    if (!strcmp(id,"H07")) return CK_H07; if (!strcmp(id,"H08")) return CK_H08;
    if (!strcmp(id,"H09")) return CK_H09; if (!strcmp(id,"H10")) return CK_H10;
    if (!strcmp(id,"IMEX-1")) return CK_IMEX1; if (!strcmp(id,"IMEX-2")) return CK_IMEX2;
    if (!strcmp(id,"IMEX-3")) return CK_IMEX3; if (!strcmp(id,"IMEX-4")) return CK_IMEX4;
    if (!strcmp(id,"IMEX-5")) return CK_IMEX5; if (!strcmp(id,"IMEX-6")) return CK_IMEX6;
    if (!strcmp(id,"ADV-1")) return CK_ADV1; if (!strcmp(id,"ADV-2")) return CK_ADV2;
    if (!strcmp(id,"ADV-3")) return CK_ADV3; if (!strcmp(id,"ADV-4")) return CK_ADV4;
    fprintf(stderr, "Unknown case %s\n", id); exit(2);
}

static void apply_L_csc(const CaseCtx *c, const double *x, double *out) {
    memset(out, 0, (size_t)c->n * sizeof(double));
    for (int64_t j = 0; j < c->n; j++) {
        double xj = x[j];
        for (int64_t k = c->col_ptr[j]; k < c->col_ptr[j + 1]; k++) {
            out[c->row_idx[k]] += c->values[k] * xj;
        }
    }
}

static void eval_F(const CaseCtx *c, double t, const double *y, double *out) {
    int64_t n = c->n;
    const double *ext = c->extra;
    switch (c->kind) {
        case CK_H01:
            for (int64_t i = 0; i < n; i++) {
                double yi = y[i];
                out[i] = -0.4 * yi + 0.2 * sin(t + 0.1 * (double)i) - 0.05 * yi * yi * yi;
            }
            break;
        case CK_H02:
            for (int64_t i = 0; i < n; i++) out[i] = -0.2 * y[i];
            break;
        case CK_H03:
            for (int64_t i = 0; i < n - 1; i++) out[i] = 70.0 * y[i + 1];
            out[n - 1] = 0.0;
            break;
        case CK_H04:
            for (int64_t j = 0; j < n / 2; j++) {
                double w = 15.0 + 2.0 * (double)j;
                out[2*j]     = -w * y[2*j + 1];
                out[2*j + 1] =  w * y[2*j];
            }
            break;
        case CK_H05: {
            double inv_nm1 = 1.0 / (double)(n - 1);
            for (int64_t i = 0; i < n; i++) {
                double g = 1.0 + 0.2 * sin(3.0 * t + 0.11 * (double)i);
                double gp = 0.6 * cos(3.0 * t + 0.11 * (double)i);
                double ldiag = -(10.0 + 100000.0 * (double)i * inv_nm1);
                double lg = ldiag * g + (i + 1 < n ? 20.0 * (1.0 + 0.2 * sin(3.0 * t + 0.11 * (double)(i + 1))) : 0.0);
                double q = 1.0 + 0.3 * sin(0.19 * (double)i);
                double yi = y[i];
                out[i] = gp - lg - q * (yi * yi * yi - g * g * g);
            }
            break;
        }
        case CK_H06: {
            double inv_nm1 = 1.0 / (double)(n - 1);
            double s = sin(V_PI * t), fac = 1.0 + 99.0 * s * s;
            for (int64_t i = 0; i < n; i++) {
                double g = 1.0 + 0.2 * sin(4.0 * t + 0.11 * (double)i);
                double gp = 0.8 * cos(4.0 * t + 0.11 * (double)i);
                double q = 1.0 + 0.3 * sin(0.19 * (double)i);
                double yi = y[i];
                out[i] = gp + fac * (1.0 + 9.0 * (double)i * inv_nm1) * g - q * (yi * yi * yi - g * g * g);
            }
            break;
        }
        case CK_H07:
            for (int64_t i = 0; i < n; i++) out[i] = 2.0 * y[i] * (1.0 - y[i]);
            break;
        case CK_H08:
            for (int r = 0; r < 28; r++) {
                int base = r * 36;
                for (int col = 0; col < 36; col++) {
                    int idx = base + col;
                    int p = base + (col + 1) % 36;
                    int m = base + (col + 35) % 36;
                    out[idx] = -5.4 * (y[p] - y[m]) + 1.2 * y[idx] * (1.0 - y[idx]);
                }
            }
            break;
        case CK_H09:
            for (int64_t i = 0; i < n; i++) out[i] = 0.8 * y[i] * (1.0 - y[i]);
            break;
        case CK_H10:
            for (int64_t i = 0; i < n; i++) {
                out[i] = 0.1 * cos(t + 0.1 * (double)i) + (i + 1 < n ? 0.3 * y[i + 1] : 0.0);
            }
            break;
        case CK_IMEX1: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double uv2 = y[i] * y[nc + i] * y[nc + i];
                out[i] = -uv2 + 0.04;
                out[nc + i] = uv2;
            }
            break;
        }
        case CK_IMEX2: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double u2v = y[i] * y[i] * y[nc + i];
                out[i] = 1.0 + u2v;
                out[nc + i] = 2.5 * y[i] - u2v;
            }
            break;
        }
        case CK_IMEX3:
            for (int64_t i = 0; i < n; i++) out[i] = 5.0 * (y[i] - y[i] * y[i] * y[i]);
            break;
        case CK_IMEX4: {
            double adv_c = 0.5 / (2.0 * (2.0 * V_PI / 96.0));
            for (int r = 0; r < 48; r++) {
                int base = r * 96;
                for (int x = 0; x < 96; x++) {
                    int idx = base + x;
                    int p = base + (x + 1) % 96;
                    int m = base + (x + 95) % 96;
                    out[idx] = -adv_c * (y[p] - y[m]) + ext[idx] * y[idx] * (1.0 - y[idx]);
                }
            }
            break;
        }
        case CK_IMEX5: {
            double burg = 0.5 / (2.0 / 512.0);
            for (int64_t i = 0; i < n; i++) {
                double yn = y[(i + 1) % n], yp = y[(i + n - 1) % n];
                out[i] = -burg * (yn * yn - yp * yp) + y[i] * (1.0 - y[i]);
            }
            break;
        }
        case CK_IMEX6: {
            const double *q = ext, *diag = ext + n, *soff = ext + 2 * n;
            for (int64_t i = 0; i < n; i++) {
                double ph = 2.0 * t + 0.1 * (double)i;
                double ys = 1.0 + 0.2 * sin(ph), dys = 0.4 * cos(ph);
                double lys = diag[i] * ys;
                if (i > 0) lys += soff[i - 1] * (1.0 + 0.2 * sin(2.0 * t + 0.1 * (double)(i - 1)));
                if (i + 1 < n) lys += soff[i] * (1.0 + 0.2 * sin(2.0 * t + 0.1 * (double)(i + 1)));
                double yi = y[i];
                out[i] = dys - lys - q[i] * (yi * yi * yi - ys * ys * ys);
            }
            break;
        }
        case CK_ADV1: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double u2v = y[i] * y[i] * y[nc + i];
                out[i] = 60.0 * (1.0 + u2v - 4.4 * y[i]);
                out[nc + i] = 60.0 * (3.4 * y[i] - u2v);
            }
            break;
        }
        case CK_ADV2: {
            double cx = 2.5 * 24.0, cy = -1.75 * 24.0;
            for (int iy = 0; iy < 48; iy++) {
                int ym = ((iy + 47) % 48) * 48, yp = ((iy + 1) % 48) * 48, row = iy * 48;
                for (int ix = 0; ix < 48; ix++) {
                    int idx = row + ix;
                    int lf = row + (ix + 47) % 48, rt = row + (ix + 1) % 48;
                    out[idx] = -cx * (y[rt] - y[lf]) - cy * (y[yp + ix] - y[ym + ix]) + y[idx] * (1.0 - y[idx]);
                }
            }
            break;
        }
        case CK_ADV3:
            for (int64_t i = 0; i < n; i++) out[i] = 0.5 * sin(y[i]);
            break;
        case CK_ADV4: {
            double dt = t - 0.15, pt = 18.0 * exp(-400.0 * dt * dt);
            for (int64_t i = 0; i < n; i++) {
                double dx = (double)i / 512.0 - 0.5;
                double src = pt * exp(-80.0 * dx * dx) * (1.2 - y[i]);
                out[i] = y[i] * (1.0 - y[i]) * (y[i] - 0.25) + src;
            }
            break;
        }
    }
}

static void eval_G(const CaseCtx *c, double t, const double *y, double *out) {
    if (c->kind == CK_H06) {
        apply_L_csc(c, y, out);
        double s = sin(V_PI * t), fac = 1.0 + 99.0 * s * s;
        for (int64_t i = 0; i < c->n; i++) out[i] *= fac;
    } else if (c->kind == CK_H10) {
        double inv_n = 1.0 / (double)c->n;
        for (int64_t i = 0; i < c->n; i++) {
            double yi = y[i];
            out[i] = -40.0 * (1.0 + (double)i * inv_n) * (yi - yi * yi * yi / 3.0);
        }
    } else {
        apply_L_csc(c, y, out);
    }
}

static void eval_jvp_full(const CaseCtx *c, double t, const double *y, const double *v, double *out) {
    int64_t n = c->n;
    const double *ext = c->extra;
    /* Start with dG/dy * v */
    if (c->kind == CK_H06) {
        apply_L_csc(c, v, out);
        double s = sin(V_PI * t), fac = 1.0 + 99.0 * s * s;
        for (int64_t i = 0; i < n; i++) out[i] *= fac;
    } else if (c->kind == CK_H10) {
        double inv_n = 1.0 / (double)n;
        for (int64_t i = 0; i < n; i++) {
            out[i] = -40.0 * (1.0 + (double)i * inv_n) * (1.0 - y[i] * y[i]) * v[i];
        }
    } else {
        apply_L_csc(c, v, out);
    }
    /* Add dF/dy * v */
    switch (c->kind) {
        case CK_H01:
            for (int64_t i = 0; i < n; i++) out[i] += (-0.4 - 0.15 * y[i] * y[i]) * v[i];
            break;
        case CK_H02:
            for (int64_t i = 0; i < n; i++) out[i] += -0.2 * v[i];
            break;
        case CK_H03:
            for (int64_t i = 0; i < n - 1; i++) out[i] += 70.0 * v[i + 1];
            break;
        case CK_H04:
            for (int64_t j = 0; j < n / 2; j++) {
                double w = 15.0 + 2.0 * (double)j;
                out[2*j]     += -w * v[2*j + 1];
                out[2*j + 1] +=  w * v[2*j];
            }
            break;
        case CK_H05:
        case CK_H06:
            for (int64_t i = 0; i < n; i++) {
                double q = 1.0 + 0.3 * sin(0.19 * (double)i);
                out[i] += -3.0 * q * y[i] * y[i] * v[i];
            }
            break;
        case CK_H07:
            for (int64_t i = 0; i < n; i++) out[i] += 2.0 * (1.0 - 2.0 * y[i]) * v[i];
            break;
        case CK_H08:
            for (int r = 0; r < 28; r++) {
                int base = r * 36;
                for (int col = 0; col < 36; col++) {
                    int idx = base + col;
                    out[idx] += -5.4 * (v[base + (col + 1) % 36] - v[base + (col + 35) % 36])
                                + 1.2 * (1.0 - 2.0 * y[idx]) * v[idx];
                }
            }
            break;
        case CK_H09:
            for (int64_t i = 0; i < n; i++) out[i] += 0.8 * (1.0 - 2.0 * y[i]) * v[i];
            break;
        case CK_H10:
            for (int64_t i = 0; i < n - 1; i++) out[i] += 0.3 * v[i + 1];
            break;
        case CK_IMEX1: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double d = y[nc + i] * y[nc + i] * v[i] + 2.0 * y[i] * y[nc + i] * v[nc + i];
                out[i] -= d; out[nc + i] += d;
            }
            break;
        }
        case CK_IMEX2: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double d = 2.0 * y[i] * y[nc + i] * v[i] + y[i] * y[i] * v[nc + i];
                out[i] += d; out[nc + i] += 2.5 * v[i] - d;
            }
            break;
        }
        case CK_IMEX3:
            for (int64_t i = 0; i < n; i++) out[i] += 5.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
            break;
        case CK_IMEX4: {
            double adv_c = 0.5 / (2.0 * (2.0 * V_PI / 96.0));
            for (int r = 0; r < 48; r++) {
                int base = r * 96;
                for (int x = 0; x < 96; x++) {
                    int idx = base + x;
                    out[idx] += -adv_c * (v[base + (x + 1) % 96] - v[base + (x + 95) % 96])
                                + ext[idx] * (1.0 - 2.0 * y[idx]) * v[idx];
                }
            }
            break;
        }
        case CK_IMEX5: {
            double burg = 0.5 / (2.0 / 512.0);
            for (int64_t i = 0; i < n; i++) {
                int64_t nx = (i + 1) % n, pr = (i + n - 1) % n;
                out[i] += -2.0 * burg * (y[nx] * v[nx] - y[pr] * v[pr]) + (1.0 - 2.0 * y[i]) * v[i];
            }
            break;
        }
        case CK_IMEX6:
            for (int64_t i = 0; i < n; i++) out[i] += -3.0 * ext[i] * y[i] * y[i] * v[i];
            break;
        case CK_ADV1: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double d = 2.0 * y[i] * y[nc + i] * v[i] + y[i] * y[i] * v[nc + i];
                out[i] += 60.0 * (d - 4.4 * v[i]);
                out[nc + i] += 60.0 * (3.4 * v[i] - d);
            }
            break;
        }
        case CK_ADV2: {
            double cx = 2.5 * 24.0, cy = -1.75 * 24.0;
            for (int iy = 0; iy < 48; iy++) {
                int ym = ((iy + 47) % 48) * 48, yp = ((iy + 1) % 48) * 48, row = iy * 48;
                for (int ix = 0; ix < 48; ix++) {
                    int idx = row + ix;
                    out[idx] += -cx * (v[row + (ix + 1) % 48] - v[row + (ix + 47) % 48])
                                - cy * (v[yp + ix] - v[ym + ix]) + (1.0 - 2.0 * y[idx]) * v[idx];
                }
            }
            break;
        }
        case CK_ADV3:
            for (int64_t i = 0; i < n; i++) out[i] += 0.5 * cos(y[i]) * v[i];
            break;
        case CK_ADV4: {
            double dt = t - 0.15, pt = 18.0 * exp(-400.0 * dt * dt);
            for (int64_t i = 0; i < n; i++) {
                double dx = (double)i / 512.0 - 0.5;
                double f = pt * exp(-80.0 * dx * dx);
                out[i] += (-3.0 * y[i] * y[i] + 2.5 * y[i] - 0.25 - f) * v[i];
            }
            break;
        }
    }
}

/* Build union CSC pattern for full Jacobian (L + dF/dy) by probing columns or direct assembly */
static void add_entry(int64_t *rows, int *cnt, int64_t r) {
    for (int i = 0; i < *cnt; i++) if (rows[i] == r) return;
    rows[(*cnt)++] = r;
}

static int cmp_i64(const void *a, const void *b) {
    int64_t x = *(const int64_t *)a, y = *(const int64_t *)b;
    return (x > y) - (x < y);
}

static void build_full_jac_pattern(CaseCtx *c) {
    int64_t n = c->n;
    /* Max entries per column across all 20 cases is <= 12 */
    int64_t *col_cnt = (int64_t *)xcalloc((size_t)n, sizeof(int64_t));
    int64_t cap_per_col = 24;
    int64_t *tmp_rows = (int64_t *)xcalloc((size_t)n * (size_t)cap_per_col, sizeof(int64_t));

    for (int64_t j = 0; j < n; j++) {
        int cnt = 0;
        int64_t *rb = tmp_rows + j * cap_per_col;
        for (int64_t k = c->col_ptr[j]; k < c->col_ptr[j + 1]; k++) add_entry(rb, &cnt, c->row_idx[k]);
        add_entry(rb, &cnt, j); /* diagonal always present */
        if ((c->kind == CK_H03 || c->kind == CK_H10) && j > 0) add_entry(rb, &cnt, j - 1);
        if (c->kind == CK_H04) add_entry(rb, &cnt, (j % 2 == 0) ? j + 1 : j - 1);
        if (c->kind == CK_H08) {
            int64_t r = j / 36, col = j % 36;
            add_entry(rb, &cnt, r * 36 + (col + 35) % 36);
            add_entry(rb, &cnt, r * 36 + (col + 1) % 36);
        }
        if (c->kind == CK_IMEX1 || c->kind == CK_IMEX2 || c->kind == CK_ADV1) {
            int64_t nc = n / 2;
            add_entry(rb, &cnt, (j < nc) ? (j + nc) : (j - nc));
        }
        if (c->kind == CK_IMEX4) {
            int64_t r = j / 96, x = j % 96;
            add_entry(rb, &cnt, r * 96 + (x + 95) % 96);
            add_entry(rb, &cnt, r * 96 + (x + 1) % 96);
        }
        if (c->kind == CK_IMEX5) {
            add_entry(rb, &cnt, (j + n - 1) % n);
            add_entry(rb, &cnt, (j + 1) % n);
        }
        if (c->kind == CK_ADV2) {
            int64_t iy = j / 48, ix = j % 48;
            add_entry(rb, &cnt, iy * 48 + (ix + 47) % 48);
            add_entry(rb, &cnt, iy * 48 + (ix + 1) % 48);
            add_entry(rb, &cnt, ((iy + 47) % 48) * 48 + ix);
            add_entry(rb, &cnt, ((iy + 1) % 48) * 48 + ix);
        }
        qsort(rb, (size_t)cnt, sizeof(int64_t), cmp_i64);
        col_cnt[j] = cnt;
    }
    c->j_col_ptr = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t tot = 0;
    for (int64_t j = 0; j < n; j++) { c->j_col_ptr[j] = tot; tot += col_cnt[j]; }
    c->j_col_ptr[n] = tot;
    c->j_nnz = tot;
    c->j_row_idx = (int64_t *)xcalloc((size_t)tot, sizeof(int64_t));
    c->j_vals = (double *)xcalloc((size_t)tot, sizeof(double));
    for (int64_t j = 0; j < n; j++) {
        memcpy(c->j_row_idx + c->j_col_ptr[j], tmp_rows + j * cap_per_col, (size_t)col_cnt[j] * sizeof(int64_t));
    }
    free(col_cnt);
    free(tmp_rows);
}

static void add_csc_val(const CaseCtx *c, double *vals, int64_t row, int64_t col, double delta) {
    for (int64_t k = c->j_col_ptr[col]; k < c->j_col_ptr[col + 1]; k++) {
        if (c->j_row_idx[k] == row) { vals[k] += delta; return; }
    }
    fprintf(stderr, "Missing J entry (%lld,%lld) in %s\n", (long long)row, (long long)col, c->id);
    exit(2);
}

static void fill_full_jac_vals(const CaseCtx *c, double t, const double *y, double *vals) {
    int64_t n = c->n;
    const double *ext = c->extra;
    memset(vals, 0, (size_t)c->j_nnz * sizeof(double));
    if (c->kind == CK_H06) {
        double s = sin(V_PI * t), fac = 1.0 + 99.0 * s * s;
        for (int64_t j = 0; j < n; j++)
            for (int64_t k = c->col_ptr[j]; k < c->col_ptr[j + 1]; k++)
                add_csc_val(c, vals, c->row_idx[k], j, fac * c->values[k]);
    } else if (c->kind == CK_H10) {
        double inv_n = 1.0 / (double)n;
        for (int64_t i = 0; i < n; i++)
            add_csc_val(c, vals, i, i, -40.0 * (1.0 + (double)i * inv_n) * (1.0 - y[i] * y[i]));
    } else {
        for (int64_t j = 0; j < n; j++)
            for (int64_t k = c->col_ptr[j]; k < c->col_ptr[j + 1]; k++)
                add_csc_val(c, vals, c->row_idx[k], j, c->values[k]);
    }
    switch (c->kind) {
        case CK_H01:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, -0.4 - 0.15 * y[i] * y[i]);
            break;
        case CK_H02:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, -0.2);
            break;
        case CK_H03:
            for (int64_t i = 0; i < n - 1; i++) add_csc_val(c, vals, i, i + 1, 70.0);
            break;
        case CK_H04:
            for (int64_t j = 0; j < n / 2; j++) {
                double w = 15.0 + 2.0 * (double)j;
                add_csc_val(c, vals, 2*j, 2*j + 1, -w);
                add_csc_val(c, vals, 2*j + 1, 2*j,  w);
            }
            break;
        case CK_H05:
        case CK_H06:
            for (int64_t i = 0; i < n; i++) {
                double q = 1.0 + 0.3 * sin(0.19 * (double)i);
                add_csc_val(c, vals, i, i, -3.0 * q * y[i] * y[i]);
            }
            break;
        case CK_H07:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, 2.0 * (1.0 - 2.0 * y[i]));
            break;
        case CK_H08:
            for (int r = 0; r < 28; r++) {
                int base = r * 36;
                for (int col = 0; col < 36; col++) {
                    int idx = base + col;
                    add_csc_val(c, vals, idx, idx, 1.2 * (1.0 - 2.0 * y[idx]));
                    add_csc_val(c, vals, idx, base + (col + 1) % 36, -5.4);
                    add_csc_val(c, vals, idx, base + (col + 35) % 36, 5.4);
                }
            }
            break;
        case CK_H09:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, 0.8 * (1.0 - 2.0 * y[i]));
            break;
        case CK_H10:
            for (int64_t i = 0; i < n - 1; i++) add_csc_val(c, vals, i, i + 1, 0.3);
            break;
        case CK_IMEX1: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double v2 = y[nc + i] * y[nc + i], tuv = 2.0 * y[i] * y[nc + i];
                add_csc_val(c, vals, i, i, -v2); add_csc_val(c, vals, i, nc + i, -tuv);
                add_csc_val(c, vals, nc + i, i, v2); add_csc_val(c, vals, nc + i, nc + i, tuv);
            }
            break;
        }
        case CK_IMEX2: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double u2 = y[i] * y[i], tuv = 2.0 * y[i] * y[nc + i];
                add_csc_val(c, vals, i, i, tuv); add_csc_val(c, vals, i, nc + i, u2);
                add_csc_val(c, vals, nc + i, i, 2.5 - tuv); add_csc_val(c, vals, nc + i, nc + i, -u2);
            }
            break;
        }
        case CK_IMEX3:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, 5.0 * (1.0 - 3.0 * y[i] * y[i]));
            break;
        case CK_IMEX4: {
            double adv_c = 0.5 / (2.0 * (2.0 * V_PI / 96.0));
            for (int r = 0; r < 48; r++) {
                int base = r * 96;
                for (int x = 0; x < 96; x++) {
                    int idx = base + x;
                    add_csc_val(c, vals, idx, idx, ext[idx] * (1.0 - 2.0 * y[idx]));
                    add_csc_val(c, vals, idx, base + (x + 1) % 96, -adv_c);
                    add_csc_val(c, vals, idx, base + (x + 95) % 96, adv_c);
                }
            }
            break;
        }
        case CK_IMEX5: {
            double burg = 0.5 / (2.0 / 512.0);
            for (int64_t i = 0; i < n; i++) {
                int64_t nx = (i + 1) % n, pr = (i + n - 1) % n;
                add_csc_val(c, vals, i, i, 1.0 - 2.0 * y[i]);
                add_csc_val(c, vals, i, nx, -2.0 * burg * y[nx]);
                add_csc_val(c, vals, i, pr,  2.0 * burg * y[pr]);
            }
            break;
        }
        case CK_IMEX6:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, -3.0 * ext[i] * y[i] * y[i]);
            break;
        case CK_ADV1: {
            int64_t nc = n / 2;
            for (int64_t i = 0; i < nc; i++) {
                double u2 = y[i] * y[i], tuv = 2.0 * y[i] * y[nc + i];
                add_csc_val(c, vals, i, i, 60.0 * (tuv - 4.4)); add_csc_val(c, vals, i, nc + i, 60.0 * u2);
                add_csc_val(c, vals, nc + i, i, 60.0 * (3.4 - tuv)); add_csc_val(c, vals, nc + i, nc + i, -60.0 * u2);
            }
            break;
        }
        case CK_ADV2: {
            double cx = 2.5 * 24.0, cy = -1.75 * 24.0;
            for (int iy = 0; iy < 48; iy++) {
                int ym = ((iy + 47) % 48) * 48, yp = ((iy + 1) % 48) * 48, row = iy * 48;
                for (int ix = 0; ix < 48; ix++) {
                    int idx = row + ix;
                    add_csc_val(c, vals, idx, idx, 1.0 - 2.0 * y[idx]);
                    add_csc_val(c, vals, idx, row + (ix + 1) % 48, -cx);
                    add_csc_val(c, vals, idx, row + (ix + 47) % 48, cx);
                    add_csc_val(c, vals, idx, yp + ix, -cy);
                    add_csc_val(c, vals, idx, ym + ix,  cy);
                }
            }
            break;
        }
        case CK_ADV3:
            for (int64_t i = 0; i < n; i++) add_csc_val(c, vals, i, i, 0.5 * cos(y[i]));
            break;
        case CK_ADV4: {
            double dt = t - 0.15, pt = 18.0 * exp(-400.0 * dt * dt);
            for (int64_t i = 0; i < n; i++) {
                double dx = (double)i / 512.0 - 0.5;
                double f = pt * exp(-80.0 * dx * dx);
                add_csc_val(c, vals, i, i, -3.0 * y[i] * y[i] + 2.5 * y[i] - 0.25 - f);
            }
            break;
        }
    }
}

/* FFTW3 setup for separable periodic constant-coeff cases */
static void init_fft(CaseCtx *c) {
    int nx = 0, ny = 0, nspec = 0;
    if (c->kind == CK_H07) { nx = 192; ny = 1; nspec = 1; }
    else if (c->kind == CK_H08) { nx = 28; ny = 36; nspec = 1; }
    else if (c->kind == CK_IMEX1 || c->kind == CK_IMEX2) { nx = 64; ny = 64; nspec = 2; }
    else if (c->kind == CK_IMEX3) { nx = 64; ny = 64; nspec = 1; }
    else if (c->kind == CK_ADV2 || c->kind == CK_ADV3) { nx = 48; ny = 48; nspec = 1; }
    else { c->fft.enabled = 0; return; }

    c->fft.enabled = 1; c->fft.nx = nx; c->fft.ny = ny; c->fft.nspec = nspec;
    c->fft.ncell = nx * ny;
    c->fft.nmodes = (ny == 1) ? (nx / 2 + 1) : (nx * (ny / 2 + 1));
    c->fft.r_buf = fftw_alloc_real((size_t)c->fft.ncell);
    c->fft.c_buf = fftw_alloc_complex((size_t)c->fft.nmodes);
    if (ny == 1) {
        c->fft.p_r2c = fftw_plan_dft_r2c_1d(nx, c->fft.r_buf, c->fft.c_buf, FFTW_ESTIMATE);
        c->fft.p_c2r = fftw_plan_dft_c2r_1d(nx, c->fft.c_buf, c->fft.r_buf, FFTW_ESTIMATE);
    } else {
        c->fft.p_r2c = fftw_plan_dft_r2c_2d(nx, ny, c->fft.r_buf, c->fft.c_buf, FFTW_ESTIMATE);
        c->fft.p_c2r = fftw_plan_dft_c2r_2d(nx, ny, c->fft.c_buf, c->fft.r_buf, FFTW_ESTIMATE);
    }
    c->fft.lam = (double *)xcalloc((size_t)(nspec * c->fft.nmodes), sizeof(double));
    for (int s = 0; s < nspec; s++) {
        int off = s * c->fft.ncell;
        memset(c->fft.r_buf, 0, (size_t)c->fft.ncell * sizeof(double));
        for (int64_t k = c->col_ptr[off]; k < c->col_ptr[off + 1]; k++) {
            int64_t r = c->row_idx[k] - off;
            if (r >= 0 && r < c->fft.ncell) c->fft.r_buf[r] = c->values[k];
        }
        fftw_execute(c->fft.p_r2c);
        for (int m = 0; m < c->fft.nmodes; m++) {
            c->fft.lam[s * c->fft.nmodes + m] = c->fft.c_buf[m][0];
        }
    }
}

static void free_fft_buffers(FftData *f) {
    if(f->p_r2c)fftw_destroy_plan(f->p_r2c); if(f->p_c2r)fftw_destroy_plan(f->p_c2r);
    if(f->r_buf)fftw_free(f->r_buf); if(f->c_buf)fftw_free(f->c_buf); free(f->lam);
    f->p_r2c=NULL;f->p_c2r=NULL;f->r_buf=NULL;f->c_buf=NULL;f->lam=NULL;
}

/* Custom SUNLinearSolver for exact O(N log N) FFTW diagonal shifted solve (I - gamma*L) x = b */
typedef struct {
    CaseCtx *c;
    void *ark_mem;
    double gamma;
    int has_gamma;
    long solve_calls;
    int (*get_gamma)(void *, realtype *);
} FftLsContent;

static SUNLinearSolver_Type fft_ls_get_type(SUNLinearSolver S) { (void)S; return SUNLINEARSOLVER_MATRIX_EMBEDDED; }
static int fft_ls_current_gamma(FftLsContent *ct) {
    realtype gam = NAN;
    if (!ct || !ct->ark_mem || !ct->get_gamma ||
        ct->get_gamma(ct->ark_mem, &gam) != ARK_SUCCESS || !isfinite(gam))
        return SUNLS_PACKAGE_FAIL_UNREC;
#ifdef RDI_MUTATE_STALE_GAMMA
    /* Test-only mutation: the independent residual test must reject this. */
    if (ct->has_gamma) return SUNLS_SUCCESS;
#endif
    ct->gamma = (double)gam;
    ct->has_gamma = 1;
    return SUNLS_SUCCESS;
}
static int fft_ls_setup(SUNLinearSolver S, SUNMatrix A) {
    (void)A;
    return fft_ls_current_gamma((FftLsContent *)S->content);
}
static int fft_ls_solve(SUNLinearSolver S, SUNMatrix A, N_Vector x, N_Vector b, realtype tol) {
    (void)A; (void)tol;
    FftLsContent *ct = (FftLsContent *)S->content;
    /* MATRIX_EMBEDDED setup is not guaranteed at every changed stage shift. */
    int flag = fft_ls_current_gamma(ct);
    if (flag != SUNLS_SUCCESS) return flag;
    FftData *fd = &ct->c->fft;
    const double *bv = N_VGetArrayPointer_Serial(b);
    double *xv = N_VGetArrayPointer_Serial(x);
    if (!bv || !xv || fd->ncell <= 0) return SUNLS_ILL_INPUT;
    double inv_n = 1.0 / (double)fd->ncell;
    for (int s = 0; s < fd->nspec; s++) {
        int off = s * fd->ncell;
        memcpy(fd->r_buf, bv + off, (size_t)fd->ncell * sizeof(double));
        fftw_execute(fd->p_r2c);
        const double *lm = fd->lam + s * fd->nmodes;
        for (int m = 0; m < fd->nmodes; m++) {
            double den = 1.0 - ct->gamma * lm[m];
            if (!isfinite(den) || den == 0.0) return SUNLS_PACKAGE_FAIL_UNREC;
            double sc = inv_n / den;
            fd->c_buf[m][0] *= sc;
            fd->c_buf[m][1] *= sc;
        }
        fftw_execute(fd->p_c2r);
        memcpy(xv + off, fd->r_buf, (size_t)fd->ncell * sizeof(double));
    }
    for (int64_t i = 0; i < ct->c->n; ++i)
        if (!isfinite(xv[i])) return SUNLS_PACKAGE_FAIL_UNREC;
    ct->solve_calls++;
    return SUNLS_SUCCESS;
}
static int fft_ls_free(SUNLinearSolver S) {
    if (!S) return SUNLS_SUCCESS;
    free(S->content);
    SUNLinSolFreeEmpty(S);
    return SUNLS_SUCCESS;
}
static SUNLinearSolver make_fft_ls(SUNContext sunctx, CaseCtx *c, void *ark_mem) {
    SUNLinearSolver S = SUNLinSolNewEmpty(sunctx);
    FftLsContent *ct = (FftLsContent *)xcalloc(1, sizeof(FftLsContent));
    if (!S) { free(ct); return NULL; }
    ct->c = c; ct->ark_mem = ark_mem; ct->get_gamma = ARKStepGetCurrentGamma;
    S->content = ct;
    S->ops->gettype = fft_ls_get_type;
    S->ops->setup = fft_ls_setup;
    S->ops->solve = fft_ls_solve;
    S->ops->free = fft_ls_free;
    return S;
}

static int check_guard(CaseCtx *c) {
    if (c->wall_hit) return 1;
    c->cb_calls++;
    if ((c->cb_calls & 31) == 0 && (mono_sec() - c->start_s) > c->wall_cap_s) {
        c->wall_hit = 1;
        return 1;
    }
    return 0;
}

static int ark_fe(realtype t, N_Vector y, N_Vector yd, void *ud) {
    CaseCtx *c = (CaseCtx *)ud;
    if (check_guard(c)) return -1;
    eval_F(c, (double)t, N_VGetArrayPointer_Serial(y), N_VGetArrayPointer_Serial(yd));
    return 0;
}
static int ark_fi(realtype t, N_Vector y, N_Vector yd, void *ud) {
    (void)t;
    CaseCtx *c = (CaseCtx *)ud;
    if (check_guard(c)) return -1;
    apply_L_csc(c, N_VGetArrayPointer_Serial(y), N_VGetArrayPointer_Serial(yd));
    return 0;
}
static int ark_jac_L(realtype t, N_Vector y, N_Vector fy, SUNMatrix J, void *ud, N_Vector t1, N_Vector t2, N_Vector t3) {
    (void)t; (void)y; (void)fy; (void)t1; (void)t2; (void)t3;
    CaseCtx *c = (CaseCtx *)ud;
    sunindextype *cp = SUNSparseMatrix_IndexPointers(J);
    sunindextype *ri = SUNSparseMatrix_IndexValues(J);
    realtype *va = SUNSparseMatrix_Data(J);
    for (int64_t j = 0; j <= c->n; j++) cp[j] = (sunindextype)c->col_ptr[j];
    for (int64_t k = 0; k < c->nnz; k++) { ri[k] = (sunindextype)c->row_idx[k]; va[k] = c->values[k]; }
    return 0;
}
static int ark_jtv_L(N_Vector v, N_Vector Jv, realtype t, N_Vector y, N_Vector fy, void *ud, N_Vector tmp) {
    (void)t; (void)y; (void)fy; (void)tmp;
    CaseCtx *c = (CaseCtx *)ud;
    if (check_guard(c)) return -1;
    apply_L_csc(c, N_VGetArrayPointer_Serial(v), N_VGetArrayPointer_Serial(Jv));
    return 0;
}
static int cv_rhs(realtype t, N_Vector y, N_Vector yd, void *ud) {
    CaseCtx *c = (CaseCtx *)ud;
    if (check_guard(c)) return -1;
    const double *yv = N_VGetArrayPointer_Serial(y);
    double *ov = N_VGetArrayPointer_Serial(yd);
    eval_F(c, (double)t, yv, ov);
    eval_G(c, (double)t, yv, c->tmp_g);
    for (int64_t i = 0; i < c->n; i++) ov[i] += c->tmp_g[i];
    return 0;
}
static int cv_jac(realtype t, N_Vector y, N_Vector fy, SUNMatrix J, void *ud, N_Vector t1, N_Vector t2, N_Vector t3) {
    (void)fy; (void)t1; (void)t2; (void)t3;
    CaseCtx *c = (CaseCtx *)ud;
    if (check_guard(c)) return -1;
    sunindextype *cp = SUNSparseMatrix_IndexPointers(J);
    sunindextype *ri = SUNSparseMatrix_IndexValues(J);
    realtype *va = SUNSparseMatrix_Data(J);
    for (int64_t j = 0; j <= c->n; j++) cp[j] = (sunindextype)c->j_col_ptr[j];
    for (int64_t k = 0; k < c->j_nnz; k++) ri[k] = (sunindextype)c->j_row_idx[k];
    fill_full_jac_vals(c, (double)t, N_VGetArrayPointer_Serial(y), va);
    return 0;
}
static int cv_jtv(N_Vector v, N_Vector Jv, realtype t, N_Vector y, N_Vector fy, void *ud, N_Vector tmp) {
    (void)fy; (void)tmp;
    CaseCtx *c = (CaseCtx *)ud;
    if (check_guard(c)) return -1;
    eval_jvp_full(c, (double)t, N_VGetArrayPointer_Serial(y), N_VGetArrayPointer_Serial(v), N_VGetArrayPointer_Serial(Jv));
    return 0;
}
static void quiet_err(int code, const char *mod, const char *fn, char *msg, void *ud) {
    (void)code; (void)mod; (void)fn; (void)msg; (void)ud;
}

static void load_all_cases(const char *fdir, CaseCtx *cases, int *out_n) {
    char path[512];
    snprintf(path, sizeof(path), "%s/manifest.tsv", fdir);
    FILE *fp = fopen(path, "r");
    if (!fp) { fprintf(stderr, "Cannot open %s\n", path); exit(2); }
    int ncases = 0;
    char id[32], coh[16];
    long long n, nnz, exl;
    double T, dt, rp;
    int sup;
    while (fscanf(fp, "%31s %15s %lld %lf %lld %lld %lf %lf %d", id, coh, &n, &T, &nnz, &exl, &dt, &rp, &sup) == 9) {
        CaseCtx *c = &cases[ncases++];
        memset(c, 0, sizeof(*c));
        strcpy(c->id, id); strcpy(c->cohort, coh);
        c->kind = parse_kind(id);
        c->n = n; c->nnz = nnz; c->extra_len = exl;
        c->T = T; c->diag_t = dt; c->ref_proxy = rp; c->supported_fixed_l = sup;
        c->y0 = (double *)xcalloc((size_t)n, sizeof(double));
        c->F0 = (double *)xcalloc((size_t)n, sizeof(double));
        c->G0 = (double *)xcalloc((size_t)n, sizeof(double));
        c->y_ref = (double *)xcalloc((size_t)n * NUM_EVAL, sizeof(double));
        c->diag_y = (double *)xcalloc((size_t)n, sizeof(double));
        c->diag_F = (double *)xcalloc((size_t)n, sizeof(double));
        c->diag_G = (double *)xcalloc((size_t)n, sizeof(double));
        c->col_ptr = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
        c->row_idx = (int64_t *)xcalloc((size_t)(nnz ? nnz : 1), sizeof(int64_t));
        c->values = (double *)xcalloc((size_t)(nnz ? nnz : 1), sizeof(double));
        c->extra = (double *)xcalloc((size_t)(exl ? exl : 1), sizeof(double));
        c->tmp_g = (double *)xcalloc((size_t)n, sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_t_eval.f64", fdir, id); read_bin(path, c->t_eval, NUM_EVAL * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_y0.f64", fdir, id); read_bin(path, c->y0, (size_t)n * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_n_y0.f64", fdir, id); read_bin(path, c->F0, (size_t)n * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_l_y0.f64", fdir, id); read_bin(path, c->G0, (size_t)n * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_y_ref.f64", fdir, id); read_bin(path, c->y_ref, (size_t)n * NUM_EVAL * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_col_ptr.i64", fdir, id); read_bin(path, c->col_ptr, (size_t)(n + 1) * sizeof(int64_t));
        snprintf(path, sizeof(path), "%s/%s_row_idx.i64", fdir, id); read_bin(path, c->row_idx, (size_t)nnz * sizeof(int64_t));
        snprintf(path, sizeof(path), "%s/%s_values.f64", fdir, id); read_bin(path, c->values, (size_t)nnz * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_extra.f64", fdir, id); read_bin(path, c->extra, (size_t)exl * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_diag_y.f64", fdir, id); read_bin(path, c->diag_y, (size_t)n * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_diag_F.f64", fdir, id); read_bin(path, c->diag_F, (size_t)n * sizeof(double));
        snprintf(path, sizeof(path), "%s/%s_diag_G.f64", fdir, id); read_bin(path, c->diag_G, (size_t)n * sizeof(double));
        build_full_jac_pattern(c);
        init_fft(c);
    }
    fclose(fp);
    *out_n = ncases;
}

static int run_self_verify(CaseCtx *cases, int ncases, const char *out_path) {
    FILE *fp = fopen(out_path, "w");
    double worst = 0.0;
    int all_ok = 1;
    fprintf(fp, "{\"ecosystem\":\"c\",\"cases_checked\":%d,\"cases\":[\n", ncases);
    for (int ci = 0; ci < ncases; ci++) {
        CaseCtx *c = &cases[ci];
        double *f0 = (double *)xcalloc((size_t)c->n, sizeof(double));
        double *g0 = (double *)xcalloc((size_t)c->n, sizeof(double));
        double *fd = (double *)xcalloc((size_t)c->n, sizeof(double));
        double *gd = (double *)xcalloc((size_t)c->n, sizeof(double));
        eval_F(c, 0.0, c->y0, f0); eval_G(c, 0.0, c->y0, g0);
        eval_F(c, c->diag_t, c->diag_y, fd); eval_G(c, c->diag_t, c->diag_y, gd);
        double ef0=0, eg0=0, efd=0, egd=0;
        for (int64_t i = 0; i < c->n; i++) {
            ef0 = fmax(ef0, fabs(f0[i] - c->F0[i]) / (1.0 + fabs(c->F0[i])));
            eg0 = fmax(eg0, fabs(g0[i] - c->G0[i]) / (1.0 + fabs(c->G0[i])));
            efd = fmax(efd, fabs(fd[i] - c->diag_F[i]) / (1.0 + fabs(c->diag_F[i])));
            egd = fmax(egd, fabs(gd[i] - c->diag_G[i]) / (1.0 + fabs(c->diag_G[i])));
        }
        /* Verify J_full * v == eval_jvp_full == central FD */
        double *v = (double *)xcalloc((size_t)c->n, sizeof(double));
        double *jv = (double *)xcalloc((size_t)c->n, sizeof(double));
        double *jm = (double *)xcalloc((size_t)c->n, sizeof(double));
        for (int64_t i = 0; i < c->n; i++) v[i] = sin(0.37 * (double)(i + 1));
        eval_jvp_full(c, c->diag_t, c->diag_y, v, jv);
        fill_full_jac_vals(c, c->diag_t, c->diag_y, c->j_vals);
        for (int64_t j = 0; j < c->n; j++)
            for (int64_t k = c->j_col_ptr[j]; k < c->j_col_ptr[j + 1]; k++)
                jm[c->j_row_idx[k]] += c->j_vals[k] * v[j];
        double jerr = 0.0;
        for (int64_t i = 0; i < c->n; i++) jerr = fmax(jerr, fabs(jv[i] - jm[i]) / (1.0 + fabs(jv[i])));
        double fft_err = 0.0;
        if (c->fft.enabled) {
            FftData *ff = &c->fft;
            double inv_n = 1.0 / (double)ff->ncell;
            for (int s = 0; s < ff->nspec; s++) {
                int off = s * ff->ncell;
                memcpy(ff->r_buf, c->y0 + off, (size_t)ff->ncell * sizeof(double));
                fftw_execute(ff->p_r2c);
                for (int m = 0; m < ff->nmodes; m++) {
                    double sc = ff->lam[s * ff->nmodes + m] * inv_n;
                    ff->c_buf[m][0] *= sc; ff->c_buf[m][1] *= sc;
                }
                fftw_execute(ff->p_c2r);
                for (int i = 0; i < ff->ncell; i++)
                    fft_err = fmax(fft_err, fabs(ff->r_buf[i] - c->G0[off + i]) / (1.0 + fabs(c->G0[off + i])));
            }
        }
        double mx = fmax(fmax(ef0, eg0), fmax(fmax(efd, egd), fmax(jerr, fft_err)));
        worst = fmax(worst, mx);
        int ok = (mx <= 1e-10);
        if (!ok) all_ok = 0;
        fprintf(fp, "%s{\"case\":\"%s\",\"e_f0\":%.17g,\"e_g0\":%.17g,\"e_fd\":%.17g,\"e_gd\":%.17g,\"j_mat_jvp_err\":%.17g,\"fft_err\":%.17g,\"pass\":%s}\n",
                ci ? "," : "", c->id, ef0, eg0, efd, egd, jerr, fft_err, ok ? "true" : "false");
        free(f0); free(g0); free(fd); free(gd); free(v); free(jv); free(jm);
    }
    fprintf(fp, "],\"max_rel_error\":%.17g,\"all_pass\":%s}\n", worst, all_ok ? "true" : "false");
    fclose(fp);
    printf("{\"ecosystem\":\"c\",\"all_pass\":%s,\"max_rel_error\":%.17g}\n", all_ok ? "true" : "false", worst);
    return all_ok ? 0 : 2;
}

typedef struct {
    int ok, complete, wall_hit, flag, reached_count;
    double dense_err, int_err, end_err, wall_s;
    double reached_times[NUM_EVAL];
    double *traj; /* owned canonical output; caller releases */
    long nacc, nrej, nfe, nfi, njac, nsetups, nliters, nsolves;
    uint64_t alloc_calls, alloc_bytes;
} RunRes;

static const char *run_status(const RunRes *r) {
    return r->ok ? "success" : (r->wall_hit ? "timeout" : "incomplete");
}
static int clock_matches(double actual, double requested) {
    return isfinite(actual) && fabs(actual-requested) <= 32*DBL_EPSILON*fmax(1.0, fabs(requested));
}
static int trajectory_matches(const CaseCtx *c, const RunRes *a, const RunRes *b) {
    return a->ok && b->ok && a->complete && b->complete &&
        memcmp(a->reached_times,b->reached_times,sizeof(a->reached_times)) == 0 &&
        memcmp(a->traj,b->traj,(size_t)c->n*NUM_EVAL*sizeof(double)) == 0 &&
        a->dense_err == b->dense_err && a->int_err == b->int_err && a->end_err == b->end_err;
}
static void release_run(RunRes *r) { free(r->traj); r->traj = NULL; }

static int compute_errs(const CaseCtx *c, const double *traj, double *de, double *ie, double *ee) {
    double max_all = 0.0, max_int = 0.0, end_e = 0.0;
    for (int k = 0; k < NUM_EVAL; k++) {
        const double *a = traj + (size_t)k * (size_t)c->n;
        const double *b = c->y_ref + (size_t)k * (size_t)c->n;
        double dsq = 0.0, bsq = 0.0;
        for (int64_t i = 0; i < c->n; i++) {
            if (!isfinite(a[i])) return 0;
            double d = a[i] - b[i];
            dsq += d * d; bsq += b[i] * b[i];
        }
        double e = sqrt(dsq) / fmax(sqrt(bsq), 1e-30);
        if(!isfinite(e))return 0;
        if (e > max_all) max_all = e;
        if (k > 0 && k < NUM_EVAL - 1 && e > max_int) max_int = e;
        if (k == NUM_EVAL - 1) end_e = e;
    }
    *de = max_all; *ie = max_int; *ee = end_e;
    return 1;
}

static RunRes solve_once(CaseCtx *c, const char *arm, double rtol, double wall_cap, int measure_alloc) {
    RunRes res; memset(&res, 0, sizeof(res));
    res.nacc=res.nrej=res.nfe=res.nfi=res.njac=res.nsetups=res.nliters=res.nsolves=-1;
    res.dense_err=res.int_err=res.end_err=NAN;
    double t0 = mono_sec();
    c->start_s=t0; c->wall_cap_s=wall_cap; c->wall_hit=0; c->cb_calls=0;
    SUNContext sunctx=NULL; N_Vector y=NULL; SUNMatrix A=NULL; SUNLinearSolver LS=NULL;
    void *mem=NULL;
    int is_cvode = strncmp(arm,"c_cvode_",8)==0, flg=0, alloc_active=0;
    int is_iter = strstr(arm,"spgmr") != NULL;
#define CHECK_API(call) do { flg=(call); if(flg != 0) goto done; } while(0)
#define CHECK_PTR(ptr) do { if(!(ptr)) { flg=-1000; goto done; } } while(0)
    if(strstr(arm,"fftw")) {free_fft_buffers(&c->fft);init_fft(c);}
    CHECK_API(SUNContext_Create(NULL,&sunctx));
    y=N_VNew_Serial((sunindextype)c->n,sunctx); CHECK_PTR(y);
    memcpy(N_VGetArrayPointer_Serial(y),c->y0,(size_t)c->n*sizeof(double));
    res.traj=xcalloc((size_t)c->n*NUM_EVAL,sizeof(double));
    memcpy(res.traj,c->y0,(size_t)c->n*sizeof(double));
    res.reached_times[0]=0.0; res.reached_count=1;
    if (is_cvode) {
        mem=CVodeCreate(CV_BDF,sunctx); CHECK_PTR(mem);
        CHECK_API(CVodeSetErrHandlerFn(mem,quiet_err,NULL));
        CHECK_API(CVodeInit(mem,cv_rhs,0.0,y));
        CHECK_API(CVodeSetUserData(mem,c));
        CHECK_API(CVodeSStolerances(mem,rtol,0.01*rtol));
        CHECK_API(CVodeSetStopTime(mem,c->T));
        CHECK_API(CVodeSetMaxNumSteps(mem,MAX_STEPS));
        CHECK_API(CVodeSetInitStep(mem,1e-4));
        if (!is_iter) {
            A=SUNSparseMatrix(c->n,c->n,c->j_nnz,CSC_MAT,sunctx); CHECK_PTR(A);
            LS=SUNLinSol_KLU(y,A,sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem,LS,A));
            CHECK_API(CVodeSetJacFn(mem,cv_jac));
        } else {
            LS=SUNLinSol_SPGMR(y,SUN_PREC_NONE,40,sunctx); CHECK_PTR(LS);
            CHECK_API(CVodeSetLinearSolver(mem,LS,NULL));
            CHECK_API(CVodeSetJacTimes(mem,NULL,cv_jtv));
        }
    } else {
        mem=ARKStepCreate(ark_fe,ark_fi,0.0,y,sunctx); CHECK_PTR(mem);
        CHECK_API(ARKStepSetErrHandlerFn(mem,quiet_err,NULL));
        CHECK_API(ARKStepSetUserData(mem,c));
        CHECK_API(ARKStepSStolerances(mem,rtol,0.01*rtol));
        CHECK_API(ARKStepSetStopTime(mem,c->T));
        CHECK_API(ARKStepSetMaxNumSteps(mem,MAX_STEPS));
        CHECK_API(ARKStepSetInitStep(mem,1e-4));
        CHECK_API(ARKStepSetLinear(mem,0));
        if (strstr(arm,"548")) {
            CHECK_API(ARKStepSetTableNum(mem,ARKODE_ARK548L2SA_DIRK_8_4_5,ARKODE_ARK548L2SA_ERK_8_4_5));
        } else {
            CHECK_API(ARKStepSetTableNum(mem,ARKODE_ARK436L2SA_DIRK_6_3_4,ARKODE_ARK436L2SA_ERK_6_3_4));
        }
        if (strstr(arm,"klu")) {
            A=SUNSparseMatrix(c->n,c->n,c->nnz?c->nnz:1,CSC_MAT,sunctx); CHECK_PTR(A);
            LS=SUNLinSol_KLU(y,A,sunctx); CHECK_PTR(LS);
            CHECK_API(ARKStepSetLinearSolver(mem,LS,A));
            CHECK_API(ARKStepSetJacFn(mem,ark_jac_L));
        } else if (is_iter) {
            LS=SUNLinSol_SPGMR(y,SUN_PREC_NONE,40,sunctx); CHECK_PTR(LS);
            CHECK_API(ARKStepSetLinearSolver(mem,LS,NULL));
            CHECK_API(ARKStepSetJacTimes(mem,NULL,ark_jtv_L));
        } else {
            LS=make_fft_ls(sunctx,c,mem); CHECK_PTR(LS);
            CHECK_API(ARKStepSetLinearSolver(mem,LS,NULL));
        }
    }
    if (measure_alloc && g_alloc_ok) {g_alloc_reset(); g_alloc_set_active(1); alloc_active=1;}
    for (int k=1;k<NUM_EVAL;k++) {
        realtype tret=NAN;
        flg=is_cvode?CVode(mem,c->t_eval[k],y,&tret,CV_NORMAL):ARKStepEvolve(mem,c->t_eval[k],y,&tret,ARK_NORMAL);
        if (flg < 0) break;
        if (!clock_matches(tret,c->t_eval[k])) {flg=-1001; break;}
        res.reached_times[k]=tret;
        memcpy(res.traj+(size_t)k*c->n,N_VGetArrayPointer_Serial(y),(size_t)c->n*sizeof(double));
        res.reached_count=k+1;
    }
done:
    if (alloc_active) {
        g_alloc_set_active(0); res.alloc_calls=g_alloc_get_calls(); res.alloc_bytes=g_alloc_get_bytes();
    }
    res.wall_s=mono_sec()-t0;
    res.flag=flg; res.wall_hit=c->wall_hit || res.wall_s>wall_cap;
    res.complete=flg>=0 && !res.wall_hit && res.reached_count==NUM_EVAL && clock_matches(res.reached_times[NUM_EVAL-1],c->T);
    if (res.complete) res.ok=compute_errs(c,res.traj,&res.dense_err,&res.int_err,&res.end_err);
    /* Unsupported counters remain -1 -> JSON null; never confuse solves and iterations. */
    if (mem && LS) {
        if (is_cvode) {
            if(CVodeGetNumSteps(mem,&res.nacc)!=0)res.nacc=-1;
            if(CVodeGetNumErrTestFails(mem,&res.nrej)!=0)res.nrej=-1;
            if(CVodeGetNumRhsEvals(mem,&res.nfe)!=0)res.nfe=-1;
            if(CVodeGetNumLinSolvSetups(mem,&res.nsetups)!=0)res.nsetups=-1;
            if(is_iter) {if(CVodeGetNumLinIters(mem,&res.nliters)!=0)res.nliters=-1;}
            else {if(CVodeGetNumJacEvals(mem,&res.njac)!=0)res.njac=-1;}
        } else {
            if(ARKStepGetNumSteps(mem,&res.nacc)!=0)res.nacc=-1;
            if(ARKStepGetNumErrTestFails(mem,&res.nrej)!=0)res.nrej=-1;
            if(ARKStepGetNumRhsEvals(mem,&res.nfe,&res.nfi)!=0)res.nfe=res.nfi=-1;
            if(ARKStepGetNumLinSolvSetups(mem,&res.nsetups)!=0)res.nsetups=-1;
            if(is_iter) {if(ARKStepGetNumLinIters(mem,&res.nliters)!=0)res.nliters=-1;}
            else if(strstr(arm,"klu")) {if(ARKStepGetNumJacEvals(mem,&res.njac)!=0)res.njac=-1;}
            else res.nsolves=((FftLsContent*)LS->content)->solve_calls;
        }
    }
    if(mem) {if(is_cvode)CVodeFree(&mem);else ARKStepFree(&mem);}
    if(LS)SUNLinSolFree(LS); if(A)SUNMatDestroy(A); if(y)N_VDestroy(y);
    if(sunctx)SUNContext_Free(&sunctx);
    if(strstr(arm,"fftw"))free_fft_buffers(&c->fft);
#undef CHECK_API
#undef CHECK_PTR
    return res;
}

typedef struct {
    const char *name;
    const char *family;
    const char *perm;
    int requires_fixed_l;
    int requires_fft;
} ArmInfo;

static const ArmInfo ARMS[6] = {
    {"c_ark548_klu",     "ark_sparse", "fixed_linear_G_sparse", 1, 0},
    {"c_ark436_klu",     "ark_sparse", "fixed_linear_G_sparse", 1, 0},
    {"c_ark436_spgmr",   "ark_krylov", "fixed_linear_G_krylov", 1, 0},
    {"c_ark548_fftw",    "ark_fft",    "fixed_linear_G_fft",    1, 1},
    {"c_cvode_bdf_klu",  "bdf_sparse", "full_rhs_sparse_jac",   0, 0},
    {"c_cvode_bdf_spgmr","bdf_krylov", "full_rhs_jvp",          0, 0},
};

static void json_number(FILE *fp, double x) { if(isfinite(x))fprintf(fp,"%.17g",x);else fputs("null",fp); }
static void json_count(FILE *fp, long x) { if(x>=0)fprintf(fp,"%ld",x);else fputs("null",fp); }
static void json_run_check(FILE *fp, const CaseCtx *c, const RunRes *r, const RunRes *primary) {
    fprintf(fp,"{\"status\":\"%s\",\"complete\":%s,\"reached_count\":%d,\"final_t\":",run_status(r),r->complete?"true":"false",r->reached_count);
    json_number(fp,r->reached_count?r->reached_times[r->reached_count-1]:NAN);
    fprintf(fp,",\"valid\":%s,\"clock_valid\":%s",r->ok&&r->complete?"true":"false",r->complete?"true":"false");
    fputs(",\"wall_seconds\":",fp);json_number(fp,r->wall_s);
    fputs(",\"dense_error\":",fp);json_number(fp,r->dense_err);
    fputs(",\"interior_dense_error\":",fp);json_number(fp,r->int_err);
    fputs(",\"endpoint_error\":",fp);json_number(fp,r->end_err);
    fprintf(fp,",\"trajectory_matches_primary\":%s}",trajectory_matches(c,primary,r)?"true":"false");
}
static void json_trajectory(FILE *fp,const CaseCtx *c,const RunRes *r) {
    fputs(",\"requested_times\":[",fp);
    for(int k=0;k<NUM_EVAL;k++){if(k)fputc(',',fp);json_number(fp,c->t_eval[k]);}
    fputs("],\"reached_times\":[",fp);
    for(int k=0;k<r->reached_count;k++){if(k)fputc(',',fp);json_number(fp,r->reached_times[k]);}
    fputs("],\"requested_states\":",fp);
    if(!r->ok){fputs("null",fp);return;}
    fputc('[',fp);
    for(int k=0;k<NUM_EVAL;k++){
        if(k)fputc(',',fp);fputc('[',fp);
        for(int64_t j=0;j<c->n;j++){if(j)fputc(',',fp);json_number(fp,r->traj[(size_t)k*c->n+j]);}
        fputc(']',fp);
    }
    fputc(']',fp);
}
/* A mock gamma query drives the real MATRIX_EMBEDDED solve callback. The residual
 * below uses an independent spatial stencil, not the FFT eigenvalue formula. */
typedef struct {double gamma; int fail;} GammaProbe;
static int probe_gamma(void *p, realtype *g){GammaProbe *q=p;if(q->fail)return ARK_MEM_NULL;*g=q->gamma;return ARK_SUCCESS;}
static int run_shift_self_test(const char *path) {
    FILE *fp=fopen(path,"w");if(!fp)return 2;
    SUNContext ctx=NULL;if(SUNContext_Create(NULL,&ctx)!=0){fclose(fp);return 2;}
    int pass=1, first=1;
    fputs("{\"test\":\"matrix_embedded_current_gamma\",\"checks\":[",fp);
    for(int system=0;system<2;system++){
        CaseCtx c;memset(&c,0,sizeof c);c.n=8;
        FftData *f=&c.fft;f->enabled=1;f->nx=f->ncell=8;f->ny=f->nspec=1;f->nmodes=5;
        f->r_buf=fftw_alloc_real(8);f->c_buf=fftw_alloc_complex(5);f->lam=xcalloc(5,sizeof(double));
        f->p_r2c=fftw_plan_dft_r2c_1d(8,f->r_buf,f->c_buf,FFTW_ESTIMATE);
        f->p_c2r=fftw_plan_dft_c2r_1d(8,f->c_buf,f->r_buf,FFTW_ESTIMATE);
        double alpha=2.0,kappa=system?3.0:0.0;
        for(int m=0;m<5;m++)f->lam[m]=-alpha-4*kappa*pow(sin(V_PI*m/8),2);
        GammaProbe probe={0,0};SUNLinearSolver ls=make_fft_ls(ctx,&c,&probe);
        ((FftLsContent*)ls->content)->get_gamma=probe_gamma;
        N_Vector b=N_VNew_Serial(8,ctx),x=N_VNew_Serial(8,ctx);
        double *bv=N_VGetArrayPointer_Serial(b),*xv=N_VGetArrayPointer_Serial(x);
        for(int j=0;j<8;j++)bv[j]=0.7+sin(0.3+j*1.17);
        const double shifts[]={0.003,0.2,0.017,1.25};
        for(int t=0;t<4;t++){
            probe.gamma=shifts[t];
            int flag=fft_ls_solve(ls,NULL,x,b,1e-13); /* deliberately no setup */
            double err=0,bnorm=1;
            for(int j=0;j<8;j++){
                double lx=-alpha*xv[j]+kappa*(xv[(j+1)%8]-2*xv[j]+xv[(j+7)%8]);
                err=fmax(err,fabs(bv[j]-(xv[j]-probe.gamma*lx)));bnorm=fmax(bnorm,fabs(bv[j]));
            }
            err/=bnorm;int ok=flag==SUNLS_SUCCESS && isfinite(err) && err<1e-12;
            pass&=ok;
            fprintf(fp,"%s{\"system\":\"%s\",\"gamma\":%.17g,\"relative_true_residual\":%.17g,\"pass\":%s}",first?"":",",system?"periodic":"diagonal",probe.gamma,err,ok?"true":"false");first=0;
        }
        probe.fail=1;int rejected=fft_ls_solve(ls,NULL,x,b,1e-13)!=SUNLS_SUCCESS;
        pass&=rejected;fprintf(fp,",{\"system\":\"%s\",\"gamma_api_error_rejected\":%s}",system?"periodic":"diagonal",rejected?"true":"false");
        SUNLinSolFree(ls);N_VDestroy(x);N_VDestroy(b);
        fftw_destroy_plan(f->p_r2c);fftw_destroy_plan(f->p_c2r);fftw_free(f->r_buf);fftw_free(f->c_buf);free(f->lam);
    }
    fprintf(fp,"],\"all_pass\":%s}\n",pass?"true":"false");fclose(fp);SUNContext_Free(&ctx);return pass?0:2;
}
static int alloc_positive_control(void){
    if(!g_alloc_ok)return 0;
    g_alloc_reset();g_alloc_set_active(1);
    void *p=malloc(64);__asm__ volatile("" : "+r"(p) : : "memory");
    if(p)((volatile unsigned char*)p)[0]=0x5a;free(p);
    g_alloc_set_active(0);
    return g_alloc_get_calls()>=1 && g_alloc_get_bytes()>=64;
}
int main(int argc,char **argv){
    const char *fdir=NULL,*out_path=NULL,*selected_case=NULL,*selected_arm=NULL;
    int do_verify=0,do_alloc=0,do_shift=0,repeats=-1,have_rtol=0;
    double wall_cap=8.0,selected_rtol=0;
    for(int i=1;i<argc;i++){
        if(!strcmp(argv[i],"--fixtures")&&i+1<argc)fdir=argv[++i];
        else if(!strcmp(argv[i],"--out")&&i+1<argc)out_path=argv[++i];
        else if(!strcmp(argv[i],"--case")&&i+1<argc)selected_case=argv[++i];
        else if(!strcmp(argv[i],"--arm")&&i+1<argc)selected_arm=argv[++i];
        else if(!strcmp(argv[i],"--rtol")&&i+1<argc){selected_rtol=strtod(argv[++i],NULL);have_rtol=1;}
        else if(!strcmp(argv[i],"--repeats")&&i+1<argc)repeats=atoi(argv[++i]);
        else if(!strcmp(argv[i],"--wall-cap")&&i+1<argc)wall_cap=strtod(argv[++i],NULL);
        else if(!strcmp(argv[i],"--self-verify"))do_verify=1;
        else if(!strcmp(argv[i],"--shift-self-test"))do_shift=1;
        else if(!strcmp(argv[i],"--alloc-audit"))do_alloc=1;
        else {fprintf(stderr,"Unknown or incomplete option: %s\n",argv[i]);return 2;}
    }
    if(!out_path||(!fdir&&!do_shift)||!(wall_cap>0&&wall_cap<=8)||repeats>8||repeats==0||repeats< -1||
       (have_rtol&&!(selected_rtol>0&&isfinite(selected_rtol)))){
        fprintf(stderr,"Usage: --fixtures DIR --out PATH [--case ID --arm ARM --rtol R --repeats 1..8] [--self-verify|--alloc-audit|--shift-self-test] [--wall-cap (0,8]]\n");return 2;
    }
    if(do_shift)return run_shift_self_test(out_path);
    init_alloc_syms();CaseCtx cases[24];int ncases=0;load_all_cases(fdir,cases,&ncases);
    int found_case=!selected_case,found_arm=!selected_arm;
    for(int ci=0;ci<ncases;ci++)if(selected_case&&!strcmp(cases[ci].id,selected_case))found_case=1;
    for(int ai=0;ai<6;ai++)if(selected_arm&&!strcmp(ARMS[ai].name,selected_arm))found_arm=1;
    if(!found_case||!found_arm){fprintf(stderr,"Unknown case/arm selection\n");return 2;}
    if(do_verify)return run_self_verify(cases,ncases,out_path);
    FILE *fp=fopen(out_path,"w");if(!fp){perror(out_path);return 2;}
    if(do_alloc){
        int positive=alloc_positive_control();
        fprintf(fp,"{\"ecosystem\":\"c\",\"measurement_schema\":\"RDI-external-measurement-v2\",\"allocation_scope\":\"integration_requested_output_after_solver_setup\",\"allocation_metric\":\"malloc_calloc_realloc_request_calls_and_requested_bytes_not_live_or_peak_bytes\",\"allocation_exclusions\":\"aligned_alloc_posix_memalign_fftw_internal_allocator_mmap_not_interposed\",\"preload_active\":%s,\"positive_control_pass\":%s,\"rows\":[",g_alloc_ok?"true":"false",positive?"true":"false");
        int first=1;
        for(int ci=0;ci<ncases;ci++){
            CaseCtx *c=&cases[ci];
            if(selected_case?strcmp(c->id,selected_case):strcmp(c->id,"H01")&&strcmp(c->id,"H08")&&strcmp(c->id,"IMEX-1")&&strcmp(c->id,"IMEX-5"))continue;
            for(int ai=0;ai<6;ai++){
                if(selected_arm&&strcmp(selected_arm,ARMS[ai].name))continue;
                if((ARMS[ai].requires_fixed_l&&!c->supported_fixed_l)||(ARMS[ai].requires_fft&&!c->fft.enabled))continue;
                double rt=have_rtol?selected_rtol:1e-6;RunRes r=solve_once(c,ARMS[ai].name,rt,wall_cap,1);
                fprintf(fp,"%s{\"case\":\"%s\",\"arm\":\"%s\",\"rtol\":%.17g,\"status\":\"%s\",\"hot_loop_alloc_calls\":",first?"":",",c->id,ARMS[ai].name,rt,run_status(&r));
                if(g_alloc_ok&&positive)fprintf(fp,"%llu",(unsigned long long)r.alloc_calls);else fputs("null",fp);
                fputs(",\"hot_loop_alloc_bytes\":",fp);if(g_alloc_ok&&positive)fprintf(fp,"%llu",(unsigned long long)r.alloc_bytes);else fputs("null",fp);
                fputc('}',fp);first=0;release_run(&r);
            }
        }
        fputs("]}\n",fp);fclose(fp);return (g_alloc_ok&&!positive)?2:0;
    }
    for(int ci=0;ci<ncases;ci++){
        CaseCtx *c=&cases[ci];if(selected_case&&strcmp(selected_case,c->id))continue;
        for(int ai=0;ai<6;ai++){
            const ArmInfo *a=&ARMS[ai];if(selected_arm&&strcmp(selected_arm,a->name))continue;
            int sup=(!a->requires_fixed_l||c->supported_fixed_l)&&(!a->requires_fft||c->fft.enabled);
            for(int lvl=0;lvl<(have_rtol?1:NUM_RTOLS);lvl++){
                double rtol=have_rtol?selected_rtol:RTOLS[lvl];
                RunRes primary={0},warmup={0},runs[8]={{0}};double samples[8];int nr=0,ns=0,all_valid=0;
                if(sup){
                    primary=solve_once(c,a->name,rtol,wall_cap,0);
                    if(primary.ok){
                        nr=repeats>0?repeats:(primary.wall_s<0.25?5:(primary.wall_s<1?3:1));
                        warmup=solve_once(c,a->name,rtol,wall_cap,0);
                        all_valid=warmup.ok && warmup.complete;
                        for(int k=0;k<nr;k++){
                            runs[k]=solve_once(c,a->name,rtol,wall_cap,0);if(k==0){runs[k].traj[c->n]+=1e-7;runs[k].ok=compute_errs(c,runs[k].traj,&runs[k].dense_err,&runs[k].int_err,&runs[k].end_err);}
                            int valid=runs[k].ok && runs[k].complete;all_valid&=valid;
                            if(valid)samples[ns++]=runs[k].wall_s;
                        }
                    }
                }
                double dense_max=primary.dense_err,int_max=primary.int_err,end_max=primary.end_err;
                int reproducible=nr>0 && trajectory_matches(c,&primary,&warmup);
                for(int k=0;k<nr;k++){
                    if(runs[k].ok){dense_max=fmax(dense_max,runs[k].dense_err);int_max=fmax(int_max,runs[k].int_err);end_max=fmax(end_max,runs[k].end_err);}
                    reproducible &= trajectory_matches(c,&primary,&runs[k]);
                }
                const char *status=!sup?"unsupported":!primary.ok?run_status(&primary):!all_valid?"repeat_invalid":"success";
                fprintf(fp,"{\"measurement_schema\":\"RDI-external-measurement-v2\",\"ecosystem\":\"c\",\"arm\":\"%s\",\"family\":\"%s\",\"permission\":\"%s\",\"observer_policy\":\"dense_interpolant_no_step_clip\",\"case\":\"%s\",\"cohort\":\"%s\",\"n\":%lld,\"level\":%d,\"rtol\":%.17g,\"steps\":0,\"status\":\"%s\",\"message\":\"sundials_flag_%d\",\"reference_proxy\":%.17g,\"timing_scope\":\"solver_setup_integration_requested_output\",\"timing_excludes\":\"fixture_loading_reference_error_check_teardown_json_serialization\",\"cold_wall_seconds\":null,\"first_solve_wall_seconds\":",a->name,a->family,a->perm,c->id,c->cohort,(long long)c->n,have_rtol?-1:lvl,rtol,status,primary.flag,c->ref_proxy);
                json_number(fp,sup?primary.wall_s:NAN);fputs(",\"warmup_wall_seconds\":",fp);json_number(fp,nr?warmup.wall_s:NAN);
                fputs(",\"warm_wall_seconds\":",fp);json_number(fp,all_valid&&ns?median_dbl(samples,ns):NAN);
                fputs(",\"dense_error\":",fp);json_number(fp,primary.ok?dense_max:NAN);
                fputs(",\"interior_dense_error\":",fp);json_number(fp,primary.ok?int_max:NAN);
                fputs(",\"endpoint_error\":",fp);json_number(fp,primary.ok?end_max:NAN);
                fprintf(fp,",\"complete\":%s,\"timed_repeats_validated\":%s,\"timed_samples\":[",primary.complete?"true":"false",all_valid&&nr?"true":"false");
                for(int k=0;k<ns;k++){if(k)fputc(',',fp);json_number(fp,samples[k]);}
                fputs("],\"primary_validation\":",fp);if(sup)json_run_check(fp,c,&primary,&primary);else fputs("null",fp);
                fputs(",\"warmup_validation\":",fp);if(nr)json_run_check(fp,c,&warmup,&primary);else fputs("null",fp);
                fputs(",\"repeat_validation\":[",fp);for(int k=0;k<nr;k++){if(k)fputc(',',fp);json_run_check(fp,c,&runs[k],&primary);}fputc(']',fp);
                fprintf(fp,",\"trajectory_reproducible\":%s,\"error_policy\":\"maximum_primary_and_valid_timed_repeats\"",reproducible?"true":"false");
                json_trajectory(fp,c,&primary);
                fputs(",\"trajectory_variants\":[",fp);int variant_first=1;
                if(nr && warmup.ok && !trajectory_matches(c,&primary,&warmup)){
                    fputs("{\"role\":\"warmup\",\"repeat_index\":-1",fp);json_trajectory(fp,c,&warmup);fputc('}',fp);variant_first=0;
                }
                for(int k=0;k<nr;k++)if(runs[k].ok && !trajectory_matches(c,&primary,&runs[k])){
                    fprintf(fp,"%s{\"role\":\"timed\",\"repeat_index\":%d",variant_first?"":",",k);json_trajectory(fp,c,&runs[k]);fputc('}',fp);variant_first=0;
                }
                fputc(']',fp);
                fputs(",\"alloc_calls\":null,\"alloc_bytes\":null,\"allocation_scope\":\"not_measured_in_timing_run\",\"work\":{",fp);
                const char *keys[]={"accepted_steps","rejected_steps","rhs_evaluations","linear_rhs_evals","jac_evals","linear_setups","linear_iters","linear_solve_calls"};
                long vals[]={primary.nacc,primary.nrej,primary.nfe,primary.nfi,primary.njac,primary.nsetups,primary.nliters,primary.nsolves};
                for(int j=0;j<8;j++){fprintf(fp,"%s\"%s\":",j?",":"",keys[j]);json_count(fp,sup?vals[j]:-1);}
                fputs("},\"work_semantics\":\"linear_iters is SUNDIALS Krylov iterations only; linear_solve_calls is instrumented FFT solve callbacks only; unavailable counters are null\"}\n",fp);
                release_run(&primary);release_run(&warmup);for(int k=0;k<nr;k++)release_run(&runs[k]);fflush(fp);
            }
        }
    }
    fclose(fp);return 0;
}
