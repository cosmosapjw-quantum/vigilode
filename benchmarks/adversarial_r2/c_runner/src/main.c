#include "bench_common.h"

#include <sundials/sundials_context.h>
#include <sundials/sundials_version.h>

/* ---------------- JSON Formatting Helpers ---------------- */

void json_write_double(FILE *fp, double x) {
    if (isfinite(x)) {
        fprintf(fp, "%.17g", x);
    } else {
        fputs("null", fp);
    }
}

void json_write_escaped(FILE *fp, const char *s) {
    fputc('"', fp);
    if (s) {
        for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
            if (*p == '"') fputs("\\\"", fp);
            else if (*p == '\\') fputs("\\\\", fp);
            else if (*p == '\n') fputs("\\n", fp);
            else if (*p == '\r') fputs("\\r", fp);
            else if (*p == '\t') fputs("\\t", fp);
            else fputc((int)*p, fp);
        }
    }
    fputc('"', fp);
}

static void json_write_vec(FILE *fp, const double *v, int64_t n) {
    fputc('[', fp);
    for (int64_t i = 0; i < n; i++) {
        if (i) fputc(',', fp);
        json_write_double(fp, v[i]);
    }
    fputc(']', fp);
}

static void json_write_states(FILE *fp, const double *states, int n_eval, int64_t n) {
    if (!states || n_eval <= 0) {
        fputs("null", fp);
        return;
    }
    fputc('[', fp);
    for (int k = 0; k < n_eval; k++) {
        if (k) fputc(',', fp);
        json_write_vec(fp, states + (size_t)k * (size_t)n, n);
    }
    fputc(']', fp);
}

static void json_write_work(FILE *fp, const WorkStats *w) {
    fprintf(fp,
            "{\"accepted_steps\":%ld,\"rejected_steps\":%ld,\"rhs_evals\":%ld,"
            "\"jac_evals\":%ld,\"jvp_evals\":%ld,\"factorizations\":%ld,"
            "\"linear_solves\":%ld,\"linear_iters\":%ld,\"output_clipped_steps\":%ld}",
            w->accepted_steps, w->rejected_steps, w->rhs_evals,
            w->jac_evals, w->jvp_evals, w->factorizations,
            w->linear_solves, w->linear_iters, w->output_clipped_steps);
}

static void json_write_events(FILE *fp, const EventRec *evs, int nev, int emit_array) {
    if (!emit_array) {
        fputs("null", fp);
        return;
    }
    fputc('[', fp);
    for (int i = 0; i < nev; i++) {
        if (i) fputc(',', fp);
        fputs("{\"event_id\":", fp);
        json_write_escaped(fp, evs[i].label);
        fprintf(fp, ",\"index\":%d,\"direction\":%d,\"t\":", evs[i].root_index, evs[i].direction);
        json_write_double(fp, evs[i].t);
        fputs(",\"y\":[", fp);
        json_write_double(fp, evs[i].y0);
        fputc(',', fp);
        json_write_double(fp, evs[i].y1);
        fputs("]}", fp);
    }
    fputc(']', fp);
}

static int cmp_dbl_main(const void *a, const void *b) {
    double da = *(const double *)a, db = *(const double *)b;
    return (da > db) - (da < db);
}

static double median_arr(const double *a, int n) {
    if (n <= 0) return NAN;
    double *tmp = (double *)xmalloc((size_t)n * sizeof(double));
    memcpy(tmp, a, (size_t)n * sizeof(double));
    qsort(tmp, (size_t)n, sizeof(double), cmp_dbl_main);
    double m = (n & 1) ? tmp[n / 2] : 0.5 * (tmp[n / 2 - 1] + tmp[n / 2]);
    free(tmp);
    return m;
}

static double vec_rel_inf_err(const double *a, const double *b, int64_t n) {
    double num = 0.0, den = 1.0;
    for (int64_t i = 0; i < n; i++) {
        double d = fabs(a[i] - b[i]);
        if (d > num) num = d;
        double m = fabs(b[i]);
        if (m > den) den = m;
    }
    return num / den;
}

static double r2_monotonic_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + 1e-9 * (double)ts.tv_nsec;
}

static double median_double_arr(const double *a, int n) {
    double tmp[16];
    for (int i = 0; i < n; i++) tmp[i] = a[i];
    for (int i = 0; i < n; i++) {
        for (int j = i + 1; j < n; j++) {
            if (tmp[j] < tmp[i]) {
                double t = tmp[i];
                tmp[i] = tmp[j];
                tmp[j] = t;
            }
        }
    }
    return (n % 2 == 1) ? tmp[n / 2] : 0.5 * (tmp[n / 2 - 1] + tmp[n / 2]);
}

static void emit_model_cost_case(CaseSpec *c, FILE *fp) {
    prepare_case_math(c);
    int64_t n = c->n;
    double *py = c->has_probe ? c->probe_y : c->y0;
    double *pv = c->has_probe ? c->probe_v : NULL;
    double *owned_pv = NULL;
    if (!pv) {
        owned_pv = (double *)xcalloc((size_t)n, sizeof(double));
        for (int64_t i = 0; i < n; i++) owned_pv[i] = 1.0 / (double)(i + 1);
        pv = owned_pv;
    }
    double pt = c->has_probe ? c->probe_t : c->t0;
    double *out = (double *)xcalloc((size_t)n, sizeof(double));
    volatile double sink = 0.0;

    double t0 = r2_monotonic_sec();
    if (c->is_dae) eval_dae_f(c, pt, py, out); else eval_rhs(c, pt, py, out);
    sink += out[0];
    double one_s = r2_monotonic_sec() - t0;
    if (one_s < 1e-8) one_s = 1e-8;
    int iters_rhs = (int)(0.005 / one_s);
    if (iters_rhs < 20) iters_rhs = 20;
    if (iters_rhs > 200000) iters_rhs = 200000;

    for (int w = 0; w < 2; w++) {
        for (int k = 0; k < iters_rhs; k++) {
            if (c->is_dae) eval_dae_f(c, pt, py, out); else eval_rhs(c, pt, py, out);
            sink += out[0];
        }
    }
    double rhs_ns[7];
    double rhs_min = 1e300;
    for (int r = 0; r < 7; r++) {
        double ts = r2_monotonic_sec();
        for (int k = 0; k < iters_rhs; k++) {
            if (c->is_dae) eval_dae_f(c, pt, py, out); else eval_rhs(c, pt, py, out);
            sink += out[0];
        }
        rhs_ns[r] = (r2_monotonic_sec() - ts) * 1e9 / (double)iters_rhs;
        if (rhs_ns[r] < rhs_min) rhs_min = rhs_ns[r];
    }

    SUNContext sctx = NULL;
    (void)SUNContext_Create(NULL, &sctx);
    const char *jac_kind = "jvp";
    SUNMatrix Jm = NULL;
    if (c->has_band && !c->is_mol) {
        jac_kind = "banded";
        Jm = SUNBandMatrix(n, c->mu, c->ml, sctx);
    } else if (n <= 64 && !c->is_dae) {
        jac_kind = "dense";
        Jm = SUNDenseMatrix(n, n, sctx);
    }

    double t1 = r2_monotonic_sec();
    if (strcmp(jac_kind, "banded") == 0) { eval_jac_band(c, pt, py, Jm); sink += SM_ELEMENT_B(Jm, 0, 0); }
    else if (strcmp(jac_kind, "dense") == 0) { eval_jac_dense(c, pt, py, Jm); sink += SM_ELEMENT_D(Jm, 0, 0); }
    else { eval_jvp(c, pt, py, pv, out); sink += out[0]; }
    double one_j = r2_monotonic_sec() - t1;
    if (one_j < 1e-8) one_j = 1e-8;
    int iters_jac = (int)(0.005 / one_j);
    if (iters_jac < 10) iters_jac = 10;
    if (iters_jac > 100000) iters_jac = 100000;

    for (int w = 0; w < 2; w++) {
        for (int k = 0; k < iters_jac; k++) {
            if (strcmp(jac_kind, "banded") == 0) { eval_jac_band(c, pt, py, Jm); sink += SM_ELEMENT_B(Jm, 0, 0); }
            else if (strcmp(jac_kind, "dense") == 0) { eval_jac_dense(c, pt, py, Jm); sink += SM_ELEMENT_D(Jm, 0, 0); }
            else { eval_jvp(c, pt, py, pv, out); sink += out[0]; }
        }
    }
    double jac_ns[7];
    double jac_min = 1e300;
    for (int r = 0; r < 7; r++) {
        double ts = r2_monotonic_sec();
        for (int k = 0; k < iters_jac; k++) {
            if (strcmp(jac_kind, "banded") == 0) { eval_jac_band(c, pt, py, Jm); sink += SM_ELEMENT_B(Jm, 0, 0); }
            else if (strcmp(jac_kind, "dense") == 0) { eval_jac_dense(c, pt, py, Jm); sink += SM_ELEMENT_D(Jm, 0, 0); }
            else { eval_jvp(c, pt, py, pv, out); sink += out[0]; }
        }
        jac_ns[r] = (r2_monotonic_sec() - ts) * 1e9 / (double)iters_jac;
        if (jac_ns[r] < jac_min) jac_min = jac_ns[r];
    }

    (void)sink;
    fprintf(fp, "{\"case_id\":");
    json_write_escaped(fp, c->id);
    fprintf(fp,
            ",\"n\":%lld,\"iters_rhs\":%d,\"rhs_ns_median\":%.6f,\"rhs_ns_min\":%.6f,"
            "\"jac_kind\":\"%s\",\"iters_jac\":%d,\"jac_ns_median\":%.6f,\"jac_ns_min\":%.6f}",
            (long long)n, iters_rhs, median_double_arr(rhs_ns, 7), rhs_min,
            jac_kind, iters_jac, median_double_arr(jac_ns, 7), jac_min);

    if (Jm) SUNMatDestroy(Jm);
    if (sctx) SUNContext_Free(&sctx);
    free(out);
    free(owned_pv);
}

/* ---------------- Parity Mode ---------------- */

static int emit_parity_case(CaseSpec *c, FILE *fp, int include_header) {
    prepare_case_math(c);
    int64_t n = c->n;
    double *f_y0 = (double *)xcalloc((size_t)n, sizeof(double));
    double *f_probe = (double *)xcalloc((size_t)n, sizeof(double));
    double *jvp_probe = (double *)xcalloc((size_t)n, sizeof(double));
    double *jac_v_probe = (double *)xcalloc((size_t)n, sizeof(double));
    double *fd_jvp = (double *)xcalloc((size_t)n, sizeof(double));

    double *py = c->has_probe ? c->probe_y : c->y0;
    double *pv = c->has_probe ? c->probe_v : NULL;
    double *owned_pv = NULL;
    if (!pv) {
        owned_pv = (double *)xcalloc((size_t)n, sizeof(double));
        double norm2 = 0.0;
        for (int64_t i = 0; i < n; i++) {
            owned_pv[i] = sin(1.234567 * (double)(i + 1));
            norm2 += owned_pv[i] * owned_pv[i];
        }
        double inv = 1.0 / (sqrt(norm2) + 1e-30);
        for (int64_t i = 0; i < n; i++) owned_pv[i] *= inv;
        pv = owned_pv;
    }
    double pt = c->has_probe ? c->probe_t : c->t0;

    if (c->is_dae) {
        eval_dae_f(c, c->t0, c->y0, f_y0);
        eval_dae_f(c, pt, py, f_probe);
    } else {
        eval_rhs(c, c->t0, c->y0, f_y0);
        eval_rhs(c, pt, py, f_probe);
    }
    eval_jvp(c, pt, py, pv, jvp_probe);

    /* Analytic matrix * v verification */
    double jac_vs_jvp_err = 0.0;
    double band_vs_jvp_err = 0.0;
    double dense_vs_jvp_err = 0.0;
    double dae_jac_err = 0.0;
    double res0_max_abs = 0.0;
    double *yp0_vec = NULL;
    double *Mv_probe = NULL;

    SUNContext sctx = NULL;
    (void)SUNContext_Create(NULL, &sctx);

    if (c->is_dae) {
        yp0_vec = (double *)xcalloc((size_t)n, sizeof(double));
        Mv_probe = (double *)xcalloc((size_t)n, sizeof(double));
        compute_dae_consistent_yp0(c, yp0_vec);
        double *r0 = (double *)xcalloc((size_t)n, sizeof(double));
        eval_dae_res(c, c->t0, c->y0, yp0_vec, r0);
        for (int64_t i = 0; i < n; i++) res0_max_abs = fmax(res0_max_abs, fabs(r0[i]));
        free(r0);

        eval_dae_M_vec(c, pv, Mv_probe);

        /* Verify J_IDA(cj=1.5) * v == 1.5 * M * v - (df/dy) * v */
        SUNMatrix Jd = SUNDenseMatrix((sunindextype)n, (sunindextype)n, sctx);
        eval_dae_jac_dense(c, pt, 1.5, py, yp0_vec, Jd);
        double *exp_j = (double *)xcalloc((size_t)n, sizeof(double));
        double *got_j = (double *)xcalloc((size_t)n, sizeof(double));
        for (int64_t i = 0; i < n; i++) {
            double acc = 0.0;
            for (int64_t j = 0; j < n; j++) acc += SM_ELEMENT_D(Jd, i, j) * pv[j];
            got_j[i] = acc;
            exp_j[i] = 1.5 * Mv_probe[i] - jvp_probe[i];
        }
        dae_jac_err = vec_rel_inf_err(got_j, exp_j, n);

        /* Also get (df/dy)*v from J_IDA(cj=0) * (-v) for jac_v_probe */
        eval_dae_jac_dense(c, pt, 0.0, py, yp0_vec, Jd);
        for (int64_t i = 0; i < n; i++) {
            double acc = 0.0;
            for (int64_t j = 0; j < n; j++) acc -= SM_ELEMENT_D(Jd, i, j) * pv[j];
            jac_v_probe[i] = acc;
        }
        jac_vs_jvp_err = vec_rel_inf_err(jac_v_probe, jvp_probe, n);
        SUNMatDestroy(Jd);
        free(exp_j);
        free(got_j);
    } else {
        if (c->has_jac_csc) {
            double *vals = (double *)xcalloc((size_t)(c->j_nnz > 0 ? c->j_nnz : 1), sizeof(double));
            eval_jac_csc_vals(c, pt, py, vals);
            memset(jac_v_probe, 0, (size_t)n * sizeof(double));
            for (int64_t j = 0; j < n; j++) {
                double vj = pv[j];
                for (int64_t k = c->j_col_ptr[j]; k < c->j_col_ptr[j + 1]; k++) {
                    jac_v_probe[c->j_row_idx[k]] += vals[k] * vj;
                }
            }
            jac_vs_jvp_err = vec_rel_inf_err(jac_v_probe, jvp_probe, n);
            free(vals);
        }
        if (c->has_band && !c->is_mol) {
            SUNMatrix Jb = SUNBandMatrix((sunindextype)n, (sunindextype)c->mu, (sunindextype)c->ml, sctx);
            eval_jac_band(c, pt, py, Jb);
            double *bv = (double *)xcalloc((size_t)n, sizeof(double));
            for (int64_t j = 0; j < n; j++) {
                int64_t r0 = (j - c->mu > 0) ? (j - c->mu) : 0;
                int64_t r1 = (j + c->ml < n - 1) ? (j + c->ml) : (n - 1);
                double vj = pv[j];
                for (int64_t i = r0; i <= r1; i++) {
                    bv[i] += SM_ELEMENT_B(Jb, i, j) * vj;
                }
            }
            band_vs_jvp_err = vec_rel_inf_err(bv, jvp_probe, n);
            if (!c->has_jac_csc) memcpy(jac_v_probe, bv, (size_t)n * sizeof(double));
            SUNMatDestroy(Jb);
            free(bv);
        }
        if (n <= 256) {
            SUNMatrix Jd = SUNDenseMatrix((sunindextype)n, (sunindextype)n, sctx);
            eval_jac_dense(c, pt, py, Jd);
            double *dv = (double *)xcalloc((size_t)n, sizeof(double));
            for (int64_t i = 0; i < n; i++) {
                double acc = 0.0;
                for (int64_t j = 0; j < n; j++) acc += SM_ELEMENT_D(Jd, i, j) * pv[j];
                dv[i] = acc;
            }
            dense_vs_jvp_err = vec_rel_inf_err(dv, jvp_probe, n);
            if (!c->has_jac_csc && !c->has_band) {
                memcpy(jac_v_probe, dv, (size_t)n * sizeof(double));
                jac_vs_jvp_err = dense_vs_jvp_err;
            }
            SUNMatDestroy(Jd);
            free(dv);
        }
    }
    SUNContext_Free(&sctx);

    /* Central finite-difference JVP check */
    double ynorm = 0.0;
    for (int64_t i = 0; i < n; i++) ynorm = fmax(ynorm, fabs(py[i]));
    double eps = 1e-7 * fmax(1e-3, ynorm);
    double *yp_fd = (double *)xcalloc((size_t)n, sizeof(double));
    double *ym_fd = (double *)xcalloc((size_t)n, sizeof(double));
    double *fp_fd = (double *)xcalloc((size_t)n, sizeof(double));
    double *fm_fd = (double *)xcalloc((size_t)n, sizeof(double));
    for (int64_t i = 0; i < n; i++) {
        yp_fd[i] = py[i] + eps * pv[i];
        ym_fd[i] = py[i] - eps * pv[i];
    }
    if (c->is_dae) {
        eval_dae_f(c, pt, yp_fd, fp_fd);
        eval_dae_f(c, pt, ym_fd, fm_fd);
    } else {
        eval_rhs(c, pt, yp_fd, fp_fd);
        eval_rhs(c, pt, ym_fd, fm_fd);
    }
    for (int64_t i = 0; i < n; i++) fd_jvp[i] = (fp_fd[i] - fm_fd[i]) / (2.0 * eps);
    double fd_rel_err = vec_rel_inf_err(fd_jvp, jvp_probe, n);
    free(yp_fd); free(ym_fd); free(fp_fd); free(fm_fd);

    /* IMEX split & FFT parity checks */
    double *L_probe = NULL, *N_probe = NULL;
    double imex_split_err = 0.0, imex_L_csc_err = 0.0, fft_L_err = 0.0;
    if (c->has_imex_split) {
        L_probe = (double *)xcalloc((size_t)n, sizeof(double));
        N_probe = (double *)xcalloc((size_t)n, sizeof(double));
        eval_imex_L(c, py, L_probe);
        eval_imex_N(c, pt, py, N_probe);
        double *sum_ln = (double *)xcalloc((size_t)n, sizeof(double));
        for (int64_t i = 0; i < n; i++) sum_ln[i] = L_probe[i] + N_probe[i];
        imex_split_err = vec_rel_inf_err(sum_ln, f_probe, n);
        free(sum_ln);

        if (c->has_imex_csc) {
            double *Lv_csc = (double *)xcalloc((size_t)n, sizeof(double));
            for (int64_t j = 0; j < n; j++) {
                double yj = py[j];
                for (int64_t k = c->li_col_ptr[j]; k < c->li_col_ptr[j + 1]; k++) {
                    Lv_csc[c->li_row_idx[k]] += c->li_values[k] * yj;
                }
            }
            imex_L_csc_err = vec_rel_inf_err(Lv_csc, L_probe, n);
            free(Lv_csc);
        }

        if (c->has_periodic_fft) {
            int nn = (int)n;
            int nmodes = nn / 2 + 1;
            double *rb = fftw_alloc_real((size_t)nn);
            fftw_complex *cb = fftw_alloc_complex((size_t)nmodes);
            fftw_plan p1 = fftw_plan_dft_r2c_1d(nn, rb, cb, FFTW_ESTIMATE);
            fftw_plan p2 = fftw_plan_dft_c2r_1d(nn, cb, rb, FFTW_ESTIMATE);
            memcpy(rb, py, (size_t)nn * sizeof(double));
            fftw_execute(p1);
            double dx = c->p_length / (double)nn;
            double scale = -4.0 * c->p_nu / (dx * dx);
            double inv_n = 1.0 / (double)nn;
            for (int m = 0; m < nmodes; m++) {
                double s = sin(BENCH_PI * (double)m / (double)nn);
                double lam = scale * s * s * inv_n;
                cb[m][0] *= lam;
                cb[m][1] *= lam;
            }
            fftw_execute(p2);
            fft_L_err = vec_rel_inf_err(rb, L_probe, n);
            fftw_destroy_plan(p1);
            fftw_destroy_plan(p2);
            fftw_free(rb);
            fftw_free(cb);
        }
    }

    int pass = (jac_vs_jvp_err < 1e-12 &&
                band_vs_jvp_err < 1e-12 &&
                dense_vs_jvp_err < 1e-12 &&
                dae_jac_err < 1e-12 &&
                res0_max_abs < 1e-12 &&
                imex_split_err < 1e-12 &&
                imex_L_csc_err < 1e-12 &&
                fft_L_err < 1e-12 &&
                fd_rel_err < 1e-4);

    fputc('{', fp);
    if (include_header) {
        fputs("\"language\":\"c\",\"sundials_version\":\"" SUNDIALS_VERSION "\",\"mode\":\"parity\",", fp);
    }
    fputs("\"case_id\":", fp);
    json_write_escaped(fp, c->id);
    fprintf(fp, ",\"n\":%lld,\"t0\":", (long long)n);
    json_write_double(fp, c->t0);
    fputs(",\"probe_t\":", fp);
    json_write_double(fp, pt);
    fputs(",\"f_y0\":", fp);
    json_write_vec(fp, f_y0, n);
    fputs(",\"f_probe\":", fp);
    json_write_vec(fp, f_probe, n);
    fputs(",\"jvp_probe\":", fp);
    json_write_vec(fp, jvp_probe, n);
    fputs(",\"jac_v_probe\":", fp);
    json_write_vec(fp, jac_v_probe, n);

    if (c->has_imex_split) {
        fputs(",\"L_probe\":", fp); json_write_vec(fp, L_probe, n);
        fputs(",\"N_probe\":", fp); json_write_vec(fp, N_probe, n);
    }
    if (c->is_dae) {
        fputs(",\"yp0\":", fp); json_write_vec(fp, yp0_vec, n);
        fputs(",\"M_v_probe\":", fp); json_write_vec(fp, Mv_probe, n);
        fputs(",\"res0_max_abs\":", fp); json_write_double(fp, res0_max_abs);
    }
    if (c->has_events) {
        double gp[4];
        eval_events_g(c, pt, py, gp);
        fputs(",\"g_probe\":", fp); json_write_vec(fp, gp, c->n_root_fns);
    }

    fputs(",\"self_checks\":{\"jac_vs_jvp_rel_err\":", fp); json_write_double(fp, jac_vs_jvp_err);
    fputs(",\"band_vs_jvp_rel_err\":", fp); json_write_double(fp, band_vs_jvp_err);
    fputs(",\"dense_vs_jvp_rel_err\":", fp); json_write_double(fp, dense_vs_jvp_err);
    fputs(",\"dae_jac_rel_err\":", fp); json_write_double(fp, dae_jac_err);
    fputs(",\"jvp_vs_fd_rel_err\":", fp); json_write_double(fp, fd_rel_err);
    fputs(",\"imex_split_rel_err\":", fp); json_write_double(fp, imex_split_err);
    fputs(",\"imex_L_csc_rel_err\":", fp); json_write_double(fp, imex_L_csc_err);
    fputs(",\"fft_L_rel_err\":", fp); json_write_double(fp, fft_L_err);
    fprintf(fp, ",\"pass\":%s},\"pass\":%s}", pass ? "true" : "false", pass ? "true" : "false");

    free(f_y0); free(f_probe); free(jvp_probe); free(jac_v_probe); free(fd_jvp);
    free(owned_pv); free(yp0_vec); free(Mv_probe); free(L_probe); free(N_probe);
    return pass;
}

/* ---------------- Main CLI Driver ---------------- */

static void print_usage(void) {
    fprintf(stderr,
            "Usage:\n"
            "  c_sundials_bench --fixtures <spec_fixtures.json> --mode parity|solve|reuse|cold|alloc\n"
            "                   --case <case_id|all> [--arm <arm_id>] [--rtol <float>]\n"
            "                   [--repeats <int>] [--warmups <int>] [--wall-cap <float>]\n"
            "                   [--mol-dir <dir>] [--out <output.json>]\n"
            "  c_sundials_bench --selftest arkode-gamma|alloc-positive [--fixtures <path>] [--out <output.json>]\n");
}

int main(int argc, char **argv) {
    double proc_start_s = mono_sec();
    bench_alloc_init_syms();

    const char *fixtures_path = NULL;
    const char *mode = "solve";
    const char *case_id = NULL;
    const char *arm_str = NULL;
    const char *mol_dir = NULL;
    const char *out_path = NULL;
    const char *selftest = NULL;
    double rtol = 1e-6;
    int repeats = -1;
    int warmups = -1;
    double wall_cap = -1.0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--fixtures") == 0 && i + 1 < argc) fixtures_path = argv[++i];
        else if (strcmp(argv[i], "--mode") == 0 && i + 1 < argc) mode = argv[++i];
        else if (strcmp(argv[i], "--case") == 0 && i + 1 < argc) case_id = argv[++i];
        else if (strcmp(argv[i], "--arm") == 0 && i + 1 < argc) arm_str = argv[++i];
        else if (strcmp(argv[i], "--rtol") == 0 && i + 1 < argc) rtol = strtod(argv[++i], NULL);
        else if (strcmp(argv[i], "--repeats") == 0 && i + 1 < argc) repeats = atoi(argv[++i]);
        else if (strcmp(argv[i], "--warmups") == 0 && i + 1 < argc) warmups = atoi(argv[++i]);
        else if (strcmp(argv[i], "--wall-cap") == 0 && i + 1 < argc) wall_cap = strtod(argv[++i], NULL);
        else if (strcmp(argv[i], "--mol-dir") == 0 && i + 1 < argc) mol_dir = argv[++i];
        else if (strcmp(argv[i], "--out") == 0 && i + 1 < argc) out_path = argv[++i];
        else if (strcmp(argv[i], "--selftest") == 0 && i + 1 < argc) selftest = argv[++i];
        else if (strcmp(argv[i], "--help") == 0 || strcmp(argv[i], "-h") == 0) {
            print_usage();
            return 0;
        } else {
            fprintf(stderr, "ERROR: unknown or incomplete option: %s\n", argv[i]);
            print_usage();
            return 2;
        }
    }

    FILE *out_fp = stdout;
    if (out_path && strcmp(out_path, "-") != 0) {
        out_fp = fopen(out_path, "w");
        if (!out_fp) {
            perror(out_path);
            return 2;
        }
    }

    /* ---------------- Selftest Dispatch ---------------- */
    if (selftest) {
        int rc = 2;
        if (strcmp(selftest, "arkode-gamma") == 0) {
            rc = run_selftest_arkode_gamma(fixtures_path, out_fp);
        } else if (strcmp(selftest, "alloc-positive") == 0) {
            rc = run_selftest_alloc_positive(out_fp);
        } else {
            fprintf(stderr, "ERROR: unknown --selftest '%s' (expected arkode-gamma or alloc-positive)\n", selftest);
            rc = 2;
        }
        if (out_fp != stdout) fclose(out_fp);
        return rc;
    }

    /* ---------------- Model Cost Mode (RL-N12 B3) ---------------- */
    if (strcmp(mode, "model_cost") == 0) {
        CaseSpec *cases = NULL;
        int ncases = 0;
        if (!fixtures_path || load_fixture_cases(fixtures_path, &cases, &ncases) != 0) {
            if (out_fp != stdout) fclose(out_fp);
            return 2;
        }
        fputs("{\"language\":\"c\",\"mode\":\"model_cost\",\"cases\":[", out_fp);
        int first = 1;
        for (int i = 0; i < ncases; i++) {
            if (cases[i].n <= 0) continue;
            if (case_id && strcmp(case_id, "all") != 0 && strcmp(cases[i].id, case_id) != 0) continue;
            if (!first) fputc(',', out_fp);
            emit_model_cost_case(&cases[i], out_fp);
            first = 0;
        }
        fputs("]}\n", out_fp);
        for (int i = 0; i < ncases; i++) free_case_spec(&cases[i]);
        free(cases);
        if (out_fp != stdout) fclose(out_fp);
        return 0;
    }

    /* ---------------- Parity Mode ---------------- */
    if (strcmp(mode, "parity") == 0) {
        int all_ok = 1;
        if (!case_id || strcmp(case_id, "all") == 0) {
            fputs("{\"language\":\"c\",\"sundials_version\":\"" SUNDIALS_VERSION "\",\"mode\":\"parity\",\"cases\":{", out_fp);
            int first = 1;
            if (fixtures_path) {
                CaseSpec *cases = NULL;
                int ncases = 0;
                if (load_fixture_cases(fixtures_path, &cases, &ncases) != 0) {
                    if (out_fp != stdout) fclose(out_fp);
                    return 2;
                }
                for (int i = 0; i < ncases; i++) {
                    if (cases[i].n <= 0) continue; /* skip abstract D1..D5 templates */
                    if (!first) fputc(',', out_fp);
                    json_write_escaped(out_fp, cases[i].id);
                    fputc(':', out_fp);
                    all_ok &= emit_parity_case(&cases[i], out_fp, 0);
                    first = 0;
                }
                for (int i = 0; i < ncases; i++) free_case_spec(&cases[i]);
                free(cases);
            }
            if (mol_dir) {
                char **mids = NULL;
                int nm = 0;
                if (load_mol_index(mol_dir, &mids, &nm) == 0) {
                    for (int i = 0; i < nm; i++) {
                        CaseSpec mc;
                        if (load_mol_case(mol_dir, mids[i], fixtures_path, &mc) == 0) {
                            if (!first) fputc(',', out_fp);
                            json_write_escaped(out_fp, mc.id);
                            fputc(':', out_fp);
                            all_ok &= emit_parity_case(&mc, out_fp, 0);
                            first = 0;
                            free_case_spec(&mc);
                        }
                        free(mids[i]);
                    }
                    free(mids);
                }
            }
            fprintf(out_fp, "},\"all_self_checks_pass\":%s}\n", all_ok ? "true" : "false");
            if (out_fp != stdout) fclose(out_fp);
            return all_ok ? 0 : 2;
        }

        /* Single-case parity */
        CaseSpec target;
        memset(&target, 0, sizeof(target));
        int found = 0;
        if (mol_dir) {
            char test_path[1024];
            snprintf(test_path, sizeof(test_path), "%s/%s.json", mol_dir, case_id);
            FILE *tf = fopen(test_path, "rb");
            if (tf) {
                fclose(tf);
                if (load_mol_case(mol_dir, case_id, fixtures_path, &target) == 0) found = 1;
            }
        }
        if (!found && fixtures_path) {
            CaseSpec *cases = NULL;
            int ncases = 0;
            if (load_fixture_cases(fixtures_path, &cases, &ncases) != 0) {
                if (out_fp != stdout) fclose(out_fp);
                return 2;
            }
            for (int i = 0; i < ncases; i++) {
                if (strcmp(cases[i].id, case_id) == 0) {
                    target = cases[i];
                    memset(&cases[i], 0, sizeof(cases[i]));
                    found = 1;
                    break;
                }
            }
            for (int i = 0; i < ncases; i++) free_case_spec(&cases[i]);
            free(cases);
        }
        if (!found || target.n <= 0) {
            fprintf(stderr, "ERROR: case '%s' not found or requires --mol-dir\n", case_id);
            free_case_spec(&target);
            if (out_fp != stdout) fclose(out_fp);
            return 2;
        }
        all_ok = emit_parity_case(&target, out_fp, 1);
        fputc('\n', out_fp);
        free_case_spec(&target);
        if (out_fp != stdout) fclose(out_fp);
        return all_ok ? 0 : 2;
    }

    /* ---------------- Solve / Reuse / Cold / Alloc Modes ---------------- */
    if (!case_id || !arm_str) {
        fprintf(stderr, "ERROR: --case and --arm are required for mode '%s'\n", mode);
        print_usage();
        if (out_fp != stdout) fclose(out_fp);
        return 2;
    }
    if (!(rtol > 0.0 && isfinite(rtol))) {
        fprintf(stderr, "ERROR: invalid --rtol\n");
        if (out_fp != stdout) fclose(out_fp);
        return 2;
    }

    ArmKind arm = parse_arm(arm_str);
    if (arm == ARM_UNKNOWN) {
        fprintf(stderr, "ERROR: unknown arm '%s'\n", arm_str);
        if (out_fp != stdout) fclose(out_fp);
        return 2;
    }

    int is_mode_reuse = (strcmp(mode, "reuse") == 0);
    int is_mode_cold = (strcmp(mode, "cold") == 0);
    int is_mode_alloc = (strcmp(mode, "alloc") == 0);
    int is_mode_solve = (strcmp(mode, "solve") == 0);
    if (!is_mode_reuse && !is_mode_cold && !is_mode_alloc && !is_mode_solve) {
        fprintf(stderr, "ERROR: unknown --mode '%s'\n", mode);
        if (out_fp != stdout) fclose(out_fp);
        return 2;
    }

    /* Load requested case (preferring MOL if <mol_dir>/<case_id>.json exists) */
    CaseSpec c;
    memset(&c, 0, sizeof(c));
    int found = 0;
    if (mol_dir) {
        char test_path[1024];
        snprintf(test_path, sizeof(test_path), "%s/%s.json", mol_dir, case_id);
        FILE *tf = fopen(test_path, "rb");
        if (tf) {
            fclose(tf);
            if (load_mol_case(mol_dir, case_id, fixtures_path, &c) == 0) found = 1;
        }
    }
    if (!found) {
        if (!fixtures_path) {
            fprintf(stderr, "ERROR: --fixtures required to load case '%s'\n", case_id);
            if (out_fp != stdout) fclose(out_fp);
            return 2;
        }
        CaseSpec *cases = NULL;
        int ncases = 0;
        if (load_fixture_cases(fixtures_path, &cases, &ncases) != 0) {
            if (out_fp != stdout) fclose(out_fp);
            return 2;
        }
        for (int i = 0; i < ncases; i++) {
            if (strcmp(cases[i].id, case_id) == 0) {
                c = cases[i];
                memset(&cases[i], 0, sizeof(cases[i]));
                found = 1;
                break;
            }
        }
        for (int i = 0; i < ncases; i++) free_case_spec(&cases[i]);
        free(cases);
    }
    if (!found) {
        fprintf(stderr, "ERROR: case '%s' not found\n", case_id);
        if (out_fp != stdout) fclose(out_fp);
        return 2;
    }

    prepare_case_math(&c);

    char reason[256];
    if (!arm_supports_case(arm, &c, reason, sizeof(reason))) {
        fprintf(stderr, "ERROR: unsupported arm/case (%s on %s): %s\n", arm_name(arm), c.id, reason);
        free_case_spec(&c);
        if (out_fp != stdout) fclose(out_fp);
        return 2;
    }

    double atol = fmax(c.atol_floor, rtol * c.atol_factor);
    double eff_wall_cap = (wall_cap > 0.0) ? wall_cap : c.wall_cap_s;
    const char *league = arm_league(arm, &c);

    /* Alloc mode fail-closed preload check */
    uint64_t pos_calls = 0, pos_bytes = 0;
    if (is_mode_alloc) {
        if (!bench_alloc_is_preloaded() || !bench_alloc_positive_control(&pos_calls, &pos_bytes)) {
            fprintf(stderr, "ERROR: --mode alloc requires LD_PRELOAD=libmalloc_counter.so and passing positive control\n");
            free_case_spec(&c);
            if (out_fp != stdout) fclose(out_fp);
            return 2;
        }
    }

    /* ---------------- Reuse Mode (or cvode_bdf_klu_reuse arm) ---------------- */
    if (is_mode_reuse || arm == ARM_CVODE_BDF_KLU_REUSE) {
        if (arm != ARM_CVODE_BDF_KLU_REUSE && arm != ARM_CVODE_BDF_KLU) {
            fprintf(stderr, "ERROR: --mode reuse is only supported for cvode_bdf_klu_reuse / cvode_bdf_klu\n");
            free_case_spec(&c);
            if (out_fp != stdout) fclose(out_fp);
            return 2;
        }
        int eff_warmups = (warmups >= 0) ? warmups : (is_mode_alloc ? 0 : 2);
        int eff_repeats = (repeats > 0) ? repeats : (is_mode_alloc ? 1 : 7);
        ReuseOutcome ro = solve_klu_reuse(&c, rtol, atol, eff_warmups, eff_repeats,
                                          eff_wall_cap, is_mode_alloc ? 1 : 0);

        fputs("{\n  \"arm\": ", out_fp); json_write_escaped(out_fp, arm_name(arm));
        fputs(",\n  \"language\": \"c\"", out_fp);
        fputs(",\n  \"league\": ", out_fp); json_write_escaped(out_fp, league);
        fputs(",\n  \"case_id\": ", out_fp); json_write_escaped(out_fp, c.id);
        fputs(",\n  \"rtol\": ", out_fp); json_write_double(out_fp, rtol);
        fputs(",\n  \"atol\": ", out_fp); json_write_double(out_fp, atol);
        fputs(",\n  \"terminal_state\": ", out_fp); json_write_escaped(out_fp, ro.terminal_state);
        fprintf(out_fp, ",\n  \"reached_t_end\": %s", ro.reached_t_end ? "true" : "false");
        fputs(",\n  \"t_reached\": ", out_fp); json_write_double(out_fp, ro.t_reached);
        fputs(",\n  \"warm_single_solve_seconds\": ", out_fp);
        json_write_double(out_fp, ro.reached_t_end ? ro.warm_single_solve_seconds : NAN);
        fputs(",\n  \"timed_samples_seconds\": ", out_fp);
        json_write_vec(out_fp, ro.timed_samples_seconds, ro.n_samples);
        fputs(",\n  \"warmup_wall_seconds\": ", out_fp);
        json_write_double(out_fp, ro.warmup_wall_seconds);
        fputs(",\n  \"cold_process_seconds\": null", out_fp);
        fputs(",\n  \"workspace_reuse_solve_seconds\": ", out_fp);
        json_write_double(out_fp, ro.reached_t_end ? ro.workspace_reuse_solve_seconds : NAN);
        fputs(",\n  \"states\": ", out_fp);
        if (ro.reached_t_end) json_write_states(out_fp, ro.nominal_states, c.n_eval, c.n);
        else fputs("null", out_fp);
        fputs(",\n  \"work\": ", out_fp); json_write_work(out_fp, &ro.nominal_work);
        if (is_mode_alloc && ro.alloc_measured) {
            fprintf(out_fp, ",\n  \"alloc_calls\": %llu,\n  \"alloc_bytes\": %llu",
                    (unsigned long long)ro.alloc_calls, (unsigned long long)ro.alloc_bytes);
        } else {
            fputs(",\n  \"alloc_calls\": null,\n  \"alloc_bytes\": null", out_fp);
        }
        fputs(",\n  \"events\": null", out_fp);
        fprintf(out_fp,
                ",\n  \"diagnostics\": {"
                "\"sundials_version\":\"" SUNDIALS_VERSION "\","
                "\"mode\":\"%s\","
                "\"isa_target\":\"native_x86_64\","
                "\"compiler_flags\":\"-O3 -march=native -fno-fast-math -ffp-contract=off\","
                "\"reuse_semantics\":\"symbolic_factor_reuse\","
                "\"timing_scope\":\"cvode_reinit_klu_partial_reinit_integration_output\","
                "\"symbolic_ptr_preserved\":%s,"
                "\"b_reuse_seq\":",
                mode, ro.symbolic_ptr_preserved ? "true" : "false");
        json_write_vec(out_fp, ro.b_values, ro.n_b_values);
        fputs(",\"last_b_solve_seconds\":", out_fp);
        json_write_vec(out_fp, ro.last_b_times, ro.n_b_values);
        fputs(",\"nominal_b_samples_seconds\":", out_fp);
        json_write_vec(out_fp, ro.b3_samples_seconds, ro.n_samples);
        if (is_mode_alloc) {
            fprintf(out_fp,
                    ",\"allocation_scope\":\"reused_solve_cvode_reinit_klu_partial_integration_output\","
                    "\"positive_control_pass\":true,"
                    "\"setup_alloc_calls\":%llu,\"setup_alloc_bytes\":%llu",
                    (unsigned long long)ro.setup_alloc_calls,
                    (unsigned long long)ro.setup_alloc_bytes);
        }
        fputs("}\n}\n", out_fp);

        free_reuse_outcome(&ro);
        free_case_spec(&c);
        if (out_fp != stdout) fclose(out_fp);
        return 0;
    }

    /* ---------------- Standard Solve / Cold / Alloc Modes ---------------- */
    int eff_warmups = (warmups >= 0) ? warmups : ((is_mode_cold || is_mode_alloc) ? 0 : 2);
    int eff_repeats = (repeats > 0) ? repeats : ((is_mode_cold || is_mode_alloc) ? 1 : 7);

    double warmup_wall = 0.0;
    for (int w = 0; w < eff_warmups; w++) {
        SolveOutcome wr = solve_case_once(&c, arm, rtol, atol, eff_wall_cap, 0);
        warmup_wall += wr.wall_seconds;
        int ok = wr.reached_t_end;
        if (!ok) {
            /* Fail fast if warmup already hits wall-cap/step-limit/stagnation; run 1 recorded repeat to emit exact state */
            free_solve_outcome(&wr);
            eff_repeats = 1;
            break;
        }
        free_solve_outcome(&wr);
    }

    double *samples = (double *)xcalloc((size_t)eff_repeats, sizeof(double));
    int n_samples = 0;
    int all_repeats_ok = 1;
    int reproducible = 1;
    SolveOutcome final_out;
    memset(&final_out, 0, sizeof(final_out));
    double *first_states = NULL;

    for (int r = 0; r < eff_repeats; r++) {
        SolveOutcome cur = solve_case_once(&c, arm, rtol, atol, eff_wall_cap,
                                           (is_mode_alloc && r == 0) ? 1 : 0);
        samples[r] = cur.wall_seconds;
        n_samples = r + 1;
        if (!cur.reached_t_end) {
            all_repeats_ok = 0;
            free_solve_outcome(&final_out);
            final_out = cur;
            break;
        }
        if (r == 0) {
            first_states = (double *)xmalloc((size_t)c.n_eval * (size_t)c.n * sizeof(double));
            memcpy(first_states, cur.states, (size_t)c.n_eval * (size_t)c.n * sizeof(double));
        } else {
            if (memcmp(first_states, cur.states, (size_t)c.n_eval * (size_t)c.n * sizeof(double)) != 0) {
                reproducible = 0;
            }
        }
        free_solve_outcome(&final_out);
        final_out = cur;
    }

    double cold_sec = is_mode_cold ? (mono_sec() - proc_start_s) : NAN;
    double warm_med = (all_repeats_ok && n_samples > 0) ? median_arr(samples, n_samples) : NAN;

    fputs("{\n  \"arm\": ", out_fp); json_write_escaped(out_fp, arm_name(arm));
    fputs(",\n  \"language\": \"c\"", out_fp);
    fputs(",\n  \"league\": ", out_fp); json_write_escaped(out_fp, league);
    fputs(",\n  \"case_id\": ", out_fp); json_write_escaped(out_fp, c.id);
    fputs(",\n  \"rtol\": ", out_fp); json_write_double(out_fp, rtol);
    fputs(",\n  \"atol\": ", out_fp); json_write_double(out_fp, atol);
    fputs(",\n  \"terminal_state\": ", out_fp); json_write_escaped(out_fp, final_out.terminal_state);
    fprintf(out_fp, ",\n  \"reached_t_end\": %s", (all_repeats_ok && final_out.reached_t_end) ? "true" : "false");
    fputs(",\n  \"t_reached\": ", out_fp); json_write_double(out_fp, final_out.t_reached);
    fputs(",\n  \"warm_single_solve_seconds\": ", out_fp);
    json_write_double(out_fp, is_mode_cold ? final_out.wall_seconds : warm_med);
    fputs(",\n  \"timed_samples_seconds\": ", out_fp);
    json_write_vec(out_fp, samples, n_samples);
    fputs(",\n  \"warmup_wall_seconds\": ", out_fp);
    json_write_double(out_fp, warmup_wall);
    fputs(",\n  \"cold_process_seconds\": ", out_fp);
    json_write_double(out_fp, cold_sec);
    fputs(",\n  \"workspace_reuse_solve_seconds\": null", out_fp);
    fputs(",\n  \"states\": ", out_fp);
    if (all_repeats_ok && final_out.reached_t_end) {
        json_write_states(out_fp, final_out.states, c.n_eval, c.n);
    } else {
        fputs("null", out_fp);
    }
    fputs(",\n  \"work\": ", out_fp); json_write_work(out_fp, &final_out.work);
    if (is_mode_alloc && final_out.alloc_measured) {
        fprintf(out_fp, ",\n  \"alloc_calls\": %llu,\n  \"alloc_bytes\": %llu",
                (unsigned long long)final_out.alloc_calls,
                (unsigned long long)final_out.alloc_bytes);
    } else {
        fputs(",\n  \"alloc_calls\": null,\n  \"alloc_bytes\": null", out_fp);
    }
    fputs(",\n  \"events\": ", out_fp);
    json_write_events(out_fp, final_out.events, final_out.n_events, (arm == ARM_CVODE_ROOT));

    /* Rich diagnostics object */
    fprintf(out_fp,
            ",\n  \"diagnostics\": {"
            "\"sundials_version\":\"" SUNDIALS_VERSION "\","
            "\"mode\":\"%s\","
            "\"isa_target\":\"native_x86_64\","
            "\"compiler_flags\":\"-O3 -march=native -fno-fast-math -ffp-contract=off\","
            "\"sundials_flag\":%d,"
            "\"max_steps\":%ld,"
            "\"observer_policy\":\"one_step_plus_native_getdky_no_interior_clip\","
            "\"timing_scope\":\"solver_setup_integration_requested_output\","
            "\"warmups\":%d,"
            "\"repeats_requested\":%d,"
            "\"repeats_completed\":%d,"
            "\"reproducible_across_repeats\":%s,"
            "\"err_test_fails\":%ld,"
            "\"step_solve_fails\":%ld",
            mode, final_out.sundials_flag, BENCH_MAX_STEPS,
            eff_warmups, eff_repeats, n_samples,
            reproducible ? "true" : "false",
            final_out.work.err_test_fails,
            final_out.work.step_solve_fails);

    if (arm == ARM_CVODE_BDF_SPGMR_BANDPRE) {
        fprintf(out_fp, ",\"bandpre_rhs_evals\":%ld,\"prec_evals\":%ld,\"prec_solves\":%ld,\"ml\":%lld,\"mu\":%lld",
                final_out.work.bandpre_rhs_evals, final_out.work.prec_evals,
                final_out.work.prec_solves, (long long)c.ml, (long long)c.mu);
    }
    if (arm == ARM_ARKODE_IMEX_KLU || arm == ARM_ARKODE_IMEX_SPGMR || arm == ARM_ARKODE_IMEX_FFTW) {
        fprintf(out_fp, ",\"ark_table\":\"ARK4(3)6L[2]SA\",\"rhs_explicit_evals\":%ld,\"rhs_implicit_evals\":%ld",
                final_out.work.rhs_explicit_evals, final_out.work.rhs_implicit_evals);
    }
    if (arm == ARM_ARKODE_IMEX_FFTW) {
        fprintf(out_fp, ",\"fft_gamma_samples\":%d,\"fft_distinct_gammas\":%d,\"fft_gamma_min\":",
                final_out.fft_gamma_samples, final_out.fft_distinct_gammas);
        json_write_double(out_fp, final_out.fft_gamma_min);
        fputs(",\"fft_gamma_max\":", out_fp);
        json_write_double(out_fp, final_out.fft_gamma_max);
    }
    if (arm == ARM_IDA_DENSE) {
        fputs(",\"ic_method\":", out_fp);
        json_write_escaped(out_fp, final_out.ic_method);
        fputs(",\"dae_res0_max_abs\":", out_fp);
        json_write_double(out_fp, final_out.dae_res0_max_abs);
    }
    if (arm == ARM_CVODE_ROOT) {
        int c0 = 0, c1 = 0;
        for (int i = 0; i < final_out.n_events; i++) {
            if (final_out.events[i].root_index == 0) c0++;
            else if (final_out.events[i].root_index == 1) c1++;
        }
        fprintf(out_fp, ",\"n_events\":%d,\"n_gevals\":%ld,\"root0_count\":%d,\"root1_count\":%d",
                final_out.n_events, final_out.work.gevals, c0, c1);
    }
    if (is_mode_alloc) {
        fprintf(out_fp,
                ",\"allocation_scope\":\"integration_requested_output_after_solver_setup\","
                "\"positive_control_pass\":true,"
                "\"positive_control_calls\":%llu,\"positive_control_bytes\":%llu,"
                "\"setup_alloc_calls\":%llu,\"setup_alloc_bytes\":%llu,"
                "\"total_alloc_calls\":%llu,\"total_alloc_bytes\":%llu",
                (unsigned long long)pos_calls, (unsigned long long)pos_bytes,
                (unsigned long long)final_out.setup_alloc_calls,
                (unsigned long long)final_out.setup_alloc_bytes,
                (unsigned long long)(final_out.setup_alloc_calls + final_out.alloc_calls),
                (unsigned long long)(final_out.setup_alloc_bytes + final_out.alloc_bytes));
    }
    fputs("}\n}\n", out_fp);

    free(first_states);
    free(samples);
    free_solve_outcome(&final_out);
    free_case_spec(&c);
    if (out_fp != stdout) fclose(out_fp);
    return 0;
}
