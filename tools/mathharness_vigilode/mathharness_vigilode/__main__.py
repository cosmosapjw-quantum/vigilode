"""Versioned command-line consumer. Outputs JSON; no native runs or auto-DAG."""
import argparse,json
from pathlib import Path
from . import __version__
from .exact import screen,screen_imex_ark,upstream_scalar_check
from .evidence import evaluate,append_record,read_ledger,match_curves,opportunity
from .search import select,mutate,mutate_tableau,pareto
from .upstream import activate
from .rdi import audit

def rd(p):return json.loads(Path(p).read_text())
def main():
    p=argparse.ArgumentParser(prog="mathharness-vigilode");p.add_argument("--version",action="version",version=__version__)
    s=p.add_subparsers(dest="cmd",required=True)
    a=s.add_parser("rdi-audit");a.add_argument("--root",type=Path,default=Path.cwd());a.add_argument("--native-binary",type=Path)
    a=s.add_parser("screen");a.add_argument("tableau");a.add_argument("--order",type=int,default=5);a.add_argument("--mode",choices=["W","exact-J","imex-ark"],default="W");a.add_argument("--archive");a.add_argument("--source")
    a=s.add_parser("mutate-tableau");a.add_argument("tableau");a.add_argument("--limit",type=int,default=12);a.add_argument("--delta",default="1/1000");a.add_argument("--order",type=int,default=5);a.add_argument("--mode",choices=["W","exact-J"],default="W")
    a=s.add_parser("mutate");a.add_argument("spec");a.add_argument("--limit",type=int,required=True)
    a=s.add_parser("evaluate");a.add_argument("record")
    a=s.add_parser("record");a.add_argument("record");a.add_argument("--ledger",required=True);a.add_argument("--root",required=True)
    a=s.add_parser("choose");a.add_argument("spec");a.add_argument("--ledger",required=True);a.add_argument("--budget",type=int,required=True)
    a=s.add_parser("match");a.add_argument("curves")
    a=s.add_parser("pareto");a.add_argument("context");a.add_argument("--ledger",required=True)
    a=s.add_parser("opportunity");a.add_argument("phase_seconds")
    a=p.parse_args()
    if a.cmd=="rdi-audit":x=audit(a.root,a.native_binary)
    elif a.cmd=="screen":
        if bool(a.archive)!=bool(a.source):p.error("archive and source together")
        if a.mode=="imex-ark":
            if a.archive or a.source:p.error("--archive/--source only supported for W/exact-J modes")
            x=screen_imex_ark(rd(a.tableau))
        elif a.archive:
            u=activate(a.archive,a.source);x={"upstream":u,**upstream_scalar_check(rd(a.tableau),a.order,a.mode)}
        else:x=screen(rd(a.tableau),a.order,a.mode)
    elif a.cmd=="mutate-tableau":x=mutate_tableau(rd(a.tableau),a.limit,a.delta,order=a.order,mode=a.mode)
    elif a.cmd=="mutate":
        z=rd(a.spec);x=mutate(z["seed"],z["axes"],a.limit,z.get("random_seed",20261202))
    elif a.cmd=="evaluate":x=evaluate(rd(a.record))
    elif a.cmd=="record":x=append_record(a.ledger,rd(a.record),a.root)
    elif a.cmd=="choose":
        z=rd(a.spec);x=select(z["candidates"],read_ledger(a.ledger),z["contexts"],a.budget,z.get("exploration",.15))
    elif a.cmd=="match":
        z=rd(a.curves);x=match_curves(z["candidate"],z["baseline"],z["target"])
    elif a.cmd=="pareto":x=pareto(read_ledger(a.ledger),rd(a.context))
    else:x=opportunity(rd(a.phase_seconds))
    print(json.dumps(x,indent=2,allow_nan=False,ensure_ascii=False))
if __name__=="__main__":main()
