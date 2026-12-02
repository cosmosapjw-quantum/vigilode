#define _GNU_SOURCE
#include <arkode/arkode.h>
#include <arkode/arkode_arkstep.h>
#include <arkode/arkode_butcher_dirk.h>
#include <arkode/arkode_butcher_erk.h>
#include <ctype.h>
#include <dlfcn.h>
#include <errno.h>
#include <fftw3.h>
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
#include <sys/stat.h>
#include <time.h>

#define V_PI 3.14159265358979323846264338327950288
#define MAX_EVAL_TIMES 32
#define MAX_TARGETS 16
#define MAX_BLOCKS 8
#define BENCH_WARMUPS 2
#define BENCH_BLOCKS 7
#define SOLVE_WALL_CAP_S 3.0

/* --------------------------------------------------------------------------
 * Optional malloc counter preload interface
 * -------------------------------------------------------------------------- */
typedef void (*alloc_reset_fn_t)(void);
typedef void (*alloc_set_active_fn_t)(int);
typedef uint64_t (*alloc_get_u64_fn_t)(void);

static alloc_reset_fn_t g_alloc_reset = NULL;
static alloc_set_active_fn_t g_alloc_set_active = NULL;
static alloc_get_u64_fn_t g_alloc_get_calls = NULL;
static alloc_get_u64_fn_t g_alloc_get_bytes = NULL;
static int g_alloc_preload_ok = 0;

static void init_alloc_counter_syms(void) {
    void *s_reset = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_reset");
    void *s_act = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_set_active");
    void *s_calls = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_get_calls");
    void *s_bytes = dlsym(RTLD_DEFAULT, "vigilode_alloc_counter_get_bytes");
    if (s_reset && s_act && s_calls && s_bytes) {
        memcpy(&g_alloc_reset, &s_reset, sizeof(g_alloc_reset));
        memcpy(&g_alloc_set_active, &s_act, sizeof(g_alloc_set_active));
        memcpy(&g_alloc_get_calls, &s_calls, sizeof(g_alloc_get_calls));
        memcpy(&g_alloc_get_bytes, &s_bytes, sizeof(g_alloc_get_bytes));
        g_alloc_preload_ok = 1;
    }
}

/* --------------------------------------------------------------------------
 * Utilities
 * -------------------------------------------------------------------------- */
static double monotonic_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + 1.0e-9 * (double)ts.tv_nsec;
}

static void *xmalloc(size_t sz) {
    void *p = malloc(sz ? sz : 1u);
    if (!p) {
        fprintf(stderr, "FATAL: out of memory (%zu bytes)\n", sz);
        exit(2);
    }
    return p;
}

static void *xcalloc(size_t n, size_t sz) {
    void *p = calloc(n ? n : 1u, sz ? sz : 1u);
    if (!p) {
        fprintf(stderr, "FATAL: out of memory (%zu x %zu)\n", n, sz);
        exit(2);
    }
    return p;
}

static char *xstrdup(const char *s) {
    size_t len = strlen(s);
    char *out = (char *)xmalloc(len + 1u);
    memcpy(out, s, len + 1u);
    return out;
}

static int file_exists_and_size(const char *path, size_t *out_size) {
    struct stat st;
    if (stat(path, &st) != 0) {
        return 0;
    }
    if (out_size) {
        *out_size = (size_t)st.st_size;
    }
    return 1;
}

static void *read_binary_file(const char *path, size_t *out_bytes) {
    FILE *fp = fopen(path, "rb");
    if (!fp) {
        fprintf(stderr, "FATAL: failed to open %s: %s\n", path, strerror(errno));
        exit(2);
    }
    if (fseek(fp, 0, SEEK_END) != 0) {
        fprintf(stderr, "FATAL: fseek failed on %s\n", path);
        exit(2);
    }
    long len = ftell(fp);
    if (len < 0) {
        fprintf(stderr, "FATAL: ftell failed on %s\n", path);
        exit(2);
    }
    rewind(fp);
    size_t ulen = (size_t)len;
    void *buf = xmalloc(ulen ? ulen : 1u);
    if (ulen > 0) {
        size_t got = fread(buf, 1, ulen, fp);
        if (got != ulen) {
            fprintf(stderr, "FATAL: short read on %s (%zu / %zu)\n", path, got, ulen);
            exit(2);
        }
    }
    fclose(fp);
    if (out_bytes) {
        *out_bytes = ulen;
    }
    return buf;
}

static char *read_text_file(const char *path) {
    size_t bytes = 0;
    char *raw = (char *)read_binary_file(path, &bytes);
    char *txt = (char *)realloc(raw, bytes + 1u);
    if (!txt) {
        fprintf(stderr, "FATAL: realloc failed\n");
        exit(2);
    }
    txt[bytes] = '\0';
    return txt;
}

static int cmp_double(const void *a, const void *b) {
    double da = *(const double *)a;
    double db = *(const double *)b;
    if (da < db) return -1;
    if (da > db) return 1;
    return 0;
}

static double median_double(const double *vals, int count) {
    if (count <= 0) return NAN;
    double tmp[64];
    int n = count < 64 ? count : 64;
    memcpy(tmp, vals, (size_t)n * sizeof(double));
    qsort(tmp, (size_t)n, sizeof(double), cmp_double);
    if (n % 2 == 1) {
        return tmp[n / 2];
    }
    return 0.5 * (tmp[n / 2 - 1] + tmp[n / 2]);
}

static double min_double(const double *vals, int count) {
    if (count <= 0) return NAN;
    double m = vals[0];
    for (int i = 1; i < count; i++) {
        if (vals[i] < m) m = vals[i];
    }
    return m;
}

/* --------------------------------------------------------------------------
 * Minimal self-contained recursive-descent JSON parser
 * -------------------------------------------------------------------------- */
typedef enum {
    J_NULL = 0,
    J_BOOL,
    J_NUM,
    J_STR,
    J_ARR,
    J_OBJ
} JType;

typedef struct JVal JVal;

typedef struct {
    char *key;
    JVal *val;
} JKV;

struct JVal {
    JType type;
    union {
        int b;
        double num;
        char *str;
        struct {
            JVal **items;
            size_t len;
            size_t cap;
        } arr;
        struct {
            JKV *kvs;
            size_t len;
            size_t cap;
        } obj;
    } u;
};

static void j_skip_ws(const char **p) {
    while (**p == ' ' || **p == '\t' || **p == '\n' || **p == '\r') {
        (*p)++;
    }
}

static char *j_parse_str(const char **p) {
    if (**p != '"') return NULL;
    (*p)++;
    size_t cap = 32;
    size_t len = 0;
    char *buf = (char *)xmalloc(cap);
    while (**p && **p != '"') {
        unsigned char c = (unsigned char)**p;
        (*p)++;
        if (c == '\\') {
            char esc = **p;
            if (!esc) {
                free(buf);
                return NULL;
            }
            (*p)++;
            switch (esc) {
                case '"': c = '"'; break;
                case '\\': c = '\\'; break;
                case '/': c = '/'; break;
                case 'b': c = '\b'; break;
                case 'f': c = '\f'; break;
                case 'n': c = '\n'; break;
                case 'r': c = '\r'; break;
                case 't': c = '\t'; break;
                case 'u': {
                    unsigned int cp = 0;
                    for (int k = 0; k < 4; k++) {
                        char h = **p;
                        if (!isxdigit((unsigned char)h)) {
                            free(buf);
                            return NULL;
                        }
                        (*p)++;
                        cp <<= 4;
                        if (h >= '0' && h <= '9') cp |= (unsigned int)(h - '0');
                        else if (h >= 'a' && h <= 'f') cp |= (unsigned int)(h - 'a' + 10);
                        else cp |= (unsigned int)(h - 'A' + 10);
                    }
                    c = (unsigned char)(cp & 0xffu);
                    break;
                }
                default: c = (unsigned char)esc; break;
            }
        }
        if (len + 2u > cap) {
            cap *= 2u;
            buf = (char *)realloc(buf, cap);
            if (!buf) exit(2);
        }
        buf[len++] = (char)c;
    }
    if (**p != '"') {
        free(buf);
        return NULL;
    }
    (*p)++;
    buf[len] = '\0';
    return buf;
}

static JVal *j_parse_val(const char **p);

static JVal *j_parse_arr(const char **p) {
    (*p)++; /* skip '[' */
    JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
    v->type = J_ARR;
    j_skip_ws(p);
    if (**p == ']') {
        (*p)++;
        return v;
    }
    while (**p) {
        JVal *item = j_parse_val(p);
        if (!item) return NULL;
        if (v->u.arr.len == v->u.arr.cap) {
            v->u.arr.cap = v->u.arr.cap ? v->u.arr.cap * 2u : 8u;
            v->u.arr.items = (JVal **)realloc(v->u.arr.items, v->u.arr.cap * sizeof(JVal *));
            if (!v->u.arr.items) exit(2);
        }
        v->u.arr.items[v->u.arr.len++] = item;
        j_skip_ws(p);
        if (**p == ',') {
            (*p)++;
            j_skip_ws(p);
        } else if (**p == ']') {
            (*p)++;
            return v;
        } else {
            return NULL;
        }
    }
    return NULL;
}

static JVal *j_parse_obj(const char **p) {
    (*p)++; /* skip '{' */
    JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
    v->type = J_OBJ;
    j_skip_ws(p);
    if (**p == '}') {
        (*p)++;
        return v;
    }
    while (**p) {
        j_skip_ws(p);
        char *key = j_parse_str(p);
        if (!key) return NULL;
        j_skip_ws(p);
        if (**p != ':') {
            free(key);
            return NULL;
        }
        (*p)++;
        JVal *val = j_parse_val(p);
        if (!val) {
            free(key);
            return NULL;
        }
        if (v->u.obj.len == v->u.obj.cap) {
            v->u.obj.cap = v->u.obj.cap ? v->u.obj.cap * 2u : 8u;
            v->u.obj.kvs = (JKV *)realloc(v->u.obj.kvs, v->u.obj.cap * sizeof(JKV));
            if (!v->u.obj.kvs) exit(2);
        }
        v->u.obj.kvs[v->u.obj.len].key = key;
        v->u.obj.kvs[v->u.obj.len].val = val;
        v->u.obj.len++;
        j_skip_ws(p);
        if (**p == ',') {
            (*p)++;
            j_skip_ws(p);
        } else if (**p == '}') {
            (*p)++;
            return v;
        } else {
            return NULL;
        }
    }
    return NULL;
}

static JVal *j_parse_val(const char **p) {
    j_skip_ws(p);
    char c = **p;
    if (c == '"') {
        char *s = j_parse_str(p);
        if (!s) return NULL;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = J_STR;
        v->u.str = s;
        return v;
    }
    if (c == '{') return j_parse_obj(p);
    if (c == '[') return j_parse_arr(p);
    if (strncmp(*p, "true", 4) == 0) {
        *p += 4;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = J_BOOL;
        v->u.b = 1;
        return v;
    }
    if (strncmp(*p, "false", 5) == 0) {
        *p += 5;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = J_BOOL;
        v->u.b = 0;
        return v;
    }
    if (strncmp(*p, "null", 4) == 0) {
        *p += 4;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = J_NULL;
        return v;
    }
    if (c == '-' || isdigit((unsigned char)c)) {
        char *end = NULL;
        double num = strtod(*p, &end);
        if (end == *p) return NULL;
        *p = end;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = J_NUM;
        v->u.num = num;
        return v;
    }
    return NULL;
}

static void j_free(JVal *v) {
    if (!v) return;
    if (v->type == J_STR) {
        free(v->u.str);
    } else if (v->type == J_ARR) {
        for (size_t i = 0; i < v->u.arr.len; i++) {
            j_free(v->u.arr.items[i]);
        }
        free(v->u.arr.items);
    } else if (v->type == J_OBJ) {
        for (size_t i = 0; i < v->u.obj.len; i++) {
            free(v->u.obj.kvs[i].key);
            j_free(v->u.obj.kvs[i].val);
        }
        free(v->u.obj.kvs);
    }
    free(v);
}

static const JVal *j_get(const JVal *obj, const char *key) {
    if (!obj || obj->type != J_OBJ) return NULL;
    for (size_t i = 0; i < obj->u.obj.len; i++) {
        if (strcmp(obj->u.obj.kvs[i].key, key) == 0) {
            return obj->u.obj.kvs[i].val;
        }
    }
    return NULL;
}

static const char *j_str(const JVal *v) {
    return (v && v->type == J_STR) ? v->u.str : NULL;
}

static double j_f64(const JVal *v, double def) {
    return (v && v->type == J_NUM) ? v->u.num : def;
}

static int64_t j_i64(const JVal *v, int64_t def) {
    return (v && v->type == J_NUM) ? (int64_t)llround(v->u.num) : def;
}

static int j_bool(const JVal *v, int def) {
    return (v && v->type == J_BOOL) ? v->u.b : def;
}

/* --------------------------------------------------------------------------
 * Case & Linear Operator Model
 * -------------------------------------------------------------------------- */
typedef enum {
    CASE_IMEX1 = 0,
    CASE_IMEX2,
    CASE_IMEX3,
    CASE_IMEX4,
    CASE_IMEX5,
    CASE_IMEX6,
    CASE_ADV1,
    CASE_ADV2,
    CASE_ADV3,
    CASE_ADV4,
    CASE_UNKNOWN
} CaseKind;

typedef enum {
    LIN_SPARSE = 0,
    LIN_SEPARABLE_2D,
    LIN_SEPARABLE_BLOCK_2D,
    LIN_SEPARABLE_SPHERE
} LinearKind;

typedef struct {
    int nx;
    int ny;
    int np_freq;
    double rate_x;
    double rate_y;
    double linear_rate;
    double *lambda; /* ny * np_freq */
    double *scale;  /* ny * np_freq */
} Block2DData;

typedef struct {
    LinearKind kind;
    int n;

    /* For LIN_SEPARABLE_2D and LIN_SEPARABLE_BLOCK_2D */
    int nblocks;
    int nx;
    int ny;
    int np_freq;
    Block2DData blocks[MAX_BLOCKS];
    fftw_plan plan_2d_r2c;
    fftw_plan plan_2d_c2r;

    /* For LIN_SEPARABLE_SPHERE */
    int nt;
    int np;
    double *azimuth;
    double *north;
    double *south;
    double *diag_sum;
    double *sin2_m;
    double *l_mult;     /* nt * np_freq */
    double *inv_u_diag; /* nt * np_freq */
    double *sup_gamma;  /* nt */
    fftw_plan plan_sph_r2c;
    fftw_plan plan_sph_c2r;

    /* Shared aligned FFTW buffers */
    double *real_buf;
    fftw_complex *freq_buf;
    double setup_ms;
} FftwPlanData;

typedef struct {
    char *id;
    CaseKind case_kind;
    LinearKind lin_kind;
    int64_t n;
    int64_t nnz;
    double tf;
    int autonomous;
    int supports_krylov;

    int n_eval;
    double t_eval[MAX_EVAL_TIMES];

    /* Geometry hints from manifest (0 if unspecified) */
    int hint_nx;
    int hint_ny;
    int hint_nt;
    int hint_np;

    /* Fixture arrays */
    double *y0;
    double *l_y0;
    double *n_y0;
    double *y_ref; /* n_eval * n (or 1 * n if endpoint-only) */
    int y_ref_count;

    int64_t *col_ptr; /* n + 1 */
    int64_t *row_idx; /* nnz */
    double *values;   /* nnz */

    double *extra;
    size_t extra_len;

    /* Augmented CSC for A = I - gamma * L (guarantees diagonal entry in every col) */
    int64_t a_nnz;
    int64_t *a_col_ptr;
    int64_t *a_row_idx;
    double *a_l_values;
    int64_t *a_diag_pos;

    /* Prebuilt FFTW data if separable */
    FftwPlanData *fftw;

    /* Per-solve runtime wall cap & call counters */
    double wall_cap_s;
    double solve_start_s;
    int wall_cap_hit;
    uint64_t fe_calls;
    uint64_t fi_calls;
} CaseCtx;

static CaseKind parse_case_kind(const char *id) {
    if (strcmp(id, "IMEX-1") == 0) return CASE_IMEX1;
    if (strcmp(id, "IMEX-2") == 0) return CASE_IMEX2;
    if (strcmp(id, "IMEX-3") == 0) return CASE_IMEX3;
    if (strcmp(id, "IMEX-4") == 0) return CASE_IMEX4;
    if (strcmp(id, "IMEX-5") == 0) return CASE_IMEX5;
    if (strcmp(id, "IMEX-6") == 0) return CASE_IMEX6;
    if (strcmp(id, "ADV-1") == 0) return CASE_ADV1;
    if (strcmp(id, "ADV-2") == 0) return CASE_ADV2;
    if (strcmp(id, "ADV-3") == 0) return CASE_ADV3;
    if (strcmp(id, "ADV-4") == 0) return CASE_ADV4;
    return CASE_UNKNOWN;
}

static LinearKind parse_linear_kind(const char *s, CaseKind ck) {
    if (s) {
        if (strcmp(s, "separable_2d") == 0) return LIN_SEPARABLE_2D;
        if (strcmp(s, "separable_block_2d") == 0) return LIN_SEPARABLE_BLOCK_2D;
        if (strcmp(s, "separable_sphere") == 0) return LIN_SEPARABLE_SPHERE;
        if (strcmp(s, "sparse") == 0 || strcmp(s, "sparse_direct") == 0) return LIN_SPARSE;
    }
    switch (ck) {
        case CASE_IMEX1:
        case CASE_IMEX2:
            return LIN_SEPARABLE_BLOCK_2D;
        case CASE_IMEX3:
        case CASE_ADV2:
        case CASE_ADV3:
            return LIN_SEPARABLE_2D;
        case CASE_IMEX4:
            return LIN_SEPARABLE_SPHERE;
        default:
            return LIN_SPARSE;
    }
}

static const char *linear_kind_str(LinearKind lk) {
    switch (lk) {
        case LIN_SEPARABLE_2D: return "separable_2d";
        case LIN_SEPARABLE_BLOCK_2D: return "separable_block_2d";
        case LIN_SEPARABLE_SPHERE: return "separable_sphere";
        case LIN_SPARSE: return "sparse";
    }
    return "sparse";
}

static int default_supports_krylov(CaseKind ck) {
    return ck == CASE_IMEX3 || ck == CASE_IMEX5 || ck == CASE_IMEX6 ||
           ck == CASE_ADV1 || ck == CASE_ADV4;
}

static int default_autonomous(CaseKind ck) {
    return ck != CASE_IMEX6 && ck != CASE_ADV4;
}

/* --------------------------------------------------------------------------
 * CSC Matrix & Wall Cap Helpers
 * -------------------------------------------------------------------------- */
static int check_wall_cap_fe(CaseCtx *ctx) {
    if (ctx->wall_cap_hit) return 1;
    if ((ctx->fe_calls & 31ULL) == 0ULL && ctx->wall_cap_s > 0.0) {
        if (monotonic_sec() - ctx->solve_start_s > ctx->wall_cap_s) {
            ctx->wall_cap_hit = 1;
            return 1;
        }
    }
    ctx->fe_calls++;
    return 0;
}

static int check_wall_cap_fi(CaseCtx *ctx) {
    if (ctx->wall_cap_hit) return 1;
    if ((ctx->fi_calls & 63ULL) == 0ULL && ctx->wall_cap_s > 0.0) {
        if (monotonic_sec() - ctx->solve_start_s > ctx->wall_cap_s) {
            ctx->wall_cap_hit = 1;
            return 1;
        }
    }
    ctx->fi_calls++;
    return 0;
}

static void apply_L_csc_raw(const CaseCtx *ctx, const double *x, double *out) {
    int64_t n = ctx->n;
    memset(out, 0, (size_t)n * sizeof(double));
    for (int64_t col = 0; col < n; col++) {
        double xc = x[col];
        int64_t start = ctx->col_ptr[col];
        int64_t end = ctx->col_ptr[col + 1];
        for (int64_t k = start; k < end; k++) {
            out[ctx->row_idx[k]] += ctx->values[k] * xc;
        }
    }
}

static void build_augmented_A_csc(CaseCtx *ctx) {
    int64_t n = ctx->n;
    int64_t missing = 0;
    for (int64_t col = 0; col < n; col++) {
        int found = 0;
        for (int64_t k = ctx->col_ptr[col]; k < ctx->col_ptr[col + 1]; k++) {
            if (ctx->row_idx[k] == col) {
                found = 1;
                break;
            }
        }
        if (!found) missing++;
    }

    ctx->a_nnz = ctx->nnz + missing;
    ctx->a_col_ptr = (int64_t *)xmalloc((size_t)(n + 1) * sizeof(int64_t));
    ctx->a_row_idx = (int64_t *)xmalloc((size_t)ctx->a_nnz * sizeof(int64_t));
    ctx->a_l_values = (double *)xmalloc((size_t)ctx->a_nnz * sizeof(double));
    ctx->a_diag_pos = (int64_t *)xmalloc((size_t)n * sizeof(int64_t));

    if (missing == 0) {
        memcpy(ctx->a_col_ptr, ctx->col_ptr, (size_t)(n + 1) * sizeof(int64_t));
        memcpy(ctx->a_row_idx, ctx->row_idx, (size_t)ctx->nnz * sizeof(int64_t));
        memcpy(ctx->a_l_values, ctx->values, (size_t)ctx->nnz * sizeof(double));
        for (int64_t col = 0; col < n; col++) {
            for (int64_t k = ctx->a_col_ptr[col]; k < ctx->a_col_ptr[col + 1]; k++) {
                if (ctx->a_row_idx[k] == col) {
                    ctx->a_diag_pos[col] = k;
                    break;
                }
            }
        }
        return;
    }

    int64_t pos = 0;
    ctx->a_col_ptr[0] = 0;
    for (int64_t col = 0; col < n; col++) {
        int inserted = 0;
        for (int64_t k = ctx->col_ptr[col]; k < ctx->col_ptr[col + 1]; k++) {
            int64_t r = ctx->row_idx[k];
            if (!inserted && r > col) {
                ctx->a_row_idx[pos] = col;
                ctx->a_l_values[pos] = 0.0;
                ctx->a_diag_pos[col] = pos;
                pos++;
                inserted = 1;
            }
            ctx->a_row_idx[pos] = r;
            ctx->a_l_values[pos] = ctx->values[k];
            if (r == col) {
                ctx->a_diag_pos[col] = pos;
                inserted = 1;
            }
            pos++;
        }
        if (!inserted) {
            ctx->a_row_idx[pos] = col;
            ctx->a_l_values[pos] = 0.0;
            ctx->a_diag_pos[col] = pos;
            pos++;
        }
        ctx->a_col_ptr[col + 1] = pos;
    }
}

/* --------------------------------------------------------------------------
 * Nonlinear Callbacks fe(t, y, ydot, user_data) for all 10 cases
 * -------------------------------------------------------------------------- */
static void eval_nonlinear_raw(const CaseCtx *ctx, double t, const double *y, double *out) {
    int64_t n = ctx->n;
    switch (ctx->case_kind) {
        case CASE_IMEX1: {
            int64_t ncell = n / 2;
            const double *u = y;
            const double *v = y + ncell;
            double *du = out;
            double *dv = out + ncell;
            for (int64_t i = 0; i < ncell; i++) {
                double uv2 = u[i] * v[i] * v[i];
                du[i] = -uv2 + 0.04;
                dv[i] = uv2;
            }
            break;
        }
        case CASE_IMEX2: {
            int64_t ncell = n / 2;
            const double *u = y;
            const double *v = y + ncell;
            double *du = out;
            double *dv = out + ncell;
            for (int64_t i = 0; i < ncell; i++) {
                double u2v = u[i] * u[i] * v[i];
                du[i] = 1.0 + u2v;
                dv[i] = 2.5 * u[i] - u2v;
            }
            break;
        }
        case CASE_IMEX3: {
            for (int64_t i = 0; i < n; i++) {
                double u = y[i];
                out[i] = 5.0 * (u - u * u * u);
            }
            break;
        }
        case CASE_IMEX4: {
            int nt = ctx->hint_nt > 0 ? ctx->hint_nt : 48;
            int np = ctx->hint_np > 0 ? ctx->hint_np : 96;
            double adv_coeff = 0.5 / (2.0 * (2.0 * V_PI / (double)np));
            const double *q = ctx->extra;
            for (int r = 0; r < nt; r++) {
                int row = r * np;
                for (int x = 0; x < np; x++) {
                    int i = row + x;
                    int prev = row + (x + np - 1) % np;
                    int next = row + (x + 1) % np;
                    double adv = -adv_coeff * (y[next] - y[prev]);
                    out[i] = adv + q[i] * y[i] * (1.0 - y[i]);
                }
            }
            break;
        }
        case CASE_IMEX5: {
            double dx = 1.0 / (double)n;
            double burg_scale = 0.5 / (2.0 * dx);
            for (int64_t i = 0; i < n; i++) {
                int64_t prev = (i + n - 1) % n;
                int64_t next = (i + 1) % n;
                double yn = y[next];
                double yp = y[prev];
                double adv = -burg_scale * (yn * yn - yp * yp);
                out[i] = adv + y[i] * (1.0 - y[i]);
            }
            break;
        }
        case CASE_IMEX6: {
            const double *q = ctx->extra;
            const double *diag = ctx->extra + n;
            const double *s_off = ctx->extra + 2 * n;
            for (int64_t i = 0; i < n; i++) {
                double ang = 2.0 * t + 0.1 * (double)i;
                double ys = 1.0 + 0.2 * sin(ang);
                double dys = 0.4 * cos(ang);
                double l_ys = diag[i] * ys;
                if (i > 0) {
                    double ys_prev = 1.0 + 0.2 * sin(2.0 * t + 0.1 * (double)(i - 1));
                    l_ys += s_off[i - 1] * ys_prev;
                }
                if (i + 1 < n) {
                    double ys_next = 1.0 + 0.2 * sin(2.0 * t + 0.1 * (double)(i + 1));
                    l_ys += s_off[i] * ys_next;
                }
                double yi = y[i];
                out[i] = dys - l_ys - q[i] * (yi * yi * yi - ys * ys * ys);
            }
            break;
        }
        case CASE_ADV1: {
            int64_t ncell = n / 2;
            const double *u = y;
            const double *v = y + ncell;
            double *du = out;
            double *dv = out + ncell;
            for (int64_t i = 0; i < ncell; i++) {
                double u2v = u[i] * u[i] * v[i];
                du[i] = 60.0 * (1.0 + u2v - 4.4 * u[i]);
                dv[i] = 60.0 * (3.4 * u[i] - u2v);
            }
            break;
        }
        case CASE_ADV2: {
            int nx = ctx->hint_nx > 0 ? ctx->hint_nx : 48;
            int ny = ctx->hint_ny > 0 ? ctx->hint_ny : 48;
            double dx = 1.0 / (double)nx;
            double dy = 1.0 / (double)ny;
            double cx = 2.5 / (2.0 * dx);
            double cy = -1.75 / (2.0 * dy);
            for (int iy = 0; iy < ny; iy++) {
                int ym = ((iy + ny - 1) % ny) * nx;
                int yp = ((iy + 1) % ny) * nx;
                int row = iy * nx;
                for (int ix = 0; ix < nx; ix++) {
                    int i = row + ix;
                    int left = row + (ix + nx - 1) % nx;
                    int right = row + (ix + 1) % nx;
                    int down = ym + ix;
                    int up = yp + ix;
                    out[i] = -cx * (y[right] - y[left]) - cy * (y[up] - y[down]) + y[i] * (1.0 - y[i]);
                }
            }
            break;
        }
        case CASE_ADV3: {
            for (int64_t i = 0; i < n; i++) {
                out[i] = 0.5 * sin(y[i]);
            }
            break;
        }
        case CASE_ADV4: {
            double dt_diff = t - 0.15;
            double pulse_t = 18.0 * exp(-400.0 * dt_diff * dt_diff);
            double inv_n = 1.0 / (double)n;
            for (int64_t i = 0; i < n; i++) {
                double x = (double)i * inv_n;
                double dx = x - 0.5;
                double src = pulse_t * exp(-80.0 * dx * dx) * (1.2 - y[i]);
                out[i] = y[i] * (1.0 - y[i]) * (y[i] - 0.25) + src;
            }
            break;
        }
        case CASE_UNKNOWN:
            memset(out, 0, (size_t)n * sizeof(double));
            break;
    }
}

static int fe_dispatch(realtype t, N_Vector y_nv, N_Vector ydot_nv, void *user_data) {
    CaseCtx *ctx = (CaseCtx *)user_data;
    if (check_wall_cap_fe(ctx)) return -1;
    const double *y = N_VGetArrayPointer_Serial(y_nv);
    double *out = N_VGetArrayPointer_Serial(ydot_nv);
    eval_nonlinear_raw(ctx, (double)t, y, out);
    return 0;
}

static int fi_csc(realtype t, N_Vector y_nv, N_Vector ydot_nv, void *user_data) {
    (void)t;
    CaseCtx *ctx = (CaseCtx *)user_data;
    if (check_wall_cap_fi(ctx)) return -1;
    const double *y = N_VGetArrayPointer_Serial(y_nv);
    double *out = N_VGetArrayPointer_Serial(ydot_nv);
    apply_L_csc_raw(ctx, y, out);
    return 0;
}

/* --------------------------------------------------------------------------
 * KLU LinSysFn & SPGMR JacTimesFn
 * -------------------------------------------------------------------------- */
static int linsys_klu(realtype t, N_Vector y, N_Vector fy, SUNMatrix A,
                      SUNMatrix M, booleantype jok, booleantype *jcur,
                      realtype gamma, void *user_data, N_Vector tmp1,
                      N_Vector tmp2, N_Vector tmp3) {
    (void)t; (void)y; (void)fy; (void)M; (void)jok;
    (void)tmp1; (void)tmp2; (void)tmp3;
    CaseCtx *ctx = (CaseCtx *)user_data;
    if (ctx->wall_cap_hit) return -1;

    realtype *ax = SUNSparseMatrix_Data(A);
    int64_t nnz = ctx->a_nnz;
    const double *lvals = ctx->a_l_values;
    for (int64_t k = 0; k < nnz; k++) {
        ax[k] = -gamma * lvals[k];
    }
    for (int64_t col = 0; col < ctx->n; col++) {
        ax[ctx->a_diag_pos[col]] += 1.0;
    }
    *jcur = SUNTRUE;
    return 0;
}

static int jtimes_L_fn(N_Vector v_nv, N_Vector Jv_nv, realtype t, N_Vector y,
                       N_Vector fy, void *user_data, N_Vector tmp) {
    (void)t; (void)y; (void)fy; (void)tmp;
    CaseCtx *ctx = (CaseCtx *)user_data;
    if (check_wall_cap_fi(ctx)) return -1;
    const double *v = N_VGetArrayPointer_Serial(v_nv);
    double *jv = N_VGetArrayPointer_Serial(Jv_nv);
    apply_L_csc_raw(ctx, v, jv);
    return 0;
}

/* --------------------------------------------------------------------------
 * FFTW Separable Exact Linear Solver (SUNLINEARSOLVER_MATRIX_EMBEDDED)
 * -------------------------------------------------------------------------- */
static double get_csc_entry(const CaseCtx *ctx, int64_t row, int64_t col) {
    for (int64_t k = ctx->col_ptr[col]; k < ctx->col_ptr[col + 1]; k++) {
        if (ctx->row_idx[k] == row) {
            return ctx->values[k];
        }
    }
    return 0.0;
}

static void infer_2d_dims(const CaseCtx *ctx, int ncell, int *out_nx, int *out_ny) {
    if (ctx->hint_nx > 0 && ctx->hint_ny > 0 && ctx->hint_nx * ctx->hint_ny == ncell) {
        *out_nx = ctx->hint_nx;
        *out_ny = ctx->hint_ny;
        return;
    }
    if (ncell == 4096) {
        *out_nx = 64;
        *out_ny = 64;
        return;
    }
    if (ncell == 2304) {
        *out_nx = 48;
        *out_ny = 48;
        return;
    }
    /* Fallback: inspect column 0 of L_csc for y-neighbor stride > 1 */
    for (int64_t k = ctx->col_ptr[0]; k < ctx->col_ptr[1]; k++) {
        int64_t r = ctx->row_idx[k];
        if (r > 1 && r < ncell && (ncell % (int)r) == 0 && (ncell / (int)r) > 2) {
            *out_nx = (int)r;
            *out_ny = ncell / (int)r;
            return;
        }
    }
    fprintf(stderr, "FATAL: cannot infer 2D grid dimensions for %s (ncell=%d)\n", ctx->id, ncell);
    exit(2);
}

static FftwPlanData *build_fftw_plan_data(const CaseCtx *ctx) {
    if (ctx->lin_kind == LIN_SPARSE) return NULL;
    double t0 = monotonic_sec();

    FftwPlanData *pd = (FftwPlanData *)xcalloc(1, sizeof(FftwPlanData));
    pd->kind = ctx->lin_kind;
    pd->n = (int)ctx->n;

    if (ctx->lin_kind == LIN_SEPARABLE_2D || ctx->lin_kind == LIN_SEPARABLE_BLOCK_2D) {
        pd->nblocks = (ctx->lin_kind == LIN_SEPARABLE_BLOCK_2D) ? 2 : 1;
        int ncell = (int)ctx->n / pd->nblocks;
        int nx = 0, ny = 0;
        infer_2d_dims(ctx, ncell, &nx, &ny);
        pd->nx = nx;
        pd->ny = ny;
        pd->np_freq = nx / 2 + 1;

        pd->real_buf = fftw_alloc_real((size_t)ncell);
        pd->freq_buf = fftw_alloc_complex((size_t)(ny * pd->np_freq));
        if (!pd->real_buf || !pd->freq_buf) {
            fprintf(stderr, "FATAL: fftw_alloc failed\n");
            exit(2);
        }
        pd->plan_2d_r2c = fftw_plan_dft_r2c_2d(ny, nx, pd->real_buf, pd->freq_buf, FFTW_MEASURE);
        pd->plan_2d_c2r = fftw_plan_dft_c2r_2d(ny, nx, pd->freq_buf, pd->real_buf, FFTW_MEASURE);
        if (!pd->plan_2d_r2c || !pd->plan_2d_c2r) {
            fprintf(stderr, "FATAL: fftw_plan_dft_2d failed\n");
            exit(2);
        }

        double *sin2_x = (double *)xmalloc((size_t)pd->np_freq * sizeof(double));
        double *sin2_y = (double *)xmalloc((size_t)ny * sizeof(double));
        for (int kx = 0; kx < pd->np_freq; kx++) {
            double s = sin(V_PI * (double)kx / (double)nx);
            sin2_x[kx] = s * s;
        }
        for (int ky = 0; ky < ny; ky++) {
            double s = sin(V_PI * (double)ky / (double)ny);
            sin2_y[ky] = s * s;
        }

        for (int b = 0; b < pd->nblocks; b++) {
            int64_t off = (int64_t)b * (int64_t)ncell;
            double diag0 = get_csc_entry(ctx, off, off);
            double rate_x = get_csc_entry(ctx, off + 1, off);
            double rate_y = get_csc_entry(ctx, off + nx, off);
            double linear_rate = diag0 + 2.0 * rate_x + 2.0 * rate_y;

            Block2DData *blk = &pd->blocks[b];
            blk->nx = nx;
            blk->ny = ny;
            blk->np_freq = pd->np_freq;
            blk->rate_x = rate_x;
            blk->rate_y = rate_y;
            blk->linear_rate = linear_rate;
            size_t nf = (size_t)(ny * pd->np_freq);
            blk->lambda = (double *)xmalloc(nf * sizeof(double));
            blk->scale = (double *)xmalloc(nf * sizeof(double));
            for (int ky = 0; ky < ny; ky++) {
                for (int kx = 0; kx < pd->np_freq; kx++) {
                    size_t idx = (size_t)ky * (size_t)pd->np_freq + (size_t)kx;
                    blk->lambda[idx] = linear_rate - 4.0 * rate_x * sin2_x[kx] - 4.0 * rate_y * sin2_y[ky];
                    blk->scale[idx] = 1.0 / (double)ncell;
                }
            }
        }
        free(sin2_x);
        free(sin2_y);
    } else if (ctx->lin_kind == LIN_SEPARABLE_SPHERE) {
        int nt = ctx->hint_nt > 0 ? ctx->hint_nt : 48;
        int np = ctx->hint_np > 0 ? ctx->hint_np : 96;
        if (nt * np != (int)ctx->n) {
            fprintf(stderr, "FATAL: sphere nt*np (%d*%d) != n (%lld)\n", nt, np, (long long)ctx->n);
            exit(2);
        }
        pd->nt = nt;
        pd->np = np;
        pd->np_freq = np / 2 + 1;

        pd->azimuth = (double *)xmalloc((size_t)nt * sizeof(double));
        pd->north = (double *)xmalloc((size_t)nt * sizeof(double));
        pd->south = (double *)xmalloc((size_t)nt * sizeof(double));
        pd->diag_sum = (double *)xmalloc((size_t)nt * sizeof(double));
        pd->sin2_m = (double *)xmalloc((size_t)pd->np_freq * sizeof(double));
        pd->l_mult = (double *)xcalloc((size_t)(nt * pd->np_freq), sizeof(double));
        pd->inv_u_diag = (double *)xcalloc((size_t)(nt * pd->np_freq), sizeof(double));
        pd->sup_gamma = (double *)xcalloc((size_t)nt, sizeof(double));

        for (int r = 0; r < nt; r++) {
            int64_t rc = (int64_t)r * (int64_t)np;
            double diag_r = get_csc_entry(ctx, rc, rc);
            double az = get_csc_entry(ctx, rc, rc + 1);
            double no = (r > 0) ? get_csc_entry(ctx, rc, (int64_t)(r - 1) * (int64_t)np) : 0.0;
            double so = (r + 1 < nt) ? get_csc_entry(ctx, rc, (int64_t)(r + 1) * (int64_t)np) : 0.0;
            pd->azimuth[r] = az;
            pd->north[r] = no;
            pd->south[r] = so;
            pd->diag_sum[r] = diag_r + 2.0 * az;
        }
        for (int m = 0; m < pd->np_freq; m++) {
            double s = sin(V_PI * (double)m / (double)np);
            pd->sin2_m[m] = s * s;
        }

        pd->real_buf = fftw_alloc_real((size_t)(nt * np));
        pd->freq_buf = fftw_alloc_complex((size_t)(nt * pd->np_freq));
        if (!pd->real_buf || !pd->freq_buf) {
            fprintf(stderr, "FATAL: fftw_alloc sphere failed\n");
            exit(2);
        }
        int n_arr[1] = { np };
        pd->plan_sph_r2c = fftw_plan_many_dft_r2c(
            1, n_arr, nt,
            pd->real_buf, NULL, 1, np,
            pd->freq_buf, NULL, 1, pd->np_freq,
            FFTW_MEASURE);
        pd->plan_sph_c2r = fftw_plan_many_dft_c2r(
            1, n_arr, nt,
            pd->freq_buf, NULL, 1, pd->np_freq,
            pd->real_buf, NULL, 1, np,
            FFTW_MEASURE);
        if (!pd->plan_sph_r2c || !pd->plan_sph_c2r) {
            fprintf(stderr, "FATAL: fftw_plan_many sphere failed\n");
            exit(2);
        }
    }

    pd->setup_ms = (monotonic_sec() - t0) * 1000.0;
    return pd;
}

static void free_fftw_plan_data(FftwPlanData *pd) {
    if (!pd) return;
    if (pd->plan_2d_r2c) fftw_destroy_plan(pd->plan_2d_r2c);
    if (pd->plan_2d_c2r) fftw_destroy_plan(pd->plan_2d_c2r);
    if (pd->plan_sph_r2c) fftw_destroy_plan(pd->plan_sph_r2c);
    if (pd->plan_sph_c2r) fftw_destroy_plan(pd->plan_sph_c2r);
    if (pd->real_buf) fftw_free(pd->real_buf);
    if (pd->freq_buf) fftw_free(pd->freq_buf);
    for (int b = 0; b < pd->nblocks; b++) {
        free(pd->blocks[b].lambda);
        free(pd->blocks[b].scale);
    }
    free(pd->azimuth);
    free(pd->north);
    free(pd->south);
    free(pd->diag_sum);
    free(pd->sin2_m);
    free(pd->l_mult);
    free(pd->inv_u_diag);
    free(pd->sup_gamma);
    free(pd);
}

static void fftw_prepare_gamma(FftwPlanData *pd, double gamma) {
    if (pd->kind == LIN_SEPARABLE_2D || pd->kind == LIN_SEPARABLE_BLOCK_2D) {
        double inv_ncell = 1.0 / (double)(pd->nx * pd->ny);
        size_t nf = (size_t)(pd->ny * pd->np_freq);
        for (int b = 0; b < pd->nblocks; b++) {
            const double *lam = pd->blocks[b].lambda;
            double *sc = pd->blocks[b].scale;
            for (size_t k = 0; k < nf; k++) {
                sc[k] = inv_ncell / (1.0 - gamma * lam[k]);
            }
        }
    } else if (pd->kind == LIN_SEPARABLE_SPHERE) {
        int nt = pd->nt;
        int np_freq = pd->np_freq;
        for (int r = 0; r < nt; r++) {
            pd->sup_gamma[r] = -gamma * pd->south[r];
        }
        /* Row 0 */
        double d0_base = pd->diag_sum[0];
        double az0 = pd->azimuth[0];
        for (int m = 0; m < np_freq; m++) {
            double diag = 1.0 - gamma * (d0_base - 4.0 * az0 * pd->sin2_m[m]);
            pd->inv_u_diag[m] = 1.0 / diag;
        }
        /* Rows 1..nt-1 */
        for (int r = 1; r < nt; r++) {
            double sub = -gamma * pd->north[r];
            double sup_prev = pd->sup_gamma[r - 1];
            double dr_base = pd->diag_sum[r];
            double azr = pd->azimuth[r];
            double *lm_row = pd->l_mult + (size_t)r * (size_t)np_freq;
            double *inv_row = pd->inv_u_diag + (size_t)r * (size_t)np_freq;
            const double *inv_prev = pd->inv_u_diag + (size_t)(r - 1) * (size_t)np_freq;
            for (int m = 0; m < np_freq; m++) {
                double lm = sub * inv_prev[m];
                double diag = 1.0 - gamma * (dr_base - 4.0 * azr * pd->sin2_m[m]);
                double u_diag = diag - lm * sup_prev;
                lm_row[m] = lm;
                inv_row[m] = 1.0 / u_diag;
            }
        }
    }
}

static void fftw_apply_solve(FftwPlanData *pd, const double *b_ptr, double *x_ptr) {
    if (pd->kind == LIN_SEPARABLE_2D || pd->kind == LIN_SEPARABLE_BLOCK_2D) {
        int ncell = pd->nx * pd->ny;
        size_t nf = (size_t)(pd->ny * pd->np_freq);
        for (int blk = 0; blk < pd->nblocks; blk++) {
            size_t off = (size_t)blk * (size_t)ncell;
            memcpy(pd->real_buf, b_ptr + off, (size_t)ncell * sizeof(double));
            fftw_execute_dft_r2c(pd->plan_2d_r2c, pd->real_buf, pd->freq_buf);
            const double *sc = pd->blocks[blk].scale;
            fftw_complex *fb = pd->freq_buf;
            for (size_t k = 0; k < nf; k++) {
                double s = sc[k];
                fb[k][0] *= s;
                fb[k][1] *= s;
            }
            fftw_execute_dft_c2r(pd->plan_2d_c2r, pd->freq_buf, pd->real_buf);
            memcpy(x_ptr + off, pd->real_buf, (size_t)ncell * sizeof(double));
        }
    } else if (pd->kind == LIN_SEPARABLE_SPHERE) {
        int nt = pd->nt;
        int np = pd->np;
        int np_freq = pd->np_freq;
        double inv_np = 1.0 / (double)np;
        memcpy(pd->real_buf, b_ptr, (size_t)(nt * np) * sizeof(double));
        fftw_execute_dft_r2c(pd->plan_sph_r2c, pd->real_buf, pd->freq_buf);

        fftw_complex *fb = pd->freq_buf;
        /* Forward Thomas sweep across latitude rows, unit stride in m */
        for (int m = 0; m < np_freq; m++) {
            fb[m][0] *= inv_np;
            fb[m][1] *= inv_np;
        }
        for (int r = 1; r < nt; r++) {
            const double *lm_row = pd->l_mult + (size_t)r * (size_t)np_freq;
            fftw_complex *cur = fb + (size_t)r * (size_t)np_freq;
            const fftw_complex *prv = fb + (size_t)(r - 1) * (size_t)np_freq;
            for (int m = 0; m < np_freq; m++) {
                double lm = lm_row[m];
                cur[m][0] = cur[m][0] * inv_np - lm * prv[m][0];
                cur[m][1] = cur[m][1] * inv_np - lm * prv[m][1];
            }
        }
        /* Backward Thomas sweep */
        {
            const double *inv_last = pd->inv_u_diag + (size_t)(nt - 1) * (size_t)np_freq;
            fftw_complex *last = fb + (size_t)(nt - 1) * (size_t)np_freq;
            for (int m = 0; m < np_freq; m++) {
                double id = inv_last[m];
                last[m][0] *= id;
                last[m][1] *= id;
            }
        }
        for (int r = nt - 2; r >= 0; r--) {
            double sp = pd->sup_gamma[r];
            const double *inv_row = pd->inv_u_diag + (size_t)r * (size_t)np_freq;
            fftw_complex *cur = fb + (size_t)r * (size_t)np_freq;
            const fftw_complex *nxt = fb + (size_t)(r + 1) * (size_t)np_freq;
            for (int m = 0; m < np_freq; m++) {
                double id = inv_row[m];
                cur[m][0] = (cur[m][0] - sp * nxt[m][0]) * id;
                cur[m][1] = (cur[m][1] - sp * nxt[m][1]) * id;
            }
        }

        fftw_execute_dft_c2r(pd->plan_sph_c2r, pd->freq_buf, pd->real_buf);
        memcpy(x_ptr, pd->real_buf, (size_t)(nt * np) * sizeof(double));
    }
}

typedef struct {
    void *arkode_mem;
    FftwPlanData *pd;
    double current_gamma;
    int has_gamma;
} FftwLinSolContent;

static SUNLinearSolver_Type fftw_ls_gettype(SUNLinearSolver S) {
    (void)S;
    return SUNLINEARSOLVER_MATRIX_EMBEDDED;
}

static SUNLinearSolver_ID fftw_ls_getid(SUNLinearSolver S) {
    (void)S;
    return SUNLINEARSOLVER_CUSTOM;
}

static int fftw_ls_initialize(SUNLinearSolver S) {
    FftwLinSolContent *c = (FftwLinSolContent *)S->content;
    c->has_gamma = 0;
    return SUNLS_SUCCESS;
}

static int fftw_ls_setup(SUNLinearSolver S, SUNMatrix A) {
    (void)A;
    FftwLinSolContent *c = (FftwLinSolContent *)S->content;
    realtype gamma = 0.0;
    if (c->arkode_mem) {
        int flag = ARKStepGetCurrentGamma(c->arkode_mem, &gamma);
        if (flag != ARK_SUCCESS) {
            gamma = 0.0;
        }
    }
    if (!c->has_gamma || (double)gamma != c->current_gamma) {
        fftw_prepare_gamma(c->pd, (double)gamma);
        c->current_gamma = (double)gamma;
        c->has_gamma = 1;
    }
    return SUNLS_SUCCESS;
}

static int fftw_ls_solve(SUNLinearSolver S, SUNMatrix A, N_Vector x, N_Vector b, realtype tol) {
    (void)A;
    (void)tol;
    FftwLinSolContent *c = (FftwLinSolContent *)S->content;
    realtype gamma = 0.0;
    if (c->arkode_mem) {
        if (ARKStepGetCurrentGamma(c->arkode_mem, &gamma) != ARK_SUCCESS) {
            gamma = 0.0;
        }
    }
    if (!c->has_gamma || (double)gamma != c->current_gamma) {
        fftw_prepare_gamma(c->pd, (double)gamma);
        c->current_gamma = (double)gamma;
        c->has_gamma = 1;
    }
    const double *bp = N_VGetArrayPointer_Serial(b);
    double *xp = N_VGetArrayPointer_Serial(x);
    fftw_apply_solve(c->pd, bp, xp);
    return SUNLS_SUCCESS;
}

static int fftw_ls_numiters(SUNLinearSolver S) {
    (void)S;
    return 1;
}

static realtype fftw_ls_resnorm(SUNLinearSolver S) {
    (void)S;
    return 0.0;
}

static sunindextype fftw_ls_lastflag(SUNLinearSolver S) {
    (void)S;
    return SUNLS_SUCCESS;
}

static int fftw_ls_space(SUNLinearSolver S, long int *lenrwLS, long int *leniwLS) {
    (void)S;
    if (lenrwLS) *lenrwLS = 0;
    if (leniwLS) *leniwLS = 0;
    return SUNLS_SUCCESS;
}

static int fftw_ls_free(SUNLinearSolver S) {
    if (!S) return SUNLS_SUCCESS;
    if (S->content) {
        free(S->content);
        S->content = NULL;
    }
    SUNLinSolFreeEmpty(S);
    return SUNLS_SUCCESS;
}

static SUNLinearSolver create_fftw_linsol(void *arkode_mem, FftwPlanData *pd, SUNContext sunctx) {
    SUNLinearSolver S = SUNLinSolNewEmpty(sunctx);
    if (!S) {
        fprintf(stderr, "FATAL: SUNLinSolNewEmpty failed\n");
        exit(2);
    }
    FftwLinSolContent *c = (FftwLinSolContent *)xcalloc(1, sizeof(FftwLinSolContent));
    c->arkode_mem = arkode_mem;
    c->pd = pd;
    S->content = c;
    S->ops->gettype = fftw_ls_gettype;
    S->ops->getid = fftw_ls_getid;
    S->ops->initialize = fftw_ls_initialize;
    S->ops->setup = fftw_ls_setup;
    S->ops->solve = fftw_ls_solve;
    S->ops->numiters = fftw_ls_numiters;
    S->ops->resnorm = fftw_ls_resnorm;
    S->ops->lastflag = fftw_ls_lastflag;
    S->ops->space = fftw_ls_space;
    S->ops->free = fftw_ls_free;
    return S;
}

/* --------------------------------------------------------------------------
 * Quiet SUNDIALS Error Handler & Norms
 * -------------------------------------------------------------------------- */
static void quiet_err_handler(int error_code, const char *module,
                              const char *function, char *msg, void *user_data) {
    (void)error_code;
    (void)module;
    (void)function;
    (void)msg;
    (void)user_data;
}

static double vec_inf_norm(const double *a, int64_t n) {
    double m = 0.0;
    for (int64_t i = 0; i < n; i++) {
        double v = fabs(a[i]);
        if (!isfinite(v)) return INFINITY;
        if (v > m) m = v;
    }
    return m;
}

static double vec_diff_inf_norm(const double *a, const double *b, int64_t n) {
    double m = 0.0;
    for (int64_t i = 0; i < n; i++) {
        double v = fabs(a[i] - b[i]);
        if (!isfinite(v)) return INFINITY;
        if (v > m) m = v;
    }
    return m;
}

static double rel_l2_err_vec(const double *a, const double *b, int64_t n) {
    double diff_sq = 0.0;
    double norm_sq = 0.0;
    for (int64_t i = 0; i < n; i++) {
        double d = a[i] - b[i];
        diff_sq += d * d;
        norm_sq += b[i] * b[i];
    }
    if (!isfinite(diff_sq) || !isfinite(norm_sq)) return INFINITY;
    double norm_b = sqrt(norm_sq);
    double denom = norm_b > 1.0 ? norm_b : 1.0;
    return sqrt(diff_sq) / denom;
}

/* --------------------------------------------------------------------------
 * Arms & Solver Runner
 * -------------------------------------------------------------------------- */
typedef enum {
    BK_FFTW = 0,
    BK_KLU,
    BK_SPGMR
} BackendKind;

typedef struct {
    const char *name;
    BackendKind backend;
    ARKODE_DIRKTableID itable;
    ARKODE_ERKTableID etable;
    const char *table_label;
} ArmSpec;

static const ArmSpec ALL_ARMS[] = {
    { "sundials_ark324_fftw",  BK_FFTW,  ARKODE_ARK324L2SA_DIRK_4_2_3, ARKODE_ARK324L2SA_ERK_4_2_3, "ARK324L2SA" },
    { "sundials_ark436_fftw",  BK_FFTW,  ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4, "ARK436L2SA" },
    { "sundials_ark437_fftw",  BK_FFTW,  ARKODE_ARK437L2SA_DIRK_7_3_4, ARKODE_ARK437L2SA_ERK_7_3_4, "ARK437L2SA" },
    { "sundials_ark548_fftw",  BK_FFTW,  ARKODE_ARK548L2SA_DIRK_8_4_5, ARKODE_ARK548L2SA_ERK_8_4_5, "ARK548L2SA" },
    { "sundials_ark436_klu",   BK_KLU,   ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4, "ARK436L2SA" },
    { "sundials_ark548_klu",   BK_KLU,   ARKODE_ARK548L2SA_DIRK_8_4_5, ARKODE_ARK548L2SA_ERK_8_4_5, "ARK548L2SA" },
    { "sundials_ark436_spgmr", BK_SPGMR, ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4, "ARK436L2SA" },
    { "sundials_ark548_spgmr", BK_SPGMR, ARKODE_ARK548L2SA_DIRK_8_4_5, ARKODE_ARK548L2SA_ERK_8_4_5, "ARK548L2SA" },
};
static const int NUM_ARMS = (int)(sizeof(ALL_ARMS) / sizeof(ALL_ARMS[0]));

static int arm_applicable_to_case(const ArmSpec *arm, const CaseCtx *ctx) {
    if (arm->backend == BK_FFTW) {
        return ctx->lin_kind == LIN_SEPARABLE_2D ||
               ctx->lin_kind == LIN_SEPARABLE_BLOCK_2D ||
               ctx->lin_kind == LIN_SEPARABLE_SPHERE;
    }
    if (arm->backend == BK_SPGMR) {
        return ctx->supports_krylov != 0;
    }
    return 1; /* KLU applies to all 10 cases */
}

typedef struct {
    SUNContext sunctx;
    N_Vector y;
    SUNMatrix A;
    SUNLinearSolver LS;
    void *arkode_mem;
    CaseCtx *ctx;
    const ArmSpec *arm;
    double setup_ms;
} ArmRunner;

static ArmRunner *runner_create(CaseCtx *ctx, const ArmSpec *arm, double rtol, double atol) {
    double t0 = monotonic_sec();
    ArmRunner *r = (ArmRunner *)xcalloc(1, sizeof(ArmRunner));
    r->ctx = ctx;
    r->arm = arm;

    if (SUNContext_Create(NULL, &r->sunctx) != 0) {
        fprintf(stderr, "FATAL: SUNContext_Create failed\n");
        exit(2);
    }
    r->y = N_VNew_Serial((sunindextype)ctx->n, r->sunctx);
    if (!r->y) {
        fprintf(stderr, "FATAL: N_VNew_Serial failed\n");
        exit(2);
    }
    memcpy(N_VGetArrayPointer_Serial(r->y), ctx->y0, (size_t)ctx->n * sizeof(double));

    double t_init = ctx->n_eval > 0 && ctx->t_eval[0] == 0.0 ? 0.0 : 0.0;
    r->arkode_mem = ARKStepCreate(fe_dispatch, fi_csc, t_init, r->y, r->sunctx);
    if (!r->arkode_mem) {
        fprintf(stderr, "FATAL: ARKStepCreate failed\n");
        exit(2);
    }

    ARKStepSetErrHandlerFn(r->arkode_mem, quiet_err_handler, NULL);
    ARKStepSetUserData(r->arkode_mem, ctx);
    if (ARKStepSetTableNum(r->arkode_mem, arm->itable, arm->etable) != ARK_SUCCESS) {
        fprintf(stderr, "FATAL: ARKStepSetTableNum failed for %s\n", arm->name);
        exit(2);
    }
    ARKStepSetMaxNumSteps(r->arkode_mem, 50000);
    ARKStepSStolerances(r->arkode_mem, rtol, atol);

    if (arm->backend == BK_FFTW) {
        r->LS = create_fftw_linsol(r->arkode_mem, ctx->fftw, r->sunctx);
        if (ARKStepSetLinearSolver(r->arkode_mem, r->LS, NULL) != ARK_SUCCESS) {
            fprintf(stderr, "FATAL: ARKStepSetLinearSolver (FFTW) failed\n");
            exit(2);
        }
    } else if (arm->backend == BK_KLU) {
        r->A = SUNSparseMatrix((sunindextype)ctx->n, (sunindextype)ctx->n,
                               (sunindextype)ctx->a_nnz, CSC_MAT, r->sunctx);
        if (!r->A) {
            fprintf(stderr, "FATAL: SUNSparseMatrix failed\n");
            exit(2);
        }
        sunindextype *ap = SUNSparseMatrix_IndexPointers(r->A);
        sunindextype *ai = SUNSparseMatrix_IndexValues(r->A);
        for (int64_t i = 0; i <= ctx->n; i++) ap[i] = (sunindextype)ctx->a_col_ptr[i];
        for (int64_t k = 0; k < ctx->a_nnz; k++) ai[k] = (sunindextype)ctx->a_row_idx[k];

        r->LS = SUNLinSol_KLU(r->y, r->A, r->sunctx);
        if (!r->LS) {
            fprintf(stderr, "FATAL: SUNLinSol_KLU failed\n");
            exit(2);
        }
        if (ARKStepSetLinearSolver(r->arkode_mem, r->LS, r->A) != ARK_SUCCESS) {
            fprintf(stderr, "FATAL: ARKStepSetLinearSolver (KLU) failed\n");
            exit(2);
        }
        if (ARKStepSetLinSysFn(r->arkode_mem, linsys_klu) != ARK_SUCCESS) {
            fprintf(stderr, "FATAL: ARKStepSetLinSysFn failed\n");
            exit(2);
        }
    } else {
        r->LS = SUNLinSol_SPGMR(r->y, SUN_PREC_NONE, 30, r->sunctx);
        if (!r->LS) {
            fprintf(stderr, "FATAL: SUNLinSol_SPGMR failed\n");
            exit(2);
        }
        if (ARKStepSetLinearSolver(r->arkode_mem, r->LS, NULL) != ARK_SUCCESS) {
            fprintf(stderr, "FATAL: ARKStepSetLinearSolver (SPGMR) failed\n");
            exit(2);
        }
        if (ARKStepSetJacTimes(r->arkode_mem, NULL, jtimes_L_fn) != ARK_SUCCESS) {
            fprintf(stderr, "FATAL: ARKStepSetJacTimes failed\n");
            exit(2);
        }
    }

    if (ARKStepSetLinear(r->arkode_mem, 0) != ARK_SUCCESS) {
        fprintf(stderr, "FATAL: ARKStepSetLinear failed\n");
        exit(2);
    }

    r->setup_ms = (monotonic_sec() - t0) * 1000.0;
    if (arm->backend == BK_FFTW && ctx->fftw) {
        r->setup_ms += ctx->fftw->setup_ms;
    }
    return r;
}

static void runner_destroy(ArmRunner *r) {
    if (!r) return;
    if (r->arkode_mem) ARKStepFree(&r->arkode_mem);
    if (r->LS) SUNLinSolFree(r->LS);
    if (r->A) SUNMatDestroy(r->A);
    if (r->y) N_VDestroy(r->y);
    if (r->sunctx) SUNContext_Free(&r->sunctx);
    free(r);
}

typedef struct {
    double rtol;
    double atol;
    int success;
    int flag;
    int wall_cap_hit;
    double err_dense_l2;
    double err_endpoint_l2;
    long int nsteps;
    long int nacc;
    long int netfails;
    long int nfe;
    long int nfi;
    long int nlinsetups;
    long int nniters;
    long int nliters;
    long int njvevals;
    double wall_ms;
} SolveResult;

static SolveResult runner_run_once(ArmRunner *r, double rtol, double atol,
                                   double *traj_out, int audit_alloc,
                                   uint64_t *alloc_calls_out, uint64_t *alloc_bytes_out) {
    CaseCtx *ctx = r->ctx;
    SolveResult res;
    memset(&res, 0, sizeof(res));
    res.rtol = rtol;
    res.atol = atol;
    res.err_dense_l2 = INFINITY;
    res.err_endpoint_l2 = INFINITY;

    memcpy(N_VGetArrayPointer_Serial(r->y), ctx->y0, (size_t)ctx->n * sizeof(double));
    ARKStepReInit(r->arkode_mem, fe_dispatch, fi_csc, 0.0, r->y);
    ARKStepSStolerances(r->arkode_mem, rtol, atol);

    ctx->wall_cap_s = SOLVE_WALL_CAP_S;
    ctx->wall_cap_hit = 0;
    ctx->fe_calls = 0;
    ctx->fi_calls = 0;

    if (audit_alloc && g_alloc_preload_ok) {
        g_alloc_reset();
        g_alloc_set_active(1);
    }

    double t_start = monotonic_sec();
    ctx->solve_start_s = t_start;

    int ok = 1;
    int last_flag = ARK_SUCCESS;
    for (int k = 0; k < ctx->n_eval; k++) {
        double tk = ctx->t_eval[k];
        if (k == 0 && tk == 0.0) {
            if (traj_out) {
                memcpy(traj_out, ctx->y0, (size_t)ctx->n * sizeof(double));
            }
            continue;
        }
        realtype tret = 0.0;
        int flag = ARKStepEvolve(r->arkode_mem, tk, r->y, &tret, ARK_NORMAL);
        if (flag < 0) {
            ok = 0;
            last_flag = flag;
            break;
        }
        const double *yp = N_VGetArrayPointer_Serial(r->y);
        for (int64_t i = 0; i < ctx->n; i++) {
            if (!isfinite(yp[i])) {
                ok = 0;
                last_flag = -99;
                break;
            }
        }
        if (!ok) break;
        if (traj_out) {
            memcpy(traj_out + (size_t)k * (size_t)ctx->n, yp, (size_t)ctx->n * sizeof(double));
        }
    }

    double t_end = monotonic_sec();

    if (audit_alloc && g_alloc_preload_ok) {
        g_alloc_set_active(0);
        if (alloc_calls_out) *alloc_calls_out = g_alloc_get_calls();
        if (alloc_bytes_out) *alloc_bytes_out = g_alloc_get_bytes();
    }

    res.wall_ms = (t_end - t_start) * 1000.0;
    res.success = ok;
    res.flag = last_flag;
    res.wall_cap_hit = ctx->wall_cap_hit;

    ARKStepGetNumSteps(r->arkode_mem, &res.nsteps);
    ARKStepGetNumAccSteps(r->arkode_mem, &res.nacc);
    ARKStepGetNumErrTestFails(r->arkode_mem, &res.netfails);
    ARKStepGetNumRhsEvals(r->arkode_mem, &res.nfe, &res.nfi);
    ARKStepGetNumLinSolvSetups(r->arkode_mem, &res.nlinsetups);
    ARKStepGetNumNonlinSolvIters(r->arkode_mem, &res.nniters);
    ARKStepGetNumLinIters(r->arkode_mem, &res.nliters);
    ARKStepGetNumJtimesEvals(r->arkode_mem, &res.njvevals);

    if (ok && traj_out && ctx->y_ref) {
        if (ctx->y_ref_count == ctx->n_eval) {
            double max_e = 0.0;
            for (int k = 0; k < ctx->n_eval; k++) {
                double e = rel_l2_err_vec(
                    traj_out + (size_t)k * (size_t)ctx->n,
                    ctx->y_ref + (size_t)k * (size_t)ctx->n,
                    ctx->n);
                if (e > max_e) max_e = e;
            }
            res.err_dense_l2 = max_e;
            res.err_endpoint_l2 = rel_l2_err_vec(
                traj_out + (size_t)(ctx->n_eval - 1) * (size_t)ctx->n,
                ctx->y_ref + (size_t)(ctx->n_eval - 1) * (size_t)ctx->n,
                ctx->n);
        } else if (ctx->y_ref_count >= 1) {
            double e = rel_l2_err_vec(
                traj_out + (size_t)(ctx->n_eval - 1) * (size_t)ctx->n,
                ctx->y_ref,
                ctx->n);
            res.err_endpoint_l2 = e;
            res.err_dense_l2 = e;
        }
    }

    return res;
}

/* --------------------------------------------------------------------------
 * Fixture Loading & Self-Verification
 * -------------------------------------------------------------------------- */
static void load_case_fixtures(CaseCtx *ctx, const char *fixtures_dir) {
    char path[1024];
    size_t bytes = 0;

    snprintf(path, sizeof(path), "%s/%s_y0.f64", fixtures_dir, ctx->id);
    ctx->y0 = (double *)read_binary_file(path, &bytes);
    if (ctx->n <= 0) {
        ctx->n = (int64_t)(bytes / sizeof(double));
    } else if ((int64_t)(bytes / sizeof(double)) != ctx->n) {
        fprintf(stderr, "FATAL: %s length mismatch (%zu vs %lld)\n",
                path, bytes / sizeof(double), (long long)ctx->n);
        exit(2);
    }

    snprintf(path, sizeof(path), "%s/%s_l_y0.f64", fixtures_dir, ctx->id);
    ctx->l_y0 = (double *)read_binary_file(path, &bytes);
    if ((int64_t)(bytes / sizeof(double)) != ctx->n) {
        fprintf(stderr, "FATAL: %s length mismatch\n", path);
        exit(2);
    }

    snprintf(path, sizeof(path), "%s/%s_n_y0.f64", fixtures_dir, ctx->id);
    ctx->n_y0 = (double *)read_binary_file(path, &bytes);
    if ((int64_t)(bytes / sizeof(double)) != ctx->n) {
        fprintf(stderr, "FATAL: %s length mismatch\n", path);
        exit(2);
    }

    snprintf(path, sizeof(path), "%s/%s_y_ref.f64", fixtures_dir, ctx->id);
    ctx->y_ref = (double *)read_binary_file(path, &bytes);
    size_t num_doubles = bytes / sizeof(double);
    if (num_doubles == (size_t)ctx->n_eval * (size_t)ctx->n) {
        ctx->y_ref_count = ctx->n_eval;
    } else if (num_doubles == (size_t)ctx->n) {
        ctx->y_ref_count = 1;
    } else {
        fprintf(stderr, "FATAL: %s unexpected element count %zu (n=%lld, n_eval=%d)\n",
                path, num_doubles, (long long)ctx->n, ctx->n_eval);
        exit(2);
    }

    snprintf(path, sizeof(path), "%s/%s_col_ptr.i64", fixtures_dir, ctx->id);
    ctx->col_ptr = (int64_t *)read_binary_file(path, &bytes);
    if ((int64_t)(bytes / sizeof(int64_t)) != ctx->n + 1) {
        fprintf(stderr, "FATAL: %s length mismatch\n", path);
        exit(2);
    }
    ctx->nnz = ctx->col_ptr[ctx->n];

    snprintf(path, sizeof(path), "%s/%s_row_idx.i64", fixtures_dir, ctx->id);
    ctx->row_idx = (int64_t *)read_binary_file(path, &bytes);
    if ((int64_t)(bytes / sizeof(int64_t)) != ctx->nnz) {
        fprintf(stderr, "FATAL: %s length mismatch\n", path);
        exit(2);
    }

    snprintf(path, sizeof(path), "%s/%s_values.f64", fixtures_dir, ctx->id);
    ctx->values = (double *)read_binary_file(path, &bytes);
    if ((int64_t)(bytes / sizeof(double)) != ctx->nnz) {
        fprintf(stderr, "FATAL: %s length mismatch\n", path);
        exit(2);
    }

    snprintf(path, sizeof(path), "%s/%s_extra.f64", fixtures_dir, ctx->id);
    if (file_exists_and_size(path, &bytes) && bytes > 0) {
        ctx->extra = (double *)read_binary_file(path, &bytes);
        ctx->extra_len = bytes / sizeof(double);
    }

    build_augmented_A_csc(ctx);
    ctx->fftw = build_fftw_plan_data(ctx);
}

static void free_case(CaseCtx *ctx) {
    free(ctx->id);
    free(ctx->y0);
    free(ctx->l_y0);
    free(ctx->n_y0);
    free(ctx->y_ref);
    free(ctx->col_ptr);
    free(ctx->row_idx);
    free(ctx->values);
    free(ctx->extra);
    free(ctx->a_col_ptr);
    free(ctx->a_row_idx);
    free(ctx->a_l_values);
    free(ctx->a_diag_pos);
    free_fftw_plan_data(ctx->fftw);
}

typedef struct {
    int passed;
    double max_l_parity_err;
    double max_n_parity_err;
    double max_fftw_op_err;
    double fftw_vs_klu_imex3_diff;
    double fftw_vs_klu_imex4_diff;
    uint64_t pos_ctrl_calls;
    uint64_t pos_ctrl_bytes;
    uint64_t fftw_cb_alloc_calls;
} VerifyReport;

static VerifyReport run_parity_and_verify(CaseCtx *cases, int ncases, int full_verify) {
    VerifyReport rep;
    memset(&rep, 0, sizeof(rep));
    rep.passed = 1;
    rep.fftw_vs_klu_imex3_diff = -1.0;
    rep.fftw_vs_klu_imex4_diff = -1.0;

    if (g_alloc_preload_ok) {
        g_alloc_reset();
        g_alloc_set_active(1);
        void *p = malloc(64);
        __asm__ volatile("" : "+r"(p) : : "memory");
        if (p) {
            ((volatile unsigned char *)p)[0] = 0x5a;
        }
        free(p);
        g_alloc_set_active(0);
        rep.pos_ctrl_calls = g_alloc_get_calls();
        rep.pos_ctrl_bytes = g_alloc_get_bytes();
        if (rep.pos_ctrl_calls < 1) {
            fprintf(stderr, "SELF-VERIFY FAIL: malloc positive control got calls=%llu (expected >= 1)\n",
                    (unsigned long long)rep.pos_ctrl_calls);
            rep.passed = 0;
        }
    }

    for (int i = 0; i < ncases; i++) {
        CaseCtx *ctx = &cases[i];
        int64_t n = ctx->n;
        double *tmp = (double *)xmalloc((size_t)n * sizeof(double));
        double *tmp2 = (double *)xmalloc((size_t)n * sizeof(double));

        /* 1. L_csc * y0 parity */
        apply_L_csc_raw(ctx, ctx->y0, tmp);
        double l_norm = vec_inf_norm(ctx->l_y0, n);
        double l_diff = vec_diff_inf_norm(tmp, ctx->l_y0, n);
        double l_rel = l_diff / (1.0 + l_norm);
        if (l_rel > rep.max_l_parity_err) rep.max_l_parity_err = l_rel;
        if (!(l_diff <= 1.0e-11 * (1.0 + l_norm))) {
            fprintf(stderr, "PARITY FAIL [%s]: ||L_csc*y0 - l_y0||_inf = %.3e (limit %.3e)\n",
                    ctx->id, l_diff, 1.0e-11 * (1.0 + l_norm));
            rep.passed = 0;
        }

        /* 2. N(0, y0) parity */
        eval_nonlinear_raw(ctx, 0.0, ctx->y0, tmp);
        double n_norm = vec_inf_norm(ctx->n_y0, n);
        double n_diff = vec_diff_inf_norm(tmp, ctx->n_y0, n);
        double n_rel = n_diff / (1.0 + n_norm);
        if (n_rel > rep.max_n_parity_err) rep.max_n_parity_err = n_rel;
        if (!(n_diff <= 1.0e-12 * (1.0 + n_norm))) {
            fprintf(stderr, "PARITY FAIL [%s]: ||N(0,y0) - n_y0||_inf = %.3e (limit %.3e)\n",
                    ctx->id, n_diff, 1.0e-12 * (1.0 + n_norm));
            rep.passed = 0;
        }

        /* 3. FFTW operator inversion parity vs (I - gamma * L_csc) */
        if (ctx->fftw) {
            double gamma = 0.0137;
            if (g_alloc_preload_ok) {
                g_alloc_reset();
                g_alloc_set_active(1);
            }
            fftw_prepare_gamma(ctx->fftw, gamma);
            fftw_apply_solve(ctx->fftw, ctx->y0, tmp);
            if (g_alloc_preload_ok) {
                g_alloc_set_active(0);
                uint64_t fc = g_alloc_get_calls();
                rep.fftw_cb_alloc_calls += fc;
                if (fc != 0) {
                    fprintf(stderr, "ALLOC FAIL [%s]: FFTW solve allocated %llu times!\n",
                            ctx->id, (unsigned long long)fc);
                    rep.passed = 0;
                }
            }
            apply_L_csc_raw(ctx, tmp, tmp2);
            for (int64_t k = 0; k < n; k++) {
                tmp2[k] = tmp[k] - gamma * tmp2[k];
            }
            double b_norm = vec_inf_norm(ctx->y0, n);
            double op_diff = vec_diff_inf_norm(tmp2, ctx->y0, n);
            double op_rel = op_diff / (1.0 + b_norm);
            if (op_rel > rep.max_fftw_op_err) rep.max_fftw_op_err = op_rel;
            if (!(op_diff <= 1.0e-11 * (1.0 + b_norm))) {
                fprintf(stderr, "PARITY FAIL [%s]: ||(I - g*L_csc)*solve_fftw(y0) - y0||_inf = %.3e\n",
                        ctx->id, op_diff);
                rep.passed = 0;
            }
        }

        free(tmp);
        free(tmp2);
    }

    if (full_verify) {
        const ArmSpec *arm_fftw = &ALL_ARMS[1]; /* sundials_ark436_fftw */
        const ArmSpec *arm_klu  = &ALL_ARMS[4]; /* sundials_ark436_klu */
        const char *verify_ids[2] = { "IMEX-3", "IMEX-4" };
        for (int vi = 0; vi < 2; vi++) {
            CaseCtx *ctx = NULL;
            for (int i = 0; i < ncases; i++) {
                if (strcmp(cases[i].id, verify_ids[vi]) == 0) {
                    ctx = &cases[i];
                    break;
                }
            }
            if (!ctx) continue;
            size_t tbytes = (size_t)ctx->n_eval * (size_t)ctx->n * sizeof(double);
            double *traj_f = (double *)xmalloc(tbytes);
            double *traj_k = (double *)xmalloc(tbytes);
            ArmRunner *rf = runner_create(ctx, arm_fftw, 1.0e-8, 1.0e-10);
            ArmRunner *rk = runner_create(ctx, arm_klu, 1.0e-8, 1.0e-10);
            SolveResult res_f = runner_run_once(rf, 1.0e-8, 1.0e-10, traj_f, 0, NULL, NULL);
            SolveResult res_k = runner_run_once(rk, 1.0e-8, 1.0e-10, traj_k, 0, NULL, NULL);
            double max_diff = INFINITY;
            if (res_f.success && res_k.success) {
                max_diff = 0.0;
                for (int k = 0; k < ctx->n_eval; k++) {
                    double d = rel_l2_err_vec(
                        traj_f + (size_t)k * (size_t)ctx->n,
                        traj_k + (size_t)k * (size_t)ctx->n,
                        ctx->n);
                    if (d > max_diff) max_diff = d;
                }
            }
            if (vi == 0) rep.fftw_vs_klu_imex3_diff = max_diff;
            else rep.fftw_vs_klu_imex4_diff = max_diff;

            if (!res_f.success || !res_k.success || !(max_diff < 1.0e-9)) {
                fprintf(stderr, "SELF-VERIFY FAIL [%s]: FFTW vs KLU max_rel_l2_diff = %.3e (f_ok=%d k_ok=%d)\n",
                        ctx->id, max_diff, res_f.success, res_k.success);
                rep.passed = 0;
            }
            runner_destroy(rf);
            runner_destroy(rk);
            free(traj_f);
            free(traj_k);
        }
    }

    return rep;
}

/* --------------------------------------------------------------------------
 * Benchmark Sweep + Frontier Paired Timing + JSON Serialization
 * -------------------------------------------------------------------------- */
static const double RTOL_LADDER[] = {
    1.0e-2, 3.0e-3, 1.0e-3, 3.0e-4, 1.0e-4, 3.0e-5, 1.0e-5,
    3.0e-6, 1.0e-6, 3.0e-7, 1.0e-7, 3.0e-8, 1.0e-8, 1.0e-9
};
static const int NUM_RTOLS = (int)(sizeof(RTOL_LADDER) / sizeof(RTOL_LADDER[0]));

typedef struct {
    int applicable;
    double setup_ms;
    int has_alloc;
    uint64_t hot_alloc_calls;
    uint64_t hot_alloc_bytes;
    int n_sweep;
    SolveResult sweep[16];

    /* Per-target frontier winner index into sweep (-1 if unmatched) */
    int dense_win_idx[MAX_TARGETS];
    int endpoint_win_idx[MAX_TARGETS];

    /* Timing results per target */
    double dense_median_ms[MAX_TARGETS];
    double dense_min_ms[MAX_TARGETS];
    double dense_samples[MAX_TARGETS][BENCH_BLOCKS];
    int dense_sample_count[MAX_TARGETS];

    double ep_median_ms[MAX_TARGETS];
    double ep_min_ms[MAX_TARGETS];
    double ep_samples[MAX_TARGETS][BENCH_BLOCKS];
    int ep_sample_count[MAX_TARGETS];
} ArmCaseResult;

static void write_frontier_entry_json(FILE *fp, const ArmCaseResult *ar, int t_idx, int is_endpoint) {
    int win_idx = is_endpoint ? ar->endpoint_win_idx[t_idx] : ar->dense_win_idx[t_idx];
    if (win_idx < 0) {
        double best_err = INFINITY;
        for (int s = 0; s < ar->n_sweep; s++) {
            if (ar->sweep[s].success) {
                double e = is_endpoint ? ar->sweep[s].err_endpoint_l2 : ar->sweep[s].err_dense_l2;
                if (e < best_err) best_err = e;
            }
        }
        fprintf(fp, "{\"status\": \"unmatched\", ");
        if (isfinite(best_err)) {
            fprintf(fp, "\"best_err\": %.12e", best_err);
        } else {
            fprintf(fp, "\"best_err\": null");
        }
        fprintf(fp, "}");
        return;
    }

    const SolveResult *sr = &ar->sweep[win_idx];
    double med = is_endpoint ? ar->ep_median_ms[t_idx] : ar->dense_median_ms[t_idx];
    double mn = is_endpoint ? ar->ep_min_ms[t_idx] : ar->dense_min_ms[t_idx];
    int sc = is_endpoint ? ar->ep_sample_count[t_idx] : ar->dense_sample_count[t_idx];
    const double *samp = is_endpoint ? ar->ep_samples[t_idx] : ar->dense_samples[t_idx];

    fprintf(fp, "{");
    fprintf(fp, "\"status\": \"matched\", ");
    fprintf(fp, "\"rtol\": %.6e, \"atol\": %.6e, ", sr->rtol, sr->atol);
    fprintf(fp, "\"err_dense_l2\": %.12e, \"err_endpoint_l2\": %.12e, ",
            sr->err_dense_l2, sr->err_endpoint_l2);
    fprintf(fp, "\"setup_ms\": %.6f, ", ar->setup_ms);
    if (isfinite(med)) {
        fprintf(fp, "\"median_wall_ms\": %.6f, \"min_wall_ms\": %.6f, ", med, mn);
    } else {
        fprintf(fp, "\"median_wall_ms\": null, \"min_wall_ms\": null, ");
    }
    fprintf(fp, "\"wall_ms_samples\": [");
    for (int b = 0; b < sc; b++) {
        fprintf(fp, "%s%.6f", b ? ", " : "", samp[b]);
    }
    fprintf(fp, "], ");
    fprintf(fp, "\"nsteps\": %ld, \"nacc\": %ld, \"netfails\": %ld, "
                "\"nfe\": %ld, \"nfi\": %ld, \"nlinsetups\": %ld, "
                "\"nniters\": %ld, \"nliters\": %ld, \"njvevals\": %ld, ",
            sr->nsteps, sr->nacc, sr->netfails,
            sr->nfe, sr->nfi, sr->nlinsetups,
            sr->nniters, sr->nliters, sr->njvevals);
    if (ar->has_alloc) {
        fprintf(fp, "\"hot_loop_alloc_calls\": %llu, \"hot_loop_alloc_bytes\": %llu",
                (unsigned long long)ar->hot_alloc_calls,
                (unsigned long long)ar->hot_alloc_bytes);
    } else {
        fprintf(fp, "\"hot_loop_alloc_calls\": null, \"hot_loop_alloc_bytes\": null");
    }
    fprintf(fp, "}");
}

static void run_paired_timing(CaseCtx *ctx, ArmCaseResult *arm_res, int ntargets,
                              int is_endpoint) {
    int eff_ntargets = (strcmp(ctx->id, "ADV-3") == 0) ? ntargets : (ntargets > 3 ? 3 : ntargets);
    for (int ti = 0; ti < eff_ntargets; ti++) {
        int active_arms[16];
        int active_win[16];
        int k = 0;
        int all_same_as_dense = is_endpoint;
        double max_win_ms = 0.0;

        for (int ai = 0; ai < NUM_ARMS; ai++) {
            ArmCaseResult *ar = &arm_res[ai];
            if (!ar->applicable) continue;
            int w = is_endpoint ? ar->endpoint_win_idx[ti] : ar->dense_win_idx[ti];
            if (w >= 0) {
                active_arms[k] = ai;
                active_win[k] = w;
                k++;
                if (ar->sweep[w].wall_ms > max_win_ms) {
                    max_win_ms = ar->sweep[w].wall_ms;
                }
                if (is_endpoint && ar->dense_win_idx[ti] != w) {
                    all_same_as_dense = 0;
                }
            }
        }
        if (k == 0) continue;

        if (is_endpoint && all_same_as_dense) {
            for (int m = 0; m < k; m++) {
                ArmCaseResult *ar = &arm_res[active_arms[m]];
                ar->ep_median_ms[ti] = ar->dense_median_ms[ti];
                ar->ep_min_ms[ti] = ar->dense_min_ms[ti];
                ar->ep_sample_count[ti] = ar->dense_sample_count[ti];
                memcpy(ar->ep_samples[ti], ar->dense_samples[ti],
                       (size_t)ar->dense_sample_count[ti] * sizeof(double));
            }
            continue;
        }

        ArmRunner *runners[16];
        double rtol_arr[16], atol_arr[16];
        double samples[16][BENCH_BLOCKS];
        int sample_counts[16];
        memset(sample_counts, 0, sizeof(sample_counts));

        for (int m = 0; m < k; m++) {
            int ai = active_arms[m];
            const SolveResult *sr = &arm_res[ai].sweep[active_win[m]];
            rtol_arr[m] = sr->rtol;
            atol_arr[m] = sr->atol;
            runners[m] = runner_create(ctx, &ALL_ARMS[ai], sr->rtol, sr->atol);
        }

        int n_warmups = (max_win_ms >= 300.0) ? 1 : BENCH_WARMUPS;
        int n_blocks  = (max_win_ms >= 300.0) ? 3 : BENCH_BLOCKS;

        for (int w = 0; w < n_warmups; w++) {
            for (int m = 0; m < k; m++) {
                (void)runner_run_once(runners[m], rtol_arr[m], atol_arr[m], NULL, 0, NULL, NULL);
            }
        }

        for (int b = 0; b < n_blocks; b++) {
            for (int off = 0; off < k; off++) {
                int m = (b + off) % k;
                SolveResult tr = runner_run_once(runners[m], rtol_arr[m], atol_arr[m],
                                                 NULL, 0, NULL, NULL);
                if (tr.success) {
                    samples[m][sample_counts[m]++] = tr.wall_ms;
                }
            }
        }

        for (int m = 0; m < k; m++) {
            ArmCaseResult *ar = &arm_res[active_arms[m]];
            int sc = sample_counts[m];
            double med = median_double(samples[m], sc);
            double mn = min_double(samples[m], sc);
            if (is_endpoint) {
                ar->ep_median_ms[ti] = med;
                ar->ep_min_ms[ti] = mn;
                ar->ep_sample_count[ti] = sc;
                memcpy(ar->ep_samples[ti], samples[m], (size_t)sc * sizeof(double));
            } else {
                ar->dense_median_ms[ti] = med;
                ar->dense_min_ms[ti] = mn;
                ar->dense_sample_count[ti] = sc;
                memcpy(ar->dense_samples[ti], samples[m], (size_t)sc * sizeof(double));
            }
            runner_destroy(runners[m]);
        }
    }
}

/* --------------------------------------------------------------------------
 * Manifest Parsing & Main
 * -------------------------------------------------------------------------- */
static void fill_default_t_eval(CaseCtx *ctx) {
    ctx->n_eval = 12;
    ctx->t_eval[0] = 0.0;
    for (int k = 0; k < 10; k++) {
        ctx->t_eval[k + 1] = ctx->tf * ((double)k + 0.371) / 10.0;
    }
    ctx->t_eval[11] = ctx->tf;
}

static void print_usage(const char *prog) {
    fprintf(stderr,
            "Usage: %s --fixtures <dir> [--out <json>] [--alloc-audit] [--self-verify]\n",
            prog);
}

int main(int argc, char **argv) {
    const char *fixtures_dir = NULL;
    const char *out_path = NULL;
    int alloc_audit = 0;
    int self_verify = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--fixtures") == 0 && i + 1 < argc) {
            fixtures_dir = argv[++i];
        } else if (strcmp(argv[i], "--out") == 0 && i + 1 < argc) {
            out_path = argv[++i];
        } else if (strcmp(argv[i], "--alloc-audit") == 0) {
            alloc_audit = 1;
        } else if (strcmp(argv[i], "--self-verify") == 0) {
            self_verify = 1;
        } else if (strcmp(argv[i], "-h") == 0 || strcmp(argv[i], "--help") == 0) {
            print_usage(argv[0]);
            return 0;
        } else {
            fprintf(stderr, "Unknown argument: %s\n", argv[i]);
            print_usage(argv[0]);
            return 2;
        }
    }

    if (!fixtures_dir) {
        print_usage(argv[0]);
        return 2;
    }
    if (!self_verify && !out_path) {
        fprintf(stderr, "ERROR: --out <json> is required unless --self-verify is used\n");
        return 2;
    }

    init_alloc_counter_syms();

    char manifest_path[1024];
    snprintf(manifest_path, sizeof(manifest_path), "%s/manifest.json", fixtures_dir);
    char *manifest_txt = read_text_file(manifest_path);
    const char *cursor = manifest_txt;
    JVal *root = j_parse_val(&cursor);
    if (!root) {
        fprintf(stderr, "FATAL: failed to parse %s\n", manifest_path);
        free(manifest_txt);
        return 2;
    }

    double targets[MAX_TARGETS] = { 1.0e-4, 1.0e-6, 1.0e-8, 1.0e-9 };
    int ntargets = 4;
    const JVal *global_t_eval = NULL;
    const JVal *cases_arr = NULL;

    if (root->type == J_ARR) {
        cases_arr = root;
    } else if (root->type == J_OBJ) {
        cases_arr = j_get(root, "cases");
        global_t_eval = j_get(root, "t_eval");
        const JVal *targs = j_get(root, "targets");
        if (targs && targs->type == J_ARR && targs->u.arr.len > 0 && targs->u.arr.len <= MAX_TARGETS) {
            ntargets = (int)targs->u.arr.len;
            for (int i = 0; i < ntargets; i++) {
                targets[i] = j_f64(targs->u.arr.items[i], targets[i]);
            }
        }
    }

    if (!cases_arr || cases_arr->type != J_ARR || cases_arr->u.arr.len == 0) {
        fprintf(stderr, "FATAL: manifest.json missing non-empty cases array\n");
        j_free(root);
        free(manifest_txt);
        return 2;
    }

    int ncases = (int)cases_arr->u.arr.len;
    CaseCtx *cases = (CaseCtx *)xcalloc((size_t)ncases, sizeof(CaseCtx));

    for (int i = 0; i < ncases; i++) {
        const JVal *co = cases_arr->u.arr.items[i];
        const char *id_str = j_str(j_get(co, "id"));
        if (!id_str) id_str = j_str(j_get(co, "case_id"));
        if (!id_str) {
            fprintf(stderr, "FATAL: case[%d] missing id\n", i);
            return 2;
        }
        CaseCtx *ctx = &cases[i];
        ctx->id = xstrdup(id_str);
        ctx->case_kind = parse_case_kind(ctx->id);
        ctx->n = j_i64(j_get(co, "n"), 0);
        ctx->tf = j_f64(j_get(co, "tf"), 0.5);

        const char *lk_str = j_str(j_get(co, "linear_kind"));
        if (!lk_str) lk_str = j_str(j_get(co, "kind"));
        if (!lk_str) lk_str = j_str(j_get(co, "operator_kind"));
        ctx->lin_kind = parse_linear_kind(lk_str, ctx->case_kind);

        ctx->autonomous = j_bool(j_get(co, "autonomous"), default_autonomous(ctx->case_kind));
        ctx->supports_krylov = j_bool(j_get(co, "supports_krylov_track"),
                                      default_supports_krylov(ctx->case_kind));

        ctx->hint_nx = (int)j_i64(j_get(co, "nx"), 0);
        ctx->hint_ny = (int)j_i64(j_get(co, "ny"), 0);
        ctx->hint_nt = (int)j_i64(j_get(co, "nt"), 0);
        ctx->hint_np = (int)j_i64(j_get(co, "np"), 0);
        const JVal *grid_arr = j_get(co, "grid");
        if (!grid_arr) grid_arr = j_get(co, "shape");
        if (grid_arr && grid_arr->type == J_ARR && grid_arr->u.arr.len >= 2) {
            int g0 = (int)j_i64(grid_arr->u.arr.items[0], 0);
            int g1 = (int)j_i64(grid_arr->u.arr.items[1], 0);
            if (ctx->lin_kind == LIN_SEPARABLE_SPHERE) {
                if (ctx->hint_nt == 0) ctx->hint_nt = g0;
                if (ctx->hint_np == 0) ctx->hint_np = g1;
            } else {
                if (ctx->hint_nx == 0) ctx->hint_nx = g0;
                if (ctx->hint_ny == 0) ctx->hint_ny = g1;
            }
        }

        const JVal *te_arr = j_get(co, "t_eval");
        if (!te_arr) te_arr = global_t_eval;
        if (te_arr && te_arr->type == J_ARR && te_arr->u.arr.len > 0 && te_arr->u.arr.len <= MAX_EVAL_TIMES) {
            ctx->n_eval = (int)te_arr->u.arr.len;
            for (int k = 0; k < ctx->n_eval; k++) {
                ctx->t_eval[k] = j_f64(te_arr->u.arr.items[k], 0.0);
            }
            if (j_get(co, "tf") == NULL) {
                ctx->tf = ctx->t_eval[ctx->n_eval - 1];
            }
        } else {
            fill_default_t_eval(ctx);
        }

        load_case_fixtures(ctx, fixtures_dir);
    }

    j_free(root);
    free(manifest_txt);

    /* Run parity + optional full self-verify */
    VerifyReport vrep = run_parity_and_verify(cases, ncases, self_verify);
    if (self_verify) {
        printf("SELF_VERIFY passed=%s l_csc_err=%.3e n_y0_err=%.3e fftw_op_err=%.3e "
               "imex3_fftw_vs_klu=%.3e imex4_fftw_vs_klu=%.3e preload=%d pos_ctrl=(%llu,%llu) fftw_alloc=%llu\n",
               vrep.passed ? "true" : "false",
               vrep.max_l_parity_err, vrep.max_n_parity_err, vrep.max_fftw_op_err,
               vrep.fftw_vs_klu_imex3_diff, vrep.fftw_vs_klu_imex4_diff,
               g_alloc_preload_ok,
               (unsigned long long)vrep.pos_ctrl_calls,
               (unsigned long long)vrep.pos_ctrl_bytes,
               (unsigned long long)vrep.fftw_cb_alloc_calls);
    }
    if (!vrep.passed) {
        for (int i = 0; i < ncases; i++) free_case(&cases[i]);
        free(cases);
        return 1;
    }
    if (!out_path) {
        for (int i = 0; i < ncases; i++) free_case(&cases[i]);
        free(cases);
        return 0;
    }

    FILE *out_fp = fopen(out_path, "w");
    if (!out_fp) {
        fprintf(stderr, "FATAL: cannot open %s for writing: %s\n", out_path, strerror(errno));
        for (int i = 0; i < ncases; i++) free_case(&cases[i]);
        free(cases);
        return 2;
    }

    fprintf(out_fp, "{\n");
    fprintf(out_fp, "  \"schema\": \"vigilode-imex-adversarial-sundials-v1\",\n");
    fprintf(out_fp, "  \"sundials_version\": \"%s\",\n", SUNDIALS_VERSION);
    fprintf(out_fp, "  \"timing_authority\": \"diagnostic_only\",\n");
    fprintf(out_fp, "  \"alloc_audit_enabled\": %s,\n", alloc_audit ? "true" : "false");
    fprintf(out_fp, "  \"alloc_preload_detected\": %s,\n", g_alloc_preload_ok ? "true" : "false");
    if (g_alloc_preload_ok) {
        fprintf(out_fp, "  \"alloc_positive_control\": {\"calls\": %llu, \"bytes\": %llu},\n",
                (unsigned long long)vrep.pos_ctrl_calls,
                (unsigned long long)vrep.pos_ctrl_bytes);
    } else {
        fprintf(out_fp, "  \"alloc_positive_control\": null,\n");
    }
    fprintf(out_fp, "  \"warmups\": %d,\n  \"blocks\": %d,\n", BENCH_WARMUPS, BENCH_BLOCKS);
    fprintf(out_fp, "  \"rtol_ladder\": [");
    for (int i = 0; i < NUM_RTOLS; i++) {
        fprintf(out_fp, "%s%.3e", i ? ", " : "", RTOL_LADDER[i]);
    }
    fprintf(out_fp, "],\n  \"targets\": [");
    for (int i = 0; i < ntargets; i++) {
        fprintf(out_fp, "%s%.3e", i ? ", " : "", targets[i]);
    }
    fprintf(out_fp, "],\n");
    fprintf(out_fp, "  \"self_verify\": {\n");
    fprintf(out_fp, "    \"passed\": %s,\n", vrep.passed ? "true" : "false");
    fprintf(out_fp, "    \"max_l_csc_parity_err\": %.6e,\n", vrep.max_l_parity_err);
    fprintf(out_fp, "    \"max_n_y0_parity_err\": %.6e,\n", vrep.max_n_parity_err);
    fprintf(out_fp, "    \"max_fftw_operator_parity_err\": %.6e,\n", vrep.max_fftw_op_err);
    if (self_verify) {
        fprintf(out_fp, "    \"fftw_vs_klu_imex3_rel_l2_diff\": %.6e,\n", vrep.fftw_vs_klu_imex3_diff);
        fprintf(out_fp, "    \"fftw_vs_klu_imex4_rel_l2_diff\": %.6e\n", vrep.fftw_vs_klu_imex4_diff);
    } else {
        fprintf(out_fp, "    \"fftw_vs_klu_imex3_rel_l2_diff\": null,\n");
        fprintf(out_fp, "    \"fftw_vs_klu_imex4_rel_l2_diff\": null\n");
    }
    fprintf(out_fp, "  },\n");
    fprintf(out_fp, "  \"cases\": [\n");

    for (int ci = 0; ci < ncases; ci++) {
        CaseCtx *ctx = &cases[ci];
        fprintf(stderr, "[sundials_bench] running %s (n=%lld, kind=%s)...\n",
                ctx->id, (long long)ctx->n, linear_kind_str(ctx->lin_kind));

        ArmCaseResult arm_res[16];
        memset(arm_res, 0, sizeof(arm_res));
        double *traj_buf = (double *)xmalloc((size_t)ctx->n_eval * (size_t)ctx->n * sizeof(double));

        for (int ai = 0; ai < NUM_ARMS; ai++) {
            ArmCaseResult *ar = &arm_res[ai];
            for (int ti = 0; ti < ntargets; ti++) {
                ar->dense_win_idx[ti] = -1;
                ar->endpoint_win_idx[ti] = -1;
                ar->dense_median_ms[ti] = NAN;
                ar->dense_min_ms[ti] = NAN;
                ar->ep_median_ms[ti] = NAN;
                ar->ep_min_ms[ti] = NAN;
            }
            if (!arm_applicable_to_case(&ALL_ARMS[ai], ctx)) {
                ar->applicable = 0;
                continue;
            }
            ar->applicable = 1;

            ArmRunner *runner = runner_create(ctx, &ALL_ARMS[ai], RTOL_LADDER[0], 0.01 * RTOL_LADDER[0]);
            ar->setup_ms = runner->setup_ms;

            if (alloc_audit && g_alloc_preload_ok) {
                /* Fast-path allocation-only pass: 1 warmup + 1 LD_PRELOAD audit at rtol=1e-5 */
                (void)runner_run_once(runner, 1.0e-5, 1.0e-7, NULL, 0, NULL, NULL);
                (void)runner_run_once(runner, 1.0e-5, 1.0e-7, NULL, 1,
                                      &ar->hot_alloc_calls, &ar->hot_alloc_bytes);
                ar->has_alloc = 1;
                runner_destroy(runner);
                continue;
            }

            double min_target = (strcmp(ctx->id, "ADV-3") == 0) ? 1.0e-9 : 1.0e-8;
            for (int ri = 0; ri < NUM_RTOLS; ri++) {
                double rtol = RTOL_LADDER[ri];
                double atol = 0.01 * rtol;
                SolveResult sr = runner_run_once(runner, rtol, atol, traj_buf, 0, NULL, NULL);
                ar->sweep[ar->n_sweep++] = sr;
                if (!sr.success) {
                    break;
                }
                if (sr.err_dense_l2 <= min_target && sr.err_endpoint_l2 <= min_target) {
                    break;
                }
            }

            runner_destroy(runner);

            /* Select frontier winners (coarsest rtol <= target) */
            int eff_ntargets = (strcmp(ctx->id, "ADV-3") == 0) ? ntargets : (ntargets > 3 ? 3 : ntargets);
            for (int ti = 0; ti < eff_ntargets; ti++) {
                double tgt = targets[ti];
                for (int s = 0; s < ar->n_sweep; s++) {
                    if (ar->sweep[s].success && ar->sweep[s].err_dense_l2 <= tgt) {
                        ar->dense_win_idx[ti] = s;
                        break;
                    }
                }
                for (int s = 0; s < ar->n_sweep; s++) {
                    if (ar->sweep[s].success && ar->sweep[s].err_endpoint_l2 <= tgt) {
                        ar->endpoint_win_idx[ti] = s;
                        break;
                    }
                }
            }
        }

        free(traj_buf);

        /* Paired timing for dense winners and endpoint winners (skip in --alloc-audit mode) */
        if (!alloc_audit) {
            run_paired_timing(ctx, arm_res, ntargets, 0);
            run_paired_timing(ctx, arm_res, ntargets, 1);
        }

        fprintf(out_fp, "    {\n");
        fprintf(out_fp, "      \"case_id\": \"%s\",\n", ctx->id);
        fprintf(out_fp, "      \"n\": %lld,\n", (long long)ctx->n);
        fprintf(out_fp, "      \"nnz\": %lld,\n", (long long)ctx->nnz);
        fprintf(out_fp, "      \"tf\": %.12g,\n", ctx->tf);
        fprintf(out_fp, "      \"linear_kind\": \"%s\",\n", linear_kind_str(ctx->lin_kind));
        fprintf(out_fp, "      \"supports_krylov_track\": %s,\n", ctx->supports_krylov ? "true" : "false");
        fprintf(out_fp, "      \"arms\": {\n");

        int first_arm = 1;
        for (int ai = 0; ai < NUM_ARMS; ai++) {
            const ArmCaseResult *ar = &arm_res[ai];
            if (!ar->applicable) continue;
            if (!first_arm) fprintf(out_fp, ",\n");
            first_arm = 0;

            const char *bk_str = ALL_ARMS[ai].backend == BK_FFTW ? "fftw" :
                                 (ALL_ARMS[ai].backend == BK_KLU ? "klu" : "spgmr");
            fprintf(out_fp, "        \"%s\": {\n", ALL_ARMS[ai].name);
            fprintf(out_fp, "          \"backend\": \"%s\",\n", bk_str);
            fprintf(out_fp, "          \"table\": \"%s\",\n", ALL_ARMS[ai].table_label);
            fprintf(out_fp, "          \"setup_ms\": %.6f,\n", ar->setup_ms);
            if (ar->has_alloc) {
                fprintf(out_fp, "          \"hot_loop_alloc_calls\": %llu,\n",
                        (unsigned long long)ar->hot_alloc_calls);
                fprintf(out_fp, "          \"hot_loop_alloc_bytes\": %llu,\n",
                        (unsigned long long)ar->hot_alloc_bytes);
            } else {
                fprintf(out_fp, "          \"hot_loop_alloc_calls\": null,\n");
                fprintf(out_fp, "          \"hot_loop_alloc_bytes\": null,\n");
            }

            fprintf(out_fp, "          \"sweep\": [\n");
            for (int s = 0; s < ar->n_sweep; s++) {
                const SolveResult *sr = &ar->sweep[s];
                const char *st = sr->success ? "success" : (sr->wall_cap_hit ? "timeout" : "failed");
                fprintf(out_fp, "            {\"rtol\": %.6e, \"atol\": %.6e, \"status\": \"%s\", \"flag\": %d, ",
                        sr->rtol, sr->atol, st, sr->flag);
                if (isfinite(sr->err_dense_l2)) fprintf(out_fp, "\"err_dense_l2\": %.12e, ", sr->err_dense_l2);
                else fprintf(out_fp, "\"err_dense_l2\": null, ");
                if (isfinite(sr->err_endpoint_l2)) fprintf(out_fp, "\"err_endpoint_l2\": %.12e, ", sr->err_endpoint_l2);
                else fprintf(out_fp, "\"err_endpoint_l2\": null, ");
                fprintf(out_fp, "\"nsteps\": %ld, \"nacc\": %ld, \"netfails\": %ld, "
                                "\"nfe\": %ld, \"nfi\": %ld, \"nlinsetups\": %ld, "
                                "\"nniters\": %ld, \"nliters\": %ld, \"njvevals\": %ld, "
                                "\"wall_ms\": %.6f}%s\n",
                        sr->nsteps, sr->nacc, sr->netfails,
                        sr->nfe, sr->nfi, sr->nlinsetups,
                        sr->nniters, sr->nliters, sr->njvevals,
                        sr->wall_ms, (s + 1 < ar->n_sweep) ? "," : "");
            }
            fprintf(out_fp, "          ],\n");

            fprintf(out_fp, "          \"dense_frontier\": {\n");
            for (int ti = 0; ti < ntargets; ti++) {
                fprintf(out_fp, "            \"%.0e\": ", targets[ti]);
                write_frontier_entry_json(out_fp, ar, ti, 0);
                fprintf(out_fp, "%s\n", (ti + 1 < ntargets) ? "," : "");
            }
            fprintf(out_fp, "          },\n");

            fprintf(out_fp, "          \"endpoint_frontier\": {\n");
            for (int ti = 0; ti < ntargets; ti++) {
                fprintf(out_fp, "            \"%.0e\": ", targets[ti]);
                write_frontier_entry_json(out_fp, ar, ti, 1);
                fprintf(out_fp, "%s\n", (ti + 1 < ntargets) ? "," : "");
            }
            fprintf(out_fp, "          }\n");
            fprintf(out_fp, "        }");
        }

        fprintf(out_fp, "\n      }\n");
        fprintf(out_fp, "    }%s\n", (ci + 1 < ncases) ? "," : "");
    }

    fprintf(out_fp, "  ]\n}\n");
    fclose(out_fp);

    for (int i = 0; i < ncases; i++) free_case(&cases[i]);
    free(cases);
    return 0;
}
