import pathlib,hashlib,gzip,json
p=pathlib.Path('/home/cosmosapjw/worktrees/vigilode-coevolution-20261204')
f=p/'crates/vigilode/src/imex_spatial.rs';out=p/'research/vigilode_evolution/20261204/cost'
original=f.read_bytes();(out/'imex_spatial_before.rs.gz').write_bytes(gzip.compress(original,mtime=0))
s=original.decode()
method = r'''    /// Check a canonical CSC descriptor against a declared constant scalar periodic
    /// diffusion stencil, then construct its existing Fourier shifted solver.
    ///
    /// Cells has one to three axes, with axis 0 fastest. Each rate is the
    /// already-discretized diffusivity / spacing^2, in inverse-time units.
    /// Every axis has at least two cells. Coincident neighbors on a two-cell
    /// axis contribute twice. Explicit zero entries and omitted zero entries
    /// have identical semantics.
    ///
    /// Admission checks every stored coefficient and every required neighbor.
    /// The diagonal must be the negative *exact real* sum of the binary64
    /// edge rates, not merely a rounded approximation. Thus a mathematically
    /// similar descriptor with a rounded, unbalanced diagonal may be refused;
    /// the caller can retain the generic sparse solver. No approximate
    /// declaration, case-name selection, or silent fallback is performed.
    ///
    /// This setup check establishes equality of the represented operators.
    /// Floating FFT evaluation still rounds; it is not a residual certificate
    /// or a global integration-error guarantee. The usual finite-positive
    /// reciprocal-shift range of this backend remains applicable.
    pub fn from_checked_sparse_periodic_diffusion(
        linear_part: &rodas5p_integrators::SparseLinearPart,
        cells: &[usize],
        rates: &[f64],
        rows: SpatialRows,
    ) -> Result<Self, SolveError> {
        let invalid = |message: &str| {
            SolveError::InvalidInput(format!("checked periodic diffusion: {message}"))
        };
        linear_part.validate().map_err(|e| invalid(&e.to_string()))?;
        if !(1..=3).contains(&cells.len()) || rates.len() != cells.len() {
            return Err(invalid("one to three matching cell/rate axes are required"));
        }
        if cells.iter().any(|&n| n < 2)
            || rates.iter().any(|&r| !r.is_finite() || r < 0.0)
        {
            return Err(invalid("each axis needs at least two cells and a finite nonnegative rate"));
        }
        let n = cells.iter().try_fold(1usize, |n, &m| n.checked_mul(m))
            .ok_or_else(|| invalid("dimension product overflow"))?;
        if linear_part.nrows != n || linear_part.ncols != n {
            return Err(invalid("CSC dimension does not match the declared grid"));
        }
        // Read the diagonal from the descriptor; exact expansion arithmetic
        // prevents rounded cancellation from silently changing the zero mode.
        let diagonal = linear_part.row_idx[linear_part.col_ptr[0]..linear_part.col_ptr[1]]
            .binary_search(&0).ok()
            .map_or(0.0, |k| linear_part.values[linear_part.col_ptr[0] + k]);
        if !exact_periodic_diagonal_balance(diagonal, rates) {
            return Err(invalid("diagonal is not the negative exact sum of the represented edge rates"));
        }
        for col in 0..n {
            let mut expected = [(0usize, 0.0f64); 6];
            let mut count = 0;
            let mut stride = 1;
            for (&m, &rate) in cells.iter().zip(rates) {
                let x = (col / stride) % m;
                let start = col - x * stride;
                for neighbor in [(x + m - 1) % m, (x + 1) % m] {
                    let row = start + neighbor * stride;
                    if let Some((_, value)) = expected[..count].iter_mut().find(|(i, _)| *i == row) {
                        *value += rate;
                        if !value.is_finite() {
                            return Err(invalid("aggregated periodic edge rate overflow"));
                        }
                    } else {
                        expected[count] = (row, rate);
                        count += 1;
                    }
                }
                stride *= m;
            }
            let lo = linear_part.col_ptr[col];
            let hi = linear_part.col_ptr[col + 1];
            let stored_rows = &linear_part.row_idx[lo..hi];
            let stored_values = &linear_part.values[lo..hi];
            let stored_diagonal = stored_rows.binary_search(&col).ok()
                .map_or(0.0, |k| stored_values[k]);
            if stored_diagonal != diagonal {
                return Err(invalid("nonuniform or missing diagonal"));
            }
            for (&row, &value) in stored_rows.iter().zip(stored_values) {
                let wanted = if row == col {
                    diagonal
                } else {
                    expected[..count].iter().find(|(i, _)| *i == row)
                        .map_or(0.0, |(_, v)| *v)
                };
                if value != wanted {
                    return Err(invalid("CSC coefficient or periodic structure mismatch"));
                }
            }
            for &(row, wanted) in &expected[..count] {
                let got = stored_rows.binary_search(&row).ok().map_or(0.0, |k| stored_values[k]);
                if got != wanted {
                    return Err(invalid("required periodic neighbor is absent"));
                }
            }
        }
        // Unit index cells preserve the supplied rate bits: length / cells = 1.
        let stages = match cells.len() {
            1 => SeparableStages::periodic_upwind_line(
                cells[0], cells[0] as f64, rates[0], 0.0, 0.0,
            )?,
            2 => DiffusionGrid::periodic_box(
                [cells[0], cells[1]],
                [cells[0] as f64, cells[1] as f64],
                [rates[0], rates[1]],
            )?.separable_stages(0.0)?,
            3 => DiffusionGrid::periodic_box(
                [cells[0], cells[1], cells[2]],
                [cells[0] as f64, cells[1] as f64, cells[2] as f64],
                [rates[0], rates[1], rates[2]],
            )?.separable_stages(0.0)?,
            _ => unreachable!("axis count validated"),
        };
        Self::from_stages(&stages, rows)
    }

'''
helper = r'''// Grow a nonoverlapping TwoSum expansion. Ordinary IEEE binary64 operations
// retain the exact sum; no fast-math/reassociation is used. At most seven
// terms (one diagonal and two edges per axis) are needed. Setup only.
fn exact_periodic_diagonal_balance(diagonal: f64, rates: &[f64]) -> bool {
    let mut expansion = [0.0f64; 7];
    let mut len = 0;
    for value in std::iter::once(diagonal).chain(rates.iter().flat_map(|&r| [r, r])) {
        let mut q = value;
        let mut next = [0.0f64; 7];
        let mut n = 0;
        for &a in &expansion[..len] {
            let s = q + a;
            let bv = s - q;
            let av = s - bv;
            let error = (q - av) + (a - bv);
            if ![s, bv, av, error].iter().all(|x| x.is_finite()) {
                return false;
            }
            if error != 0.0 {
                next[n] = error;
                n += 1;
            }
            q = s;
        }
        if q != 0.0 {
            next[n] = q;
            n += 1;
        }
        expansion = next;
        len = n;
    }
    len == 0
}

'''
needle='    /// Construct a separable IMEX linear operator from an existing [`SeparableStages`].\n'
assert s.count(needle)==1
s=s.replace(needle,method+needle)
needle='impl SeparableImexLinear {\n'
assert s.count(needle)==1
s=s.replace(needle,helper+needle)
f.write_text(s)
print(json.dumps({'before_sha256':hashlib.sha256(original).hexdigest(),'after_sha256':hashlib.sha256(f.read_bytes()).hexdigest()}))
