"""Inventory one completed Clippy log; never execute Cargo or edit production source."""
from pathlib import Path
import collections,csv,hashlib,json,posixpath,re,subprocess
ROOT=Path(__file__).resolve().parents[4]
OUT=Path(__file__).resolve().parent
LOGS=OUT.parent/'native/logs'
LABEL='ENGINEERING_CLIPPY_INVENTORY'
receipt_path=LOGS/(LABEL+'.receipt.json')
receipt=json.loads(receipt_path.read_text())
assert receipt['exit_code']==101 and receipt['timed_out'] is False
assert receipt['source_changed_during_run']==[]
log_path=LOGS/(LABEL+'.stderr.log')
raw=log_path.read_bytes()
assert hashlib.sha256(raw).hexdigest()==receipt['stderr.log']['sha256']
assert len(raw)==receipt['stderr.log']['bytes']
source_path=ROOT/receipt['source_manifest']
source_raw=source_path.read_bytes()
assert hashlib.sha256(source_raw).hexdigest()==receipt['source_manifest_sha256']
source=json.loads(source_raw)
text=raw.decode('utf-8')
heads=list(re.finditer(r'(?m)^error(?:\[([^\]]+)\])?: (.*)$',text))
diagnostics=[];failures=[]
for index,head in enumerate(heads):
 end=heads[index+1].start() if index+1<len(heads) else len(text)
 body=text[head.start():end];message=head.group(2)
 log_line=text.count('\n',0,head.start())+1
 if message.startswith('could not compile '):
  target=re.fullmatch(r'could not compile .(\S+). \((.+)\) due to (\d+) previous errors?',message)
  assert target,message
  t=target.group(2)
  kind='library_test' if t=='lib test' else 'integration_test' if t.startswith('test ') else 'example' if t.startswith('example ') else 'other'
  failures.append(dict(message=message,log_line=log_line,package=target.group(1),target=t,kind=kind,reported_errors=int(target.group(3))))
  continue
 loc=re.search(r'(?m)^\s*-->\s+(.+?):(\d+):(\d+)\s*$',body)
 assert loc,('missing span',message)
 raw_file=loc.group(1);file=posixpath.normpath(raw_file)
 url=re.search(r'https://rust-lang\.github\.io/rust-clippy/[^\s]+#([a-z0-9_]+)',body)
 note=re.search(r'(?:-D|-W) (clippy::[a-z_-]+|[a-z_-]+)',body)
 if url:lint,identity='clippy::'+url.group(1),'clippy_help_url'
 elif note and note.group(1)!='warnings':lint,identity=note.group(1).replace('-','_'),'lint_note'
 elif message.startswith(('unused import:','unused imports:')):lint,identity='unused_imports','rustc_message_class'
 elif message.startswith('unused variable:'):lint,identity='unused_variables','rustc_message_class'
 elif message.startswith('value assigned to ') and message.endswith(' is never read'):lint,identity='unused_assignments','rustc_message_class'
 elif re.search(r'is never (?:used|read|constructed)|are never (?:used|read|constructed)',message):lint,identity='dead_code','rustc_message_class'
 elif head.group(1):lint,identity=head.group(1),'compiler_error_code'
 else:raise AssertionError(('unclassified',message,body[:800]))
 if file.startswith('crates/vigilode-bench/'):scope='benchmark_source_included_by_example'
 elif '/examples/' in file:scope='example_source'
 elif '/tests/' in file:scope='integration_test_source'
 elif '/benches/' in file:scope='benchmark_target_source'
 elif '/src/' in file and lint=='clippy::items_after_test_module':scope='library_test_configuration'
 elif '/src/' in file:scope='library_source'
 else:scope='other'
 context='test_includes_example' if '/tests/../examples/' in raw_file else 'example_includes_benchmark' if 'examples/../../vigilode-bench/' in raw_file else 'direct'
 diagnostics.append(dict(id=len(diagnostics)+1,log_line=log_line,file=file,raw_file=raw_file,line=int(loc.group(2)),column=int(loc.group(3)),lint=lint,lint_identity_method=identity,message=message,source_scope=scope,inclusion_context=context))
assert len(heads)==len(diagnostics)+len(failures)
groups={}
for row in diagnostics:groups.setdefault((row['file'],row['line'],row['lint']),[]).append(row)
unique=[]
for (file,line,lint),rows in sorted(groups.items()):
 unique.append(dict(file=file,line=line,lint=lint,source_scope=rows[0]['source_scope'],occurrences=len(rows),columns=sorted({x['column'] for x in rows}),raw_paths=sorted({x['raw_file'] for x in rows}),messages=sorted({x['message'] for x in rows}),diagnostic_ids=[x['id'] for x in rows]))
def counts(rows,key):return dict(collections.Counter(x[key] for x in rows).most_common())
span_count=len({(x['file'],x['line'],x['column'],x['lint']) for x in diagnostics})
provenance=[]
for file in sorted({x['file'] for x in diagnostics}):
 before=subprocess.run(['git','show',receipt['base_commit']+':'+file],cwd=ROOT,capture_output=True)
 bh=hashlib.sha256(before.stdout).hexdigest() if before.returncode==0 else None
 provenance.append(dict(file=file,run_source_sha256=source.get(file),base_sha256=bh,run_source_matches_base=source.get(file) is not None and source[file]==bh))
cache_files={k:v for k,v in source.items() if 'frg_dense_cache_probe' in k}
cache=dict(run_source_files=cache_files,current_source_still_matches_run={k:hashlib.sha256((ROOT/k).read_bytes()).hexdigest()==v for k,v in cache_files.items()},reported_diagnostics=[x for x in diagnostics if 'frg_dense_cache_probe' in x['file']],failed_target_summaries=[x for x in failures if 'frg_dense_cache_probe' in x['target']],interpretation='No reported diagnostic/failed-target summary in this run; not a replacement for focused acceptance receipts.')
result=dict(
 schema='vigilode.clippy-inventory.v1',unit=receipt['unit'],gate_B2_all_targets='FAIL',
 scope='Read-only parsing of one completed all-target keep-going run; no production edits.',
 input=dict(receipt=str(receipt_path.relative_to(ROOT)),receipt_sha256=hashlib.sha256(receipt_path.read_bytes()).hexdigest(),stderr=str(log_path.relative_to(ROOT)),stderr_sha256=hashlib.sha256(raw).hexdigest(),stderr_bytes=len(raw),source_manifest_sha256=receipt['source_manifest_sha256'],base_commit=receipt['base_commit'],argv=receipt['argv'],exit_code=receipt['exit_code'],wall_seconds=receipt['wall_seconds'],timed_out=receipt['timed_out'],source_changed_during_run=receipt['source_changed_during_run']),
 counts=dict(error_headers=len(heads),compile_failure_summary_headers=len(failures),rendered_actual_diagnostic_blocks=len(diagnostics),unique_normalized_file_line_lint=len(unique),unique_normalized_file_line_column_lint=span_count,repeated_canonical_span_lint_occurrences=len(diagnostics)-span_count,additional_same_line_distinct_column_collapses=span_count-len(unique),unique_files=len(provenance),sum_of_failed_target_reported_errors_not_unique=sum(x['reported_errors'] for x in failures),compiler_error_code_blocks=sum(x['lint_identity_method']=='compiler_error_code' for x in diagnostics),unclassified_blocks=0),
 scope_occurrences=counts(diagnostics,'source_scope'),scope_unique_file_line_lint=counts(unique,'source_scope'),
 lint_occurrences=counts(diagnostics,'lint'),lint_unique_file_line_lint=counts(unique,'lint'),
 file_occurrences=counts(diagnostics,'file'),file_unique_file_line_lint=counts(unique,'file'),
 failed_targets_by_kind=counts(failures,'kind'),inclusion_context_occurrences=counts(diagnostics,'inclusion_context'),
 file_provenance=provenance,new_cache_examples=cache,diagnostics=diagnostics,unique_diagnostics=unique,failed_target_summaries=failures)
(OUT/'CLIPPY_ALL_TARGET_INVENTORY.json').write_text(json.dumps(result,indent=2)+'\n')
with (OUT/'CLIPPY_DIAGNOSTICS.csv').open('w',newline='') as stream:
 writer=csv.DictWriter(stream,fieldnames=list(diagnostics[0]));writer.writeheader();writer.writerows(diagnostics)
print(json.dumps(dict(counts=result['counts'],scope_occurrences=result['scope_occurrences'],scope_unique=result['scope_unique_file_line_lint'],lint_unique=result['lint_unique_file_line_lint'],diagnostic_files_matching_base=sum(x['run_source_matches_base'] for x in provenance),nonmatching_base=[x for x in provenance if not x['run_source_matches_base']],new_cache_examples=cache),indent=2))
