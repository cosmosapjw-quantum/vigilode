/* Original installed SUNDIALS comparator + RDI single-call observation adapter.
 * No external source/dependency installation; original benchmark source untouched. */
#define main historical_benchmark_main
#include "../../../tools/benchmarks/imex_adversarial/sundials_arkode_bench.c"
#undef main
static double *arr_d(const JVal *v, size_t n) {
    if(!v || v->type!=J_ARR || v->u.arr.len!=n){fprintf(stderr,"bad fixture array\n");exit(3);}
    double *a=xcalloc(n,sizeof(double));for(size_t i=0;i<n;i++)a[i]=j_f64(v->u.arr.items[i],NAN);return a;
}
static int64_t *arr_i(const JVal *v, size_t n) {
    if(!v || v->type!=J_ARR || v->u.arr.len!=n){fprintf(stderr,"bad fixture index array\n");exit(3);}
    int64_t *a=xcalloc(n,sizeof(int64_t));for(size_t i=0;i<n;i++)a[i]=j_i64(v->u.arr.items[i],-1);return a;
}
static double cpu_sec(void){struct timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+1e-9*t.tv_nsec;}
static void array_json(const double*a,size_t n){printf("[");for(size_t i=0;i<n;i++)printf("%s%.17g",i?",":"",a[i]);printf("]");}
int main(int argc,char **argv) {
    if(argc!=5){fprintf(stderr,"usage: sundials_single fixture.json case arm rtol\n");return 2;}
    const char *name=argv[2],*armname=argv[3];double rtol=strtod(argv[4],0);
    double begin=monotonic_sec();char *txt=read_text_file(argv[1]);const char*cursor=txt;JVal *root=j_parse_val(&cursor);
    CaseCtx ctx;memset(&ctx,0,sizeof(ctx));ctx.id=xstrdup(name);ctx.case_kind=parse_case_kind(name);
    if(ctx.case_kind==CASE_UNKNOWN){printf("{\"status\":\"unsupported_adapter\",\"case\":\"%s\",\"arm\":\"%s\"}\n",name,armname);return 0;}
    ctx.n=j_i64(j_get(root,"n"),0);ctx.tf=j_f64(j_get(root,"T"),0);
    ctx.lin_kind=parse_linear_kind(NULL,ctx.case_kind);ctx.autonomous=default_autonomous(ctx.case_kind);
    ctx.supports_krylov=default_supports_krylov(ctx.case_kind);
    const JVal *tt=j_get(root,"times");ctx.n_eval=(int)tt->u.arr.len;
    for(int i=0;i<ctx.n_eval;i++)ctx.t_eval[i]=j_f64(tt->u.arr.items[i],NAN);
    ctx.y0=arr_d(j_get(root,"y0"),ctx.n);ctx.l_y0=arr_d(j_get(root,"G0"),ctx.n);ctx.n_y0=arr_d(j_get(root,"F0"),ctx.n);
    const JVal *lc=j_get(root,"L_csc");ctx.col_ptr=arr_i(j_get(lc,"col_ptr"),ctx.n+1);ctx.nnz=ctx.col_ptr[ctx.n];
    ctx.row_idx=arr_i(j_get(lc,"row_idx"),ctx.nnz);ctx.values=arr_d(j_get(lc,"values"),ctx.nnz);
    const JVal *extra=j_get(root,"extra_f64");if(extra&&extra->type==J_ARR){ctx.extra_len=extra->u.arr.len;ctx.extra=arr_d(extra,ctx.extra_len);}
    const ArmSpec *arm=NULL;for(int a=0;a<NUM_ARMS;a++)if(strcmp(ALL_ARMS[a].name,armname)==0)arm=&ALL_ARMS[a];
    if(!arm || !arm_applicable_to_case(arm,&ctx)){printf("{\"status\":\"unsupported\",\"case\":\"%s\",\"arm\":\"%s\",\"message\":\"original backend applicability declaration\"}\n",name,armname);return 0;}
    /* Parity of independent C callbacks at the noninitial probe. */
    const JVal *diag=j_get(root,"diagnostic");double t=j_f64(j_get(diag,"t"),0);
    double *y=arr_d(j_get(diag,"y"),ctx.n),*wantf=arr_d(j_get(diag,"F"),ctx.n),*wantg=arr_d(j_get(diag,"G"),ctx.n);
    double *ff=xcalloc(ctx.n,sizeof(double)),*gg=xcalloc(ctx.n,sizeof(double));eval_nonlinear_raw(&ctx,t,y,ff);apply_L_csc_raw(&ctx,y,gg);
    double maxerr=0.;for(int i=0;i<ctx.n;i++){maxerr=fmax(maxerr,fabs(ff[i]-wantf[i])/(1.+fabs(wantf[i])));maxerr=fmax(maxerr,fabs(gg[i]-wantg[i])/(1.+fabs(wantg[i])));}
    free(y);free(wantf);free(wantg);free(ff);free(gg);j_free(root);free(txt);
    if(maxerr>1e-10){printf("{\"status\":\"parity_failure\",\"max_error\":%.17g}\n",maxerr);free_case(&ctx);return 0;}
    double input_seconds=monotonic_sec()-begin, start=monotonic_sec(), cpustart=cpu_sec();
    build_augmented_A_csc(&ctx);
    /* FFT setup is performed only for FFT arm and is inside charged interval. */
    if(arm->backend==BK_FFTW)ctx.fftw=build_fftw_plan_data(&ctx);
    double *traj=xcalloc((size_t)ctx.n*ctx.n_eval,sizeof(double));
    ArmRunner *r=runner_create(&ctx,arm,rtol,.01*rtol);
    ARKStepSetStopTime(r->arkode_mem,ctx.tf);
    ARKStepSetMaxNumSteps(r->arkode_mem,10000);
    ARKStepSetInitStep(r->arkode_mem,1e-4);
    SolveResult z=runner_run_once(r,rtol,.01*rtol,traj,0,NULL,NULL);
    /* Last successful requested observation is the returned terminal output.
       ARKStep normal evolution plus stop time forbids solution extrapolation. */
    double elapsed=monotonic_sec()-start,cpu=cpu_sec()-cpustart;
    printf("{\"case\":\"%s\",\"arm\":\"%s\",\"rtol\":%.17g,\"steps\":0,\"status\":\"%s\",\"n\":%lld,\"T\":%.17g,\"wall_seconds\":%.17g,\"cpu_seconds\":%.17g,\"input_seconds\":%.17g,\"complete_seconds\":%.17g,\"parity_max_error\":%.17g,\"message\":\"SUNDIALS flag %d; original inner 3s wall guard\",\"work\":{\"accepted_steps\":%ld,\"rejected_steps\":%ld,\"rhs_evaluations\":%ld,\"linear_rhs_evaluations\":%ld,\"linear_setups\":%ld,\"nonlinear_iterations\":%ld,\"linear_iterations\":%ld,\"jvp_calls\":%ld},\"times\":",
      name,armname,rtol,z.success?"success":z.wall_cap_hit?"timeout":"incomplete",(long long)ctx.n,ctx.tf,elapsed,cpu,input_seconds,monotonic_sec()-begin,maxerr,z.flag,z.nacc,z.netfails,z.nfe,z.nfi,z.nlinsetups,z.nniters,z.nliters,z.njvevals);
    array_json(ctx.t_eval,ctx.n_eval);
    printf(",\"final_t\":");if(z.success)printf("%.17g",ctx.tf);else printf("null");
    printf(",\"states\":[");if(z.success)for(int k=0;k<ctx.n_eval;k++){if(k)printf(",");array_json(traj+(size_t)k*ctx.n,ctx.n);}printf("]}\n");
    runner_destroy(r);free(traj);free_case(&ctx);return 0;
}
