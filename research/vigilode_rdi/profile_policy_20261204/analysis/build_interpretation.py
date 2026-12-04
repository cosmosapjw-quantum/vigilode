#!/usr/bin/env python3
"""Pure postprocessing of campaign001; no native execution/build."""
from pathlib import Path
import collections,hashlib,json,statistics
P=Path(__file__).resolve().parents[1];O=Path(__file__).resolve().parent;C=P/'campaign_001'
J=json.loads((C/'RESULTS.json').read_text());R=[json.loads(s) for s in (C/'RUNS.jsonl').read_text().splitlines()]
cases=['H01','H04','H08','IMEX-1'];med=statistics.median
def f(x):return f'{x:.9g}'
def tab(h,rs):return '\n'.join(['| '+' | '.join(h)+' |','|'+'|'.join(['---']*len(h))+'|']+['| '+' | '.join(map(str,r))+' |' for r in rs])
pairs=[]
for p in J['pairs']:
 pairs.append({k:p[k] for k in ['id','case','q','lifecycle','arms','ratio_orientation','paired_speed_ratio','paired_speed_ratio_ci95','strict_same_error_gates','timing_admitted','bitwise_state_work_parity']})
 for a in p['arms']:pairs[-1][a]={k:p['arms_summary'][a][k] for k in ['solver_seconds_median','phase_seconds_median','error_range','accepted','rejected']}
alloc=[];callbacks=[];memory=[];routes=[]
for r in R:
 if r['mode']=='allocation' and r['q']==12 and r['arm'] in ['ark43-full','ark43-sampled']:
  a=r['allocation_profile'];ph=['caller_setup','integration_api','post_output'] if r['lifecycle']=='fresh' else ['integration_api','post_output']
  alloc.append({'case':r['case'],'life':r['lifecycle'],'arm':r['arm'],'run_id':r['run_id'],'phases_charged':ph,
    'calls':sum(a[p]['alloc_calls']+a[p]['alloc_zeroed_calls']+a[p]['realloc_calls'] for p in ph),
    'bytes':sum(a[p]['allocated_requested_bytes']+a[p]['reallocated_new_bytes'] for p in ph)})
  if r['lifecycle']=='fresh' and r['arm']=='ark43-full':memory.append({'case':r['case'],'n':r['n'],'accepted':r['accepted'],'full':r['storage']['full']})
  if r['lifecycle']=='fresh' and r['arm']=='ark43-sampled':
   next(x for x in memory if x['case']==r['case'])['sampled']=r['storage']['sampling']
 if r['mode']=='callbacks' and r['q']==12 and r['lifecycle']=='fresh' and r['arm'] in ['ark43-sampled','k1-sampled','reset-sampled']:
  c=r['callback_profile'];callbacks.append({'case':r['case'],'arm':r['arm'],'run_id':r['run_id'],'integration_seconds':c['integration_api_seconds'],'components':c['callbacks'],'residual_seconds':c['driver_and_observer_residual_seconds']})
g=collections.defaultdict(list)
for r in R:
 if r['kind']=='route_diagnostic':g[(r['case'],r['arm'],r['q'],r['lifecycle'])].append(r)
for k,rr in g.items():
 r=rr[0];routes.append({'case':k[0],'arm':k[1],'q':k[2],'life':k[3],'repeats':len(rr),'median_seconds':med(x['solver_call_seconds'] for x in rr),'error':r['independent_validation']['max_error'],'endpoint_error':r['independent_validation']['endpoint_error'],'accepted':r['accepted'],'rejected':r['rejected'],'work':{k:r['work'][k] for k in ['rhs_calls','linear_solves','direct_factorizations','jvp_calls','ft_calls']},'api':r['api_receipt'],'run_ids':[x['run_id'] for x in rr]})
work={a:{k:v for k,v in next(r for r in R if r['arm']==a and r['mode']=='plain')['work'].items() if v} for a in ['k1-sampled','reset-sampled']}
workflow=[]
for case in ['H08','IMEX-1']:
 for life in ['fresh','reuse']:
  rr=[r for r in R if r['case']==case and r['arm']=='ark43-sampled' and r['q']==12 and r['lifecycle']==life and r['kind']=='primary' and not r['warmup']]
  workflow.append({'case':case,'life':life,**{k:med(r['phases'][k]['seconds'] for r in rr) for k in ['model_setup','caller_setup','integration_api','post_output','validation']},
   'solver':med(r['solver_call_seconds'] for r in rr),'serialization':med(r['serialization']['seconds'] for r in rr),'outer_process':med(r['outer_process_seconds'] for r in rr)})
S={'schema':'profile-interpretation-v1','input_sha256':{str(p.relative_to(P)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [C/'RESULTS.json',C/'RUNS.jsonl',P/'CONTRACT.json']},'counts':{'native':len(R),'valid':sum(r['independent_validation']['valid'] for r in R),'by_kind':dict(collections.Counter(r['kind'] for r in R)),'by_mode':dict(collections.Counter(r['mode'] for r in R))},'workflow_medians_seconds':workflow,'pairs':pairs,'strata':J['strata'],'q12_allocation':alloc,'q12_storage':memory,'q12_fresh_callbacks':callbacks,'k1_reset_work':work,'route_diagnostics':routes,'formulas':{'ratio':'exp(median(log(T_first/T_second))) over15timed pairedblocks; original bootstrap95/10000draws/seed20261203','error':'E=max_requested(norm2(y-yref)/max(norm2(yref),1e-30));d=frozen empirical reference proxy','gate':'max(E+d)<=tau;d<=tau/100;min(E-d)>0;max(E+d)/min(E-d)<=1.25','allocation':'calls=alloc+alloc_zeroed+realloc;bytes=allocated_requested_bytes+reallocated_new_bytes;fresh charged setup+API+output,reuse API+output','callback_fraction':'component seconds / same audit integration seconds'},'unknowns':{'foreign_malloc':None,'peak_live_memory':None,'RSS':None,'orthogonalization_exclusive_time':None},'status':'derived from campaign only; no new native runs'}
(O/'SUMMARY.json').write_text(json.dumps(S,indent=2)+'\n')
L=['# ③ 실제 API 비용·저장·계산량 해석','','근거 상태: 원 캠페인은 implementation-verified / numerically checked, 본 수치 해석은 derived이다. 추가 solver 실행·빌드·tolerance 조정 없이 기존 결과만 읽었다. 원 입력은 `../campaign_001/RESULTS.json`, `RUNS.jsonl`, `../CONTRACT.json`이며 SHA와 exact 수치는 SUMMARY.json에 있다.','','## 1. 핵심 결론','','750/750 native record가 유효하다. 구성은 primary plain612, route plain42, callback48, allocation48이다. 17/17 pair가 적어도 하나의 사전 지정 target에서 strict same-error admission된다. 모든 target이나 임의 문제에 대한 인증을 뜻하지 않는다. 같은 ARK43의 output policy쌍은 출력 bits와 native work가 같다. q12 fresh의 네 case는 모두 CI>1이나 reuse H01/H08은 CI가1을 포함한다. K1/reset ratio는 K1/reset 방향1.145612이므로 reset이 빠르다.','','## 2. 통계·시간 경계','','3warmup 뒤15paired blocks. R=exp(median(log(T_first/T_second))), CI는 원 percentile bootstrap10000회(seed20261203) 결과다. fresh T=caller setup+integration API+requested output/history discard; reuse T=같은 mutable 객체 prime 뒤 두 번째 API+output. model·metadata·validation·JSON·process startup/stdout은 제외한다. 각 arm/phase 중앙값은 개별 중앙값이므로 합과 비가 paired 통계와 같을 필요가 없다. IMEX-1 q12fresh의 arm 중앙시간 비는 약1.806이나 paired R은1.213이다. pairing을 버려 큰 speedup으로 주장하지 않는다. shared host이며 SMT sibling은 예약하지 않았다.']
for q,title in [(12,'q12 full / sampled'),(2,'q2 full / endpoints')]:
 L+=['','## '+title,'',tab(['case','life','full ms','selected ms','R','95%CI'],[[p['case'],p['lifecycle'],f(p[p['arms'][0]]['solver_seconds_median']*1e3),f(p[p['arms'][1]]['solver_seconds_median']*1e3),f(p['paired_speed_ratio']),f(p['paired_speed_ratio_ci95'][0])+'–'+f(p['paired_speed_ratio_ci95'][1])] for p in pairs if p['q']==q and p['arms'][0]=='ark43-full'])]
L+=['','q2는 endpoint-only 오차 계약이며 q12와 합쳐 판단하지 않는다. H01 q2 sampled의 coefficient builds=0이어도 scratch768B와 row metadata48B는 남는다. endpoint만 필요하면 명시 Endpoints가 적절하다. full은 history를 보존하는 API를 실제 호출하되 이 consumer는 요청값을 조회한 뒤 post_output에서 버린다. 사후 임의시점 query를 필요로 하는 소비자는 retained API의 수명을 그대로 유지해야 한다.','','## 3. 오차 gate와 nominal tolerance','','E=max_t ||y−y_ref||₂/max(||y_ref||₂,10⁻³⁰), d=frozen reference proxy. 조건은 max(E+d)≤τ, d≤τ/100, min(E−d)>0, max(E+d)/min(E−d)≤1.25다. d는 경험적 reference 분해능이며 엄밀한 연속시간 오차 상계는 아니다.']
er=[]
for c in cases:
 a=next(x for x in pairs if x['id']==c+'_q2_fresh');b=next(x for x in pairs if x['id']==c+'_q12_fresh')
 er.append([c,'1e-8',f(a['ark43-full']['error_range'][1]),f(b['ark43-full']['error_range'][1]),','.join(f(g['target']) for g in a['strict_same_error_gates'] if g['eligible']),','.join(f(g['target']) for g in b['strict_same_error_gates'] if g['eligible'])])
L+=['',tab(['case','rtol','q2 E','q12 E','q2 허용τ','q12 허용τ'],er),'','네 case 모두 q12 E>1e-8이므로 q12에서 τ=1e-8은 통과하지 않는다. 허용 target은1e-4와1e-6이다. H04 K1/reset은 rtol1e-6에 E=4.786693816326e-5 /4.785354587234e-5, τ=1e-4에서만 admission된다. nominal tolerance를 global error로 읽지 않는다.','','## 4. q12 plain phase 중앙값(ms)','','아래 setup은 reuse에서도 보존하지만 measured second-call 합계에서 제외한다. 각 phase 중앙값 합은 total 중앙값과 다를 수 있다.']
pr=[]
for p in pairs:
 if p['q']!=12 or p['arms'][0]!='ark43-full':continue
 for a in p['arms']:
  h=p[a]['phase_seconds_median'];pr.append([p['case'],p['lifecycle'],a,*[f(h[k]*1e3) for k in ['caller_setup','integration_api','post_output','model_setup','validation']]])
L+=['',tab(['case','life','arm','setup','API','post','model','validation'],pr),'','fresh/reuse는 수행 시점과 host 상태도 다른 별도 stratum이다. 그 중앙값을 나누어 cache speedup을 주장하지 않는다. 동일 backend를 유지해도 native factorization 수는 그대로 남을 수 있다.','','## 5. callback audit 구성비(%)','','단일 fresh q12 sampled audit에서 component/API를 계산했다. 별도 audit 절대시간을 서로 빼서 paired speedup 원인 기여율로 삼지 않는다.']
cr=[]
for x in callbacks:
 cr.append([x['case'],x['arm'],*[f(100*x['components'][k]['seconds']/x['integration_seconds']) for k in ['explicit_rhs','top_level_l_apply','prepare_shifted','solve_shifted']],f(100*x['residual_seconds']/x['integration_seconds'])])
L+=['',tab(['case','arm','F','L','prepare','solve','residual'],cr),'','H08 sampled prepare70.80%+solve21.14%는 선형 backend가 주된 비용임을 보여준다. output 최적화의 fresh 약1.49% 이득과 reuse CI가1을 포함하는 결과에 부합한다. IMEX-1 residual75.01%에는 내부초기화·stage/vector·controller/norm·observer/storage·계측이 모두 포함되어 observer75%라고 분해할 수 없다.','','## 6. H04 K1/reset: iteration 감소와 시간 증가']
kp=next(p for p in pairs if p['id']=='H04_k1_reset_q12_fresh')
L+=['','K1/reset='+f(kp['paired_speed_ratio'])+' [ '+f(kp['paired_speed_ratio_ci95'][0])+', '+f(kp['paired_speed_ratio_ci95'][1])+' ]. K1은 reset보다14.5612% 긴 시간, reset은 K1보다12.7104% 작은 시간이다. K1/reset plain 중앙시간은9.474215/8.252106ms다.','',tab(['work','K1','reset'],[[k,work['k1-sampled'].get(k,0),work['reset-sampled'].get(k,0)] for k in ['accepted_steps','rhs_calls','linear_solves','linear_iterations','linear_matvecs','jvp_calls','orthogonalization_inner_products','orthogonalization_vector_updates','recycle_projection_calls','recycle_cross_operator_refreshes','recycle_refresh_matvecs','recycle_updates']]),'',
tab(['arm','prepare ms','solve ms','residual ms'],[[x['arm'],f(x['components']['prepare_shifted']['seconds']*1e3),f(x['components']['solve_shifted']['seconds']*1e3),f(x['residual_seconds']*1e3)] for x in callbacks if x['arm'] in ['k1-sampled','reset-sampled']]),'',
'K1 iterations는2999→2327이나 inner products18010→27730, vector updates24285→44085로 늘어난다. prepare0.810959ms 대0.006792ms 및 K1의 cross-operator refresh232회는 recycling/refresh/orthogonalization 비용이 이익을 상쇄하는 구체적 설명 후보다. orthogonalization 독립 timer가 없어 인과 기여율은 미분리다. reset도 projection1004회 등 within-step reuse가 있으므로 무재활용 방식이라고 부르지 않는다.','','## 7. capacity / cumulative allocation volume / RSS','','full은 history payload capacity이고 별도 requested output도 생성한다. sample은 observation+coefficient scratch+row metadata이며 일반 backend/workspace·step기록·allocator bookkeeping은 제외한다.']
mr=[]
for x in memory:
 s=x['sampled'];mr.append([x['case'],x['n'],x['accepted'],x['full']['payload_capacity_bytes'],s['observation_capacity_bytes'],s['coefficient_scratch_capacity_bytes'],s['row_metadata_capacity_bytes'],sum(s[k] for k in ['observation_capacity_bytes','coefficient_scratch_capacity_bytes','row_metadata_capacity_bytes'])])
L+=['',tab(['case','n','S','full history B','sample output B','sample scratch B','sample metadata B','sample 합 B'],mr),'','sampled는 모두 retained_segments=0, coefficient_builds=10이다. full의 S=29/836/15/22이다. 이 값은 process peak/RSS가 아니다.','',
'다음 누적 요청량: calls=alloc+alloc_zeroed+realloc, bytes=allocated_requested_bytes+reallocated_new_bytes. realloc old bytes를 빼지 않는다. fresh는setup+API+output, reuse는API+output만 청구한다.']
ar=[]
for c in cases:
 for l in ['fresh','reuse']:
  a,b=[next(x for x in alloc if (x['case'],x['life'],x['arm'])==(c,l,z)) for z in ['ark43-full','ark43-sampled']];ar.append([c,l,a['calls'],b['calls'],a['bytes'],b['bytes']])
L+=['',tab(['case','life','full calls','sample calls','full bytes','sample bytes'],ar),'','H04sample reuse9383B에 비해 H08sample reuse는7132117B/4902요청이 남는다. output history 제거가 allocation-free solver를 뜻하지 않는다. foreign malloc·peak live memory·RSS는 측정되지 않았다(null). 8GiB 주소공간 제한은 측정된 RSS가 아니다.','','## 8. 실제 DOPRI / RODAS route 진단','','다음 H01 q12는 각3회 plain 진단이다. cross-method speed winner 또는 충분한 latency 통계로 해석하지 않는다.','',
tab(['arm','median ms','E','accepted','RHS','solves','factor','JVP'],[[x['arm'],f(x['median_seconds']*1e3),f(x['error']),x['accepted'],x['work']['rhs_calls'],x['work']['linear_solves'],x['work']['direct_factorizations'],x['work']['jvp_calls']] for x in routes if x['q']==12]),'',
'DOPRI clipped는 solve_observed/StepLandings에서 18 accepted/RHS109/E≈1.07e-9, sampled는 solve_dense_observed/quartic에서 15 accepted/RHS91/E≈1.116e-8이다. q2는 두 경로 모두 15 accepted/RHS91이며 endpoint 오차가 같지만, q12에서는 output 시점이 clipped mesh를 바꾼다. 같은 연산·같은 오차의 storage 최적화 쌍이 아니다.','',
'RODAS sequential full/sample은 sequential-dense-v2(with_segments/with_partial)로 requested 값과 work가 같다. H01 fast facade는 fast-banded-dense-v1, PreparedSparse는 fast-client-dense-v1을 실제 선택했다. 모두 20 accepted/RHS160/solves160/factor20이지만 prepared는 JVP20을 추가하며 float 결과도 서로 완전히 같지는 않다. assembly/backend 경로가 달라 work 숫자만으로 wall 비용을 예측할 수 없다. exact API receipt/run_id는 SUMMARY.json에 있다.','','## 9. 정책과 남은 미분리 항목','','endpoint 요구에는 Endpoints, 알려진 요청 시점에는 RequestedSamples, 사후 임의시점 query에는 RetainedContinuous가 타당하다. 이것은 caller-selected family 안의 계약 선택이고 case ID/reference로 solver를 바꾸는 규칙이 아니다. 생산 기본값·release G0·전체 solver 승자는 변경하지 않는다. H08 factorization 상세, IMEX-1 residual 세분, Krylov orthogonalization 독립 시간, foreign allocation/RSS는 미분리 상태이며 0으로 대체하지 않았다.','','재현: build_interpretation.py는 원 결과만 읽고 원 CI를 복사한다. 수식은 ../profile_campaign.py의 strict_gate/bootstrap_logs/summarize_pairs에 있다. phase/allocator는 crates/vigilode/examples/rdi_profile/{consumer,instrumentation}.rs이며, source/binary binding은 ../profiling/FINAL_MANIFEST.json에 있다.']
L+=['','## 10. 모델 생성·직렬화·호출 전체 수명','',
'다음은 q12 sampled의 기존 plain15회 중앙값(ms)이다. 별도 phase 중앙값들은 합산되지 않는다. model은 frozen factory의 구성 비용이고, serialization은 JSON Value를 문자열로 만드는 한 번의 pass다. metadata Value 생성·receipt append·stdout I/O는 serialization 시간에 포함되지 않는다.','',
tab(['case','life','model','setup','API','post','validation','JSON','Tsolver','outer'],[[x['case'],x['life'],*[f(x[k]*1e3) for k in ['model_setup','caller_setup','integration_api','post_output','validation','serialization','solver','outer_process']]] for x in workflow]),'',
'IMEX-1 fresh의 model5.826ms와 JSON3.698ms는 Tsolver15.861ms에 비해 작지 않다. 따라서 kernel 중심의 solver-call 성능과 전체 workflow 지연을 함께 구분해야 한다. reuse는 prime 상태와 measured 상태를 모두 JSON에 보존하므로 직렬화량 자체가 fresh보다 크다. outer process는 prime integration·model/setup·metadata·검증·I/O·프로세스 수명까지 포함하며, 그 차이를 모두 solver overhead 또는 cache overhead로 해석할 수 없다. 실제 전체 호출 지연은 raw outer_process_seconds에 보존돼 있지만 paired speed ratio의 T는 명시한 solver-call 경계다.','']
(O/'PROFILE_INTERPRETATION.md').write_text('\n'.join(L)+'\n')
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
fig,ax=plt.subplots(figsize=(7.6,4.6),layout='constrained')
for life,d,col in [('fresh',-.1,'#125da8'),('reuse',.1,'#b05d00')]:
 ps=[next(x for x in pairs if x['id']==c+'_q12_'+life) for c in cases];v=[x['paired_speed_ratio'] for x in ps]
 ax.errorbar(v,[i+d for i in range(4)],xerr=[[v[i]-x['paired_speed_ratio_ci95'][0] for i,x in enumerate(ps)],[x['paired_speed_ratio_ci95'][1]-v[i] for i,x in enumerate(ps)]],fmt='o',capsize=4,color=col,label=life)
ax.axvline(1,color='black',ls='--',lw=1);ax.set_yticks(range(4),cases);ax.invert_yaxis();ax.grid(axis='x',alpha=.2);ax.legend()
ax.set_xlabel('Paired time ratio: retained full / requested samples');ax.set_title('ARK43 q=12: 15 paired blocks, bootstrap 95% CI')
for e in ['svg','png']:fig.savefig(O/('Q12_PAIRED_RATIOS.'+e),dpi=180,bbox_inches='tight')
plt.close(fig)
print(json.dumps({'summary_bytes':(O/'SUMMARY.json').stat().st_size,'report_bytes':(O/'PROFILE_INTERPRETATION.md').stat().st_size,'counts':S['counts']}))
