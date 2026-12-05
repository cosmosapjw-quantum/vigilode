Clear[t,w,z,x,y,u,d0,d1,d2,k];
a={{0,0,0},{1/2,0,0},{1-t,t,0}};
b={1/(3t),1-2/(3t),1/(3t)};
c=a.ConstantArray[1,3];
stab=Factor[1+z b.Inverse[IdentityMatrix[3]-z a].ConstantArray[1,3]];
bush=Factor[b.Map[#^2&,c]];
gb=GroebnerBasis[{3t w-1,1/4+w/2-1/3},{t,w}];
bt={{0,12,0},{0,0,2},{0,0,0}}; dv={d0,d1,d2};
rho=x dv+x^2/2 bt.dv+x^3/6 MatrixPower[bt,2].dv;
identity=Simplify[D[rho,x]-bt.rho-dv];
expn={k (1-(1+x) Exp[-x]),1-Exp[-x]};
nm=Simplify[D[expn,x]-{{-1,k},{0,-1}}.expn-{0,1}];
torus=GroebnerBasis[{x+y+1,x+2y+1,u*x*y-1},{u,x,y}];
ExportString[<|"stability"->ToString[stab,InputForm],"bush"->ToString[bush,InputForm],"order_ideal_basis"->ToString[gb,InputForm],"nilpotent_barrier_identity"->identity,"nonnormal_forcing_identity"->nm,"torus_saturated_ideal"->torus,"moving_scale_squared_errors"->{9801/10000,9801/8281},"scope"->"Exact symbolic controls only; not a native solver or universal novelty check"|>,"RawJSON"]

