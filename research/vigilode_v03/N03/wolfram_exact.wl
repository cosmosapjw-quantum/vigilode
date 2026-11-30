ClearAll[h,dd,ell,y0,alpha,gm,kh,b,bt,ks,yh,res,yi,yhi,calc,ad,at,er];
h=1/2; dd=2; ell=-2; y0=1/3;
alpha={{0,0,0},{1/2,0,0},{-1/3,2/3,0}};
gm={{1,0,0},{1/3,1,0},{-1/4,1/5,1}};
kh={1/40,1/35,1/50}; b={1/6,2/3,1/6}; bt={1/4,-1/2,1/4};
ks={}; yh={}; res={};
Do[
 yi=y0+Total[Table[alpha[[i,j]]ks[[j]],{j,1,i-1}]];
 yhi=y0+Total[Table[alpha[[i,j]]kh[[j]],{j,1,i-1}]];
 AppendTo[ks,(h yi^2+h ell Total[Table[gm[[i,j]]ks[[j]],{j,1,i-1}]])/dd];
 AppendTo[yh,yhi];
 AppendTo[res,h yhi^2+h ell Total[Table[gm[[i,j]]kh[[j]],{j,1,i-1}]]-dd kh[[i]]],
 {i,1,3}];
calc[direct_]:=Module[{aa={},rr,bb},
 Do[rr=Total[Table[Abs[alpha[[i,j]]]aa[[j]],{j,1,i-1}]];
 bb=Table[If[direct,
 h Max[Abs[2 alpha[[i,j]](yh[[i]]-rr)+gm[[i,j]]ell],Abs[2 alpha[[i,j]](yh[[i]]+rr)+gm[[i,j]]ell]],
 h (Abs[alpha[[i,j]]]2(Abs[yh[[i]]]+rr)+Abs[gm[[i,j]]]Abs[ell])],{j,1,i-1}];
 AppendTo[aa,(Abs[res[[i]]]+Total[Table[bb[[j]]aa[[j]],{j,1,i-1}]])/Abs[dd]],{i,1,3}];aa];
ad=calc[True];at=calc[False];er=Abs[ks-kh];
ExportString[<|"first_radius_is_one_over_360"->(ad[[1]]==at[[1]]==1/360),
"exact_stages"->ToString[ks,InputForm],"direct_radii"->ToString[ad,InputForm],
"triangle_radii"->ToString[at,InputForm],
"all_stages_enclosed"->And@@Thread[er<=ad],
"direct_no_wider_than_triangle"->And@@Thread[ad<=at],
"main_error"->ToString[Abs[b.(ks-kh)],InputForm],
"embedded_error"->ToString[Abs[bt.(ks-kh)],InputForm],
"main_bound_direct"->ToString[Abs[b].ad,InputForm],
"embedded_bound_direct"->ToString[Abs[bt].ad,InputForm],
"extra_h_embedded_invalid"->(Abs[bt.(ks-kh)]>h Abs[bt].ad)|>,"RawJSON"]
