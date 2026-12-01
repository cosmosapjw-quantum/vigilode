from pathlib import Path
def edit(path,fn):
 p=Path(path);p.write_text(fn(p.read_text()))
def one(s,a,b):
 assert s.count(a)==1,(a,s.count(a));return s.replace(a,b,1)
def spatial(s):
 a=s.index('    /// R2-N05 red scaffold:');b=s.index('    /// Build an autonomous problem',a)
 return s[:a]+'''    /// A six-colour plan for exact compressed JVP assembly on an even-longitude
    /// sphere with at least four longitudes. No change to the stencil or the
    /// model is implied. Only use it with a true face-neighbour declaration;
    /// the sparse client independently validates the plan against that pattern.
    /// Odd/small widths and Cartesian geometries are intentionally unsupported.
    pub fn sphere_sparse_coloring(&self) -> Option<Vec<usize>> {
        if !matches!(&*self.geometry, Geometry::Sphere(_))
            || self.width < 4 || self.width % 2 != 0 {
            return None;
        }
        let p = self.width;
        // Longitude increments in {1,3}. Choose k=0,1,2 isolated 3 edges
        // so that p+2k=0 mod 6. Edges 0 and 2 are never adjacent on this cycle.
        let k = (3 - (p / 2) % 3) % 3;
        let mut longitude = Vec::with_capacity(p);
        let mut a = 0;
        for x in 0..p {
            longitude.push(a);
            a = (a + if x % 2 == 0 && x / 2 < k {3} else {1}) % 6;
        }
        debug_assert_eq!(a, 0);
        Some((0..self.dimension).map(|i| {
            (longitude[i % p] + 2 * ((i / p) % 3)) % 6
        }).collect())
    }

'''+s[b:]
edit('crates/vigilode/src/spatial.rs',spatial)
def client(s):
 s=one(s,'use super::assembly::{SparsityPattern, colour_columns};','use super::assembly::{SparsityPattern, colour_columns, colouring_is_valid};')
 needle='''    pub fn with_path(pattern: &SparsityPattern, path: SparseLuPath) -> CoreResult<Self> {
        let n = pattern.n();'''
 s=one(s,needle,'''    pub fn with_path(pattern: &SparsityPattern, path: SparseLuPath) -> CoreResult<Self> {
        Self::with_optional_colouring(pattern,path,None)
    }

    /// Explicit compressed-JVP seed plan. Check length, compact group labels
    /// and structural orthogonality against the actual declared pattern.
    /// As with greedy assembly, the caller must provide a true sparsity
    /// declaration and an exact, deterministic linear JVP. Changing groups
    /// can change detection of undeclared dependencies; it does not certify
    /// an invalid sparsity declaration or a nonlinear/stateful JVP.
    pub fn with_colouring(pattern:&SparsityPattern,path:SparseLuPath,colour:&[usize])->CoreResult<Self>{
        Self::with_optional_colouring(pattern,path,Some(colour))
    }

    fn with_optional_colouring(pattern:&SparsityPattern,path:SparseLuPath,provided:Option<&[usize]>)->CoreResult<Self>{
        let n = pattern.n();
        let explicit_count=if let Some(colour)=provided {
            if colour.len()!=n || colour.iter().any(|&c|c>=n) || !colouring_is_valid(pattern,colour){
                return Err(CoreError::InvalidInput("invalid compressed JVP colour plan".into()));
            }
            let count=1+*colour.iter().max().expect("nonempty pattern");
            let mut used=vec![false;count];
            for &g in colour{used[g]=true;}
            if used.iter().any(|&u|!u){
                return Err(CoreError::InvalidInput("noncompact compressed JVP colour plan".into()));
            }
            Some(count)
        }else{None};''')
 s=one(s,'        let (colour, count) = colour_columns(pattern);','''        let generated;
        let (colour,count)=if let Some(provided)=provided{
            (provided,explicit_count.expect("validated explicit plan"))
        }else{
            generated=colour_columns(pattern);
            (generated.0.as_slice(),generated.1)
        };''')
 return s
edit('crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs',client)
def solve(s):
 s=one(s,'    SparseDirect(SparseLuPath),',"    SparseDirect(SparseLuPath, Option<&'a [usize]>),")
 # Preserve current entry point, only pass optional plan internally.
 a=s.index('    pub(crate) fn solve_sparse_direct(');b=s.index('    #[allow(clippy::too_many_arguments)]',a)
 old=s[a:b]
 new=old.replace('        path: SparseLuPath,\n    )','        path: SparseLuPath,\n    )',1)
 new=new.replace('        Self::solve_with_clients_and_events(','        Self::solve_sparse_direct_with_colouring(problem,t_span,y0,opts,path,None)\n    }\n\n    pub(crate) fn solve_sparse_direct_with_colouring(\n        problem:&Problem,t_span:(f64,f64),y0:&[f64],opts:&Options,path:SparseLuPath,colours:Option<&[usize]>,\n    )->Result<Solution,SolveError>{\n        Self::solve_with_clients_and_events(',1)
 new=new.replace('Some(OptInStages::SparseDirect(path))','Some(OptInStages::SparseDirect(path,colours))',1)
 s=s[:a]+new+s[b:]
 s=one(s,'            Some(OptInStages::SparseDirect(path)) => (Some(path), None),','            Some(OptInStages::SparseDirect(path,colours)) => (Some((path,colours)), None),')
 s=one(s,'            Jacobian::SparseJvp { pattern, jvp } => sparse.map(|path| (path, pattern, jvp)),','            Jacobian::SparseJvp { pattern, jvp } => sparse.map(|(path,colours)| (path, pattern, jvp,colours)),')
 s=one(s,'        let lowered = sparse.map(|(_, _, jvp)| Problem {','        let lowered = sparse.map(|(_, _, jvp,_)| Problem {')
 s=one(s,'                let (path, pattern, _) = sparse.expect("the guard checked the sparse request");','                let (path, pattern, _,explicit) = sparse.expect("the guard checked the sparse request");')
 s=one(s,'''                let client = SparseLuStageClient::with_path(&pattern, path)
                    .map_err(|e| driver_error(e, &guard))?;''','''                let client = match explicit{
                    Some(colours)=>SparseLuStageClient::with_colouring(&pattern,path,colours),
                    None=>SparseLuStageClient::with_path(&pattern,path),
                }.map_err(|e| driver_error(e,&guard))?;''')
 return s
edit('crates/vigilode/src/solve.rs',solve)
def unified(s):
 a=s.index('    /// R2-N05 red scaffold:');b=s.index('    /// Solve on the banded fast RODAS5P route',a)
 return s[:a]+'''    /// Explicit compressed-JVP seed plan for the same protected sparse
    /// driver as solve_sparse. The caller declares true structural sparsity
    /// and a deterministic exact linear JVP; the seed plan is checked against
    /// that pattern before any model callback. No default route changes.
    /// See DiffusionGrid::sphere_sparse_coloring for the even-longitude plan.
    pub fn solve_sparse_coloured(
        problem:&Problem,span:(f64,f64),y0:&[f64],options:&crate::Options,
        path:SparseLuPath,colours:&[usize],
    )->Result<crate::Solution,SolveError>{
        crate::Rodas5p::capabilities(problem, options).map_err(SolveError::Unsupported)?;
        crate::Rodas5p::solve_sparse_direct_with_colouring(problem,span,y0,options,path,Some(colours))
    }

'''+s[b:]
edit('crates/vigilode/src/unified/mod.rs',unified)
