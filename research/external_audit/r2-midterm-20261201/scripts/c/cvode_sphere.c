/* E2/E10: independent semidiscrete integration of the UC-S1 sphere model with CVODE BDF + KLU.
   Face formula transcribed from the model definition (see sphere_model.py); time integration is independent of the project. */
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#include <string.h>
#include <time.h>
#include <cvode/cvode.h>
#include <nvector/nvector_serial.h>
#include <sunmatrix/sunmatrix_sparse.h>
#include <sunlinsol/sunlinsol_klu.h>
#include <sundials/sundials_types.h>
typedef struct { int nt, np, n, nnz; double *g, *area; int *fi, *fj, nf; int *colp, *rowi; double *base; int *diag; double rho; long nrhs, njac; } UD;
static const double PI = 3.14159265358979323846;
static int rhsfn(realtype t, N_Vector yv, N_Vector dv, void *ud) {
  UD *d = (UD*)ud; double *y = NV_DATA_S(yv), *f = NV_DATA_S(dv); d->nrhs++;
  for (int i = 0; i < d->n; i++) f[i] = 0;
  for (int k = 0; k < d->nf; k++) { double z = d->g[k] * (y[d->fi[k]] - y[d->fj[k]]); f[d->fi[k]] -= z / d->area[d->fi[k]]; f[d->fj[k]] += z / d->area[d->fj[k]]; }
  for (int i = 0; i < d->n; i++) f[i] += d->rho * y[i] * (1 - y[i]);
  return 0;
}
static int jacfn(realtype t, N_Vector yv, N_Vector fy, SUNMatrix J, void *ud, N_Vector a, N_Vector b, N_Vector c) {
  UD *d = (UD*)ud; double *y = NV_DATA_S(yv); d->njac++;
  sunindextype *cp = SM_INDEXPTRS_S(J), *ri = SM_INDEXVALS_S(J); realtype *v = SM_DATA_S(J);
  for (int c0 = 0; c0 <= d->n; c0++) cp[c0] = d->colp[c0];
  for (int k = 0; k < d->nnz; k++) { ri[k] = d->rowi[k]; v[k] = d->base[k]; }
  for (int i = 0; i < d->n; i++) v[d->diag[i]] += d->rho * (1 - 2 * y[i]);
  return 0;
}
typedef struct { int r, c; double v; } Ent;
static int cmp(const void *a, const void *b) { const Ent *x = a, *y = b; return x->c != y->c ? x->c - y->c : x->r - y->r; }
int main(int argc, char **argv) {
  if (argc < 6) { fprintf(stderr, "nt np rtol atolfac out [steps]\n"); return 2; }
  UD d; memset(&d, 0, sizeof d); d.nt = atoi(argv[1]); d.np = atoi(argv[2]); double rtol = atof(argv[3]), af = atof(argv[4]); const char *out = argv[5];
  d.n = d.nt * d.np; d.rho = 1.5; double dt = PI / d.nt, dp = 2 * PI / d.np;
  d.area = malloc(sizeof(double) * d.n); double *coef = malloc(sizeof(double) * d.n), *y0 = malloc(sizeof(double) * d.n);
  for (int i = 0; i < d.n; i++) { double th = (i / d.np + .5) * dt, ph = (i % d.np) * dp; d.area[i] = 2 * sin(th) * sin(dt / 2) * dp; coef[i] = 1 + .8 * sin(2 * ph + 1) * sin(th) + .15 * cos(3 * th); y0[i] = 1 + .4 * cos(th) + .3 * sin(th) * cos(ph + .3) - .1 * sin(2 * ph) * sin(th) * sin(th); }
  d.nf = d.n + d.np * (d.nt - 1); d.fi = malloc(sizeof(int) * d.nf); d.fj = malloc(sizeof(int) * d.nf); d.g = malloc(sizeof(double) * d.nf); int k = 0;
  for (int i = 0; i < d.n; i++) { int r = i / d.np, c = i % d.np, e = r * d.np + (c + 1) % d.np; double th = (r + .5) * dt; d.fi[k] = i; d.fj[k] = e; d.g[k++] = .5 * (coef[i] + coef[e]) * dt / (sin(th) * dp); }
  for (int i = 0; i + d.np < d.n; i++) { int r = i / d.np; d.fi[k] = i; d.fj[k] = i + d.np; d.g[k++] = .5 * (coef[i] + coef[i + d.np]) * sin((r + 1) * dt) * dp / dt; }
  Ent *e = malloc(sizeof(Ent) * (4 * d.nf + d.n)); int m = 0;
  for (int f = 0; f < d.nf; f++) { int a = d.fi[f], b = d.fj[f]; double g = d.g[f];
    e[m++] = (Ent){a, a, -g / d.area[a]}; e[m++] = (Ent){a, b, g / d.area[a]}; e[m++] = (Ent){b, b, -g / d.area[b]}; e[m++] = (Ent){b, a, g / d.area[b]}; }
  for (int i = 0; i < d.n; i++) e[m++] = (Ent){i, i, 0.0};
  qsort(e, m, sizeof(Ent), cmp);
  d.colp = calloc(d.n + 1, sizeof(int)); d.rowi = malloc(sizeof(int) * m); d.base = malloc(sizeof(double) * m); d.diag = malloc(sizeof(int) * d.n); int nz = 0, prevc = -1, prevr = -1;
  for (int q = 0; q < m; q++) { if (nz > 0 && e[q].c == prevc && e[q].r == prevr) d.base[nz - 1] += e[q].v; else { while (prevc < e[q].c) { prevc++; d.colp[prevc] = nz; } d.rowi[nz] = e[q].r; d.base[nz] = e[q].v; prevr = e[q].r; nz++; } if (e[q].c == e[q].r) d.diag[e[q].r] = nz - 1; prevc = e[q].c; }
  for (int c0 = prevc + 1; c0 <= d.n; c0++) d.colp[c0] = nz; d.nnz = nz;
  SUNContext ctx; SUNContext_Create(NULL, &ctx); N_Vector y = N_VNew_Serial(d.n, ctx); memcpy(NV_DATA_S(y), y0, sizeof(double) * d.n);
  SUNMatrix J = SUNSparseMatrix(d.n, d.n, d.nnz, CSC_MAT, ctx); SUNLinearSolver LS = SUNLinSol_KLU(y, J, ctx); void *cv = CVodeCreate(CV_BDF, ctx);
  CVodeInit(cv, rhsfn, 0.0, y); CVodeSetUserData(cv, &d); CVodeSStolerances(cv, rtol, af * rtol); CVodeSetMaxNumSteps(cv, 1000000); CVodeSetStopTime(cv, 0.2); CVodeSetLinearSolver(cv, LS, J); CVodeSetJacFn(cv, jacfn); CVodeSetErrFile(cv, stderr);
  if (argc > 6) CVodeSetMaxOrd(cv, atoi(argv[6]));
  realtype t = 0; struct timespec a, b; clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &a); int f = CVode(cv, 0.2, y, &t, CV_NORMAL); clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &b);
  long ns, nni, nfe, nsetups, nje; CVodeGetNumSteps(cv, &ns); CVodeGetNumNonlinSolvIters(cv, &nni); CVodeGetNumRhsEvals(cv, &nfe); CVodeGetNumLinSolvSetups(cv, &nsetups); CVodeGetNumJacEvals(cv, &nje); long netf; CVodeGetNumErrTestFails(cv, &netf);
  FILE *o = fopen(out, "wb"); fwrite(NV_DATA_S(y), sizeof(double), d.n, o); fclose(o);
  printf("{\"flag\":%d,\"t\":%.17g,\"steps\":%ld,\"nni\":%ld,\"rhs\":%ld,\"setups\":%ld,\"jac\":%ld,\"err_fails\":%ld,\"cpu_s\":%.4f,\"rtol\":%g}\n", f, (double)t, ns, nni, nfe, nsetups, nje, netf, (b.tv_sec - a.tv_sec) + 1e-9 * (b.tv_nsec - a.tv_nsec), rtol);
  return f == 0 ? 0 : 1;
}
