#!/usr/bin/env python3
"""Build/verify the current finite-unit source archive, including runtime fixture input."""
import argparse, importlib.util, json, pathlib, subprocess
p=argparse.ArgumentParser();p.add_argument("--output",required=True);p.add_argument("--extract")
a=p.parse_args();root=pathlib.Path(__file__).resolve().parents[3]
spec=importlib.util.spec_from_file_location("source_archive",root/"tools/vigilode_release/source_archive.py")
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
extensions=("research/vigilode_release/20261205_full_gate/","research/vigilode_release/20261206_frg/")
runtime=("research/rnext04_laguerre_admission_20261003/cases.json",)
mod.PREFIXES=mod.PREFIXES+extensions;mod.EXACT=mod.EXACT+runtime
head=subprocess.check_output(["git","-C",str(root),"rev-parse","HEAD"],text=True).strip()
archive=pathlib.Path(a.output)
receipt=mod.build(root,head,archive)
verified=mod.verify(archive,archive.with_name(archive.name+".receipt.json"),pathlib.Path(a.extract) if a.extract else None)
scope=dict(schema="vigilode.frg-source-archive-scope.v1",source_commit=head,prefix_extensions=extensions,runtime_fixture_extensions=runtime,reason="Preserve current FRG evidence and the runtime JSON input needed by the B7 exporter outside static Rust include closure",receipt=receipt,payload_verification=verified,execution_verification="separate restoration execution receipt; payload verification alone is not native execution")
archive.with_name(archive.name+".scope.json").write_text(json.dumps(scope,indent=2)+"\n")
print(json.dumps(scope),flush=True)
