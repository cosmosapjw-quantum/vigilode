#!/usr/bin/env python3
"""Check the prepared local handoff; --launch explicitly starts interactive Codex."""
import argparse, hashlib, json, pathlib, shutil, subprocess, sys

ROOT=pathlib.Path(__file__).resolve().parents[2]
PROMPT=ROOT/'research/vigilode_evolution/HANDOFF_PROMPT_KO.txt'

def main():
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument('--launch',action='store_true',help='Start the existing interactive codex CLI with its current host configuration.')
 p.add_argument('--print-prompt',action='store_true')
 a=p.parse_args()
 r=subprocess.run([sys.executable,'-B',str(ROOT/'tools/vigilode_evolution/evolution.py'),'preflight',str(ROOT/'EVOLUTION_SSOT.json')],cwd=ROOT,capture_output=True,text=True,timeout=30)
 if r.returncode:
  print(r.stderr,file=sys.stderr);return r.returncode
 prompt=PROMPT.read_text()
 if a.print_prompt:
  print(prompt);return 0
 cli=shutil.which('codex')
 state={'status':'HANDOFF_READY' if cli else 'PROMPT_READY_CLI_UNAVAILABLE',
        'root':str(ROOT),'cli':cli,'prompt':str(PROMPT),'prompt_sha256':hashlib.sha256(PROMPT.read_bytes()).hexdigest(),
        'next':'wave01 R1','native_execution_started':False,'agent_started':False,
        'permissions':'Existing host CLI configuration is inherited; no bypass, trust, auth or approval overrides.'}
 if not a.launch:
  print(json.dumps(state,ensure_ascii=False,indent=2));return 0
 if not cli:
  print(json.dumps(state,ensure_ascii=False,indent=2));return 2
 if not sys.stdin.isatty() or not sys.stdout.isatty():
  print('Launch in an interactive terminal so the existing CLI can request any required approval.',file=sys.stderr);return 2
 return subprocess.call([cli,'-C',str(ROOT),prompt],cwd=ROOT)

if __name__=='__main__':raise SystemExit(main())
