#ifndef VIGILODE_C_BENCH_COMMON_H
#define VIGILODE_C_BENCH_COMMON_H

#define _GNU_SOURCE
#include <float.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <fftw3.h>
#include <sundials/sundials_types.h>
#include <sunmatrix/sunmatrix_band.h>
#include <sunmatrix/sunmatrix_dense.h>
#include <sunmatrix/sunmatrix_sparse.h>

#define BENCH_PI 3.14159265358979323846264338327950288
#define BENCH_MAX_STEPS 100000L
#define BENCH_SPGMR_MAXL 60
#define BENCH_MAX_EVENTS 4096

typedef enum {
    PROB_UNKNOWN = 0,
    PROB_A1_ROBERTSON,
    PROB_A2_HIRES,
    PROB_A3_OREGONATOR,
    PROB_VDP,          /* A4, A5, A6, B2 */
    PROB_A7_POLLUTION20,
    PROB_A8_E5,
    PROB_A9_BURST,
    PROB_A10_KREISS,
    PROB_B1_PROTHERO,
    PROB_B34_QUERY_DENSITY,
    PROB_C12_IMEX_BAND,
    PROB_C3_PERIODIC_BURGERS,
    PROB_C456_BRUSS2D,
    PROB_D6_FISHER_KPP,
    PROB_D7_ADR_2D,
    PROB_E1_ROBERTSON_DAE,
    PROB_E2_AKZO_DAE,
    PROB_E3_TRANSISTOR_DAE,
    PROB_E4_OSC_EVENTS,
    PROB_E5_GRAZING_EVENTS,
    PROB_MOL_EXPORTED  /* Suite D exported CSC operators D1..D5 */
} ProblemKind;

typedef enum {
    MOL_REACT_NONE = 0,
    MOL_REACT_LINEAR_FORCED,
    MOL_REACT_ALLEN_CAHN,
    MOL_REACT_GRAY_SCOTT,
    MOL_REACT_SPHERE_LINEAR
} MolReactKind;

typedef enum {
    ARM_UNKNOWN = 0,
    ARM_CVODE_ADAMS,
    ARM_CVODE_BDF_DENSE,
    ARM_CVODE_BDF_BAND,
    ARM_CVODE_BDF_KLU,
    ARM_CVODE_BDF_KLU_REUSE,
    ARM_CVODE_BDF_SPGMR,
    ARM_CVODE_BDF_SPGMR_BANDPRE,
    ARM_CVODE_ROOT,
    ARM_ARKODE_IMEX_KLU,
    ARM_ARKODE_IMEX_SPGMR,
    ARM_ARKODE_IMEX_FFTW,
    ARM_IDA_DENSE
} ArmKind;

typedef struct {
    char id[96];
    char suite[16];
    char kind_str[48];
    char base_case[64];
    ProblemKind prob;
    MolReactKind mol_react;

    int64_t n;
    int64_t nx;
    int64_t ny;
    int64_t ml;
    int64_t mu;
    int has_band;
    int is_dae;
    int has_imex_split;
    int has_periodic_fft;
    int has_events;
    int n_root_fns;
    int is_mol;
    int mol_radius;
    int has_forcing;
    int has_exact;

    double t0;
    double t1;
    int n_eval;
    double *t_eval;

    double *y0;
    double *yp0;      /* optional from fixture or computed analytically */
    int has_fixture_yp0;

    double atol_factor;
    double atol_floor;
    double wall_cap_s;

    double probe_t;
    double *probe_y;
    double *probe_v;
    int has_probe;

    /* Problem-specific parameters */
    double p_mu;          /* VdP mu */
    double p_lambda;      /* Prothero lambda */
    double p_diff;        /* B3/B4 diff */
    double p_react;       /* B3/B4, C1/C2, C3, D7 react */
    double p_d0, p_d1, p_adv, p_thresh; /* C1/C2 */
    double p_nu, p_length;              /* C3 */
    double p_a, p_b, p_alpha;           /* C4/C5/C6 */
    double b_reuse_seq[16];
    int n_b_reuse;
    double p_dx_diff, p_dy_diff, p_ax, p_ay; /* D7 */
    double p_omega, p_zeta, p_threshold;     /* E4 */
    double p_tangent_level, p_double_eps;    /* E5 */
    double p_amp, p_width, p_kick, p_omega_kick; /* A9 */
    double p_centers[8];
    int n_centers;
    double p_shear, p_komega, p_cubic;       /* A10 */
    double p_feed, p_kill, p_decay;          /* MOL D1..D5 */

    /* Precomputed 1D spatially varying coeffs for C1/C2 */
    double *c_dplus;
    double *c_dminus;
    double *c_adv;

    /* Exported MOL linear operator L (CSC) */
    int64_t l_nnz;
    int64_t *l_col_ptr;
    int64_t *l_row_idx;
    double *l_values;
    double *forcing;
    double *weights;
    double *exact_end;

    /* Analytic Full-Jacobian CSC sparsity pattern (0-based, sorted rows per col) */
    int has_jac_csc;
    int64_t j_nnz;
    int64_t *j_col_ptr;
    int64_t *j_row_idx;
    /* Direct index maps for O(nnz) MOL Jacobian fill */
    int64_t *l_to_j;
    int64_t *diag_to_j;
    int64_t *gs_uv_to_j; /* entry (2p, 2p+1) in col 2p+1 */
    int64_t *gs_vu_to_j; /* entry (2p+1, 2p) in col 2p */

    /* Analytic Implicit-Linear L CSC pattern (for ARKODE IMEX KLU on C1/C2/C3/MOL) */
    int has_imex_csc;
    int64_t li_nnz;
    int64_t *li_col_ptr;
    int64_t *li_row_idx;
    double *li_values;

    /* Mutable runtime state during a solve */
    double active_b; /* for Brusselator reuse sweep */
    double wall_start_s;
    double active_wall_cap_s;
    int wall_hit;
    int64_t cb_calls;

    /* Exact callback counters (reset before every solve) */
    long cb_rhs_calls;
    long cb_fe_calls;
    long cb_fi_calls;
    long cb_jac_calls;
    long cb_jvp_calls;
    long cb_res_calls;

    /* Scratch buffer (size n, allocated once per case outside timed loop or in setup) */
    double *scratch;
} CaseSpec;

typedef struct {
    long accepted_steps;
    long rejected_steps;
    long rhs_evals;
    long jac_evals;
    long jvp_evals;
    long factorizations;
    long linear_solves;
    long linear_iters;
    long output_clipped_steps;

    /* Extra diagnostic counters */
    long err_test_fails;
    long step_solve_fails;
    long rhs_explicit_evals;
    long rhs_implicit_evals;
    long bandpre_rhs_evals;
    long prec_evals;
    long prec_solves;
    long gevals;
} WorkStats;

typedef struct {
    int root_index;
    int direction;
    double t;
    double y0;
    double y1;
    char label[48];
} EventRec;

typedef struct {
    char terminal_state[32];
    int reached_t_end;
    double t_reached;
    int sundials_flag;
    int wall_hit;
    double wall_seconds;
    int n_eval_filled;
    double *states; /* n_eval * n */
    WorkStats work;

    /* Events (for cvode_root) */
    int n_events;
    EventRec *events;

    /* Allocation measurements (valid iff measure_alloc == 1) */
    int alloc_measured;
    uint64_t alloc_calls;
    uint64_t alloc_bytes;
    uint64_t setup_alloc_calls;
    uint64_t setup_alloc_bytes;

    /* FFT / dynamic gamma diagnostics */
    int fft_gamma_samples;
    int fft_distinct_gammas;
    double fft_gamma_min;
    double fft_gamma_max;

    /* DAE IC diagnostics */
    double dae_res0_max_abs;
    char ic_method[64];
} SolveOutcome;

/* Utilities */
static inline double mono_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + 1e-9 * (double)ts.tv_nsec;
}

static inline void *xcalloc(size_t n, size_t sz) {
    void *p = calloc(n ? n : 1u, sz ? sz : 1u);
    if (!p) {
        fprintf(stderr, "FATAL: out of memory allocating %zu * %zu bytes\n", n, sz);
        exit(2);
    }
    return p;
}

static inline void *xmalloc(size_t bytes) {
    void *p = malloc(bytes ? bytes : 1u);
    if (!p) {
        fprintf(stderr, "FATAL: out of memory allocating %zu bytes\n", bytes);
        exit(2);
    }
    return p;
}

/* Alloc counter hooks (resolved via dlsym from LD_PRELOAD libmalloc_counter.so) */
void bench_alloc_init_syms(void);
int bench_alloc_is_preloaded(void);
void bench_alloc_reset(void);
void bench_alloc_set_active(int active);
uint64_t bench_alloc_get_calls(void);
uint64_t bench_alloc_get_bytes(void);
int bench_alloc_positive_control(uint64_t *out_calls, uint64_t *out_bytes);

/* JSON formatting helpers */
void json_write_double(FILE *fp, double x);
void json_write_escaped(FILE *fp, const char *s);

/* Case loading (json_loader.c) */
int load_fixture_cases(const char *fixtures_path, CaseSpec **out_cases, int *out_count);
int load_mol_case(const char *mol_dir, const char *mol_id, const char *fixtures_path, CaseSpec *out_case);
int load_mol_index(const char *mol_dir, char ***out_ids, int *out_count);
void free_case_spec(CaseSpec *c);

/* Problem preparation & mathematical evaluation (problems.c) */
void prepare_case_math(CaseSpec *c);
void eval_rhs(const CaseSpec *c, double t, const double *y, double *out);
void eval_imex_L(const CaseSpec *c, const double *y, double *out);
void eval_imex_N(const CaseSpec *c, double t, const double *y, double *out);
void eval_jvp(const CaseSpec *c, double t, const double *y, const double *v, double *out);
void eval_imex_L_jvp(const CaseSpec *c, const double *v, double *out);
void eval_jac_dense(const CaseSpec *c, double t, const double *y, SUNMatrix J);
void eval_jac_band(const CaseSpec *c, double t, const double *y, SUNMatrix J);
void eval_jac_csc_vals(const CaseSpec *c, double t, const double *y, double *vals);
void eval_dae_f(const CaseSpec *c, double t, const double *y, double *f_out);
void eval_dae_M_vec(const CaseSpec *c, const double *v, double *Mv);
void eval_dae_res(const CaseSpec *c, double t, const double *y, const double *yp, double *res);
void eval_dae_jac_dense(const CaseSpec *c, double t, double cj, const double *y, const double *yp, SUNMatrix J);
void compute_dae_consistent_yp0(const CaseSpec *c, double *yp0_out);
void eval_events_g(const CaseSpec *c, double t, const double *y, double *gout);
const char *event_label(const CaseSpec *c, int idx);

/* Arm metadata & solvers (solvers.c) */
ArmKind parse_arm(const char *name);
const char *arm_name(ArmKind arm);
const char *arm_league(ArmKind arm, const CaseSpec *c);
int arm_supports_case(ArmKind arm, const CaseSpec *c, char *reason_buf, size_t reason_sz);

SolveOutcome solve_case_once(CaseSpec *c, ArmKind arm, double rtol, double atol,
                             double wall_cap, int measure_alloc);
void free_solve_outcome(SolveOutcome *o);

typedef struct {
    char terminal_state[32];
    int reached_t_end;
    double t_reached;
    int symbolic_ptr_preserved;
    int n_b_values;
    double b_values[16];
    double last_b_times[16];
    double warmup_wall_seconds;
    int n_samples;
    double *timed_samples_seconds; /* per-solve mean across b_reuse_seq for each repeat */
    double *b3_samples_seconds;    /* nominal b=3.0 samples across repeats */
    double workspace_reuse_solve_seconds;
    double warm_single_solve_seconds; /* nominal b=3.0 median */
    double *nominal_states;        /* n_eval * n at nominal b=3.0 */
    WorkStats nominal_work;
    int alloc_measured;
    uint64_t alloc_calls;
    uint64_t alloc_bytes;
    uint64_t setup_alloc_calls;
    uint64_t setup_alloc_bytes;
} ReuseOutcome;

ReuseOutcome solve_klu_reuse(CaseSpec *c, double rtol, double atol,
                             int warmups, int repeats, double wall_cap, int measure_alloc);
void free_reuse_outcome(ReuseOutcome *r);

/* Selftests (solvers.c) */
int run_selftest_arkode_gamma(const char *fixtures_path, FILE *out_fp);
int run_selftest_alloc_positive(FILE *out_fp);

#endif /* VIGILODE_C_BENCH_COMMON_H */
