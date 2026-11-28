import hashlib,json,pathlib,subprocess
P=pathlib.Path(__file__).resolve().parent
base='dc5d4e151a0a4bebe58f34de4e751a243c3b7d09'
def git(*a):return subprocess.check_output(['git',*a])
def sha(x):return hashlib.sha256(x).hexdigest()
r=next(json.loads(l) for l in git('show',base+':research/LEDGER.jsonl').decode().splitlines() if '"L-0204"' in l)
rows=[]
for path,wanted in r['outputs_sha256'].items():
    def get(rev):
        p=subprocess.run(['git','show',rev+':'+path],capture_output=True)
        return sha(p.stdout) if p.returncode==0 else None
    now,old=get(base),get(r['commit'])
    rows.append({'path':path,'recorded':wanted,'historical':old,'current':now,'historic_match':old==wanted,'current_match':now==wanted})
mismatches=[x for x in rows if not x['current_match']]
assert len(mismatches)==2 and all(x['historic_match'] for x in mismatches)
for row in mismatches:
    row['changes']=git('log','--format=%H %s',r['commit']+'..'+base,'--',row['path']).decode().splitlines()
out={'row':r['id'],'historical_commit':r['commit'],'current':base,'outputs':len(rows),'historical_matches':sum(x['historic_match'] for x in rows),'current_matches':sum(x['current_match'] for x in rows),'mismatches':mismatches,'all_outputs':rows,'status':'HISTORICAL_BYTES_AUTHENTIC_CURRENT_CHECKER_MISMATCH_RETAINED'}
(P/'LEDGER_IDENTITY.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({k:v for k,v in out.items() if k!='all_outputs'},indent=2))
