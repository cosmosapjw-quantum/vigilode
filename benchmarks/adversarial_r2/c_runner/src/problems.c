#include "bench_common.h"

/* ---------------- A7 Pollution20 Reaction Stoichiometry Table ---------------- */

static const double POLL_K[25] = {
    0.350,    0.266e2,  0.123e5,  0.860e-3, 0.820e-3,
    0.150e5,  0.130e-3, 0.240e5,  0.165e5,  0.900e4,
    0.220e-1, 0.120e5,  0.188e1,  0.163e5,  0.480e7,
    0.350e-3, 0.175e-1, 0.100e9,  0.444e12, 0.124e4,
    0.210e1,  0.578e1,  0.474e-1, 0.178e4,  0.312e1
};

/* 0-based species indices for each reaction r[0..24]; idx_b == -1 if unimolecular */
static const int POLL_A[25] = {
    0,  1,  4,  6,  6,
    6,  8,  8, 10, 10,
   12,  9, 13,  0,  2,
    3,  3, 15, 15, 16,
   18, 18,  0, 18, 19
};
static const int POLL_B[25] = {
   -1,  3,  1, -1, -1,
    5, -1,  5,  1,  0,
   -1,  1, -1,  5, -1,
   -1, -1, -1, -1,  5,
   -1, -1,  3,  0, -1
};

static void apply_poll_stoich(const double r[25], double f[20]) {
    /* r[0..24] corresponds to 1-based r1..r25 */
    f[0]  = -(r[0] + r[9] + r[13] + r[22] + r[23]) + (r[1] + r[2] + r[8] + r[10] + r[11] + r[21] + r[24]);
    f[1]  = -(r[1] + r[2] + r[8] + r[11]) + (r[0] + r[20]);
    f[2]  = -r[14] + (r[0] + r[16] + r[18] + r[21]);
    f[3]  = -(r[1] + r[15] + r[16] + r[22]) + r[14];
    f[4]  = -r[2] + 2.0 * r[3] + r[5] + r[6] + r[12] + r[19];
    f[5]  = -(r[5] + r[7] + r[13] + r[19]) + (r[2] + 2.0 * r[17]);
    f[6]  = -(r[3] + r[4] + r[5]) + r[12];
    f[7]  = r[3] + r[4] + r[5] + r[6];
    f[8]  = -(r[6] + r[7]);
    f[9]  = -r[11] + r[6] + r[8];
    f[10] = -(r[8] + r[9]) + r[7] + r[10];
    f[11] = r[8];
    f[12] = -r[10] + r[9];
    f[13] = -r[12] + r[11];
    f[14] = r[13];
    f[15] = -(r[17] + r[18]) + r[15];
    f[16] = -r[19];
    f[17] = r[19];
    f[18] = -(r[20] + r[21] + r[23]) + r[22] + r[24];
    f[19] = -r[24] + r[23];
}

/* ---------------- CSC helpers ---------------- */

static void csc_matvec(int64_t n, const int64_t *col_ptr, const int64_t *row_idx,
                       const double *vals, const double *x, double *out) {
    memset(out, 0, (size_t)n * sizeof(double));
    for (int64_t j = 0; j < n; j++) {
        double xj = x[j];
        for (int64_t k = col_ptr[j]; k < col_ptr[j + 1]; k++) {
            out[row_idx[k]] += vals[k] * xj;
        }
    }
}

static int cmp_i64_asc(const void *a, const void *b) {
    int64_t x = *(const int64_t *)a;
    int64_t y = *(const int64_t *)b;
    return (x > y) - (x < y);
}

static int64_t find_row_in_col(const int64_t *col_ptr, const int64_t *row_idx, int64_t col, int64_t row) {
    int64_t lo = col_ptr[col], hi = col_ptr[col + 1] - 1;
    while (lo <= hi) {
        int64_t mid = lo + ((hi - lo) >> 1);
        if (row_idx[mid] == row) return mid;
        if (row_idx[mid] < row) lo = mid + 1;
        else hi = mid - 1;
    }
    return -1;
}

/* ---------------- Case Preparation ---------------- */

static void build_tridiag_csc(int64_t n, int64_t **out_cp, int64_t **out_ri, int64_t *out_nnz) {
    int64_t *cp = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t nnz = (n == 1) ? 1 : (3 * n - 2);
    int64_t *ri = (int64_t *)xcalloc((size_t)nnz, sizeof(int64_t));
    int64_t pos = 0;
    for (int64_t j = 0; j < n; j++) {
        cp[j] = pos;
        if (j > 0) ri[pos++] = j - 1;
        ri[pos++] = j;
        if (j + 1 < n) ri[pos++] = j + 1;
    }
    cp[n] = pos;
    *out_cp = cp;
    *out_ri = ri;
    *out_nnz = pos;
}

static void build_periodic_tridiag_csc(int64_t n, int64_t **out_cp, int64_t **out_ri, int64_t *out_nnz) {
    int64_t *cp = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t nnz = 3 * n;
    int64_t *ri = (int64_t *)xcalloc((size_t)nnz, sizeof(int64_t));
    int64_t pos = 0;
    for (int64_t j = 0; j < n; j++) {
        cp[j] = pos;
        int64_t r[3];
        r[0] = (j == 0) ? (n - 1) : (j - 1);
        r[1] = j;
        r[2] = (j + 1 == n) ? 0 : (j + 1);
        qsort(r, 3, sizeof(int64_t), cmp_i64_asc);
        ri[pos++] = r[0];
        ri[pos++] = r[1];
        ri[pos++] = r[2];
    }
    cp[n] = pos;
    *out_cp = cp;
    *out_ri = ri;
    *out_nnz = pos;
}

static void build_bruss2d_csc(CaseSpec *c) {
    int64_t nx = c->nx, ny = c->ny, n = c->n;
    int64_t *cp = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t cap = 6 * n;
    int64_t *ri = (int64_t *)xcalloc((size_t)cap, sizeof(int64_t));
    int64_t pos = 0;
    for (int64_t iy = 0; iy < ny; iy++) {
        for (int64_t ix = 0; ix < nx; ix++) {
            int64_t p = iy * nx + ix;
            /* Column 2*p (u_p) */
            cp[2 * p] = pos;
            if (iy > 0) ri[pos++] = 2 * (p - nx);
            if (ix > 0) ri[pos++] = 2 * (p - 1);
            ri[pos++] = 2 * p;
            ri[pos++] = 2 * p + 1;
            if (ix + 1 < nx) ri[pos++] = 2 * (p + 1);
            if (iy + 1 < ny) ri[pos++] = 2 * (p + nx);

            /* Column 2*p + 1 (v_p) */
            cp[2 * p + 1] = pos;
            if (iy > 0) ri[pos++] = 2 * (p - nx) + 1;
            if (ix > 0) ri[pos++] = 2 * (p - 1) + 1;
            ri[pos++] = 2 * p;
            ri[pos++] = 2 * p + 1;
            if (ix + 1 < nx) ri[pos++] = 2 * (p + 1) + 1;
            if (iy + 1 < ny) ri[pos++] = 2 * (p + nx) + 1;
        }
    }
    cp[n] = pos;
    c->j_col_ptr = cp;
    c->j_row_idx = ri;
    c->j_nnz = pos;
    c->has_jac_csc = 1;
}

static void build_adr2d_csc(CaseSpec *c) {
    int64_t nx = c->nx, ny = c->ny, n = c->n;
    int64_t *cp = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t *ri = (int64_t *)xcalloc((size_t)(5 * n), sizeof(int64_t));
    int64_t pos = 0;
    for (int64_t iy = 0; iy < ny; iy++) {
        for (int64_t ix = 0; ix < nx; ix++) {
            int64_t p = iy * nx + ix;
            cp[p] = pos;
            if (iy > 0) ri[pos++] = p - nx;
            if (ix > 0) ri[pos++] = p - 1;
            ri[pos++] = p;
            if (ix + 1 < nx) ri[pos++] = p + 1;
            if (iy + 1 < ny) ri[pos++] = p + nx;
        }
    }
    cp[n] = pos;
    c->j_col_ptr = cp;
    c->j_row_idx = ri;
    c->j_nnz = pos;
    c->has_jac_csc = 1;
}

static void build_mol_csc_union(CaseSpec *c) {
    int64_t n = c->n;
    /* Implicit L CSC is directly l_col_ptr / l_row_idx / l_values */
    c->has_imex_csc = 1;
    c->li_nnz = c->l_nnz;
    c->li_col_ptr = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    c->li_row_idx = (int64_t *)xcalloc((size_t)(c->l_nnz > 0 ? c->l_nnz : 1), sizeof(int64_t));
    c->li_values = (double *)xcalloc((size_t)(c->l_nnz > 0 ? c->l_nnz : 1), sizeof(double));
    memcpy(c->li_col_ptr, c->l_col_ptr, (size_t)(n + 1) * sizeof(int64_t));
    if (c->l_nnz > 0) {
        memcpy(c->li_row_idx, c->l_row_idx, (size_t)c->l_nnz * sizeof(int64_t));
        memcpy(c->li_values, c->l_values, (size_t)c->l_nnz * sizeof(double));
    }

    /* Full Jacobian CSC: union of L pattern + diagonal (+ 2x2 off-diag for Gray-Scott) */
    int64_t max_add = (c->mol_react == MOL_REACT_GRAY_SCOTT) ? 2 : 1;
    int64_t *cp = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t cap = c->l_nnz + max_add * n + 16;
    int64_t *ri = (int64_t *)xcalloc((size_t)cap, sizeof(int64_t));

    int64_t max_col_len = 0;
    for (int64_t j = 0; j < n; j++) {
        int64_t len = c->l_col_ptr[j + 1] - c->l_col_ptr[j];
        if (len > max_col_len) max_col_len = len;
    }
    int64_t *tmp = (int64_t *)xcalloc((size_t)(max_col_len + 4), sizeof(int64_t));

    int64_t pos = 0;
    for (int64_t j = 0; j < n; j++) {
        cp[j] = pos;
        int64_t cnt = 0;
        for (int64_t k = c->l_col_ptr[j]; k < c->l_col_ptr[j + 1]; k++) {
            tmp[cnt++] = c->l_row_idx[k];
        }
        tmp[cnt++] = j;
        if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
            tmp[cnt++] = (j % 2 == 0) ? (j + 1) : (j - 1);
        }
        qsort(tmp, (size_t)cnt, sizeof(int64_t), cmp_i64_asc);
        for (int64_t m = 0; m < cnt; m++) {
            if (m == 0 || tmp[m] != tmp[m - 1]) {
                ri[pos++] = tmp[m];
            }
        }
    }
    cp[n] = pos;
    free(tmp);

    c->j_col_ptr = cp;
    c->j_row_idx = ri;
    c->j_nnz = pos;
    c->has_jac_csc = 1;

    /* Build O(nnz) direct index maps */
    c->l_to_j = (int64_t *)xcalloc((size_t)(c->l_nnz > 0 ? c->l_nnz : 1), sizeof(int64_t));
    for (int64_t j = 0; j < n; j++) {
        for (int64_t k = c->l_col_ptr[j]; k < c->l_col_ptr[j + 1]; k++) {
            int64_t idx = find_row_in_col(cp, ri, j, c->l_row_idx[k]);
            if (idx < 0) {
                fprintf(stderr, "FATAL: MOL L->J mapping failed\n");
                exit(2);
            }
            c->l_to_j[k] = idx;
        }
    }
    c->diag_to_j = (int64_t *)xcalloc((size_t)n, sizeof(int64_t));
    for (int64_t j = 0; j < n; j++) {
        c->diag_to_j[j] = find_row_in_col(cp, ri, j, j);
    }
    if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
        int64_t ncells = n / 2;
        c->gs_uv_to_j = (int64_t *)xcalloc((size_t)ncells, sizeof(int64_t));
        c->gs_vu_to_j = (int64_t *)xcalloc((size_t)ncells, sizeof(int64_t));
        for (int64_t p = 0; p < ncells; p++) {
            /* J[2p, 2p+1] lives in column 2p+1, row 2p */
            c->gs_uv_to_j[p] = find_row_in_col(cp, ri, 2 * p + 1, 2 * p);
            /* J[2p+1, 2p] lives in column 2p, row 2p+1 */
            c->gs_vu_to_j[p] = find_row_in_col(cp, ri, 2 * p, 2 * p + 1);
        }
    }
}

static void build_dense_as_csc(CaseSpec *c) {
    int64_t n = c->n;
    int64_t *cp = (int64_t *)xcalloc((size_t)(n + 1), sizeof(int64_t));
    int64_t *ri = (int64_t *)xcalloc((size_t)(n * n), sizeof(int64_t));
    int64_t pos = 0;
    for (int64_t j = 0; j < n; j++) {
        cp[j] = pos;
        for (int64_t i = 0; i < n; i++) ri[pos++] = i;
    }
    cp[n] = pos;
    c->j_col_ptr = cp;
    c->j_row_idx = ri;
    c->j_nnz = pos;
    c->has_jac_csc = 1;
}

void prepare_case_math(CaseSpec *c) {
    if (c->n <= 0) return;
    if (!c->scratch) c->scratch = (double *)xcalloc((size_t)c->n, sizeof(double));
    c->active_b = c->p_b;

    if (c->prob == PROB_C12_IMEX_BAND) {
        int64_t n = c->n;
        double dx = 1.0 / (double)(n + 1);
        double inv_dx2 = 1.0 / (dx * dx);
        c->c_dplus = (double *)xcalloc((size_t)n, sizeof(double));
        c->c_dminus = (double *)xcalloc((size_t)n, sizeof(double));
        c->c_adv = (double *)xcalloc((size_t)n, sizeof(double));
        for (int64_t i = 0; i < n; i++) {
            double xi = (double)(i + 1) * dx;
            double sp = sin(BENCH_PI * (xi + 0.5 * dx));
            double sm = sin(BENCH_PI * (xi - 0.5 * dx));
            c->c_dplus[i] = c->p_d0 + c->p_d1 * sp * sp;
            c->c_dminus[i] = c->p_d0 + c->p_d1 * sm * sm;
            c->c_adv[i] = c->p_adv * cos(2.0 * BENCH_PI * xi);
        }
        /* Full Jacobian CSC (tridiagonal) */
        build_tridiag_csc(n, &c->j_col_ptr, &c->j_row_idx, &c->j_nnz);
        c->has_jac_csc = 1;

        /* Implicit linear L CSC (tridiagonal, constant) */
        build_tridiag_csc(n, &c->li_col_ptr, &c->li_row_idx, &c->li_nnz);
        c->li_values = (double *)xcalloc((size_t)c->li_nnz, sizeof(double));
        for (int64_t j = 0; j < n; j++) {
            int64_t k = c->li_col_ptr[j];
            if (j > 0) {
                /* Row j-1, col j: L[j-1, j] = D_plus(j-1)/dx^2 */
                c->li_values[k++] = c->c_dplus[j - 1] * inv_dx2;
            }
            /* Row j, col j */
            c->li_values[k++] = -(c->c_dplus[j] + c->c_dminus[j]) * inv_dx2;
            if (j + 1 < n) {
                /* Row j+1, col j: L[j+1, j] = D_minus(j+1)/dx^2 */
                c->li_values[k++] = c->c_dminus[j + 1] * inv_dx2;
            }
        }
        c->has_imex_csc = 1;
    } else if (c->prob == PROB_C3_PERIODIC_BURGERS) {
        int64_t n = c->n;
        double dx = c->p_length / (double)n;
        double coeff = c->p_nu / (dx * dx);
        build_periodic_tridiag_csc(n, &c->j_col_ptr, &c->j_row_idx, &c->j_nnz);
        c->has_jac_csc = 1;

        build_periodic_tridiag_csc(n, &c->li_col_ptr, &c->li_row_idx, &c->li_nnz);
        c->li_values = (double *)xcalloc((size_t)c->li_nnz, sizeof(double));
        for (int64_t j = 0; j < n; j++) {
            for (int64_t k = c->li_col_ptr[j]; k < c->li_col_ptr[j + 1]; k++) {
                c->li_values[k] = (c->li_row_idx[k] == j) ? (-2.0 * coeff) : coeff;
            }
        }
        c->has_imex_csc = 1;
    } else if (c->prob == PROB_B34_QUERY_DENSITY || c->prob == PROB_D6_FISHER_KPP) {
        build_tridiag_csc(c->n, &c->j_col_ptr, &c->j_row_idx, &c->j_nnz);
        c->has_jac_csc = 1;
    } else if (c->prob == PROB_C456_BRUSS2D) {
        build_bruss2d_csc(c);
    } else if (c->prob == PROB_D7_ADR_2D) {
        build_adr2d_csc(c);
    } else if (c->prob == PROB_MOL_EXPORTED) {
        build_mol_csc_union(c);
    } else if (!c->is_dae && c->n <= 64) {
        build_dense_as_csc(c);
    }
}

/* ---------------- Full ODE RHS Evaluation ---------------- */

void eval_rhs(const CaseSpec *c, double t, const double *y, double *out) {
    (void)t;
    int64_t n = c->n;
    switch (c->prob) {
        case PROB_A1_ROBERTSON: {
            double y0 = y[0], y1 = y[1], y2 = y[2];
            out[0] = -0.04 * y0 + 1.0e4 * y1 * y2;
            out[1] =  0.04 * y0 - 1.0e4 * y1 * y2 - 3.0e7 * y1 * y1;
            out[2] =  3.0e7 * y1 * y1;
            break;
        }
        case PROB_A2_HIRES: {
            out[0] = -1.71 * y[0] + 0.43 * y[1] + 8.32 * y[2] + 0.0007;
            out[1] =  1.71 * y[0] - 8.75 * y[1];
            out[2] = -10.03 * y[2] + 0.43 * y[3] + 0.035 * y[4];
            out[3] =  8.32 * y[1] + 1.71 * y[2] - 1.12 * y[3];
            out[4] = -1.745 * y[4] + 0.43 * y[5] + 0.43 * y[6];
            out[5] = -280.0 * y[5] * y[7] + 0.69 * y[3] + 1.71 * y[4] - 0.43 * y[5] + 0.69 * y[6];
            out[6] =  280.0 * y[5] * y[7] - 1.81 * y[6];
            out[7] = -280.0 * y[5] * y[7] + 1.81 * y[6];
            break;
        }
        case PROB_A3_OREGONATOR: {
            const double s = 77.27, w = 0.161, q = 8.375e-6;
            out[0] = s * (y[1] - y[0] * y[1] + y[0] - q * y[0] * y[0]);
            out[1] = (-y[1] - y[0] * y[1] + y[2]) / s;
            out[2] = w * (y[0] - y[2]);
            break;
        }
        case PROB_VDP: {
            out[0] = y[1];
            out[1] = c->p_mu * (1.0 - y[0] * y[0]) * y[1] - y[0];
            break;
        }
        case PROB_A7_POLLUTION20: {
            double r[25];
            for (int m = 0; m < 25; m++) {
                int a = POLL_A[m], b = POLL_B[m];
                r[m] = (b < 0) ? (POLL_K[m] * y[a]) : (POLL_K[m] * y[a] * y[b]);
            }
            apply_poll_stoich(r, out);
            break;
        }
        case PROB_A8_E5: {
            const double A = 7.89e-10, B = 1.1e7, C = 1.13e3, M = 1.0e6;
            const double MC = M * C;
            out[0] = -A * y[0] - B * y[0] * y[2];
            out[1] =  A * y[0] - MC * y[1] * y[2];
            out[2] =  A * y[0] - B * y[0] * y[2] - MC * y[1] * y[2] + C * y[3];
            out[3] =  B * y[0] * y[2] - C * y[3];
            break;
        }
        case PROB_A9_BURST: {
            double z = y[2];
            double inv_w = 1.0 / c->p_width;
            double sum_g = 0.0;
            for (int m = 0; m < c->n_centers; m++) {
                double d = (z - c->p_centers[m]) * inv_w;
                sum_g += exp(-d * d);
            }
            double sigma = 1.0 + c->p_amp * sum_g;
            out[0] = y[1];
            out[1] = -y[0] - sigma * (y[1] - cos(z)) - sin(z) + c->p_kick * sin(c->p_omega_kick * z);
            out[2] = 1.0;
            break;
        }
        case PROB_A10_KREISS: {
            for (int64_t i = 0; i < n; i++) {
                double frac = (double)i / 15.0;
                double di = -0.5 - 3.0 * frac * frac;
                double yi = y[i];
                double val = di * yi - c->p_cubic * yi * yi * yi;
                if (i < n - 1) val += c->p_shear * y[i + 1];
                if ((i & 1) == 0) val += c->p_komega * y[i + 1];
                else val -= c->p_komega * y[i - 1];
                out[i] = val;
            }
            break;
        }
        case PROB_B1_PROTHERO: {
            out[0] = c->p_lambda * (y[0] - cos(y[1])) - sin(y[1]);
            out[1] = 1.0;
            break;
        }
        case PROB_B34_QUERY_DENSITY: {
            double dx = 1.0 / (double)(n + 1);
            double coeff = c->p_diff / (dx * dx);
            double r = c->p_react;
            for (int64_t i = 0; i < n; i++) {
                double ul = (i > 0) ? y[i - 1] : 0.0;
                double ur = (i + 1 < n) ? y[i + 1] : 0.0;
                double ui = y[i];
                out[i] = coeff * (ul - 2.0 * ui + ur) + r * ui * (1.0 - ui);
            }
            break;
        }
        case PROB_C12_IMEX_BAND: {
            double dx = 1.0 / (double)(n + 1);
            double inv_dx2 = 1.0 / (dx * dx);
            double inv_2dx = 1.0 / (2.0 * dx);
            double react = c->p_react, th = c->p_thresh;
            for (int64_t i = 0; i < n; i++) {
                double ul = (i > 0) ? y[i - 1] : 0.0;
                double ur = (i + 1 < n) ? y[i + 1] : 0.0;
                double ui = y[i];
                double L_i = (c->c_dplus[i] * (ur - ui) - c->c_dminus[i] * (ui - ul)) * inv_dx2;
                double N_i = -c->c_adv[i] * (ur - ul) * inv_2dx + react * ui * (1.0 - ui) * (ui - th);
                out[i] = L_i + N_i;
            }
            break;
        }
        case PROB_C3_PERIODIC_BURGERS: {
            double dx = c->p_length / (double)n;
            double inv_dx2 = 1.0 / (dx * dx);
            double inv_2dx = 1.0 / (2.0 * dx);
            double nu = c->p_nu, r = c->p_react;
            for (int64_t i = 0; i < n; i++) {
                double ul = y[(i == 0) ? (n - 1) : (i - 1)];
                double ur = y[(i + 1 == n) ? 0 : (i + 1)];
                double ui = y[i];
                double L_i = nu * (ul - 2.0 * ui + ur) * inv_dx2;
                double N_i = -ui * (ur - ul) * inv_2dx + r * ui * (1.0 - ui);
                out[i] = L_i + N_i;
            }
            break;
        }
        case PROB_C456_BRUSS2D: {
            int64_t nx = c->nx, ny = c->ny;
            double inv_dx2 = (double)(nx * nx);
            double inv_dy2 = (double)(ny * ny);
            double A = c->p_a, B = c->active_b, alpha = c->p_alpha;
            double Bp1 = B + 1.0;
            for (int64_t iy = 0; iy < ny; iy++) {
                int64_t ym = (iy > 0) ? (iy - 1) : 0;
                int64_t yp = (iy + 1 < ny) ? (iy + 1) : (ny - 1);
                for (int64_t ix = 0; ix < nx; ix++) {
                    int64_t xm = (ix > 0) ? (ix - 1) : 0;
                    int64_t xp = (ix + 1 < nx) ? (ix + 1) : (nx - 1);
                    int64_t p = iy * nx + ix;
                    int64_t p_xm = iy * nx + xm, p_xp = iy * nx + xp;
                    int64_t p_ym = ym * nx + ix, p_yp = yp * nx + ix;
                    double u = y[2 * p], v = y[2 * p + 1];
                    double lap_u = (y[2 * p_xm] - 2.0 * u + y[2 * p_xp]) * inv_dx2
                                 + (y[2 * p_ym] - 2.0 * u + y[2 * p_yp]) * inv_dy2;
                    double lap_v = (y[2 * p_xm + 1] - 2.0 * v + y[2 * p_xp + 1]) * inv_dx2
                                 + (y[2 * p_ym + 1] - 2.0 * v + y[2 * p_yp + 1]) * inv_dy2;
                    double u2v = u * u * v;
                    out[2 * p]     = alpha * lap_u + A + u2v - Bp1 * u;
                    out[2 * p + 1] = alpha * lap_v + B * u - u2v;
                }
            }
            break;
        }
        case PROB_D6_FISHER_KPP: {
            double dx = 1.0 / (double)(n + 1);
            double inv = 1.0 / (dx * dx);
            for (int64_t i = 0; i < n; i++) {
                double ul = (i > 0) ? y[i - 1] : 0.0;
                double ur = (i + 1 < n) ? y[i + 1] : 0.0;
                double ui = y[i];
                out[i] = (ul - 2.0 * ui + ur) * inv + ui * (1.0 - ui);
            }
            break;
        }
        case PROB_D7_ADR_2D: {
            int64_t nx = c->nx, ny = c->ny;
            double dx = 1.0 / (double)(nx + 1);
            double dy = 1.0 / (double)(ny + 1);
            double inv_dx2 = 1.0 / (dx * dx);
            double inv_dy2 = 1.0 / (dy * dy);
            double inv_2dx = 1.0 / (2.0 * dx);
            double inv_2dy = 1.0 / (2.0 * dy);
            double Dx = c->p_dx_diff, Dy = c->p_dy_diff;
            double ax = c->p_ax, ay = c->p_ay, r = c->p_react;
            for (int64_t iy = 0; iy < ny; iy++) {
                for (int64_t ix = 0; ix < nx; ix++) {
                    int64_t p = iy * nx + ix;
                    double u = y[p];
                    double uL = (ix > 0) ? y[p - 1] : 0.0;
                    double uR = (ix + 1 < nx) ? y[p + 1] : 0.0;
                    double uD = (iy > 0) ? y[p - nx] : 0.0;
                    double uU = (iy + 1 < ny) ? y[p + nx] : 0.0;
                    out[p] = Dx * (uL - 2.0 * u + uR) * inv_dx2
                           + Dy * (uD - 2.0 * u + uU) * inv_dy2
                           - ax * (uR - uL) * inv_2dx
                           - ay * (uU - uD) * inv_2dy
                           + r * u * (1.0 - u);
                }
            }
            break;
        }
        case PROB_E4_OSC_EVENTS: {
            double om = c->p_omega, z = c->p_zeta;
            out[0] = y[1];
            out[1] = -(om * om) * y[0] - 2.0 * z * om * y[1];
            break;
        }
        case PROB_E5_GRAZING_EVENTS: {
            double om = c->p_omega;
            out[0] = y[1];
            out[1] = -(om * om) * y[0];
            break;
        }
        case PROB_MOL_EXPORTED: {
            csc_matvec(n, c->l_col_ptr, c->l_row_idx, c->l_values, y, out);
            if (c->mol_react == MOL_REACT_LINEAR_FORCED) {
                if (c->forcing) {
                    for (int64_t i = 0; i < n; i++) out[i] += c->forcing[i];
                }
            } else if (c->mol_react == MOL_REACT_ALLEN_CAHN) {
                for (int64_t i = 0; i < n; i++) {
                    double yi = y[i];
                    out[i] += yi - yi * yi * yi;
                }
            } else if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
                int64_t ncells = n / 2;
                double feed = c->p_feed, fk = c->p_feed + c->p_kill;
                for (int64_t p = 0; p < ncells; p++) {
                    double u = y[2 * p], v = y[2 * p + 1];
                    double uv2 = u * v * v;
                    out[2 * p]     += -uv2 + feed * (1.0 - u);
                    out[2 * p + 1] +=  uv2 - fk * v;
                }
            }
            /* MOL_REACT_SPHERE_LINEAR: L*y only */
            break;
        }
        default:
            eval_dae_f(c, t, y, out);
            break;
    }
}

/* ---------------- IMEX Split Evaluation (Stiff L and Nonstiff N) ---------------- */

void eval_imex_L(const CaseSpec *c, const double *y, double *out) {
    int64_t n = c->n;
    if (c->prob == PROB_C12_IMEX_BAND) {
        double dx = 1.0 / (double)(n + 1);
        double inv_dx2 = 1.0 / (dx * dx);
        for (int64_t i = 0; i < n; i++) {
            double ul = (i > 0) ? y[i - 1] : 0.0;
            double ur = (i + 1 < n) ? y[i + 1] : 0.0;
            double ui = y[i];
            out[i] = (c->c_dplus[i] * (ur - ui) - c->c_dminus[i] * (ui - ul)) * inv_dx2;
        }
    } else if (c->prob == PROB_C3_PERIODIC_BURGERS) {
        double dx = c->p_length / (double)n;
        double coeff = c->p_nu / (dx * dx);
        for (int64_t i = 0; i < n; i++) {
            double ul = y[(i == 0) ? (n - 1) : (i - 1)];
            double ur = y[(i + 1 == n) ? 0 : (i + 1)];
            out[i] = coeff * (ul - 2.0 * y[i] + ur);
        }
    } else if (c->prob == PROB_MOL_EXPORTED) {
        csc_matvec(n, c->l_col_ptr, c->l_row_idx, c->l_values, y, out);
    } else {
        memset(out, 0, (size_t)n * sizeof(double));
    }
}

void eval_imex_N(const CaseSpec *c, double t, const double *y, double *out) {
    (void)t;
    int64_t n = c->n;
    if (c->prob == PROB_C12_IMEX_BAND) {
        double dx = 1.0 / (double)(n + 1);
        double inv_2dx = 1.0 / (2.0 * dx);
        double react = c->p_react, th = c->p_thresh;
        for (int64_t i = 0; i < n; i++) {
            double ul = (i > 0) ? y[i - 1] : 0.0;
            double ur = (i + 1 < n) ? y[i + 1] : 0.0;
            double ui = y[i];
            out[i] = -c->c_adv[i] * (ur - ul) * inv_2dx + react * ui * (1.0 - ui) * (ui - th);
        }
    } else if (c->prob == PROB_C3_PERIODIC_BURGERS) {
        double dx = c->p_length / (double)n;
        double inv_2dx = 1.0 / (2.0 * dx);
        double r = c->p_react;
        for (int64_t i = 0; i < n; i++) {
            double ul = y[(i == 0) ? (n - 1) : (i - 1)];
            double ur = y[(i + 1 == n) ? 0 : (i + 1)];
            double ui = y[i];
            out[i] = -ui * (ur - ul) * inv_2dx + r * ui * (1.0 - ui);
        }
    } else if (c->prob == PROB_MOL_EXPORTED) {
        if (c->mol_react == MOL_REACT_LINEAR_FORCED) {
            if (c->forcing) memcpy(out, c->forcing, (size_t)n * sizeof(double));
            else memset(out, 0, (size_t)n * sizeof(double));
        } else if (c->mol_react == MOL_REACT_ALLEN_CAHN) {
            for (int64_t i = 0; i < n; i++) {
                double yi = y[i];
                out[i] = yi - yi * yi * yi;
            }
        } else if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
            int64_t ncells = n / 2;
            double feed = c->p_feed, fk = c->p_feed + c->p_kill;
            for (int64_t p = 0; p < ncells; p++) {
                double u = y[2 * p], v = y[2 * p + 1];
                double uv2 = u * v * v;
                out[2 * p]     = -uv2 + feed * (1.0 - u);
                out[2 * p + 1] =  uv2 - fk * v;
            }
        } else {
            memset(out, 0, (size_t)n * sizeof(double));
        }
    } else {
        memset(out, 0, (size_t)n * sizeof(double));
    }
}

void eval_imex_L_jvp(const CaseSpec *c, const double *v, double *out) {
    /* L is linear, so (dL/dy)*v == L(v) */
    eval_imex_L(c, v, out);
}

/* ---------------- Analytic Full JVP Evaluation: (df/dy) * v ---------------- */

void eval_jvp(const CaseSpec *c, double t, const double *y, const double *v, double *out) {
    (void)t;
    int64_t n = c->n;
    switch (c->prob) {
        case PROB_A1_ROBERTSON: {
            double d12 = 1.0e4 * (y[2] * v[1] + y[1] * v[2]);
            double d11 = 6.0e7 * y[1] * v[1];
            out[0] = -0.04 * v[0] + d12;
            out[1] =  0.04 * v[0] - d12 - d11;
            out[2] =  d11;
            break;
        }
        case PROB_A2_HIRES: {
            double d57 = 280.0 * (y[7] * v[5] + y[5] * v[7]);
            out[0] = -1.71 * v[0] + 0.43 * v[1] + 8.32 * v[2];
            out[1] =  1.71 * v[0] - 8.75 * v[1];
            out[2] = -10.03 * v[2] + 0.43 * v[3] + 0.035 * v[4];
            out[3] =  8.32 * v[1] + 1.71 * v[2] - 1.12 * v[3];
            out[4] = -1.745 * v[4] + 0.43 * v[5] + 0.43 * v[6];
            out[5] = -d57 + 0.69 * v[3] + 1.71 * v[4] - 0.43 * v[5] + 0.69 * v[6];
            out[6] =  d57 - 1.81 * v[6];
            out[7] = -d57 + 1.81 * v[6];
            break;
        }
        case PROB_A3_OREGONATOR: {
            const double s = 77.27, w = 0.161, q = 8.375e-6;
            out[0] = s * ((1.0 - y[1] - 2.0 * q * y[0]) * v[0] + (1.0 - y[0]) * v[1]);
            out[1] = (-y[1] * v[0] - (1.0 + y[0]) * v[1] + v[2]) / s;
            out[2] = w * (v[0] - v[2]);
            break;
        }
        case PROB_VDP: {
            out[0] = v[1];
            out[1] = (-2.0 * c->p_mu * y[0] * y[1] - 1.0) * v[0]
                   + c->p_mu * (1.0 - y[0] * y[0]) * v[1];
            break;
        }
        case PROB_A7_POLLUTION20: {
            double dr[25];
            for (int m = 0; m < 25; m++) {
                int a = POLL_A[m], b = POLL_B[m];
                dr[m] = (b < 0) ? (POLL_K[m] * v[a])
                                : (POLL_K[m] * (v[a] * y[b] + y[a] * v[b]));
            }
            apply_poll_stoich(dr, out);
            break;
        }
        case PROB_A8_E5: {
            const double A = 7.89e-10, B = 1.1e7, C = 1.13e3, M = 1.0e6;
            const double MC = M * C;
            double db02 = B * (y[2] * v[0] + y[0] * v[2]);
            double dm12 = MC * (y[2] * v[1] + y[1] * v[2]);
            out[0] = -A * v[0] - db02;
            out[1] =  A * v[0] - dm12;
            out[2] =  A * v[0] - db02 - dm12 + C * v[3];
            out[3] =  db02 - C * v[3];
            break;
        }
        case PROB_A9_BURST: {
            double z = y[2];
            double inv_w = 1.0 / c->p_width;
            double inv_w2 = inv_w * inv_w;
            double sum_g = 0.0, sum_gp = 0.0;
            for (int m = 0; m < c->n_centers; m++) {
                double dz = z - c->p_centers[m];
                double g = exp(-(dz * inv_w) * (dz * inv_w));
                sum_g += g;
                sum_gp += g * (-2.0 * dz * inv_w2);
            }
            double sigma = 1.0 + c->p_amp * sum_g;
            double sigma_p = c->p_amp * sum_gp;
            double df1_dz = -sigma_p * (y[1] - cos(z)) - sigma * sin(z) - cos(z)
                          + c->p_kick * c->p_omega_kick * cos(c->p_omega_kick * z);
            out[0] = v[1];
            out[1] = -v[0] - sigma * v[1] + df1_dz * v[2];
            out[2] = 0.0;
            break;
        }
        case PROB_A10_KREISS: {
            for (int64_t i = 0; i < n; i++) {
                double frac = (double)i / 15.0;
                double di = -0.5 - 3.0 * frac * frac;
                double val = (di - 3.0 * c->p_cubic * y[i] * y[i]) * v[i];
                if (i < n - 1) val += c->p_shear * v[i + 1];
                if ((i & 1) == 0) val += c->p_komega * v[i + 1];
                else val -= c->p_komega * v[i - 1];
                out[i] = val;
            }
            break;
        }
        case PROB_B1_PROTHERO: {
            out[0] = c->p_lambda * v[0] + (c->p_lambda * sin(y[1]) - cos(y[1])) * v[1];
            out[1] = 0.0;
            break;
        }
        case PROB_B34_QUERY_DENSITY: {
            double dx = 1.0 / (double)(n + 1);
            double coeff = c->p_diff / (dx * dx);
            double r = c->p_react;
            for (int64_t i = 0; i < n; i++) {
                double vl = (i > 0) ? v[i - 1] : 0.0;
                double vr = (i + 1 < n) ? v[i + 1] : 0.0;
                out[i] = coeff * (vl - 2.0 * v[i] + vr) + r * (1.0 - 2.0 * y[i]) * v[i];
            }
            break;
        }
        case PROB_C12_IMEX_BAND: {
            double dx = 1.0 / (double)(n + 1);
            double inv_dx2 = 1.0 / (dx * dx);
            double inv_2dx = 1.0 / (2.0 * dx);
            double react = c->p_react;
            for (int64_t i = 0; i < n; i++) {
                double vl = (i > 0) ? v[i - 1] : 0.0;
                double vr = (i + 1 < n) ? v[i + 1] : 0.0;
                double vi = v[i], ui = y[i];
                double dL = (c->c_dplus[i] * (vr - vi) - c->c_dminus[i] * (vi - vl)) * inv_dx2;
                double dr = react * (-3.0 * ui * ui + 2.0 * (1.0 + c->p_thresh) * ui - c->p_thresh);
                out[i] = dL - c->c_adv[i] * (vr - vl) * inv_2dx + dr * vi;
            }
            break;
        }
        case PROB_C3_PERIODIC_BURGERS: {
            double dx = c->p_length / (double)n;
            double inv_dx2 = 1.0 / (dx * dx);
            double inv_2dx = 1.0 / (2.0 * dx);
            double nu = c->p_nu, r = c->p_react;
            for (int64_t i = 0; i < n; i++) {
                int64_t im = (i == 0) ? (n - 1) : (i - 1);
                int64_t ip = (i + 1 == n) ? 0 : (i + 1);
                double dL = nu * (v[im] - 2.0 * v[i] + v[ip]) * inv_dx2;
                double dAdv = -(v[i] * (y[ip] - y[im]) + y[i] * (v[ip] - v[im])) * inv_2dx;
                double dR = r * (1.0 - 2.0 * y[i]) * v[i];
                out[i] = dL + dAdv + dR;
            }
            break;
        }
        case PROB_C456_BRUSS2D: {
            int64_t nx = c->nx, ny = c->ny;
            double inv_dx2 = (double)(nx * nx);
            double inv_dy2 = (double)(ny * ny);
            double B = c->active_b, alpha = c->p_alpha, Bp1 = B + 1.0;
            for (int64_t iy = 0; iy < ny; iy++) {
                int64_t ym = (iy > 0) ? (iy - 1) : 0;
                int64_t yp = (iy + 1 < ny) ? (iy + 1) : (ny - 1);
                for (int64_t ix = 0; ix < nx; ix++) {
                    int64_t xm = (ix > 0) ? (ix - 1) : 0;
                    int64_t xp = (ix + 1 < nx) ? (ix + 1) : (nx - 1);
                    int64_t p = iy * nx + ix;
                    int64_t p_xm = iy * nx + xm, p_xp = iy * nx + xp;
                    int64_t p_ym = ym * nx + ix, p_yp = yp * nx + ix;
                    double u = y[2 * p], vv = y[2 * p + 1];
                    double du = v[2 * p], dv = v[2 * p + 1];
                    double lap_du = (v[2 * p_xm] - 2.0 * du + v[2 * p_xp]) * inv_dx2
                                  + (v[2 * p_ym] - 2.0 * du + v[2 * p_yp]) * inv_dy2;
                    double lap_dv = (v[2 * p_xm + 1] - 2.0 * dv + v[2 * p_xp + 1]) * inv_dx2
                                  + (v[2 * p_ym + 1] - 2.0 * dv + v[2 * p_yp + 1]) * inv_dy2;
                    double d_u2v = 2.0 * u * vv * du + u * u * dv;
                    out[2 * p]     = alpha * lap_du + d_u2v - Bp1 * du;
                    out[2 * p + 1] = alpha * lap_dv + B * du - d_u2v;
                }
            }
            break;
        }
        case PROB_D6_FISHER_KPP: {
            double dx = 1.0 / (double)(n + 1);
            double inv = 1.0 / (dx * dx);
            for (int64_t i = 0; i < n; i++) {
                double vl = (i > 0) ? v[i - 1] : 0.0;
                double vr = (i + 1 < n) ? v[i + 1] : 0.0;
                out[i] = (vl - 2.0 * v[i] + vr) * inv + (1.0 - 2.0 * y[i]) * v[i];
            }
            break;
        }
        case PROB_D7_ADR_2D: {
            int64_t nx = c->nx, ny = c->ny;
            double dx = 1.0 / (double)(nx + 1);
            double dy = 1.0 / (double)(ny + 1);
            double inv_dx2 = 1.0 / (dx * dx);
            double inv_dy2 = 1.0 / (dy * dy);
            double inv_2dx = 1.0 / (2.0 * dx);
            double inv_2dy = 1.0 / (2.0 * dy);
            double Dx = c->p_dx_diff, Dy = c->p_dy_diff;
            double ax = c->p_ax, ay = c->p_ay, r = c->p_react;
            for (int64_t iy = 0; iy < ny; iy++) {
                for (int64_t ix = 0; ix < nx; ix++) {
                    int64_t p = iy * nx + ix;
                    double vp = v[p];
                    double vL = (ix > 0) ? v[p - 1] : 0.0;
                    double vR = (ix + 1 < nx) ? v[p + 1] : 0.0;
                    double vD = (iy > 0) ? v[p - nx] : 0.0;
                    double vU = (iy + 1 < ny) ? v[p + nx] : 0.0;
                    out[p] = Dx * (vL - 2.0 * vp + vR) * inv_dx2
                           + Dy * (vD - 2.0 * vp + vU) * inv_dy2
                           - ax * (vR - vL) * inv_2dx
                           - ay * (vU - vD) * inv_2dy
                           + r * (1.0 - 2.0 * y[p]) * vp;
                }
            }
            break;
        }
        case PROB_E4_OSC_EVENTS: {
            double om = c->p_omega, z = c->p_zeta;
            out[0] = v[1];
            out[1] = -(om * om) * v[0] - 2.0 * z * om * v[1];
            break;
        }
        case PROB_E5_GRAZING_EVENTS: {
            double om = c->p_omega;
            out[0] = v[1];
            out[1] = -(om * om) * v[0];
            break;
        }
        case PROB_MOL_EXPORTED: {
            csc_matvec(n, c->l_col_ptr, c->l_row_idx, c->l_values, v, out);
            if (c->mol_react == MOL_REACT_ALLEN_CAHN) {
                for (int64_t i = 0; i < n; i++) {
                    out[i] += (1.0 - 3.0 * y[i] * y[i]) * v[i];
                }
            } else if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
                int64_t ncells = n / 2;
                double feed = c->p_feed, fk = c->p_feed + c->p_kill;
                for (int64_t p = 0; p < ncells; p++) {
                    double u = y[2 * p], vv = y[2 * p + 1];
                    double du = v[2 * p], dv = v[2 * p + 1];
                    double duv2 = vv * vv * du + 2.0 * u * vv * dv;
                    out[2 * p]     += -duv2 - feed * du;
                    out[2 * p + 1] +=  duv2 - fk * dv;
                }
            }
            break;
        }
        case PROB_E1_ROBERTSON_DAE: {
            double d12 = 1.0e4 * (y[2] * v[1] + y[1] * v[2]);
            double d11 = 6.0e7 * y[1] * v[1];
            out[0] = -0.04 * v[0] + d12;
            out[1] =  0.04 * v[0] - d12 - d11;
            out[2] =  v[0] + v[1] + v[2];
            break;
        }
        case PROB_E2_AKZO_DAE: {
            const double k1 = 18.7, k2 = 0.58, k3 = 0.09, k4 = 0.42;
            const double K = 34.4, klA = 3.3, Ks = 115.83;
            double y1g = (y[1] > 1e-30) ? y[1] : 1e-30;
            double sq = sqrt(y1g);
            double inv2sq = 0.5 / sq;
            double y0 = y[0], y0_3 = y0 * y0 * y0, y0_4 = y0_3 * y0;
            double dr1 = 4.0 * k1 * y0_3 * sq * v[0] + k1 * y0_4 * inv2sq * v[1];
            double dr2 = k2 * (y[3] * v[2] + y[2] * v[3]);
            double dr3 = (k2 / K) * (y[4] * v[0] + y0 * v[4]);
            double dr4 = k3 * (y[3] * y[3] * v[0] + 2.0 * y0 * y[3] * v[3]);
            double dr5 = k4 * (y[5] * y[5] * inv2sq * v[1] + 2.0 * y[5] * sq * v[5]);
            double dFin = -klA * v[1];
            out[0] = -2.0 * dr1 + dr2 - dr3 - dr4;
            out[1] = -0.5 * dr1 - dr4 - 0.5 * dr5 + dFin;
            out[2] =  dr1 - dr2 + dr3;
            out[3] = -dr2 + dr3 - 2.0 * dr4;
            out[4] =  dr2 - dr3 + dr5;
            out[5] =  Ks * (y[3] * v[0] + y0 * v[3]) - v[5];
            break;
        }
        case PROB_E3_TRANSISTOR_DAE: {
            const double Uf = 0.026, alpha = 0.99, beta = 1.0e-6;
            const double R0 = 1000.0, R = 9000.0;
            double dg1 = (beta / Uf) * exp((y[1] - y[2]) / Uf) * (v[1] - v[2]);
            double dg2 = (beta / Uf) * exp((y[4] - y[5]) / Uf) * (v[4] - v[5]);
            out[0] = v[0] / R0;
            out[1] = (2.0 / R) * v[1] + (1.0 - alpha) * dg1;
            out[2] = v[2] / R - dg1;
            out[3] = v[3] / R + alpha * dg1;
            out[4] = (2.0 / R) * v[4] + (1.0 - alpha) * dg2;
            out[5] = v[5] / R - dg2;
            out[6] = v[6] / R + alpha * dg2;
            out[7] = v[7] / R;
            break;
        }
        default:
            memset(out, 0, (size_t)n * sizeof(double));
            break;
    }
}

/* ---------------- Analytic Dense Jacobian (ODE) ---------------- */

void eval_jac_dense(const CaseSpec *c, double t, const double *y, SUNMatrix J) {
    (void)t;
    SUNMatZero(J);
    int64_t n = c->n;
    switch (c->prob) {
        case PROB_A1_ROBERTSON: {
            SM_ELEMENT_D(J, 0, 0) = -0.04;
            SM_ELEMENT_D(J, 0, 1) =  1.0e4 * y[2];
            SM_ELEMENT_D(J, 0, 2) =  1.0e4 * y[1];
            SM_ELEMENT_D(J, 1, 0) =  0.04;
            SM_ELEMENT_D(J, 1, 1) = -1.0e4 * y[2] - 6.0e7 * y[1];
            SM_ELEMENT_D(J, 1, 2) = -1.0e4 * y[1];
            SM_ELEMENT_D(J, 2, 1) =  6.0e7 * y[1];
            break;
        }
        case PROB_A2_HIRES: {
            SM_ELEMENT_D(J, 0, 0) = -1.71;  SM_ELEMENT_D(J, 0, 1) = 0.43;   SM_ELEMENT_D(J, 0, 2) = 8.32;
            SM_ELEMENT_D(J, 1, 0) =  1.71;  SM_ELEMENT_D(J, 1, 1) = -8.75;
            SM_ELEMENT_D(J, 2, 2) = -10.03; SM_ELEMENT_D(J, 2, 3) = 0.43;   SM_ELEMENT_D(J, 2, 4) = 0.035;
            SM_ELEMENT_D(J, 3, 1) =  8.32;  SM_ELEMENT_D(J, 3, 2) = 1.71;   SM_ELEMENT_D(J, 3, 3) = -1.12;
            SM_ELEMENT_D(J, 4, 4) = -1.745; SM_ELEMENT_D(J, 4, 5) = 0.43;   SM_ELEMENT_D(J, 4, 6) = 0.43;
            SM_ELEMENT_D(J, 5, 3) =  0.69;  SM_ELEMENT_D(J, 5, 4) = 1.71;
            SM_ELEMENT_D(J, 5, 5) = -280.0 * y[7] - 0.43;
            SM_ELEMENT_D(J, 5, 6) =  0.69;  SM_ELEMENT_D(J, 5, 7) = -280.0 * y[5];
            SM_ELEMENT_D(J, 6, 5) =  280.0 * y[7]; SM_ELEMENT_D(J, 6, 6) = -1.81; SM_ELEMENT_D(J, 6, 7) = 280.0 * y[5];
            SM_ELEMENT_D(J, 7, 5) = -280.0 * y[7]; SM_ELEMENT_D(J, 7, 6) =  1.81; SM_ELEMENT_D(J, 7, 7) = -280.0 * y[5];
            break;
        }
        case PROB_A3_OREGONATOR: {
            const double s = 77.27, w = 0.161, q = 8.375e-6;
            SM_ELEMENT_D(J, 0, 0) = s * (1.0 - y[1] - 2.0 * q * y[0]);
            SM_ELEMENT_D(J, 0, 1) = s * (1.0 - y[0]);
            SM_ELEMENT_D(J, 1, 0) = -y[1] / s;
            SM_ELEMENT_D(J, 1, 1) = -(1.0 + y[0]) / s;
            SM_ELEMENT_D(J, 1, 2) = 1.0 / s;
            SM_ELEMENT_D(J, 2, 0) = w;
            SM_ELEMENT_D(J, 2, 2) = -w;
            break;
        }
        case PROB_VDP: {
            SM_ELEMENT_D(J, 0, 1) = 1.0;
            SM_ELEMENT_D(J, 1, 0) = -2.0 * c->p_mu * y[0] * y[1] - 1.0;
            SM_ELEMENT_D(J, 1, 1) = c->p_mu * (1.0 - y[0] * y[0]);
            break;
        }
        case PROB_A7_POLLUTION20: {
            for (int j = 0; j < 20; j++) {
                double dr[25];
                for (int m = 0; m < 25; m++) {
                    int a = POLL_A[m], b = POLL_B[m];
                    if (b < 0) {
                        dr[m] = (a == j) ? POLL_K[m] : 0.0;
                    } else {
                        double val = 0.0;
                        if (a == j) val += POLL_K[m] * y[b];
                        if (b == j) val += POLL_K[m] * y[a];
                        dr[m] = val;
                    }
                }
                apply_poll_stoich(dr, SM_COLUMN_D(J, j));
            }
            break;
        }
        case PROB_A8_E5: {
            const double A = 7.89e-10, B = 1.1e7, C = 1.13e3, M = 1.0e6;
            const double MC = M * C;
            SM_ELEMENT_D(J, 0, 0) = -A - B * y[2];
            SM_ELEMENT_D(J, 0, 2) = -B * y[0];
            SM_ELEMENT_D(J, 1, 0) =  A;
            SM_ELEMENT_D(J, 1, 1) = -MC * y[2];
            SM_ELEMENT_D(J, 1, 2) = -MC * y[1];
            SM_ELEMENT_D(J, 2, 0) =  A - B * y[2];
            SM_ELEMENT_D(J, 2, 1) = -MC * y[2];
            SM_ELEMENT_D(J, 2, 2) = -B * y[0] - MC * y[1];
            SM_ELEMENT_D(J, 2, 3) =  C;
            SM_ELEMENT_D(J, 3, 0) =  B * y[2];
            SM_ELEMENT_D(J, 3, 2) =  B * y[0];
            SM_ELEMENT_D(J, 3, 3) = -C;
            break;
        }
        case PROB_A9_BURST: {
            double z = y[2];
            double inv_w = 1.0 / c->p_width;
            double inv_w2 = inv_w * inv_w;
            double sum_g = 0.0, sum_gp = 0.0;
            for (int m = 0; m < c->n_centers; m++) {
                double dz = z - c->p_centers[m];
                double g = exp(-(dz * inv_w) * (dz * inv_w));
                sum_g += g;
                sum_gp += g * (-2.0 * dz * inv_w2);
            }
            double sigma = 1.0 + c->p_amp * sum_g;
            double sigma_p = c->p_amp * sum_gp;
            SM_ELEMENT_D(J, 0, 1) = 1.0;
            SM_ELEMENT_D(J, 1, 0) = -1.0;
            SM_ELEMENT_D(J, 1, 1) = -sigma;
            SM_ELEMENT_D(J, 1, 2) = -sigma_p * (y[1] - cos(z)) - sigma * sin(z) - cos(z)
                                  + c->p_kick * c->p_omega_kick * cos(c->p_omega_kick * z);
            break;
        }
        case PROB_A10_KREISS: {
            for (int64_t i = 0; i < n; i++) {
                double frac = (double)i / 15.0;
                double di = -0.5 - 3.0 * frac * frac;
                SM_ELEMENT_D(J, i, i) = di - 3.0 * c->p_cubic * y[i] * y[i];
                if (i < n - 1) SM_ELEMENT_D(J, i, i + 1) += c->p_shear;
                if ((i & 1) == 0) SM_ELEMENT_D(J, i, i + 1) += c->p_komega;
                else SM_ELEMENT_D(J, i, i - 1) -= c->p_komega;
            }
            break;
        }
        case PROB_B1_PROTHERO: {
            SM_ELEMENT_D(J, 0, 0) = c->p_lambda;
            SM_ELEMENT_D(J, 0, 1) = c->p_lambda * sin(y[1]) - cos(y[1]);
            break;
        }
        case PROB_E4_OSC_EVENTS: {
            double om = c->p_omega, z = c->p_zeta;
            SM_ELEMENT_D(J, 0, 1) = 1.0;
            SM_ELEMENT_D(J, 1, 0) = -(om * om);
            SM_ELEMENT_D(J, 1, 1) = -2.0 * z * om;
            break;
        }
        case PROB_E5_GRAZING_EVENTS: {
            double om = c->p_omega;
            SM_ELEMENT_D(J, 0, 1) = 1.0;
            SM_ELEMENT_D(J, 1, 0) = -(om * om);
            break;
        }
        default: {
            /* Generic fallback via CSC values if available */
            if (c->has_jac_csc) {
                double *vals = (double *)xcalloc((size_t)(c->j_nnz > 0 ? c->j_nnz : 1), sizeof(double));
                eval_jac_csc_vals(c, t, y, vals);
                for (int64_t j = 0; j < n; j++) {
                    for (int64_t k = c->j_col_ptr[j]; k < c->j_col_ptr[j + 1]; k++) {
                        SM_ELEMENT_D(J, c->j_row_idx[k], j) = vals[k];
                    }
                }
                free(vals);
            }
            break;
        }
    }
}

/* ---------------- Analytic Banded Jacobian (ODE) ---------------- */

void eval_jac_band(const CaseSpec *c, double t, const double *y, SUNMatrix J) {
    (void)t;
    SUNMatZero(J);
    int64_t n = c->n;
    if (c->prob == PROB_B34_QUERY_DENSITY) {
        double dx = 1.0 / (double)(n + 1);
        double coeff = c->p_diff / (dx * dx);
        double r = c->p_react;
        for (int64_t i = 0; i < n; i++) {
            if (i > 0) SM_ELEMENT_B(J, i, i - 1) = coeff;
            SM_ELEMENT_B(J, i, i) = -2.0 * coeff + r * (1.0 - 2.0 * y[i]);
            if (i + 1 < n) SM_ELEMENT_B(J, i, i + 1) = coeff;
        }
    } else if (c->prob == PROB_C12_IMEX_BAND) {
        double dx = 1.0 / (double)(n + 1);
        double inv_dx2 = 1.0 / (dx * dx);
        double inv_2dx = 1.0 / (2.0 * dx);
        double react = c->p_react, th = c->p_thresh;
        for (int64_t i = 0; i < n; i++) {
            double ui = y[i];
            if (i > 0) SM_ELEMENT_B(J, i, i - 1) = c->c_dminus[i] * inv_dx2 + c->c_adv[i] * inv_2dx;
            SM_ELEMENT_B(J, i, i) = -(c->c_dplus[i] + c->c_dminus[i]) * inv_dx2
                                  + react * (-3.0 * ui * ui + 2.0 * (1.0 + th) * ui - th);
            if (i + 1 < n) SM_ELEMENT_B(J, i, i + 1) = c->c_dplus[i] * inv_dx2 - c->c_adv[i] * inv_2dx;
        }
    } else if (c->prob == PROB_D6_FISHER_KPP) {
        double dx = 1.0 / (double)(n + 1);
        double inv = 1.0 / (dx * dx);
        for (int64_t i = 0; i < n; i++) {
            if (i > 0) SM_ELEMENT_B(J, i, i - 1) = inv;
            SM_ELEMENT_B(J, i, i) = -2.0 * inv + (1.0 - 2.0 * y[i]);
            if (i + 1 < n) SM_ELEMENT_B(J, i, i + 1) = inv;
        }
    } else if (c->prob == PROB_D7_ADR_2D) {
        int64_t nx = c->nx, ny = c->ny;
        double dx = 1.0 / (double)(nx + 1);
        double dy = 1.0 / (double)(ny + 1);
        double c_x = c->p_dx_diff / (dx * dx);
        double c_y = c->p_dy_diff / (dy * dy);
        double a_x = c->p_ax / (2.0 * dx);
        double a_y = c->p_ay / (2.0 * dy);
        double r = c->p_react;
        for (int64_t iy = 0; iy < ny; iy++) {
            for (int64_t ix = 0; ix < nx; ix++) {
                int64_t p = iy * nx + ix;
                if (iy > 0)      SM_ELEMENT_B(J, p, p - nx) = c_y + a_y;
                if (ix > 0)      SM_ELEMENT_B(J, p, p - 1)  = c_x + a_x;
                SM_ELEMENT_B(J, p, p) = -2.0 * c_x - 2.0 * c_y + r * (1.0 - 2.0 * y[p]);
                if (ix + 1 < nx) SM_ELEMENT_B(J, p, p + 1)  = c_x - a_x;
                if (iy + 1 < ny) SM_ELEMENT_B(J, p, p + nx) = c_y - a_y;
            }
        }
    } else if (c->prob == PROB_A10_KREISS) {
        for (int64_t i = 0; i < n; i++) {
            double frac = (double)i / 15.0;
            double di = -0.5 - 3.0 * frac * frac;
            SM_ELEMENT_B(J, i, i) = di - 3.0 * c->p_cubic * y[i] * y[i];
            if (i < n - 1) SM_ELEMENT_B(J, i, i + 1) += c->p_shear;
            if ((i & 1) == 0) SM_ELEMENT_B(J, i, i + 1) += c->p_komega;
            else SM_ELEMENT_B(J, i, i - 1) -= c->p_komega;
        }
    }
}

/* ---------------- Analytic Sparse CSC Jacobian Values ---------------- */

void eval_jac_csc_vals(const CaseSpec *c, double t, const double *y, double *vals) {
    int64_t n = c->n;
    if (c->prob == PROB_B34_QUERY_DENSITY) {
        double dx = 1.0 / (double)(n + 1);
        double coeff = c->p_diff / (dx * dx);
        double r = c->p_react;
        for (int64_t j = 0; j < n; j++) {
            int64_t k = c->j_col_ptr[j];
            if (j > 0) vals[k++] = coeff;
            vals[k++] = -2.0 * coeff + r * (1.0 - 2.0 * y[j]);
            if (j + 1 < n) vals[k++] = coeff;
        }
    } else if (c->prob == PROB_C12_IMEX_BAND) {
        double dx = 1.0 / (double)(n + 1);
        double inv_dx2 = 1.0 / (dx * dx);
        double inv_2dx = 1.0 / (2.0 * dx);
        double react = c->p_react, th = c->p_thresh;
        for (int64_t j = 0; j < n; j++) {
            int64_t k = c->j_col_ptr[j];
            if (j > 0) {
                /* Row j-1, col j: J[j-1, j] */
                vals[k++] = c->c_dplus[j - 1] * inv_dx2 - c->c_adv[j - 1] * inv_2dx;
            }
            double uj = y[j];
            vals[k++] = -(c->c_dplus[j] + c->c_dminus[j]) * inv_dx2
                      + react * (-3.0 * uj * uj + 2.0 * (1.0 + th) * uj - th);
            if (j + 1 < n) {
                /* Row j+1, col j: J[j+1, j] */
                vals[k++] = c->c_dminus[j + 1] * inv_dx2 + c->c_adv[j + 1] * inv_2dx;
            }
        }
    } else if (c->prob == PROB_C3_PERIODIC_BURGERS) {
        double dx = c->p_length / (double)n;
        double coeff = c->p_nu / (dx * dx);
        double inv_2dx = 1.0 / (2.0 * dx);
        double r = c->p_react;
        for (int64_t j = 0; j < n; j++) {
            int64_t r_prev = (j == 0) ? (n - 1) : (j - 1);
            int64_t r_next = (j + 1 == n) ? 0 : (j + 1);
            for (int64_t k = c->j_col_ptr[j]; k < c->j_col_ptr[j + 1]; k++) {
                int64_t row = c->j_row_idx[k];
                if (row == j) {
                    vals[k] = -2.0 * coeff - (y[r_next] - y[r_prev]) * inv_2dx + r * (1.0 - 2.0 * y[j]);
                } else if (row == r_prev) {
                    /* Row r_prev has ip(r_prev) == j -> J[r_prev, j] = coeff - y[r_prev]*inv_2dx */
                    vals[k] = coeff - y[r_prev] * inv_2dx;
                } else {
                    /* Row r_next has im(r_next) == j -> J[r_next, j] = coeff + y[r_next]*inv_2dx */
                    vals[k] = coeff + y[r_next] * inv_2dx;
                }
            }
        }
    } else if (c->prob == PROB_C456_BRUSS2D) {
        int64_t nx = c->nx, ny = c->ny;
        double inv_dx2 = (double)(nx * nx);
        double inv_dy2 = (double)(ny * ny);
        double B = c->active_b, alpha = c->p_alpha, Bp1 = B + 1.0;
        double ax = alpha * inv_dx2, ay = alpha * inv_dy2;
        for (int64_t iy = 0; iy < ny; iy++) {
            double diag_y = ((iy > 0 ? -1.0 : 0.0) + (iy + 1 < ny ? -1.0 : 0.0)) * ay;
            for (int64_t ix = 0; ix < nx; ix++) {
                double diag_x = ((ix > 0 ? -1.0 : 0.0) + (ix + 1 < nx ? -1.0 : 0.0)) * ax;
                double d_lap = diag_x + diag_y;
                int64_t p = iy * nx + ix;
                double u = y[2 * p], v = y[2 * p + 1];
                double two_uv = 2.0 * u * v, u2 = u * u;

                /* Column 2*p */
                int64_t k = c->j_col_ptr[2 * p];
                if (iy > 0) vals[k++] = ay;
                if (ix > 0) vals[k++] = ax;
                vals[k++] = d_lap + two_uv - Bp1;
                vals[k++] = B - two_uv;
                if (ix + 1 < nx) vals[k++] = ax;
                if (iy + 1 < ny) vals[k++] = ay;

                /* Column 2*p + 1 */
                k = c->j_col_ptr[2 * p + 1];
                if (iy > 0) vals[k++] = ay;
                if (ix > 0) vals[k++] = ax;
                vals[k++] = u2;
                vals[k++] = d_lap - u2;
                if (ix + 1 < nx) vals[k++] = ax;
                if (iy + 1 < ny) vals[k++] = ay;
            }
        }
    } else if (c->prob == PROB_D6_FISHER_KPP) {
        double dx = 1.0 / (double)(n + 1);
        double inv = 1.0 / (dx * dx);
        for (int64_t j = 0; j < n; j++) {
            int64_t k = c->j_col_ptr[j];
            if (j > 0) vals[k++] = inv;
            vals[k++] = -2.0 * inv + (1.0 - 2.0 * y[j]);
            if (j + 1 < n) vals[k++] = inv;
        }
    } else if (c->prob == PROB_D7_ADR_2D) {
        int64_t nx = c->nx, ny = c->ny;
        double dx = 1.0 / (double)(nx + 1);
        double dy = 1.0 / (double)(ny + 1);
        double c_x = c->p_dx_diff / (dx * dx);
        double c_y = c->p_dy_diff / (dy * dy);
        double a_x = c->p_ax / (2.0 * dx);
        double a_y = c->p_ay / (2.0 * dy);
        double r = c->p_react;
        for (int64_t iy = 0; iy < ny; iy++) {
            for (int64_t ix = 0; ix < nx; ix++) {
                int64_t p = iy * nx + ix;
                int64_t k = c->j_col_ptr[p];
                /* Row p - nx, col p: J[p-nx, p] = c_y - a_y */
                if (iy > 0) vals[k++] = c_y - a_y;
                /* Row p - 1, col p: J[p-1, p] = c_x - a_x */
                if (ix > 0) vals[k++] = c_x - a_x;
                /* Row p, col p */
                vals[k++] = -2.0 * c_x - 2.0 * c_y + r * (1.0 - 2.0 * y[p]);
                /* Row p + 1, col p: J[p+1, p] = c_x + a_x */
                if (ix + 1 < nx) vals[k++] = c_x + a_x;
                /* Row p + nx, col p: J[p+nx, p] = c_y + a_y */
                if (iy + 1 < ny) vals[k++] = c_y + a_y;
            }
        }
    } else if (c->prob == PROB_MOL_EXPORTED) {
        memset(vals, 0, (size_t)c->j_nnz * sizeof(double));
        for (int64_t k = 0; k < c->l_nnz; k++) {
            vals[c->l_to_j[k]] += c->l_values[k];
        }
        if (c->mol_react == MOL_REACT_ALLEN_CAHN) {
            for (int64_t i = 0; i < n; i++) {
                vals[c->diag_to_j[i]] += 1.0 - 3.0 * y[i] * y[i];
            }
        } else if (c->mol_react == MOL_REACT_GRAY_SCOTT) {
            int64_t ncells = n / 2;
            double feed = c->p_feed, fk = c->p_feed + c->p_kill;
            for (int64_t p = 0; p < ncells; p++) {
                double u = y[2 * p], v = y[2 * p + 1];
                double v2 = v * v, two_uv = 2.0 * u * v;
                vals[c->diag_to_j[2 * p]]     += -v2 - feed;
                vals[c->gs_uv_to_j[p]]        += -two_uv;
                vals[c->gs_vu_to_j[p]]        +=  v2;
                vals[c->diag_to_j[2 * p + 1]] +=  two_uv - fk;
            }
        }
    } else if (!c->is_dae && c->n <= 64) {
        /* Dense-as-CSC fallback for small ODEs */
        SUNContext tmp_ctx = NULL;
        if (SUNContext_Create(NULL, &tmp_ctx) == 0) {
            SUNMatrix D = SUNDenseMatrix((sunindextype)n, (sunindextype)n, tmp_ctx);
            eval_jac_dense(c, t, y, D);
            for (int64_t j = 0; j < n; j++) {
                for (int64_t i = 0; i < n; i++) {
                    vals[j * n + i] = SM_ELEMENT_D(D, i, j);
                }
            }
            SUNMatDestroy(D);
            SUNContext_Free(&tmp_ctx);
        }
    }
}

/* ---------------- Suite E DAE Functions (M*yp - f(t, y) = 0) ---------------- */

void eval_dae_f(const CaseSpec *c, double t, const double *y, double *f) {
    if (c->prob == PROB_E1_ROBERTSON_DAE) {
        f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        f[1] =  0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        f[2] =  y[0] + y[1] + y[2] - 1.0;
    } else if (c->prob == PROB_E2_AKZO_DAE) {
        const double k1 = 18.7, k2 = 0.58, k3 = 0.09, k4 = 0.42;
        const double K = 34.4, klA = 3.3, Ks = 115.83, pCO2 = 0.9, H = 737.0;
        double y1p = (y[1] > 0.0) ? y[1] : 0.0;
        double sq = sqrt(y1p);
        double y0_2 = y[0] * y[0], y0_4 = y0_2 * y0_2;
        double r1 = k1 * y0_4 * sq;
        double r2 = k2 * y[2] * y[3];
        double r3 = (k2 / K) * y[0] * y[4];
        double r4 = k3 * y[0] * y[3] * y[3];
        double r5 = k4 * y[5] * y[5] * sq;
        double Fin = klA * (pCO2 / H - y[1]);
        f[0] = -2.0 * r1 + r2 - r3 - r4;
        f[1] = -0.5 * r1 - r4 - 0.5 * r5 + Fin;
        f[2] =  r1 - r2 + r3;
        f[3] = -r2 + r3 - 2.0 * r4;
        f[4] =  r2 - r3 + r5;
        f[5] =  Ks * y[0] * y[3] - y[5];
    } else if (c->prob == PROB_E3_TRANSISTOR_DAE) {
        const double Ub = 6.0, Uf = 0.026, alpha = 0.99, beta = 1.0e-6;
        const double R0 = 1000.0, R = 9000.0;
        double Ue = 0.1 * sin(200.0 * BENCH_PI * t);
        double g1 = beta * expm1((y[1] - y[2]) / Uf);
        double g2 = beta * expm1((y[4] - y[5]) / Uf);
        f[0] = (y[0] - Ue) / R0;
        f[1] = y[1] / R + (y[1] - Ub) / R + (1.0 - alpha) * g1;
        f[2] = y[2] / R - g1;
        f[3] = (y[3] - Ub) / R + alpha * g1;
        f[4] = y[4] / R + (y[4] - Ub) / R + (1.0 - alpha) * g2;
        f[5] = y[5] / R - g2;
        f[6] = (y[6] - Ub) / R + alpha * g2;
        f[7] = y[7] / R;
    }
}

void eval_dae_M_vec(const CaseSpec *c, const double *v, double *Mv) {
    if (c->prob == PROB_E1_ROBERTSON_DAE) {
        Mv[0] = v[0]; Mv[1] = v[1]; Mv[2] = 0.0;
    } else if (c->prob == PROB_E2_AKZO_DAE) {
        Mv[0] = v[0]; Mv[1] = v[1]; Mv[2] = v[2];
        Mv[3] = v[3]; Mv[4] = v[4]; Mv[5] = 0.0;
    } else if (c->prob == PROB_E3_TRANSISTOR_DAE) {
        const double C1 = 1.0e-6, C2 = 2.0e-6, C3 = 3.0e-6, C4 = 4.0e-6, C5 = 5.0e-6;
        Mv[0] = -C1 * v[0] + C1 * v[1];
        Mv[1] =  C1 * v[0] - C1 * v[1];
        Mv[2] = -C2 * v[2];
        Mv[3] = -C3 * v[3] + C3 * v[4];
        Mv[4] =  C3 * v[3] - C3 * v[4];
        Mv[5] = -C4 * v[5];
        Mv[6] = -C5 * v[6] + C5 * v[7];
        Mv[7] =  C5 * v[6] - C5 * v[7];
    }
}

void eval_dae_res(const CaseSpec *c, double t, const double *y, const double *yp, double *res) {
    double Myp[8], f[8];
    eval_dae_M_vec(c, yp, Myp);
    eval_dae_f(c, t, y, f);
    for (int64_t i = 0; i < c->n; i++) {
        res[i] = Myp[i] - f[i];
    }
}

/* Exact IDA Jacobian: dF/dy + cj * dF/dyp = cj * M - df/dy */
void eval_dae_jac_dense(const CaseSpec *c, double t, double cj, const double *y, const double *yp, SUNMatrix J) {
    (void)t; (void)yp;
    SUNMatZero(J);
    if (c->prob == PROB_E1_ROBERTSON_DAE) {
        SM_ELEMENT_D(J, 0, 0) = cj + 0.04;
        SM_ELEMENT_D(J, 0, 1) = -1.0e4 * y[2];
        SM_ELEMENT_D(J, 0, 2) = -1.0e4 * y[1];
        SM_ELEMENT_D(J, 1, 0) = -0.04;
        SM_ELEMENT_D(J, 1, 1) = cj + 1.0e4 * y[2] + 6.0e7 * y[1];
        SM_ELEMENT_D(J, 1, 2) =  1.0e4 * y[1];
        SM_ELEMENT_D(J, 2, 0) = -1.0;
        SM_ELEMENT_D(J, 2, 1) = -1.0;
        SM_ELEMENT_D(J, 2, 2) = -1.0;
    } else if (c->prob == PROB_E2_AKZO_DAE) {
        const double k1 = 18.7, k2 = 0.58, k3 = 0.09, k4 = 0.42;
        const double K = 34.4, klA = 3.3, Ks = 115.83;
        double y1g = (y[1] > 1e-30) ? y[1] : 1e-30;
        double sq = sqrt(y1g);
        double inv2sq = 0.5 / sq;
        double y0 = y[0], y0_3 = y0 * y0 * y0, y0_4 = y0_3 * y0;

        double dr1_0 = 4.0 * k1 * y0_3 * sq;
        double dr1_1 = k1 * y0_4 * inv2sq;
        double dr2_2 = k2 * y[3];
        double dr2_3 = k2 * y[2];
        double dr3_0 = (k2 / K) * y[4];
        double dr3_4 = (k2 / K) * y0;
        double dr4_0 = k3 * y[3] * y[3];
        double dr4_3 = 2.0 * k3 * y0 * y[3];
        double dr5_1 = k4 * y[5] * y[5] * inv2sq;
        double dr5_5 = 2.0 * k4 * y[5] * sq;

        /* -df/dy */
        SM_ELEMENT_D(J, 0, 0) = cj - (-2.0 * dr1_0 - dr3_0 - dr4_0);
        SM_ELEMENT_D(J, 0, 1) = -(-2.0 * dr1_1);
        SM_ELEMENT_D(J, 0, 2) = -(dr2_2);
        SM_ELEMENT_D(J, 0, 3) = -(dr2_3 - dr4_3);
        SM_ELEMENT_D(J, 0, 4) = -(-dr3_4);

        SM_ELEMENT_D(J, 1, 0) = -(-0.5 * dr1_0 - dr4_0);
        SM_ELEMENT_D(J, 1, 1) = cj - (-0.5 * dr1_1 - 0.5 * dr5_1 - klA);
        SM_ELEMENT_D(J, 1, 3) = -(-dr4_3);
        SM_ELEMENT_D(J, 1, 5) = -(-0.5 * dr5_5);

        SM_ELEMENT_D(J, 2, 0) = -(dr1_0 + dr3_0);
        SM_ELEMENT_D(J, 2, 1) = -(dr1_1);
        SM_ELEMENT_D(J, 2, 2) = cj - (-dr2_2);
        SM_ELEMENT_D(J, 2, 3) = -(-dr2_3);
        SM_ELEMENT_D(J, 2, 4) = -(dr3_4);

        SM_ELEMENT_D(J, 3, 0) = -(dr3_0 - 2.0 * dr4_0);
        SM_ELEMENT_D(J, 3, 2) = -(-dr2_2);
        SM_ELEMENT_D(J, 3, 3) = cj - (-dr2_3 - 2.0 * dr4_3);
        SM_ELEMENT_D(J, 3, 4) = -(dr3_4);

        SM_ELEMENT_D(J, 4, 0) = -(-dr3_0);
        SM_ELEMENT_D(J, 4, 1) = -(dr5_1);
        SM_ELEMENT_D(J, 4, 2) = -(dr2_2);
        SM_ELEMENT_D(J, 4, 3) = -(dr2_3);
        SM_ELEMENT_D(J, 4, 4) = cj - (-dr3_4);
        SM_ELEMENT_D(J, 4, 5) = -(dr5_5);

        SM_ELEMENT_D(J, 5, 0) = -(Ks * y[3]);
        SM_ELEMENT_D(J, 5, 3) = -(Ks * y0);
        SM_ELEMENT_D(J, 5, 5) = -(-1.0);
    } else if (c->prob == PROB_E3_TRANSISTOR_DAE) {
        const double Uf = 0.026, alpha = 0.99, beta = 1.0e-6;
        const double R0 = 1000.0, R = 9000.0;
        const double C1 = 1.0e-6, C2 = 2.0e-6, C3 = 3.0e-6, C4 = 4.0e-6, C5 = 5.0e-6;
        double g1p = (beta / Uf) * exp((y[1] - y[2]) / Uf);
        double g2p = (beta / Uf) * exp((y[4] - y[5]) / Uf);

        /* cj * M */
        SM_ELEMENT_D(J, 0, 0) = -cj * C1; SM_ELEMENT_D(J, 0, 1) =  cj * C1;
        SM_ELEMENT_D(J, 1, 0) =  cj * C1; SM_ELEMENT_D(J, 1, 1) = -cj * C1;
        SM_ELEMENT_D(J, 2, 2) = -cj * C2;
        SM_ELEMENT_D(J, 3, 3) = -cj * C3; SM_ELEMENT_D(J, 3, 4) =  cj * C3;
        SM_ELEMENT_D(J, 4, 3) =  cj * C3; SM_ELEMENT_D(J, 4, 4) = -cj * C3;
        SM_ELEMENT_D(J, 5, 5) = -cj * C4;
        SM_ELEMENT_D(J, 6, 6) = -cj * C5; SM_ELEMENT_D(J, 6, 7) =  cj * C5;
        SM_ELEMENT_D(J, 7, 6) =  cj * C5; SM_ELEMENT_D(J, 7, 7) = -cj * C5;

        /* Subtract df/dy */
        SM_ELEMENT_D(J, 0, 0) -= 1.0 / R0;

        SM_ELEMENT_D(J, 1, 1) -= (2.0 / R) + (1.0 - alpha) * g1p;
        SM_ELEMENT_D(J, 1, 2) -= -(1.0 - alpha) * g1p;

        SM_ELEMENT_D(J, 2, 1) -= -g1p;
        SM_ELEMENT_D(J, 2, 2) -= (1.0 / R) + g1p;

        SM_ELEMENT_D(J, 3, 1) -=  alpha * g1p;
        SM_ELEMENT_D(J, 3, 2) -= -alpha * g1p;
        SM_ELEMENT_D(J, 3, 3) -=  1.0 / R;

        SM_ELEMENT_D(J, 4, 4) -= (2.0 / R) + (1.0 - alpha) * g2p;
        SM_ELEMENT_D(J, 4, 5) -= -(1.0 - alpha) * g2p;

        SM_ELEMENT_D(J, 5, 4) -= -g2p;
        SM_ELEMENT_D(J, 5, 5) -= (1.0 / R) + g2p;

        SM_ELEMENT_D(J, 6, 4) -=  alpha * g2p;
        SM_ELEMENT_D(J, 6, 5) -= -alpha * g2p;
        SM_ELEMENT_D(J, 6, 6) -=  1.0 / R;

        SM_ELEMENT_D(J, 7, 7) -=  1.0 / R;
    }
}

void compute_dae_consistent_yp0(const CaseSpec *c, double *yp0) {
    if (c->prob == PROB_E1_ROBERTSON_DAE) {
        double f0[3];
        eval_dae_f(c, c->t0, c->y0, f0);
        yp0[0] = f0[0];
        yp0[1] = f0[1];
        yp0[2] = -(yp0[0] + yp0[1]);
    } else if (c->prob == PROB_E2_AKZO_DAE) {
        const double Ks = 115.83;
        double f0[6];
        eval_dae_f(c, c->t0, c->y0, f0);
        for (int i = 0; i < 5; i++) yp0[i] = f0[i];
        /* Differentiated algebraic constraint: d/dt(Ks*y0*y3 - y5) = 0 */
        yp0[5] = Ks * (yp0[0] * c->y0[3] + c->y0[0] * yp0[3]);
    } else if (c->prob == PROB_E3_TRANSISTOR_DAE) {
        /* Exact consistent yp0 satisfying BOTH M*yp0 = f(t0, y0) AND differentiated
         * algebraic constraints d/dt(f0+f1)=0, d/dt(f3+f4)=0, d/dt(f6+f7)=0. */
        const double Uf = 0.026, alpha = 0.99, beta = 1.0e-6;
        const double R0 = 1000.0, R = 9000.0;
        const double C1 = 1.0e-6, C2 = 2.0e-6, C3 = 3.0e-6, C4 = 4.0e-6, C5 = 5.0e-6;
        double f0[8];
        eval_dae_f(c, c->t0, c->y0, f0);
        double Ue_p = 20.0 * BENCH_PI * cos(200.0 * BENCH_PI * c->t0);
        double g1p = (beta / Uf) * exp((c->y0[1] - c->y0[2]) / Uf);
        double g2p = (beta / Uf) * exp((c->y0[4] - c->y0[5]) / Uf);

        /* Direct rows: -C2*yp2 = f2, -C4*yp5 = f5 */
        double yp2 = -f0[2] / C2;
        double yp5 = -f0[5] / C4;

        /* Pair (0,1): -C1*(yp0 - yp1) = f0 => yp0 = yp1 - f0/C1.
         * Differentiated f0+f1=0:
         * (yp0 - Ue_p)/R0 + (2/R)*yp1 + (1-alpha)*g1p*(yp1 - yp2) = 0 */
        double d01 = -f0[0] / C1;
        double a1 = (1.0 / R0) + (2.0 / R) + (1.0 - alpha) * g1p;
        double rhs1 = (Ue_p - d01) / R0 + (1.0 - alpha) * g1p * yp2;
        double yp1 = rhs1 / a1;
        double yp0_v = yp1 + d01;

        /* Pair (3,4): -C3*(yp3 - yp4) = f3 => yp3 = yp4 - f3/C3.
         * Differentiated f3+f4=0:
         * yp3/R + alpha*g1p*(yp1 - yp2) + (2/R)*yp4 + (1-alpha)*g2p*(yp4 - yp5) = 0 */
        double d34 = -f0[3] / C3;
        double a2 = (3.0 / R) + (1.0 - alpha) * g2p;
        double rhs2 = -d34 / R - alpha * g1p * (yp1 - yp2) + (1.0 - alpha) * g2p * yp5;
        double yp4 = rhs2 / a2;
        double yp3 = yp4 + d34;

        /* Pair (6,7): -C5*(yp6 - yp7) = f6 => yp6 = yp7 - f6/C5.
         * Differentiated f6+f7=0:
         * yp6/R + alpha*g2p*(yp4 - yp5) + yp7/R = 0 */
        double d67 = -f0[6] / C5;
        double a3 = 2.0 / R;
        double rhs3 = -d67 / R - alpha * g2p * (yp4 - yp5);
        double yp7 = rhs3 / a3;
        double yp6 = yp7 + d67;

        yp0[0] = yp0_v; yp0[1] = yp1; yp0[2] = yp2; yp0[3] = yp3;
        yp0[4] = yp4;   yp0[5] = yp5; yp0[6] = yp6; yp0[7] = yp7;
    }
}

/* ---------------- Suite E Event Root Functions ---------------- */

void eval_events_g(const CaseSpec *c, double t, const double *y, double *gout) {
    (void)t;
    if (c->prob == PROB_E4_OSC_EVENTS) {
        gout[0] = y[0] - c->p_threshold;
    } else if (c->prob == PROB_E5_GRAZING_EVENTS) {
        /* Event A: exact tangent touch (y0 - 1)^2 = 0
         * Event B: sub-step double crossing y0 - (1 - double_eps) = y0 - 0.9999 = 0 */
        double dA = y[0] - c->p_tangent_level;
        gout[0] = dA * dA;
        gout[1] = y[0] - (c->p_tangent_level - c->p_double_eps);
    }
}

const char *event_label(const CaseSpec *c, int idx) {
    if (c->prob == PROB_E4_OSC_EVENTS) {
        return "crossing_y0_0p25";
    }
    if (c->prob == PROB_E5_GRAZING_EVENTS) {
        return (idx == 0) ? "event_A_tangent" : "event_B_double_crossing";
    }
    return "root";
}
