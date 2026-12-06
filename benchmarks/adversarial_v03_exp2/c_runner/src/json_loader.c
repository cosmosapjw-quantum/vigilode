#include "bench_common.h"
#include <ctype.h>
#include <errno.h>

/* ---------------- Minimal Zero-Dep Recursive-Descent JSON DOM ---------------- */

typedef enum {
    JV_NULL = 0,
    JV_BOOL,
    JV_NUM,
    JV_STR,
    JV_ARR,
    JV_OBJ
} JValType;

typedef struct JVal JVal;

typedef struct {
    char *key;
    JVal *val;
} JMember;

struct JVal {
    JValType type;
    int bval;
    double nval;
    char *sval;
    JVal **items;
    size_t len;
    size_t cap;
    JMember *members;
};

typedef struct {
    const char *src;
    size_t pos;
    size_t len;
} JParser;

static void jval_free(JVal *v) {
    if (!v) return;
    if (v->type == JV_STR) {
        free(v->sval);
    } else if (v->type == JV_ARR) {
        for (size_t i = 0; i < v->len; i++) jval_free(v->items[i]);
        free(v->items);
    } else if (v->type == JV_OBJ) {
        for (size_t i = 0; i < v->len; i++) {
            free(v->members[i].key);
            jval_free(v->members[i].val);
        }
        free(v->members);
    }
    free(v);
}

static void skip_ws(JParser *p) {
    while (p->pos < p->len) {
        unsigned char ch = (unsigned char)p->src[p->pos];
        if (ch == ' ' || ch == '\t' || ch == '\r' || ch == '\n') p->pos++;
        else break;
    }
}

static char *parse_string_raw(JParser *p) {
    if (p->pos >= p->len || p->src[p->pos] != '"') return NULL;
    p->pos++;
    size_t cap = 64, len = 0;
    char *buf = (char *)xmalloc(cap);
    while (p->pos < p->len) {
        char ch = p->src[p->pos++];
        if (ch == '"') {
            buf[len] = '\0';
            return buf;
        }
        if (ch == '\\') {
            if (p->pos >= p->len) { free(buf); return NULL; }
            char esc = p->src[p->pos++];
            switch (esc) {
                case '"': ch = '"'; break;
                case '\\': ch = '\\'; break;
                case '/': ch = '/'; break;
                case 'b': ch = '\b'; break;
                case 'f': ch = '\f'; break;
                case 'n': ch = '\n'; break;
                case 'r': ch = '\r'; break;
                case 't': ch = '\t'; break;
                case 'u':
                    if (p->pos + 4 <= p->len) p->pos += 4;
                    ch = '?';
                    break;
                default: ch = esc; break;
            }
        }
        if (len + 2 > cap) {
            cap *= 2;
            char *nb = (char *)realloc(buf, cap);
            if (!nb) { free(buf); exit(2); }
            buf = nb;
        }
        buf[len++] = ch;
    }
    free(buf);
    return NULL;
}

static JVal *parse_value(JParser *p);

static JVal *parse_array(JParser *p) {
    p->pos++; /* '[' */
    JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
    v->type = JV_ARR;
    skip_ws(p);
    if (p->pos < p->len && p->src[p->pos] == ']') {
        p->pos++;
        return v;
    }
    while (p->pos < p->len) {
        skip_ws(p);
        JVal *elem = parse_value(p);
        if (!elem) { jval_free(v); return NULL; }
        if (v->len == v->cap) {
            v->cap = v->cap ? v->cap * 2 : 16;
            v->items = (JVal **)realloc(v->items, v->cap * sizeof(JVal *));
            if (!v->items) exit(2);
        }
        v->items[v->len++] = elem;
        skip_ws(p);
        if (p->pos < p->len && p->src[p->pos] == ',') {
            p->pos++;
            continue;
        }
        if (p->pos < p->len && p->src[p->pos] == ']') {
            p->pos++;
            return v;
        }
        jval_free(v);
        return NULL;
    }
    jval_free(v);
    return NULL;
}

static JVal *parse_object(JParser *p) {
    p->pos++; /* '{' */
    JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
    v->type = JV_OBJ;
    skip_ws(p);
    if (p->pos < p->len && p->src[p->pos] == '}') {
        p->pos++;
        return v;
    }
    while (p->pos < p->len) {
        skip_ws(p);
        char *key = parse_string_raw(p);
        if (!key) { jval_free(v); return NULL; }
        skip_ws(p);
        if (p->pos >= p->len || p->src[p->pos] != ':') {
            free(key); jval_free(v); return NULL;
        }
        p->pos++;
        skip_ws(p);
        JVal *val = parse_value(p);
        if (!val) { free(key); jval_free(v); return NULL; }
        if (v->len == v->cap) {
            v->cap = v->cap ? v->cap * 2 : 16;
            v->members = (JMember *)realloc(v->members, v->cap * sizeof(JMember));
            if (!v->members) exit(2);
        }
        v->members[v->len].key = key;
        v->members[v->len].val = val;
        v->len++;
        skip_ws(p);
        if (p->pos < p->len && p->src[p->pos] == ',') {
            p->pos++;
            continue;
        }
        if (p->pos < p->len && p->src[p->pos] == '}') {
            p->pos++;
            return v;
        }
        jval_free(v);
        return NULL;
    }
    jval_free(v);
    return NULL;
}

static JVal *parse_value(JParser *p) {
    skip_ws(p);
    if (p->pos >= p->len) return NULL;
    char ch = p->src[p->pos];
    if (ch == '{') return parse_object(p);
    if (ch == '[') return parse_array(p);
    if (ch == '"') {
        char *s = parse_string_raw(p);
        if (!s) return NULL;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = JV_STR;
        v->sval = s;
        return v;
    }
    if (ch == 't' && p->pos + 4 <= p->len && memcmp(p->src + p->pos, "true", 4) == 0) {
        p->pos += 4;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = JV_BOOL;
        v->bval = 1;
        return v;
    }
    if (ch == 'f' && p->pos + 5 <= p->len && memcmp(p->src + p->pos, "false", 5) == 0) {
        p->pos += 5;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = JV_BOOL;
        v->bval = 0;
        return v;
    }
    if (ch == 'n' && p->pos + 4 <= p->len && memcmp(p->src + p->pos, "null", 4) == 0) {
        p->pos += 4;
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = JV_NULL;
        return v;
    }
    if (ch == '-' || (ch >= '0' && ch <= '9')) {
        char *endp = NULL;
        double d = strtod(p->src + p->pos, &endp);
        if (endp == p->src + p->pos) return NULL;
        p->pos = (size_t)(endp - p->src);
        JVal *v = (JVal *)xcalloc(1, sizeof(JVal));
        v->type = JV_NUM;
        v->nval = d;
        return v;
    }
    return NULL;
}

static JVal *json_parse_file(const char *path) {
    FILE *fp = fopen(path, "rb");
    if (!fp) return NULL;
    if (fseek(fp, 0, SEEK_END) != 0) { fclose(fp); return NULL; }
    long sz = ftell(fp);
    if (sz < 0) { fclose(fp); return NULL; }
    if (fseek(fp, 0, SEEK_SET) != 0) { fclose(fp); return NULL; }
    char *buf = (char *)xmalloc((size_t)sz + 1u);
    size_t got = fread(buf, 1, (size_t)sz, fp);
    fclose(fp);
    if (got != (size_t)sz) { free(buf); return NULL; }
    buf[sz] = '\0';
    JParser p = { buf, 0, (size_t)sz };
    JVal *root = parse_value(&p);
    free(buf);
    return root;
}

static const JVal *obj_get(const JVal *obj, const char *key) {
    if (!obj || obj->type != JV_OBJ) return NULL;
    for (size_t i = 0; i < obj->len; i++) {
        if (strcmp(obj->members[i].key, key) == 0) return obj->members[i].val;
    }
    return NULL;
}

static double obj_num(const JVal *obj, const char *key, double def) {
    const JVal *v = obj_get(obj, key);
    return (v && v->type == JV_NUM) ? v->nval : def;
}

static int obj_bool(const JVal *obj, const char *key, int def) {
    const JVal *v = obj_get(obj, key);
    return (v && v->type == JV_BOOL) ? v->bval : def;
}

static const char *obj_str(const JVal *obj, const char *key, const char *def) {
    const JVal *v = obj_get(obj, key);
    return (v && v->type == JV_STR) ? v->sval : def;
}

static double *extract_double_array(const JVal *arr, int *out_len) {
    if (!arr || arr->type != JV_ARR) { *out_len = 0; return NULL; }
    int n = (int)arr->len;
    double *buf = (double *)xcalloc((size_t)(n > 0 ? n : 1), sizeof(double));
    for (int i = 0; i < n; i++) {
        buf[i] = (arr->items[i] && arr->items[i]->type == JV_NUM) ? arr->items[i]->nval : 0.0;
    }
    *out_len = n;
    return buf;
}

/* ---------------- Binary helper for MOL operators ---------------- */

static int read_binary_exact(const char *path, void *dst, size_t nbytes) {
    if (nbytes == 0) return 0;
    FILE *fp = fopen(path, "rb");
    if (!fp) return -1;
    size_t got = fread(dst, 1, nbytes, fp);
    fclose(fp);
    return (got == nbytes) ? 0 : -1;
}

static int file_exists(const char *path) {
    FILE *fp = fopen(path, "rb");
    if (!fp) return 0;
    fclose(fp);
    return 1;
}

/* ---------------- Case Mapping ---------------- */

static ProblemKind classify_fixture_case(const char *id) {
    if (strcmp(id, "A1_robertson_1e11") == 0) return PROB_A1_ROBERTSON;
    if (strcmp(id, "A2_hires") == 0) return PROB_A2_HIRES;
    if (strcmp(id, "A3_oregonator") == 0) return PROB_A3_OREGONATOR;
    if (strncmp(id, "A4_vdp", 6) == 0 || strncmp(id, "A5_vdp", 6) == 0 ||
        strncmp(id, "A6_vdp", 6) == 0 || strcmp(id, "B2_midpoint_bubble_vdp50") == 0) {
        return PROB_VDP;
    }
    if (strcmp(id, "A7_pollution20") == 0) return PROB_A7_POLLUTION20;
    if (strcmp(id, "A8_e5_ultrascale") == 0) return PROB_A8_E5;
    if (strcmp(id, "A9_regime_burst_oscillator") == 0) return PROB_A9_BURST;
    if (strcmp(id, "A10_kreiss_nonnormal_zerocross") == 0) return PROB_A10_KREISS;
    if (strcmp(id, "B1_midpoint_bubble_prothero") == 0) return PROB_B1_PROTHERO;
    if (strncmp(id, "B3_query_density_", 17) == 0 || strncmp(id, "B4_query_density_", 17) == 0) {
        return PROB_B34_QUERY_DENSITY;
    }
    if (strncmp(id, "C1_imex6_noncommuting_band_", 27) == 0 ||
        strncmp(id, "C2_imex6_noncommuting_band_", 27) == 0) {
        return PROB_C12_IMEX_BAND;
    }
    if (strcmp(id, "C3_periodic_burgers_react_n256") == 0) return PROB_C3_PERIODIC_BURGERS;
    if (strncmp(id, "C4_brusselator_", 15) == 0 ||
        strncmp(id, "C5_brusselator_", 15) == 0 ||
        strncmp(id, "C6_brusselator_", 15) == 0) {
        return PROB_C456_BRUSS2D;
    }
    if (strncmp(id, "D6_c5_fisher_kpp_", 17) == 0) return PROB_D6_FISHER_KPP;
    if (strcmp(id, "D7_adr_2d_mf_n4096") == 0) return PROB_D7_ADR_2D;
    if (strcmp(id, "E1_robertson_dae") == 0) return PROB_E1_ROBERTSON_DAE;
    if (strcmp(id, "E2_akzo_nobel_dae") == 0) return PROB_E2_AKZO_DAE;
    if (strcmp(id, "E3_transistor_amplifier_dae") == 0) return PROB_E3_TRANSISTOR_DAE;
    if (strcmp(id, "E4_high_freq_oscillator_events") == 0) return PROB_E4_OSC_EVENTS;
    if (strcmp(id, "E5_grazing_double_root_events") == 0) return PROB_E5_GRAZING_EVENTS;
    return PROB_UNKNOWN;
}

int load_fixture_cases(const char *fixtures_path, CaseSpec **out_cases, int *out_count) {
    JVal *root = json_parse_file(fixtures_path);
    if (!root) {
        fprintf(stderr, "ERROR: failed to parse fixtures JSON: %s\n", fixtures_path);
        return -1;
    }
    const JVal *arr = obj_get(root, "cases");
    if (!arr || arr->type != JV_ARR) {
        fprintf(stderr, "ERROR: fixtures JSON missing 'cases' array\n");
        jval_free(root);
        return -1;
    }
    int ncases = (int)arr->len;
    CaseSpec *list = (CaseSpec *)xcalloc((size_t)(ncases > 0 ? ncases : 1), sizeof(CaseSpec));

    for (int i = 0; i < ncases; i++) {
        const JVal *obj = arr->items[i];
        CaseSpec *c = &list[i];
        snprintf(c->id, sizeof(c->id), "%s", obj_str(obj, "id", ""));
        snprintf(c->suite, sizeof(c->suite), "%s", obj_str(obj, "suite", ""));
        snprintf(c->kind_str, sizeof(c->kind_str), "%s", obj_str(obj, "kind", ""));
        c->prob = classify_fixture_case(c->id);

        c->n = (int64_t)llround(obj_num(obj, "n", 0.0));
        c->nx = (int64_t)llround(obj_num(obj, "nx", 0.0));
        c->ny = (int64_t)llround(obj_num(obj, "ny", 0.0));
        if (obj_get(obj, "ml") && obj_get(obj, "mu")) {
            c->ml = (int64_t)llround(obj_num(obj, "ml", 0.0));
            c->mu = (int64_t)llround(obj_num(obj, "mu", 0.0));
            c->has_band = 1;
        }
        c->t0 = obj_num(obj, "t0", 0.0);
        c->t1 = obj_num(obj, "t1", 1.0);
        c->atol_factor = obj_num(obj, "atol_factor", 1e-2);
        c->atol_floor = obj_num(obj, "atol_floor", 1e-12);
        c->wall_cap_s = obj_num(obj, "wall_cap_s", 15.0);

        c->t_eval = extract_double_array(obj_get(obj, "t_eval"), &c->n_eval);

        int n_y0 = 0;
        c->y0 = extract_double_array(obj_get(obj, "y0"), &n_y0);
        if (obj_get(obj, "yp0")) {
            int n_yp = 0;
            c->yp0 = extract_double_array(obj_get(obj, "yp0"), &n_yp);
            if (n_yp == c->n) c->has_fixture_yp0 = 1;
        }

        if (obj_get(obj, "probe_y") && obj_get(obj, "probe_v")) {
            int npy = 0, npv = 0;
            c->probe_t = obj_num(obj, "probe_t", c->t0);
            c->probe_y = extract_double_array(obj_get(obj, "probe_y"), &npy);
            c->probe_v = extract_double_array(obj_get(obj, "probe_v"), &npv);
            if (npy == c->n && npv == c->n) c->has_probe = 1;
        }

        /* Defaults & params */
        const JVal *pr = obj_get(obj, "params");
        c->p_mu = obj_num(pr, "mu", 10.0);
        c->p_lambda = obj_num(pr, "lambda", -1.0e4);
        c->p_diff = obj_num(pr, "diff", 0.05);
        c->p_react = obj_num(pr, "react", 2.0);
        c->p_d0 = obj_num(pr, "d0", 0.02);
        c->p_d1 = obj_num(pr, "d1", 0.08);
        c->p_adv = obj_num(pr, "adv", 0.5);
        c->p_thresh = obj_num(pr, "thresh", 0.25);
        c->p_nu = obj_num(pr, "nu", 0.05);
        c->p_length = obj_num(pr, "length", 2.0 * BENCH_PI);
        c->p_a = obj_num(pr, "a", 1.0);
        c->p_b = obj_num(pr, "b", 3.0);
        c->active_b = c->p_b;
        c->p_alpha = obj_num(pr, "alpha", 0.02);
        const JVal *breuse = obj_get(pr, "b_reuse_seq");
        if (breuse && breuse->type == JV_ARR) {
            c->n_b_reuse = (int)(breuse->len < 16 ? breuse->len : 16);
            for (int k = 0; k < c->n_b_reuse; k++) {
                c->b_reuse_seq[k] = breuse->items[k]->nval;
            }
        }
        c->p_dx_diff = obj_num(pr, "dx_diff", 0.02);
        c->p_dy_diff = obj_num(pr, "dy_diff", 0.02);
        c->p_ax = obj_num(pr, "ax", 0.4);
        c->p_ay = obj_num(pr, "ay", -0.3);
        c->p_omega = obj_num(pr, "omega", 3.0);
        c->p_zeta = obj_num(pr, "zeta", 0.05);
        c->p_threshold = obj_num(pr, "threshold", 0.25);
        c->p_tangent_level = obj_num(pr, "tangent_level", 1.0);
        c->p_double_eps = obj_num(pr, "double_eps", 1.0e-4);
        c->p_amp = obj_num(pr, "amp", 4000.0);
        c->p_width = obj_num(pr, "width", 0.45);
        c->p_kick = obj_num(pr, "kick", 0.35);
        c->p_omega_kick = obj_num(pr, "omega_kick", 2.3);
        const JVal *ctrs = obj_get(pr, "centers");
        if (ctrs && ctrs->type == JV_ARR) {
            c->n_centers = (int)(ctrs->len < 8 ? ctrs->len : 8);
            for (int k = 0; k < c->n_centers; k++) c->p_centers[k] = ctrs->items[k]->nval;
        } else {
            c->n_centers = 3;
            c->p_centers[0] = 5.0; c->p_centers[1] = 15.0; c->p_centers[2] = 25.0;
        }
        c->p_shear = obj_num(pr, "shear", 18.0);
        c->p_komega = obj_num(pr, "omega", 6.0);
        c->p_cubic = obj_num(pr, "cubic", 0.05);

        /* Flags */
        if (c->prob == PROB_E1_ROBERTSON_DAE || c->prob == PROB_E2_AKZO_DAE || c->prob == PROB_E3_TRANSISTOR_DAE) {
            c->is_dae = 1;
        }
        if (c->prob == PROB_C12_IMEX_BAND || c->prob == PROB_C3_PERIODIC_BURGERS) {
            c->has_imex_split = 1;
        }
        if (c->prob == PROB_C3_PERIODIC_BURGERS) {
            c->has_periodic_fft = 1;
        }
        if (c->prob == PROB_E4_OSC_EVENTS) {
            c->has_events = 1;
            c->n_root_fns = 1;
        } else if (c->prob == PROB_E5_GRAZING_EVENTS) {
            c->has_events = 1;
            c->n_root_fns = 2;
        }
    }

    jval_free(root);
    *out_cases = list;
    *out_count = ncases;
    return 0;
}

int load_mol_index(const char *mol_dir, char ***out_ids, int *out_count) {
    char path[1024];
    snprintf(path, sizeof(path), "%s/index.json", mol_dir);
    JVal *root = json_parse_file(path);
    if (!root) return -1;
    const JVal *arr = NULL;
    if (root->type == JV_ARR) arr = root;
    else {
        arr = obj_get(root, "mol_cases");
        if (!arr) arr = obj_get(root, "cases");
    }
    if (!arr || arr->type != JV_ARR) {
        jval_free(root);
        return -1;
    }
    int n = (int)arr->len;
    char **ids = (char **)xcalloc((size_t)(n > 0 ? n : 1), sizeof(char *));
    for (int i = 0; i < n; i++) {
        if (arr->items[i]->type == JV_STR) {
            ids[i] = strdup(arr->items[i]->sval);
        } else {
            ids[i] = strdup("");
        }
    }
    jval_free(root);
    *out_ids = ids;
    *out_count = n;
    return 0;
}

int load_mol_case(const char *mol_dir, const char *mol_id, const char *fixtures_path, CaseSpec *c) {
    memset(c, 0, sizeof(*c));
    char path[1024];
    snprintf(path, sizeof(path), "%s/%s.json", mol_dir, mol_id);
    JVal *root = json_parse_file(path);
    if (!root || root->type != JV_OBJ) {
        fprintf(stderr, "ERROR: failed to load MOL metadata JSON: %s\n", path);
        jval_free(root);
        return -1;
    }

    snprintf(c->id, sizeof(c->id), "%s", obj_str(root, "id", mol_id));
    snprintf(c->suite, sizeof(c->suite), "D");
    snprintf(c->kind_str, sizeof(c->kind_str), "mol_v2_r2_factorial");
    snprintf(c->base_case, sizeof(c->base_case), "%s", obj_str(root, "base_case", ""));
    c->prob = PROB_MOL_EXPORTED;
    c->is_mol = 1;
    c->has_imex_split = 1;
    c->mol_radius = (int)llround(obj_num(root, "radius", 1.0));
    c->n = (int64_t)llround(obj_num(root, "n", 0.0));
    c->l_nnz = (int64_t)llround(obj_num(root, "nnz", 0.0));
    c->t0 = obj_num(root, "t0", 0.0);
    c->t1 = obj_num(root, "t1", 0.25);
    c->has_forcing = obj_bool(root, "has_forcing", 0);
    c->has_exact = obj_bool(root, "has_exact", 0);

    const char *rk = obj_str(root, "reaction_kind", "");
    if (strcmp(rk, "linear_forced") == 0) c->mol_react = MOL_REACT_LINEAR_FORCED;
    else if (strcmp(rk, "allen_cahn") == 0) c->mol_react = MOL_REACT_ALLEN_CAHN;
    else if (strcmp(rk, "gray_scott_interleaved") == 0) c->mol_react = MOL_REACT_GRAY_SCOTT;
    else if (strcmp(rk, "sphere_linear") == 0) c->mol_react = MOL_REACT_SPHERE_LINEAR;
    else {
        fprintf(stderr, "ERROR: unknown MOL reaction_kind '%s' in %s\n", rk, path);
        jval_free(root);
        return -1;
    }

    const JVal *pr = obj_get(root, "params");
    c->p_feed = obj_num(pr, "feed", 0.04);
    c->p_kill = obj_num(pr, "kill", 0.06);
    c->p_decay = obj_num(pr, "decay", 0.0);

    c->atol_factor = obj_num(root, "atol_factor", 1e-2);
    c->atol_floor = obj_num(root, "atol_floor", 1e-12);
    c->wall_cap_s = obj_num(root, "wall_cap_s", 60.0);

    /* Optionally inherit tolerances/wall_cap from base_case in fixtures_path */
    if (fixtures_path && c->base_case[0] != '\0') {
        JVal *froot = json_parse_file(fixtures_path);
        if (froot) {
            const JVal *farr = obj_get(froot, "cases");
            if (farr && farr->type == JV_ARR) {
                for (size_t i = 0; i < farr->len; i++) {
                    const JVal *fc = farr->items[i];
                    if (strcmp(obj_str(fc, "id", ""), c->base_case) == 0) {
                        if (!obj_get(root, "atol_factor")) c->atol_factor = obj_num(fc, "atol_factor", c->atol_factor);
                        if (!obj_get(root, "atol_floor")) c->atol_floor = obj_num(fc, "atol_floor", c->atol_floor);
                        if (!obj_get(root, "wall_cap_s")) c->wall_cap_s = obj_num(fc, "wall_cap_s", c->wall_cap_s);
                        break;
                    }
                }
            }
            jval_free(froot);
        }
    }

    c->t_eval = extract_double_array(obj_get(root, "t_eval"), &c->n_eval);
    if (c->n_eval <= 0) {
        free(c->t_eval);
        c->n_eval = 2;
        c->t_eval = (double *)xcalloc(2, sizeof(double));
        c->t_eval[0] = c->t0;
        c->t_eval[1] = c->t1;
    }

    jval_free(root);

    if (c->n <= 0 || c->l_nnz < 0) {
        fprintf(stderr, "ERROR: invalid MOL dimensions n=%lld nnz=%lld\n",
                (long long)c->n, (long long)c->l_nnz);
        return -1;
    }

    c->l_col_ptr = (int64_t *)xcalloc((size_t)(c->n + 1), sizeof(int64_t));
    c->l_row_idx = (int64_t *)xcalloc((size_t)(c->l_nnz > 0 ? c->l_nnz : 1), sizeof(int64_t));
    c->l_values = (double *)xcalloc((size_t)(c->l_nnz > 0 ? c->l_nnz : 1), sizeof(double));
    c->y0 = (double *)xcalloc((size_t)c->n, sizeof(double));

    snprintf(path, sizeof(path), "%s/%s.col_ptrs.i64", mol_dir, mol_id);
    if (read_binary_exact(path, c->l_col_ptr, (size_t)(c->n + 1) * sizeof(int64_t)) != 0) {
        fprintf(stderr, "ERROR: failed reading %s\n", path); return -1;
    }
    snprintf(path, sizeof(path), "%s/%s.row_idx.i64", mol_dir, mol_id);
    if (read_binary_exact(path, c->l_row_idx, (size_t)c->l_nnz * sizeof(int64_t)) != 0) {
        fprintf(stderr, "ERROR: failed reading %s\n", path); return -1;
    }
    snprintf(path, sizeof(path), "%s/%s.values.f64", mol_dir, mol_id);
    if (read_binary_exact(path, c->l_values, (size_t)c->l_nnz * sizeof(double)) != 0) {
        fprintf(stderr, "ERROR: failed reading %s\n", path); return -1;
    }
    snprintf(path, sizeof(path), "%s/%s.y0.f64", mol_dir, mol_id);
    if (read_binary_exact(path, c->y0, (size_t)c->n * sizeof(double)) != 0) {
        fprintf(stderr, "ERROR: failed reading %s\n", path); return -1;
    }

    if (c->has_forcing) {
        c->forcing = (double *)xcalloc((size_t)c->n, sizeof(double));
        snprintf(path, sizeof(path), "%s/%s.forcing.f64", mol_dir, mol_id);
        if (read_binary_exact(path, c->forcing, (size_t)c->n * sizeof(double)) != 0) {
            fprintf(stderr, "ERROR: failed reading %s\n", path); return -1;
        }
    }

    snprintf(path, sizeof(path), "%s/%s.weights.f64", mol_dir, mol_id);
    if (file_exists(path)) {
        c->weights = (double *)xcalloc((size_t)c->n, sizeof(double));
        (void)read_binary_exact(path, c->weights, (size_t)c->n * sizeof(double));
    }

    if (c->has_exact) {
        snprintf(path, sizeof(path), "%s/%s.exact.f64", mol_dir, mol_id);
        if (file_exists(path)) {
            c->exact_end = (double *)xcalloc((size_t)c->n, sizeof(double));
            (void)read_binary_exact(path, c->exact_end, (size_t)c->n * sizeof(double));
        }
    }

    char py_path[1024], pv_path[1024];
    snprintf(py_path, sizeof(py_path), "%s/%s.probe_y.f64", mol_dir, mol_id);
    snprintf(pv_path, sizeof(pv_path), "%s/%s.probe_v.f64", mol_dir, mol_id);
    if (file_exists(py_path) && file_exists(pv_path)) {
        c->probe_y = (double *)xcalloc((size_t)c->n, sizeof(double));
        c->probe_v = (double *)xcalloc((size_t)c->n, sizeof(double));
        if (read_binary_exact(py_path, c->probe_y, (size_t)c->n * sizeof(double)) == 0 &&
            read_binary_exact(pv_path, c->probe_v, (size_t)c->n * sizeof(double)) == 0) {
            c->probe_t = 0.5 * (c->t0 + c->t1);
            c->has_probe = 1;
        }
    }

    /* Compute bandwidth of L (+ reaction coupling) for optional banded preconditioning */
    int64_t max_lo = 0, max_hi = 0;
    for (int64_t j = 0; j < c->n; j++) {
        for (int64_t k = c->l_col_ptr[j]; k < c->l_col_ptr[j + 1]; k++) {
            int64_t r = c->l_row_idx[k];
            if (r > j && (r - j) > max_lo) max_lo = r - j;
            if (j > r && (j - r) > max_hi) max_hi = j - r;
        }
    }
    if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
        if (max_lo < 1) max_lo = 1;
        if (max_hi < 1) max_hi = 1;
    }
    c->ml = max_lo;
    c->mu = max_hi;
    c->has_band = (c->ml <= 256 && c->mu <= 256) ? 1 : 0;

    return 0;
}

void free_case_spec(CaseSpec *c) {
    if (!c) return;
    free(c->t_eval);
    free(c->y0);
    free(c->yp0);
    free(c->probe_y);
    free(c->probe_v);
    free(c->c_dplus);
    free(c->c_dminus);
    free(c->c_adv);
    free(c->l_col_ptr);
    free(c->l_row_idx);
    free(c->l_values);
    free(c->forcing);
    free(c->weights);
    free(c->exact_end);
    free(c->j_col_ptr);
    free(c->j_row_idx);
    free(c->l_to_j);
    free(c->diag_to_j);
    free(c->gs_uv_to_j);
    free(c->gs_vu_to_j);
    free(c->li_col_ptr);
    free(c->li_row_idx);
    free(c->li_values);
    free(c->scratch);
    memset(c, 0, sizeof(*c));
}
