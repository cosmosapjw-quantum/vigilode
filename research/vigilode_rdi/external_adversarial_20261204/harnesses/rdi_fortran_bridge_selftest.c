/* Exercises the actual bridge callbacks without depending on integration output.
 * The independent residual uses a spatial stencil. Define
 * RDI_MUTATE_STALE_GAMMA while compiling: this executable must exit nonzero. */
#include "rdi_fortran_bridge.c"
#include <float.h>

typedef struct { double gamma; int api_failure,periodic; } Probe;
static int gamma_query(void *ctx,realtype *out){Probe *p=ctx;if(p->api_failure)return ARK_MEM_NULL;*out=p->gamma;return ARK_SUCCESS;}
typedef struct { double used_gamma; int periodic; } SolveCtx;
static void setup_probe(void *ctx,double gamma){((SolveCtx*)ctx)->used_gamma=gamma;}
static void solve_probe(void *ctx,const double *b,double *x){
    SolveCtx *p=ctx;double a[8][9]={{0}};
    for(int i=0;i<8;i++){
        if(p->periodic){a[i][i]=1+8*p->used_gamma;a[i][(i+1)%8]=-3*p->used_gamma;a[i][(i+7)%8]=-3*p->used_gamma;}
        else a[i][i]=1+(i+1)*p->used_gamma;
        a[i][8]=b[i];
    }
    for(int j=0;j<8;j++){
        double d=a[j][j];for(int k=j;k<9;k++)a[j][k]/=d;
        for(int i=0;i<8;i++)if(i!=j){double z=a[i][j];for(int k=j;k<9;k++)a[i][k]-=z*a[j][k];}
    }
    for(int i=0;i<8;i++)x[i]=a[i][8];
}
int main(void){
    SUNContext ctx=NULL;if(SUNContext_Create(NULL,&ctx)!=0)return 2;
    int pass=1;double worst=0;
    for(int periodic=0;periodic<2;periodic++){
        Probe p={0,0,periodic};SolveCtx sc={0,periodic};
        SUNLinearSolver ls=c_make_fortran_embedded_linsol(&p,ctx,setup_probe,solve_probe,&sc);
        ((FortranEmbeddedContent*)ls->content)->get_gamma=gamma_query;
        N_Vector b=N_VNew_Serial(8,ctx),x=N_VNew_Serial(8,ctx);
        double *bv=N_VGetArrayPointer_Serial(b),*xv=N_VGetArrayPointer_Serial(x);
        for(int i=0;i<8;i++)bv[i]=0.8+sin(i*1.3);
        const double shifts[]={0.003,0.2,0.017,1.25};
        for(int k=0;k<4;k++){
            p.gamma=shifts[k];int flag=fe_ls_solve(ls,NULL,x,b,1e-13);double residual=0,scale=1;
            for(int i=0;i<8;i++){
                double lx=periodic?-2*xv[i]+3*(xv[(i+1)%8]-2*xv[i]+xv[(i+7)%8]):-(i+1)*xv[i];
                residual=fmax(residual,fabs(bv[i]-(xv[i]-p.gamma*lx)));scale=fmax(scale,fabs(bv[i]));
            }
            residual/=scale;worst=fmax(worst,residual);int ok=flag==0&&isfinite(residual)&&residual<1e-12;pass&=ok;
            printf("{\"system\":\"%s\",\"gamma\":%.17g,\"relative_true_residual\":%.17g,\"pass\":%s}\n",periodic?"periodic":"diagonal",p.gamma,residual,ok?"true":"false");
        }
        p.api_failure=1;int rejected=fe_ls_solve(ls,NULL,x,b,1e-13)!=0;pass&=rejected;
        pass&=c_fortran_embedded_solve_calls(ls)==4 && fe_ls_numiters(ls)==0;
        printf("{\"gamma_api_error_rejected\":%s,\"solve_calls\":%ld,\"krylov_iterations\":%d}\n",rejected?"true":"false",c_fortran_embedded_solve_calls(ls),fe_ls_numiters(ls));
        SUNLinSolFree(ls);N_VDestroy(x);N_VDestroy(b);
    }
    SUNContext_Free(&ctx);printf("{\"all_pass\":%s,\"worst_true_residual\":%.17g}\n",pass?"true":"false",worst);return pass?0:2;
}
