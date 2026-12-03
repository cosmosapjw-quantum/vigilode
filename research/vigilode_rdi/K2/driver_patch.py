from pathlib import Path
p=Path('crates/rodas5p-integrators/src/lib.rs')
s=p.read_text();assert s.count('pub mod imex_rosenbrock;')==1
p.write_text(s.replace('pub mod imex_rosenbrock;','pub mod imex_rosenbrock;\n/// Opt-in RDI K2 fixed declared band/low-rank IMEX kernel.\npub mod rdi_bordered_imex;'))
s=Path('crates/vigilode/examples/rdi_k1.rs').read_text()
s=s.replace('//! K1 actual native','//! K2 actual native')
s=s.replace('use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;', '''use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;
use rodas5p_integrators::rdi_bordered_imex::BorderedImexLinear;
use vigilode::{SeparableImexLinear,spatial::{SeparableStages,SpatialRows}};''')
s=s.replace('    Direct(SparseDirectImexLinear),','    Direct(SparseDirectImexLinear),\n    Bordered(BorderedImexLinear),\n    Spectral(SeparableImexLinear),')
s=s.replace('            Self::Direct(x) => x,','            Self::Direct(x) => x,\n            Self::Bordered(x) => x,\n            Self::Spectral(x) => x,')
a=s.index('            Self::Direct(_) =>');b=s.index('\n        }',a)
s=s[:a]+'''            Self::Direct(_) | Self::Spectral(_) => json!({"reuse":null,"projection_bytes":null,"gmres_bytes":null,"bordered":null}),
            Self::Bordered(x)=>json!({"reuse":null,"projection_bytes":null,"gmres_bytes":null,"bordered":x.stats(),"adapter_bytes":x.adapter_bytes()}),'''+s[b:]
s=s.replace('fn backend(lp: &SparseLinearPart, n: usize, arm: &str) -> R<Backend> {','''fn backend(lp: &SparseLinearPart, n: usize, name:&str,arm: &str) -> R<Backend> {
    if arm=="bordered" {return Ok(Backend::Bordered(BorderedImexLinear::new(lp)?))}
    if arm=="spectral"{
        let diff=match name{"IMEX-5"=>0.05,"diffusion64"|"diffusion256"=>0.04,_=>return Err("spectral unsupported".into())};
        let dx=1./n as f64;let c=diff/dx/dx;
        // Check all declared CSC entries against exact periodic diffusion stencil.
        for j in 0..n{
            let lo=lp.col_ptr[j];let hi=lp.col_ptr[j+1];assert_eq!(hi-lo,3);
            for k in lo..hi{
                let i=lp.row_idx[k];
                let x=if i==j{-2.*c}else if i==(j+1)%n||i==(j+n-1)%n{c}else{return Err("spectral structure mismatch".into())};
                if lp.values[k]!=x{return Err("spectral coefficient mismatch".into())}
            }
        }
        let stages=SeparableStages::periodic_upwind_line(n,1.,diff,0.,0.)?;
        return Ok(Backend::Spectral(SeparableImexLinear::from_stages(&stages,SpatialRows::Serial)?))
    }''')
s=s.replace('        "transport" => b.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)?,','        "transport" => b.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)?,\n        "adaptive" => b.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Adaptive)?,')
s=s.replace('backend(&lp, n, arm)?','backend(&lp, n, name,arm)?')
s=s.replace('let row = match args.get(1).map(String::as_str) {','let mut row = match args.get(1).map(String::as_str) {')
s=s.replace('usage: rdi_k1','usage: rdi_k2')
s=s.replace('    println!("{}", serde_json::to_string(&row)?);','''    let status=std::fs::read_to_string("/proc/self/status")?;
    let peak=status.lines().find_map(|l|l.strip_prefix("VmHWM:")).and_then(|v|v.split_whitespace().next()).and_then(|v|v.parse::<u64>().ok()).ok_or("VmHWM missing")?;
    row["peak_rss_kib"]=json!(peak);
    println!("{}", serde_json::to_string(&row)?);''')
s=s[:s.index('#[cfg(test)]\nmod tests')]+'''
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn k2_adaptive_rejects_orthogonal_inherited_space(){
   let n=3;let mut b=MatrixFreeKrylovImexLinear::new(n,true,Arc::new(|_,x,o|{for i in 0..3{o[i]=-(i+1)as f64*x[i];}Ok(())}),gmres()).unwrap().with_fixed_operator_shift_reuse(ImexShiftReuseMode::Adaptive).unwrap();
   let mut w=WorkCounters::default();let mut x=[0.;3];
   b.prepare_shifted(0.,0.1,&mut w).unwrap();b.solve_shifted_into(&[1.,0.,0.],&mut x,1e-12,&mut w).unwrap();
   b.prepare_shifted(1.,0.2,&mut w).unwrap();b.solve_shifted_into(&[0.,1.,0.],&mut x,1e-12,&mut w).unwrap();
   assert_eq!(b.shift_reuse_stats().weak_inherited_resets,1);
   assert!(rel(&x,&[0.,1./1.4,0.])<1e-12);
   b.prepare_shifted(2.,0.3,&mut w).unwrap();b.solve_shifted_into(&[0.,1.,0.],&mut x,1e-12,&mut w).unwrap();
   assert_eq!(b.shift_reuse_stats().strong_inherited_uses,1);
   assert!(rel(&x,&[0.,1./1.6,0.])<1e-12);
   b.invalidate_shift_reuse();assert!(b.solve_shifted_into(&[0.,1.,0.],&mut x,1e-12,&mut w).is_err());
 }
}
'''
Path('crates/vigilode/examples/rdi_k2.rs').write_text(s)
