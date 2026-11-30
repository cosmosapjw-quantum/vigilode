#!/usr/bin/env python3
"""Independent finite exact N03 examples. Does not import production/composer code."""
import json
from pathlib import Path
import sympy as S

Q = S.Rational
records = []
def check(name, predicate, **values):
    assert bool(predicate), name
    records.append(dict(name=name, status="passed", **{k:str(v) for k,v in values.items()}))
def inf_mat(A):
    return max(sum(abs(A[i,j]) for j in range(A.cols)) for i in range(A.rows))
def inf_vec(v):
    return max(abs(x) for x in v)
def block(v, i):
    return v[2*i:2*i+2, 0]
alpha = S.Matrix([[0,0,0],[Q(1,2),0,0],[Q(-1,3),Q(2,3),0]])
off_gamma = S.Matrix([[0,0,0],[Q(1,3),0,0],[Q(-1,4),Q(1,5),0]])
rows = {
    "main": [Q(1,6),Q(2,3),Q(1,6)],
    "embedded_difference": [Q(1,4),Q(-1,2),Q(1,4)],
    "synthetic_dense_basis_0": [1,0,0],
    "synthetic_dense_basis_1": [0,-1,1],
    "synthetic_dense_basis_2": [Q(1,3),Q(-1,4),Q(2,5)],
}

# Fixture A: solve the full six-dimensional exact affine block equation.
h = Q(1,4)
gamma = Q(1,2)
M = S.Matrix([[2,Q(1,3)],[0,1]])
L = S.Matrix([[-2,1],[Q(1,2),-3]])
J = S.Matrix([[1,2],[-1,0]])
q = S.Matrix([Q(1,7),Q(-2,9)])
y = S.Matrix([Q(1,3),Q(-2,5)])
D = M-h*gamma*L
sx = S.diag(2,3)
se = S.diag(5,7)
kh = S.Matrix([Q(1,40),Q(-1,30),Q(1,35),Q(1,45),Q(1,50),Q(-1,55)])
B = S.zeros(6,6)
rhs = S.zeros(6,1)
coupling = {}
for i in range(3):
    B[2*i:2*i+2,2*i:2*i+2] = D
    rhs[2*i:2*i+2,0] = h*(J*y+q)
    for j in range(i):
        H = h*(alpha[i,j]*J+off_gamma[i,j]*L)
        coupling[i,j] = H
        B[2*i:2*i+2,2*j:2*j+2] = -H
k = B.inv()*rhs
delta = k-kh
r = S.zeros(6,1)
for i in range(3):
    yh = y+sum((alpha[i,j]*block(kh,j) for j in range(i)), S.zeros(2,1))
    rr = h*(J*yh+q)+h*L*sum((off_gamma[i,j]*block(kh,j) for j in range(i)), S.zeros(2,1))-D*block(kh,i)
    r[2*i:2*i+2,0] = rr
check("affine_independently_assembled_residual",r==rhs-B*kh)
check("affine_full_block_error_identity",B*delta==r)
check("affine_distinct_frozen_operator",J!=L, J_minus_L=J-L)
check("affine_J_L_noncommute",J*L!=L*J,commutator=J*L-L*J)
check("affine_coupling_blocks_noncommute",coupling[1,0]*coupling[2,1]!=coupling[2,1]*coupling[1,0])
check("affine_D_coupling_noncommute",D*coupling[1,0]!=coupling[1,0]*D)
kappa = inf_mat(sx.inv()*D.inv()*se)
aa = []
RR = []
for i in range(3):
    eta = inf_vec(se.inv()*block(r,i))
    rad = sum(abs(alpha[i,j])*aa[j] for j in range(i))
    beta = [inf_mat(se.inv()*coupling[i,j]*sx) for j in range(i)]
    ai = kappa*(eta+sum(beta[j]*aa[j] for j in range(i)))
    actual = inf_vec(sx.inv()*block(delta,i))
    aa.append(ai); RR.append(rad)
    check("affine_stage_"+str(i),actual<=ai,actual=actual,bound=ai,argument_radius=rad)
affine_outputs = {}
for label,c in rows.items():
    err = sum((c[i]*block(delta,i) for i in range(3)), S.zeros(2,1))
    actual = inf_vec(sx.inv()*err)
    bound = sum(abs(c[i])*aa[i] for i in range(3))
    check("affine_output_"+label,actual<=bound,actual=actual,bound=bound)
    affine_outputs[label] = {"delta":str(err),"actual_norm":str(actual),"bound":str(bound)}
# Changing the ordered D^{-1}H_10 product is not a harmless scalar rewrite.
wrong_second = D.inv()*block(r,1)+coupling[1,0]*D.inv()*block(delta,0)
check("affine_order_mutant_is_discriminated",wrong_second!=block(delta,1))

# Fixture N: reconstruct immutable f(y)=y^2 data, without importing its script.
h = Q(1,2)
L_scalar = Q(-2)
D_scalar = Q(2)
y = Q(1,3)
kh_scalar = [Q(1,40),Q(1,35),Q(1,50)]
ks = []; rs = []; ys = []
tri_radii = []; direct_radii = []
for i in range(3):
    yi = y+sum(alpha[i,j]*ks[j] for j in range(i))
    yhi = y+sum(alpha[i,j]*kh_scalar[j] for j in range(i))
    ki = (h*yi**2+h*L_scalar*sum(off_gamma[i,j]*ks[j] for j in range(i)))/D_scalar
    ri = h*yhi**2+h*L_scalar*sum(off_gamma[i,j]*kh_scalar[j] for j in range(i))-D_scalar*kh_scalar[i]
    rt = sum(abs(alpha[i,j])*tri_radii[j] for j in range(i))
    jt = 2*(abs(yhi)+rt)
    bt = [h*(abs(alpha[i,j])*jt+abs(off_gamma[i,j]*L_scalar)) for j in range(i)]
    at = (abs(ri)+sum(bt[j]*tri_radii[j] for j in range(i)))/D_scalar
    rd = sum(abs(alpha[i,j])*direct_radii[j] for j in range(i))
    bd = [max(abs(h*(2*alpha[i,j]*z+off_gamma[i,j]*L_scalar)) for z in [yhi-rd,yhi+rd]) for j in range(i)]
    ad = (abs(ri)+sum(bd[j]*direct_radii[j] for j in range(i)))/D_scalar
    actual = abs(ki-kh_scalar[i])
    ks.append(ki); rs.append(ri); ys.append(yhi)
    tri_radii.append(at); direct_radii.append(ad)
    check("nonlinear_stage_"+str(i),actual<=ad<=at,actual=actual,direct_bound=ad,triangle_bound=at)
check("handoff_first_radius_exact",tri_radii[0]==Q(1,360),a1=tri_radii[0])
dd = S.Matrix(ks)-S.Matrix(kh_scalar)
check("extra_h_would_underbound_first_stage",h*tri_radii[0]<abs(dd[0]))
nonlinear_outputs = {}
for label,c in rows.items():
    exact = sum(c[i]*dd[i] for i in range(3))
    bd = sum(abs(c[i])*direct_radii[i] for i in range(3))
    bt = sum(abs(c[i])*tri_radii[i] for i in range(3))
    check("nonlinear_output_"+label,abs(exact)<=bd<=bt,exact=exact,direct_bound=bd,triangle_bound=bt)
    nonlinear_outputs[label] = {"exact":str(exact),"direct_bound":str(bd),"triangle_bound":str(bt)}
check("handoff_main_exact_reference",sum(rows["main"][i]*dd[i] for i in range(3))==Q(367103311,4063327027200))
wrong_emb = sum((rows["main"][i]-rows["embedded_difference"][i])*dd[i] for i in range(3))
correct_emb = sum(rows["embedded_difference"][i]*dd[i] for i in range(3))
check("already_differenced_row_mutant_is_discriminated",wrong_emb!=correct_emb)
out = {
    "node":"V03-N03","status":"passed","assertions":len(records),
    "arithmetic":"exact rational SymPy","sympy":S.__version__,
    "fixtures":2,"max_state_dimension":2,"max_block_dimension":6,"max_stage_count":3,
    "affine":{"D":str(D),"kappa_equation_to_state_inf":str(kappa),
              "exact_stages":str(k),"stage_radii":[str(x) for x in aa],
              "output_rows":"explicit synthetic rows in this script, not native RODAS rows",
              "outputs":affine_outputs},
    "nonlinear":{"exact_stages":[str(x) for x in ks],"residuals":[str(x) for x in rs],
                 "triangle_radii":[str(x) for x in tri_radii],"direct_radii":[str(x) for x in direct_radii],
                 "outputs":nonlinear_outputs},
    "records":records,
    "limits":"Finite exact examples and an order mutant. Native row/runtime evidence is reviewed separately; no generic theorem or solver-performance claim."
}
path = Path(__file__).with_name("RESULT.json")
path.write_text(json.dumps(out,indent=2)+"\n")
print(json.dumps({"status":out["status"],"assertions":len(records),"a1":str(tri_radii[0]),"result":str(path)}))
