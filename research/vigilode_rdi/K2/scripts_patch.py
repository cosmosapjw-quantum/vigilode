from pathlib import Path
p=Path('research/vigilode_rdi/K2')
src=Path('research/vigilode_rdi/K1')
s=(src/'run.py').read_text().replace('rdi_k1','rdi_k2').replace('K1/PLAN.json','K2/PLAN.json').replace('K1/run.py','K2/run.py').replace('campaign_cap_s\':240','campaign_cap_s\':300').replace('remaining=240-','remaining=300-')
s=s.replace("'crates/rodas5p-integrators/src/current_w_projection.rs',","'crates/rodas5p-integrators/src/rdi_bordered_imex.rs','crates/rodas5p-integrators/src/lib.rs','crates/rodas5p-core/src/low_rank_bordered.rs','crates/rodas5p-core/src/bordered.rs','crates/vigilode/src/imex_spatial.rs','crates/vigilode/src/spatial/separable.rs','crates/rodas5p-integrators/src/current_w_projection.rs',")
a=s.index("arms=plan['arms']");b=s.index('statuses=collections.Counter()',a)
s=s[:a]+"""def arms(c):
 return plan['arms']+(['spectral'] if c in plan['spectral_supported'] else [])
for i,c in enumerate(plan['shift_cases']):
 aa=arms(c);off=i%len(aa)
 for a in aa[off:]+aa[:off]:jobs.append(('sequence',c,a,None))
for i,tol in enumerate(plan['rtols']):
 for j,c in enumerate(plan['ivp_cases']):
  aa=arms(c);off=(i+j)%len(aa)
  for a in aa[off:]+aa[:off]:jobs.append(('ivp',c,a,tol))
assert len(jobs)==99
"""+s[b:]
(p/'run.py').write_text(s)
s=(src/'analyze.py').read_text()
s=s.replace('==72','==99').replace("'planned_processes':72,'planned_shift_solves':2400","'planned_processes':99,'planned_shift_solves':3300")
s=s.replace("'pc_apps':w['preconditioner_apps']", "'pc_apps':w['preconditioner_apps'],'direct_calls':w['direct_solve_calls'],'diagnostic_matvecs':w.get('diagnostic_matvecs',0),'explicit_jacobian_products':w.get('jacobian_matvecs',0)")
s=s.replace("('refresh','transport')","('adaptive','bordered')")
s=s.replace("if stats and r['arm'] in ('adaptive','bordered'):","if stats and r['arm'] in ('adaptive','transport'):")
s=s.replace("  if stats and r['arm']=='refresh':assert stats['transported_columns']==0\n","")
s=s.replace("'wall_seconds':r['wall_seconds']})","'wall_seconds':r['wall_seconds'],'peak_rss_kib':r['peak_rss_kib']})")
s=s.replace("'accepted','rejected','telemetry')","'accepted','rejected','telemetry','peak_rss_kib')")
a=s.index('seq_pairs=[]');b=s.index('pairs=[];front=[];same=[]',a)
s=s[:a]+"""seq_pairs=[]
for c in plan['shift_cases']:
 for a in ('adaptive','bordered'):
  q=next(x for x in seq if (x['case'],x['arm'])==(c,a))
  for ctrl in ['baseline','transport','direct']+(['spectral'] if c in plan['spectral_supported'] else []):
   base=next(x for x in seq if (x['case'],x['arm'])==(c,ctrl))
   if base.get('success')!=100 or q.get('success')!=100:continue
   if a=='adaptive' and ctrl in ('baseline','transport'):
    assert q['telemetry']['projection_bytes']==base['telemetry']['projection_bytes'] and q['telemetry']['gmres_bytes']==base['telemetry']['gmres_bytes']
   seq_pairs.append({'case':c,'arm':a,'control':ctrl,'jvp_ratio':q['work']['jvp']/max(base['work']['jvp'],1),'matvec_ratio':q['work']['matvecs']/max(base['work']['matvecs'],1),'kernel_time_ratio':q['kernel_seconds']/max(base['kernel_seconds'],1e-30),'wall_ratio':q['wall_seconds']/max(base['wall_seconds'],1e-30),'max_solution_error':q['max_relative_solution_error'],'baseline_max_solution_error':base['max_relative_solution_error'],'strict_success':q.get('independent_strict',0),'within_margin':q.get('within_margin',0),'peak_rss_ratio':q['peak_rss_kib']/max(base['peak_rss_kib'],1)})
"""+s[b:]
s=s.replace("for arm in plan['arms']:","for arm in plan['arms']+(['spectral'] if c in plan['spectral_supported'] else []):")
s=s.replace("for ctrl in ('baseline','direct'):","for ctrl in ['baseline','transport','direct']+(['spectral'] if c in plan['spectral_supported'] else []):")
s=s.replace("q['arm'],'jvp'", "q['arm'],q.get('control','baseline'),'jvp'")
s=s.replace("fixed L, identity PC, finite training only.","fixed L, declared CSC for bordered, identity PC for adaptive, finite training only.")
(p/'analyze.py').write_text(s)
s=(src/'timing.py').read_text().replace('rdi_k1','rdi_k2').replace("order=[('IMEX-6','transport','baseline'),('IMEX-5','transport','baseline'),('IMEX-6','transport','direct'),('IMEX-5','refresh','baseline'),('IMEX-6','refresh','baseline')]","order=[('IMEX-6','bordered','direct'),('IMEX-5','bordered','spectral'),('IMEX-5','adaptive','transport'),('IMEX-6','adaptive','transport'),('IMEX-5','bordered','direct')]").replace('if len(chosen)==3:','if len(chosen)==4:').replace('K1 diagnostic','K2 diagnostic').replace("'telemetry':j['telemetry']", "'telemetry':j['telemetry'],'peak_rss_kib':j['peak_rss_kib']")
(p/'timing.py').write_text(s)
