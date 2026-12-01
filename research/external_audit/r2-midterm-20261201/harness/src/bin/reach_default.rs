//! Audit B: link-time reachability probe, default entry points only.
//! Function addresses are kept alive with `black_box`; nothing is executed. `nm` on this binary shows
//! which library functions the default facade calls can reach (linker section GC removes the rest).
use vigilode::{Dopri5, Options, Problem, Rodas5p, VigilODE};
#[inline(never)]
fn keep(p: *const ()) {
    std::hint::black_box(p);
}
fn main() {
    keep(Rodas5p::solve as *const ());
    keep(Dopri5::solve as *const ());
    let unified: fn(&Problem, (f64, f64), &[f64], &Options) = |p, s, y, o| {
        let _ = std::hint::black_box(VigilODE::solve(p, s, y, o));
    };
    keep(unified as *const ());
}
