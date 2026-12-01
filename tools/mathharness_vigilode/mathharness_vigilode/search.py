"""Finite, actual budgeted project selection and internal algorithm mutation.

No simulated performance rewards. Callers attach measured observations from
real native consumers; a new recipe or implementation has a new identity.
"""
from copy import deepcopy
from fractions import Fraction as Q
import itertools,math,random,statistics
from .evidence import identity,nonnegative
from .exact import tableau,screen,rational

def recipe_id(recipe):
    return identity(recipe)

def mutate(seed,axes,limit,random_seed=20261202):
    """Finite one-gene then two-gene mutation, not just a method-name switch."""
    if not 1<=limit<=24 or not axes or not isinstance(seed.get("parameters"),dict):
        raise ValueError("bounded internal mutation needs parameters/axes")
    base=seed["parameters"];changes=[]
    for key,values in sorted(axes.items()):
        if key not in base or not isinstance(values,list) or not values:
            raise ValueError("unknown or empty mutation axis "+key)
        for v in values:
            if v!=base[key]:changes.append((key,v))
    rng=random.Random(random_seed)
    # One-gene changes first, then two different genes, deterministic seed.
    singles=[(x,) for x in changes];pairs=[(x,y) for x,y in itertools.combinations(changes,2) if x[0]!=y[0]]
    rng.shuffle(singles);rng.shuffle(pairs)
    seen={recipe_id(seed)};out=[]
    for group in singles+pairs:
        r=deepcopy(seed)
        for key,v in group:r["parameters"][key]=v
        rid=recipe_id(r)
        if rid in seen:continue
        seen.add(rid);out.append({"recipe":r,"recipe_id":rid,"parent_recipe_id":recipe_id(seed),"mutation":[{"gene":k,"before":base[k],"after":v} for k,v in group]})
        if len(out)==limit:break
    return out

def mutate_tableau(t,limit=12,delta="1/1000",seed=20261202,order=5,mode="W"):
    """Generate exact changed raw-U coefficients/edges and necessary screens.

    This deliberately does NOT admit a new tableau. A nonlinear order/stability
    proof and native work are distinct obligations.
    """
    if not 1<=limit<=24:raise ValueError("candidate budget")
    a,c,b,g=tableau(t);d=rational(delta)
    if d<=0:raise ValueError("positive rational perturbation")
    base={"gamma":str(g),"A":[list(map(str,row))for row in a],"C":[list(map(str,row))for row in c],"b_code":list(map(str,b))}
    choices=[]
    for field,rows in (("A",a),("C",c)):
        for i,row in enumerate(rows):
            for j in range(i):
                for v in {row[j]-d,row[j]+d,Q(0)}-{row[j]}:
                    choices.append((field,i,j,v))
    for i,x in enumerate(b):
        for v in {x-d,x+d}-{x}:choices.append(("b_code",i,None,v))
    for v in [g-d,g+d]:
        if v>0:choices.append(("gamma",None,None,v))
    choices.sort(key=lambda x:(x[0],-1 if x[1] is None else x[1],-1 if x[2] is None else x[2],x[3]))
    random.Random(seed).shuffle(choices)
    out=[];seen=set()
    for field,i,j,v in choices:
        z=deepcopy(base)
        if field=="gamma":z[field]=str(v)
        elif field=="b_code":z[field][i]=str(v)
        else:z[field][i][j]=str(v)
        rid=recipe_id(z)
        if rid in seen:continue
        seen.add(rid)
        out.append({"recipe_id":rid,"parent_recipe_id":recipe_id(base),"tableau":z,
                    "mutation":{"field":field,"i":i,"j":j,"value":str(v)},
                    "screen":screen(z,order,mode)})
        if len(out)==limit:break
    return out

def select(candidates,observations,contexts,budget,exploration=0.15):
    """Choose actual trial recipes; training observations only, exact context
    AND exact implementation identities. No transfer of a failure to a family.

    Each candidate must declare a hypothesis prior and provenance; it is not a
    measurement. Cold score = hypothesized log gain + exploration*uncertainty.
    Measured score = median across eligible case median-log gains, plus small
    uncertainty bonus; never pool across unrelated contexts/implementations.
    This is a decision heuristic, not an inferred statistical posterior.
    """
    if not isinstance(budget,int) or not 1<=budget<=24 or not nonnegative(exploration):
        raise ValueError("selection budget")
    ctx={identity(c) for c in contexts}
    if not ctx or len(ctx)!=len(contexts):raise ValueError("distinct explicit training contexts required")
    eligible=[];excluded=[];seen=set()
    for x in candidates:
        rid=x["recipe_id"]
        if rid!=recipe_id(x["recipe"]) or rid in seen:raise ValueError("recipe identity")
        seen.add(rid)
        if x["legality"] not in ("eligible","exploratory","refuted","unsupported"):
            raise ValueError("legality")
        if x["legality"] in ("refuted","unsupported"):
            excluded.append({"recipe_id":rid,"reason":x["legality"]});continue
        if x.get("baseline_implementation") is None:raise ValueError("comparator implementation identity")
        pr=x["prior"]
        if not isinstance(pr["log_gain"],(float,int)) or not math.isfinite(pr["log_gain"]) or not nonnegative(pr["uncertainty"]) or not pr["basis"]:
            raise ValueError("explicit hypothesis prior required")
        per_case={}
        evidence=[]
        for rec in observations:
            v=rec["evaluation"]
            if (not v["eligible_learning"] or v["split"]!="train" or
                v["recipe_id"]!=rid or v["implementation"]!=x.get("implementation") or
                v["baseline_implementation"]!=x["baseline_implementation"] or identity(v["context"]) not in ctx):
                continue
            k=identity(v["context"])
            per_case.setdefault(k,[]).append(v["median_log_speedup"])
            evidence.append(rec["observation_id"])
        # Never let repeat count on one case stand in for family coverage.
        measured=[statistics.median(v) for v in per_case.values()]
        if measured:
            center=statistics.median(measured);u=max(0.0,(max(measured)-min(measured))/2)
            # Explicit coverage shrinkage to the hypothesis, not a hidden
            # penalty for censored or failed measurements.
            weight=len(measured)/len(ctx)
            gain=weight*center+(1-weight)*pr["log_gain"]
            uncertainty=weight*u+(1-weight)*pr["uncertainty"]
        else:gain=pr["log_gain"];uncertainty=pr["uncertainty"]
        eligible.append({"recipe_id":rid,"recipe":x["recipe"],"implementation":x.get("implementation"),
                         "baseline_implementation":x["baseline_implementation"],"score":gain+exploration*uncertainty,
                         "gain":gain,"uncertainty":uncertainty,"matched_training_contexts":len(per_case),
                         "requested_contexts":len(ctx),"observations":evidence,"prior":pr,
                         "legality":x["legality"]})
    eligible.sort(key=lambda x:(-x["score"],x["recipe_id"]))
    chosen=eligible[:budget]
    return {"budget":budget,"legal_count":len(eligible),"actual_budgeted_choice":0<len(chosen)<len(eligible),
            "selected":chosen,"not_selected":eligible[budget:],"excluded":excluded,
            "learning_scope":"exact contextual train observations only; not holdout/historical or global family posterior",
            "algorithm":"contextual-budget-v1"}

def pareto(observations,context):
    """Conservative descriptive frontier for same exact context.

    Compare matched observations only. Do not infer missing work values or
    statistical significance; require separated observed log-speed ranges
    for a strict time advantage. Work dimensions supplied by both are shown.
    """
    rows=[x for x in observations if x["evaluation"]["status"]=="MATCHED" and x["evaluation"]["context"]==context]
    out=[]
    for r in rows:
        a=r["evaluation"];dom=[]
        for s in rows:
            if s["observation_id"]==r["observation_id"]:continue
            b=s["evaluation"]
            if b["baseline_implementation"]!=a["baseline_implementation"]:continue
            aw=a["work"]["candidate"];bw=b["work"]["candidate"]
            common=sorted(k for k in aw.keys()|bw.keys() if isinstance(aw.get(k),(float,int)) and isinstance(bw.get(k),(float,int)))
            missing=sorted((aw.keys()|bw.keys())-set(common))
            # Missing axes cannot be silently imputed. Matched error is still
            # retained as a separate dimension.
            if missing or not common:continue
            if b["min_log_speedup"]>=a["max_log_speedup"] and b["candidate_error_upper"]<=a["candidate_error_upper"] and all(bw[k]<=aw[k] for k in common):
                if b["min_log_speedup"]>a["max_log_speedup"] or b["candidate_error_upper"]<a["candidate_error_upper"] or any(bw[k]<aw[k]for k in common):
                    dom.append(s["observation_id"])
        out.append({"observation_id":r["observation_id"],"dominated_by":dom,"nondominated_observed":not dom})
    return {"scope":"observed ranges only, missing axes preclude dominance, not a statistical proof","frontier":out}
