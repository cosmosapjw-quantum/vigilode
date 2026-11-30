#!/usr/bin/env python3
"""N03 exact finite oracle: actual binary64 tableau, direct full block solve."""
from fractions import Fraction as F
from pathlib import Path
import argparse, hashlib, json, math
ROOT=Path(__file__).resolve().parents[3]
NODE=Path(__file__).resolve().parent
checks=[]
def ck(name,condition):
    if not condition: raise AssertionError(name)
    checks.append(name)
def q(x): return F(x)
def fb(x): return F.from_float(float(x))
def mat(a): return [[q(x) for x in r] for r in a]
def mv(A,x): return [sum((a*b for a,b in zip(r,x)),F(0)) for r in A]
def norm(x): return max((abs(v) for v in x),default=F(0))
def nmat(A): return max((sum(map(abs,r),F(0)) for r in A),default=F(0))
def prod(A,B): return [[sum((A[i][k]*B[k][j] for k in range(len(B))),F(0)) for j in range(len(B[0]))] for i in range(len(A))]
def sub(A,B): return [[a-b for a,b in zip(r,s)] for r,s in zip(A,B)]
def inv2(A):
    det=A[0][0]*A[1][1]-A[0][1]*A[1][0]
    assert det
    return [[A[1][1]/det,-A[0][1]/det],[-A[1][0]/det,A[0][0]/det]]
def solve(A,b):
    a=[list(r)+[v] for r,v in zip(A,b)];n=len(a)
    for k in range(n):
        p=next(i for i in range(k,n) if a[i][k])
        a[k],a[p]=a[p],a[k]
        pivot=a[k][k];a[k]=[v/pivot for v in a[k]]
        for i in range(n):
            if i==k or a[i][k]==0:continue
            t=a[i][k];a[i]=[v-t*w for v,w in zip(a[i],a[k])]
    return [r[-1] for r in a]
def enc(x):
    if isinstance(x,F):return str(x)
    if isinstance(x,dict):return {k:enc(v) for k,v in x.items()}
    if isinstance(x,(list,tuple)):return [enc(v) for v in x]
    return x
def floats(x):
    if isinstance(x,F):return float(x)
    if isinstance(x,dict):return {k:floats(v) for k,v in x.items()}
    if isinstance(x,(list,tuple)):return [floats(v) for v in x]
    return x
def upper(x):
    v=float(x)
    return math.nextafter(v,math.inf) if fb(v)<x else v
def safe_upper(x):
    if isinstance(x,F):return upper(x)
    if isinstance(x,dict):return {k:safe_upper(v) for k,v in x.items()}
    if isinstance(x,(list,tuple)):return [safe_upper(v) for v in x]
    return x
theta=[q(0),q('1/4'),q('1/2'),q(1)]
tabraw=json.loads((NODE/'ACTUAL_TABLEAU.json').read_text())
tab={k:([[fb(z) for z in r] for r in v] if isinstance(v,list) and v and isinstance(v[0],list) else [fb(z) for z in v] if isinstance(v,list) else fb(v)) for k,v in tabraw.items() if k!='schema'}
def outrows(tab,errors,radii_d,radii_t):
    s=len(errors);n=len(errors[0])
    def one(row):
        error=norm([sum((row[i]*errors[i][k] for i in range(s)),F(0)) for k in range(n)])
        bd=sum((abs(row[i])*radii_d[i] for i in range(s)),F(0))
        bt=sum((abs(row[i])*radii_t[i] for i in range(s)),F(0))
        return {'error_inf':error,'bound_direct':bd,'bound_triangle':bt}
    outs={key:one(tab[key]) for key in ['b','btilde']}
    outs={'main':outs['b'],'embedded':outs['btilde']}
    dense=[]
    for z in theta:
        row=[z*tab['b'][i]+z*(1-z)*(tab['dense_d'][0][i]+z*(tab['dense_d'][1][i]+z*tab['dense_d'][2][i])) for i in range(s)]
        dense.append({'theta':z,'row':row,**one(row)})
    outs['dense']=dense
    for key in ['main','embedded']:
        ck('readout_'+key+'_enclosure',outs[key]['error_inf']<=outs[key]['bound_direct']<=outs[key]['bound_triangle'])
    for row in dense: ck('dense_point_enclosure',row['error_inf']<=row['bound_direct']<=row['bound_triangle'])
    ck('dense_theta0_zero',all(v==0 for v in dense[0]['row']))
    ck('dense_theta1_main',dense[-1]['row']==tab['b'])
    return outs
def affine(label,h,D,delta=F(0)):
    J=mat([[-1,2],[-3,-4]]);L=mat([[-2,1],[0,-3]])
    y=mat([['1/8','-1/4']])[0];offset=mat([['1/4','-1/8']])[0]
    s=len(tab['b']);n=2
    kh=[[q(i+1)/128+delta,-q(i+1)/256] for i in range(s)]
    B=[[F(0) for _ in range(n*s)] for _ in range(n*s)]
    b0=[h*(v+c) for v,c in zip(mv(J,y),offset)];rhs=b0*s
    H={}
    for i in range(s):
        for a in range(n):
            for b in range(n): B[n*i+a][n*i+b]=D[a][b]
        for j in range(i):
            A=[[h*(tab['alpha'][i][j]*J[a][b]+tab['gamma_matrix'][i][j]*L[a][b]) for b in range(n)] for a in range(n)]
            H[i,j]=A
            for a in range(n):
                for b in range(n):B[n*i+a][n*j+b]=-A[a][b]
    kflat=solve(B,rhs);ks=[kflat[n*i:n*(i+1)] for i in range(s)]
    ck(label+'_direct_block_solve',mv(B,kflat)==rhs)
    errors=[[a-b for a,b in zip(r,t)] for r,t in zip(ks,kh)]
    rflat=[a-b for a,b in zip(rhs,mv(B,[v for row in kh for v in row]))]
    rr=[rflat[n*i:n*(i+1)] for i in range(s)]
    # Independent residual assembly from the original stage equation.
    for i in range(s):
        Y=[y[a]+sum((tab['alpha'][i][j]*kh[j][a] for j in range(i)),F(0)) for a in range(n)]
        gam=[sum((tab['gamma_matrix'][i][j]*kh[j][a] for j in range(i)),F(0)) for a in range(n)]
        ri=[h*(u+c+v)-w for u,c,v,w in zip(mv(J,Y),offset,mv(L,gam),mv(D,kh[i]))]
        ck(label+'_residual_original_vs_block_'+str(i),ri==rr[i])
    kapa=nmat(inv2(D));eta=[norm(r) for r in rr];rd=[];rt=[];R=[];betad=[];betat=[]
    for i in range(s):
        bd=[nmat(H[i,j]) for j in range(i)]
        bt=[h*(abs(tab['alpha'][i][j])*nmat(J)+abs(tab['gamma_matrix'][i][j])*nmat(L)) for j in range(i)]
        ad=kapa*(eta[i]+sum((bd[j]*rd[j] for j in range(i)),F(0)))
        at=kapa*(eta[i]+sum((bt[j]*rt[j] for j in range(i)),F(0)))
        R.append(sum((abs(tab['alpha'][i][j])*rd[j] for j in range(i)),F(0)))
        rd.append(ad);rt.append(at);betad.append(bd);betat.append(bt)
        ck(label+'_radius_enclosure_'+str(i),norm(errors[i])<=ad<=at)
    ck(label+'_noncommuting_J_L',any(v for row in sub(prod(J,L),prod(L,J)) for v in row))
    ck(label+'_noncommuting_coupling_blocks',any(v for row in sub(prod(H[1,0],H[2,0]),prod(H[2,0],H[1,0])) for v in row))
    values={'exact_stages':ks,'stage_errors_inf':[norm(r) for r in errors],'residual_inf':eta,'residual_vectors':rr,
            'kappa_inf':kapa,'argument_radii':R,'radii_direct':rd,'radii_triangle':rt,
            'beta_direct':betad,'beta_triangle':betat,'outputs':outrows(tab,errors,rd,rt)}
    return {'id':label,'kind':'affine','arithmetic':'Exact Q representation of actual binary64 tableau; exact rational model/candidates.',
       'input':enc({'h':h,'D':D,'M_implied':[[D[i][j]+h*tab['gamma']*L[i][j] for j in range(n)] for i in range(n)],'J':J,'L':L,'offset':offset,'y0':y,'khat':kh}),
       'exact':enc(values),'f64':floats(values),'upper_f64':safe_upper({k:values[k] for k in ['stage_errors_inf','residual_inf','kappa_inf','radii_direct','radii_triangle','outputs']})}
def nonlinear(label,binary):
    cv=lambda x:fb(float(q(x))) if binary else q(x)
    h=cv('1/2');D=cv(2);L=cv(-2);y=cv('1/3')
    A=[[cv(x) for x in r] for r in [[0,0,0],['1/2',0,0],['-1/3','2/3',0]]]
    G=[[cv(x) for x in r] for r in [[1,0,0],['1/3',1,0],['-1/4','1/5',1]]]
    kh=[cv(v) for v in ['1/40','1/35','1/50']]
    dense=[[cv(v) for v in r] for r in [['1/2','-1/3','1/4'],['1/5','1/6','-1/7'],['-1/8','1/9','1/10']]]
    b=[cv(x) for x in ['1/6','2/3','1/6']];bt=[cv(x) for x in ['1/4','-1/2','1/4']]
    tt={'b':b,'btilde':bt,'dense_d':dense}
    k=[];Yh=[];res=[]
    for i in range(3):
        yi=y+sum((A[i][j]*k[j] for j in range(i)),F(0))
        yh=y+sum((A[i][j]*kh[j] for j in range(i)),F(0))
        k.append((h*yi**2+h*L*sum((G[i][j]*k[j] for j in range(i)),F(0)))/D)
        res.append(h*yh**2+h*L*sum((G[i][j]*kh[j] for j in range(i)),F(0))-D*kh[i])
        Yh.append(yh)
    ad=[];at=[];args=[];bdd=[];btt=[]
    for i in range(3):
        rd=sum((abs(A[i][j])*ad[j] for j in range(i)),F(0))
        rt=sum((abs(A[i][j])*at[j] for j in range(i)),F(0))
        bd=[h*max(abs(A[i][j]*2*(Yh[i]-rd)+G[i][j]*L),abs(A[i][j]*2*(Yh[i]+rd)+G[i][j]*L)) for j in range(i)]
        btrow=[h*(abs(A[i][j])*2*(abs(Yh[i])+rt)+abs(G[i][j])*abs(L)) for j in range(i)]
        ad.append((abs(res[i])+sum((bd[j]*ad[j] for j in range(i)),F(0)))/abs(D))
        at.append((abs(res[i])+sum((btrow[j]*at[j] for j in range(i)),F(0)))/abs(D))
        args.append(rd);bdd.append(bd);btt.append(btrow)
        ck(label+'_radius_'+str(i),abs(k[i]-kh[i])<=ad[i]<=at[i])
    if not binary:ck('nonlinear_original_first_radius_1_360',ad[0]==at[0]==F(1,360))
    errors=[[a-b] for a,b in zip(k,kh)]
    values={'exact_stages':[[v] for v in k],'stage_errors_inf':[abs(r[0]) for r in errors],'residual_inf':list(map(abs,res)),
            'residual_vectors':[[v] for v in res],'kappa_inf':1/abs(D),'argument_radii':args,
            'radii_direct':ad,'radii_triangle':at,'beta_direct':bdd,'beta_triangle':btt,
            'outputs':outrows(tt,errors,ad,at)}
    ck(label+'_extra_h_embedded_mutant_detected',values['outputs']['embedded']['error_inf']>h*values['outputs']['embedded']['bound_direct'])
    ck(label+'_wrong_embedded_row_detected',sum((bt[i]*errors[i][0] for i in range(3)),F(0))!=sum(((b[i]-bt[i])*errors[i][0] for i in range(3)),F(0)))
    return {'id':label,'kind':'scalar_quadratic','arithmetic':'exact binary64 represented counterpart' if binary else 'original exact rational handoff',
       'input':enc({'h':h,'D':[[D]],'L':[[L]],'y0':[y],'khat':[[v] for v in kh],'alpha':A,'gamma_matrix':G,'b':b,'btilde':bt,'dense_d':dense}),
       'exact':enc(values),'f64':floats(values),'upper_f64':safe_upper({k:values[k] for k in ['stage_errors_inf','residual_inf','kappa_inf','radii_direct','radii_triangle','outputs']})}
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--output',required=True);args=parser.parse_args()
    D=mat([[2,'1/4'],['1/8','3/2']])
    cases=[affine('affine_h_'+name,h,D) for name,h in [('half',F(1,2)),('quarter',F(1,4)),('eighth',F(1,8))]]
    cases += [affine('conditioning_q_'+name,F(1,4),mat([[v,0],[0,1]])) for name,v in [('one',F(1)),('sixteenth',F(1,16))]]
    cases.append(affine('candidate_perturbation',F(1,4),D,F(1,1024)))
    cases.extend([nonlinear('nonlinear_original_q',False),nonlinear('nonlinear_binary64',True)])
    ck('finite_case_cap',len(cases)<=16)
    out={'schema':'vigilode-n03-exact-v1','node':'V03-N03','status':'PASS_EXACT_FINITE','case_count':len(cases),
      'assertions':len(checks),'assertion_names':checks,'actual_tableau_sha256':hashlib.sha256((NODE/'ACTUAL_TABLEAU.json').read_bytes()).hexdigest(),
      'actual_coefficient_semantics':'Each exported f64 treated as its exact represented real number. Effective Gamma is lower storage plus scalar diagonal.',
      'dense_convention':'theta*b + theta*(1-theta)*(d0+theta*(d1+theta*d2)); exact same-row stage contamination only.',
      'state_dimension_max':2,'actual_stage_count':8,'largest_independent_block_dimension':16,
      'dense_parameter_points':[str(z) for z in theta],'registered_dense_domains':[['0','1'],['0','1/2'],['1/2','1'],['1/4','3/4']],
      'cases':cases,'nonclaims':['No order, trajectory/global-error or speedup result.','Exact rational nonlinear original is distinct from represented-binary64 production input.','Point evaluations do not certify an entire dense domain; interval arithmetic and proof supply domain-wide evidence.']}
    Path(args.output).write_text(json.dumps(out,indent=2)+'\n')
    print(json.dumps({'status':out['status'],'cases':len(cases),'assertions':len(checks),'table_sha256':out['actual_tableau_sha256'],
      'nonlinear_a1':cases[-2]['exact']['radii_triangle'][0],
      'summary':[{'id':c['id'],'kappa':c['f64']['kappa_inf'],'main_error':c['f64']['outputs']['main']['error_inf'],'direct_bound':c['f64']['outputs']['main']['bound_direct'],'triangle_bound':c['f64']['outputs']['main']['bound_triangle']} for c in cases]},indent=2))
if __name__=='__main__':main()
