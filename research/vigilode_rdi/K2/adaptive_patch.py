from pathlib import Path
p=Path('crates/rodas5p-integrators/src/imex_rosenbrock.rs');s=p.read_text()
start=s.index('pub enum ImexShiftReuseMode');end=s.index('/// Partitioned nonlinear callback specification',start)
pre,sec,post=s[:start],s[start:end],s[end:]
assert sec.count('    Transport,')==1
sec=sec.replace('    Transport,','    Transport,\n    /// Retain only two columns; reject weak inherited space on first RHS.\n    Adaptive,')
sec=sec.replace('    pub max_rank: usize,','    pub max_rank: usize,\n    #[serde(skip_serializing_if = "is_zero_u64")]\n    pub weak_inherited_resets: u64,\n    #[serde(skip_serializing_if = "is_zero_u64")]\n    pub strong_inherited_uses: u64,')
sec=sec.replace('/// Matrix-free Krylov backend for','fn is_zero_u64(x:&u64)->bool{*x==0}\n\n/// Matrix-free Krylov backend for',1)
sec=sec.replace('    shift_reuse_age: u64,','    shift_reuse_age: u64,\n    inherited_first_rhs: bool,')
sec=sec.replace('            shift_reuse_age: 0,','            shift_reuse_age: 0,\n            inherited_first_rhs: false,')
sec=sec.replace('        self.shift_reuse_age = 0;','        self.shift_reuse_age = 0;\n        self.inherited_first_rhs = false;')
sec=sec.replace('            let age = self.shift_reuse_age;','            let age = self.shift_reuse_age;\n            let retain=if mode==ImexShiftReuseMode::Adaptive{2}else{4};')
sec=sec.replace('self.projection.retain_prefix(4)', 'self.projection.retain_prefix(retain)')
sec=sec.replace('let algebraic = mode == ImexShiftReuseMode::Transport && age % 8 != 0;', 'let algebraic = mode != ImexShiftReuseMode::Refresh && age % 8 != 0;')
sec=sec.replace('                        4,\n                        self.max_basis_amplification,','                        retain,\n                        self.max_basis_amplification,')
sec=sec.replace('        self.prepared_ready = true;','        self.inherited_first_rhs=self.shift_reuse==Some(ImexShiftReuseMode::Adaptive)&&self.projection.rank()>0;\n        self.prepared_ready = true;')
a=sec.index('        let outcome = self.projection.project_with_guard(');b=sec.index('        let initial_verified = match outcome',a)
sec=sec[:a]+'''        let inherited=std::mem::take(&mut self.inherited_first_rhs);
        let outcome = if inherited {
            // Existing complement screen before the single live W application.
            let result=self.projection.project_physical_with_guard(&op,rhs,tol,0.5,counters)?;
            let strong=match result {
                G3ProjectionOutcome::ExactExit{..}=>true,
                G3ProjectionOutcome::WarmStart{residual_norm}=>residual_norm<=0.5*safe_l2(rhs),
                _=>false,
            };
            if strong {
                self.shift_reuse_stats.strong_inherited_uses+=1;
                result
            } else {
                self.shift_reuse_stats.weak_inherited_resets+=1;
                self.projection.reset();
                G3ProjectionOutcome::Skipped
            }
        } else {
            self.projection.project_with_guard(&op,rhs,tol,self.min_projection_cosine,counters)?
        };
'''+sec[b:]
p.write_text(pre+sec+post)
# Make existing complement guard visible to the IMEX consumer, without changing its semantics.
p=Path('crates/rodas5p-integrators/src/current_w_projection.rs');s=p.read_text()
assert s.count('pub(super) fn project_physical_with_guard(')==1
p.write_text(s.replace('pub(super) fn project_physical_with_guard(','pub(crate) fn project_physical_with_guard('))
