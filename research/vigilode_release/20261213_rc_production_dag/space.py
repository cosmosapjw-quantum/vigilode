"""Enumerate module obligations, never sign or dispatch a solver."""
from generate import identity, canonical, require
from itertools import combinations
from collections import Counter
import argparse, hashlib, json, sys

CORE = {1, 2, 9, 23, 25, 26}
# Match the M01..26 module-consumer map. One mask expresses a research
# question. Some combinations still require a new native consumer.
FAMILIES = {
    "generic_jvp": ([], [3,4,6,8,10,11,22]),
    "imex_pencil": ([4], [3,5,6,7,8,10,11,14,22]),
    "mass_index1": ([18], [4,5,6,10,11,12,14,17,22]),
    "mol_separable": ([19,20], [3,4,5,6,8,10,11,21,22]),
    "spatial_adjoint": ([19,21], [4,5,6,10,11,12,17,20,22]),
    "chart_packet": ([12,13], [4,5,6,7,8,10,11,15,22]),
    "coupled_trace": ([14], [3,4,5,6,7,8,10,11,15,16]),
    "retro_fourier": ([15,16], [4,6,7,8,10,11,12,14,17,22]),
    "hybrid_events": ([17,24], [3,4,5,10,11,12,13,15,18,22]),
    "dae_mol": ([18,19], [4,5,10,11,14,17,20,21,22]),
    "packet_spatial": ([13,19], [4,5,6,7,8,10,11,12,20,21]),
}
def ids(items):
    return [f"M{i:02d}" for i in sorted(items)]

def records():
    represented=set()
    for family,(fixed,axes) in FAMILIES.items():
        require(len(CORE|set(fixed)|set(axes))==len(CORE)+len(fixed)+len(axes),family)
        for mask in range(1<<len(axes)):
            subset={k for i,k in enumerate(axes) if (1<<i)&mask}
            x=dict(version=1,family=family,modules=ids(CORE|set(fixed)|subset),
                   removable=ids(subset),scope="dev",status="NEEDS_TYPE_AND_CONSUMER_CHECK")
            represented.update(combinations(x['modules'],2))
            yield dict(id=identity(x),**x)
    for pair in sorted(set(combinations(ids(range(1,27)),2))-represented):
        x=dict(version=1,family='missing_bridge',modules=sorted(ids(CORE)+list(pair)),
               removable=list(pair),scope='dev',status='BRIDGE_OR_INCOMPATIBILITY_PROOF')
        yield dict(id=identity(x),**x)

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--emit',action='store_true')
    ap.add_argument('--shards',type=int,default=1)
    ap.add_argument('--index',type=int,default=0)
    a=ap.parse_args()
    require(0<=a.index<a.shards<=4096,'shard')
    seen=set()
    count=Counter()
    coverage=Counter()
    pairs=set()
    digest=hashlib.sha256()
    selected=0
    for row in records():
        key=row['id']
        require(key not in seen,'duplicate')
        seen.add(key)
        count[row['family']]+=1
        coverage.update(row['modules'])
        pairs.update(combinations(row['modules'],2))
        line=canonical(row)+b'\n'
        digest.update(line)
        if int(key,16)%a.shards==a.index:
            selected+=1
            if a.emit:sys.stdout.buffer.write(line)
    bridges=count.pop('missing_bridge')
    require(bridges==19 and len(pairs)==325,'pair coverage')
    require(count=={k:2**len(b) for k,(_,b) in FAMILIES.items()},'missing masks')
    all_ids=ids(range(1,27))
    require(set(coverage)==set(all_ids),'module coverage')
    if not a.emit:
        print(json.dumps(dict(masks=len(seen),families=count,bridge_questions=bridges,occurrences=coverage,
               stream_sha256=digest.hexdigest(),selected=selected,represented_pairs=len(pairs),
               uncovered_pairs=sorted(set(combinations(all_ids,2))-pairs),
               status='PROPOSALS_ONLY'),indent=2,sort_keys=True))
if __name__=='__main__':main()
