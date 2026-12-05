"""Create a source-pinned patch; do not apply it to the remote worktree."""
from pathlib import Path
import hashlib
import difflib

root = Path(__file__).resolve().parent
base = root.parent / "package/inventory/snapshots/crates/vigilode/src/evo_wave06.rs"
original = base.read_text()
assert hashlib.sha256(base.read_bytes()).hexdigest() == "efb09b1cb424240bf86950968ccc7a64e49133de2867fdff149349a553d735ac"
text = original

def replace_once(old, new):
    global text
    assert text.count(old) == 1, (old[:100], text.count(old))
    text = text.replace(old, new, 1)

for coefficient in ["dense_d", "dense_h"]:
    replace_once(f"    {coefficient}: [[f64; RODAS_STAGES]; 3],\n",
        f"    {coefficient}: [[f64; RODAS_STAGES]; 3],\n"
        "    // Completed-stage rows only; rebuilt after the last correction/replay.\n"
        "    dense_rows: Vec<[f64; 3]>,\n"
        "    #[cfg(test)]\n    dense_rows_reference: bool,\n"
        "    #[cfg(test)]\n    dense_rows_builds: usize,\n"
        + ("    #[cfg(test)]\n    force_dense_cache_replay_once: bool,\n" if coefficient == "dense_h" else ""))
    replace_once(f"            {coefficient},\n",
        f"            {coefficient},\n"
        "            dense_rows: vec![[0.0; 3]; dimension],\n"
        "            #[cfg(test)]\n            dense_rows_reference: false,\n"
        "            #[cfg(test)]\n            dense_rows_builds: 0,\n"
        + ("            #[cfg(test)]\n            force_dense_cache_replay_once: false,\n" if coefficient == "dense_h" else ""))

for suffix, arg in [("k", "q"), ("u", "c_idx")]:
    old = f"    #[inline(always)]\n    fn dense_rows_{suffix}(&self, {arg}: usize) -> [f64; 3] {{\n"
    new = f"    fn refresh_dense_rows_{suffix}(&mut self) {{\n"
    new += f"        for component in 0..self.n {{\n            self.dense_rows[component] = self.compute_dense_rows_{suffix}(component);\n        }}\n"
    new += "        #[cfg(test)]\n        {\n            self.dense_rows_builds += 1;\n        }\n    }\n\n"
    new += f"    #[inline(always)]\n    fn dense_rows_{suffix}(&self, {arg}: usize) -> [f64; 3] {{\n"
    new += "        #[cfg(test)]\n        if self.dense_rows_reference {\n"
    new += f"            return self.compute_dense_rows_{suffix}({arg});\n        }}\n"
    new += f"        self.dense_rows[{arg}]\n    }}\n\n"
    new += f"    #[inline(always)]\n    fn compute_dense_rows_{suffix}(&self, {arg}: usize) -> [f64; 3] {{\n"
    replace_once(old, new)

replace_once("                let do_lift = self.config.enable_quintic_lift && has_int;\n                let emit_res: AttemptResult<(usize, f64, bool)> = (|| {\n",
    "                let do_lift = self.config.enable_quintic_lift && has_int;\n"
    "                if has_int {\n"
    "                    // All residual sweeps are complete. Keep endpoint-only output lazy.\n"
    "                    self.refresh_dense_rows_k();\n"
    "                }\n"
    "                let emit_res: AttemptResult<(usize, f64, bool)> = (|| {\n")
replace_once("                // W-filtered midpoint interior control probe: W * E_{1/2} = 0.5 * h * d_4(1/2).\n",
    "                // No U mutation follows the final causal fallback/replay above.\n"
    "                self.refresh_dense_rows_u();\n\n"
    "                // W-filtered midpoint interior control probe: W * E_{1/2} = 0.5 * h * d_4(1/2).\n")
replace_once("                if self.config.use_discrete_stage_budget && b_dual > majorant_limit {\n",
    "                // Only unit tests may force this branch; production retains the numerical condition.\n"
    "                #[cfg(test)]\n"
    "                let force_replay = std::mem::take(&mut self.force_dense_cache_replay_once);\n"
    "                #[cfg(not(test))]\n"
    "                let force_replay = false;\n"
    "                if self.config.use_discrete_stage_budget\n"
    "                    && (b_dual > majorant_limit || force_replay)\n"
    "                {\n")
text += (root / "dense_cache_unit_tests.rs").read_text()
(root / "evo_wave06_cache_candidate.rs").write_text(text)
patch = ''.join(difflib.unified_diff(original.splitlines(True), text.splitlines(True),
    fromfile="a/crates/vigilode/src/evo_wave06.rs", tofile="b/crates/vigilode/src/evo_wave06.rs"))
(root / "completed_dense_cache.patch").write_text(patch)
print(f"Generated source-pinned patch: {len(patch)} bytes; remote production source untouched")
