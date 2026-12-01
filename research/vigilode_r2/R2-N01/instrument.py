from pathlib import Path
import hashlib, subprocess
root=Path.cwd(); n=Path('research/vigilode_r2/R2-N01')
p=Path('crates/rodas5p-integrators/src/frg_inner_budget.rs')
s=p.read_text()
assert hashlib.sha256(p.read_bytes()).hexdigest()=='4a6972644521c7fb996170811bb0a90d1e9bf5ee1c4345fe5f13a1b9cc243c3e'
module=r'''
// Temporary R2-N01 measurement only. Removed from final solver source.
#[doc(hidden)]
pub mod r2_profile {
    use std::{cell::Cell, time::Instant};
    const P: usize = 10;
    thread_local! {
        static ACTIVE: Cell<bool> = const { Cell::new(false) };
        static PHASE: Cell<usize> = const { Cell::new(0) };
        static TIMER: Cell<Option<Instant>> = const { Cell::new(None) };
        static NS: Cell<[u128; P]> = const { Cell::new([0; P]) };
    }
    pub fn start(timing: bool) {
        PHASE.set(0); NS.set([0; P]); TIMER.set(if timing {Some(Instant::now())} else {None});
        ACTIVE.set(true);
    }
    pub fn phase() -> usize { PHASE.get() }
    #[inline]
    pub(super) fn mark(next: usize) {
        if !ACTIVE.get() {return;}
        if let Some(t) = TIMER.get() {
            let now = Instant::now();
            let mut ns = NS.get(); ns[PHASE.get()] += now.duration_since(t).as_nanos();
            NS.set(ns); TIMER.set(Some(now));
        }
        PHASE.set(next);
    }
    pub fn finish() -> [u128; P] {
        mark(0); ACTIVE.set(false); TIMER.set(None); NS.get()
    }
}
'''
s=s.replace('const S: usize = 8;', 'const S: usize = 8;\n'+module,1)
# exact statement boundaries, no altered mathematical inputs/outputs.
a=s.index('    pub fn attempt(');b=s.index('    fn certified_candidate(',a)
v=s[a:b]
v=v.replace('bw.native_attempts += 1;', 'r2_profile::mark(9);\n                bw.native_attempts += 1;')
# native branch receipt wraps solver call; label entire native/fallback including receipt.
s=s[:a]+v+s[b:]
a=s.index('    fn certified_candidate(');b=s.index('\nfn budgets(',a)
v=s[a:b]
repls=[
('        check_binary64_environment()', '        r2_profile::mark(1);\n        check_binary64_environment()'),
('        let pred = enclose(', '        r2_profile::mark(2);\n        let pred = enclose('),
('        let budgets = budgets(', '        r2_profile::mark(3);\n        let budgets = budgets('),
('            Self::kernel(', '            r2_profile::mark(4);\n            Self::kernel('),
('            let actual = stage_array(', '            r2_profile::mark(5);\n            let actual = stage_array('),
('            let check = plan.recheck(', '            r2_profile::mark(6);\n            let check = plan.recheck('),
('            bw.guard_checks += 1;', '            r2_profile::mark(7);\n            bw.guard_checks += 1;'),
('            let main = e.main(', '            r2_profile::mark(8);\n            let main = e.main('),
]
for x,y in repls:
 assert v.count(x)==1,x
 v=v.replace(x,y,1)
# setup/preflight refused at phase0; fallback is phase9. Signed retry starts target again.
s=s[:a]+v+s[b:]
p.write_text(s)
(n/'INSTRUMENTATION.patch').write_bytes(subprocess.check_output(['git','diff','--',str(p)]))
(n/'instrumented_source.rs.txt').write_bytes(p.read_bytes())
