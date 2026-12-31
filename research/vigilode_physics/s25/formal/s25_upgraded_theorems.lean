/-!
VigilODE S25 Upgraded Theorems (Lean 4.36.0 pure core, zero `sorry`, zero `native_decide`).
Proves cleared-denominator polynomial identities, Metzler 2-block monotonicity,
nonnegative linear stencil 4th-moment barrier, FCT pairwise mass conservation & donor-limited
nonnegativity, Ketcheson SSP-RK(10,4) convex weight sums and order-4 Butcher equations
(exact scaled integers), and Lorentz-boosted Planck tail cancellation.
-/

namespace VigilODES25Upgraded

/-! ## Problem 1: Bianchi I Shear Identities & 2-Block Metzler Monotonicity -/

/-- Cleared-denominator identity for M1a (s = 0, l >= 1). -/
theorem bianchi_shear_diag_s0_cleared (l : Int) :
    -(6 * (l + 4) * (l + 1)^2 * (2 * l - 1)
      + 6 * (3 - l) * l^2 * (2 * l + 3)
      - 8 * (2 * l - 1) * (2 * l + 1) * (2 * l + 3))
    = 5 * (2 * l - 1) * (2 * l + 1) * (2 * l + 3)
      - 15 * ((l + 1)^2 * (2 * l - 1) + l^2 * (2 * l + 3)) := by
  grind

/-- Cleared-denominator identity for M1b (s = 2, l >= 2). -/
theorem bianchi_shear_diag_s2_cleared (l : Int) :
    -(6 * (l + 4) * ((l + 1)^2 - 4) * (2 * l - 1)
      + 6 * (3 - l) * (l^2 - 4) * (2 * l + 3)
      - 8 * (2 * l - 1) * (2 * l + 1) * (2 * l + 3))
    = 5 * (2 * l - 1) * (2 * l + 1) * (2 * l + 3)
      - 15 * (((l + 1)^2 - 4) * (2 * l - 1) + (l^2 - 4) * (2 * l + 3)) := by
  grind

/-- Exact 2-block Metzler step monotonicity (Kamke cooperativity over Int;
    scales by any common positive denominator for all rationals). -/
theorem metzler_two_block_monotone
    (g11 g12 g21 g22 x1 x2 y1 y2 r1 r2 : Int)
    (hg11 : 0 ≤ g11) (hg12 : 0 ≤ g12) (hg21 : 0 ≤ g21) (hg22 : 0 ≤ g22)
    (hx1 : x1 ≤ y1) (hx2 : x2 ≤ y2) (hr : r1 ≤ r2) :
    g11 * x1 + g12 * x2 ≤ g11 * y1 + g12 * y2
    ∧ g21 * x1 + g22 * x2 + r1 ≤ g21 * y1 + g22 * y2 + r2 := by
  have h11 := Int.mul_le_mul_of_nonneg_left hx1 hg11
  have h12 := Int.mul_le_mul_of_nonneg_left hx2 hg12
  have h21 := Int.mul_le_mul_of_nonneg_left hx1 hg21
  have h22 := Int.mul_le_mul_of_nonneg_left hx2 hg22
  exact ⟨by omega, by omega⟩

/-! ## Problem 2: Stencil Barrier, FCT Conservation/Nonnegativity, SSP-RK(10,4) -/

/-- M2a: Nonnegative linear stencil 4th-moment barrier: j^4 >= j^2 for all integers j. -/
theorem stencil_fourth_moment_barrier (j : Int) : j ^ 4 ≥ j ^ 2 := by
  by_cases h0 : j = 0
  · subst h0; decide
  · have hpos : j * j ≥ 1 := by
      cases Int.lt_or_gt_of_ne h0 with
      | inl hlt =>
        have hneg : -j ≥ 1 := by omega
        have := Int.mul_le_mul hneg hneg (by omega) (by omega)
        simpa [Int.neg_mul_neg] using this
      | inr hgt =>
        have hge : j ≥ 1 := by omega
        exact Int.mul_le_mul hge hge (by omega) (by omega)
    have h4 : j ^ 4 = (j * j) * (j * j) := by
      simp [Int.pow_succ, Int.pow_zero, Int.mul_assoc]
    have h2 : j ^ 2 = j * j := by
      simp [Int.pow_succ, Int.pow_zero]
    rw [h4, h2]
    have := Int.mul_le_mul_of_nonneg_left hpos (by omega : 0 ≤ j * j)
    simpa using this

/-- Pairwise anti-symmetric mass transfer preserves exact total mass (cell a receives +d, b gives -d). -/
theorem fct_pairwise_mass_conservation (ma mb rest d : Int) :
    (ma + d) + (mb - d) + rest = ma + mb + rest := by
  omega

/-- Donor-limited FCT update preserves nonnegativity under alpha * p_out <= m_low. -/
theorem fct_donor_step_nonneg
    (mLow qIn pOut alpha : Int)
    (hq : 0 ≤ qIn) (hlim : alpha * pOut ≤ mLow) :
    0 ≤ mLow + qIn - alpha * pOut := by
  omega

/-- Ketcheson SSP-RK(10,4) convex weights (cleared denominators 5 and 25). -/
theorem ssp_rk104_weights_convex :
    (0 : Nat) ≤ 3 ∧ (0 : Nat) ≤ 2 ∧ 3 + 2 = 5
    ∧ (0 : Nat) ≤ 1 ∧ (0 : Nat) ≤ 9 ∧ (0 : Nat) ≤ 15 ∧ 1 + 9 + 15 = 25 := by
  decide

/-- Scaled integer Butcher table for Ketcheson SSP-RK(10,4):
    30 * A_{i,j} (exact integers in {0, 2, 5}), 10 * b_j = 1, 6 * c_i in {0..5}. -/
def sspA30 (i j : Nat) : Nat :=
  if j < i then
    if i ≤ 4 then 5
    else if j ≤ 4 then 2
    else 5
  else 0

def sspC6 (i : Nat) : Nat :=
  match i with
  | 0 => 0 | 1 => 1 | 2 => 2 | 3 => 3 | 4 => 4
  | 5 => 2 | 6 => 3 | 7 => 4 | 8 => 5 | 9 => 6
  | _ => 0

def sum10 (f : Nat → Nat) : Nat :=
  f 0 + f 1 + f 2 + f 3 + f 4 + f 5 + f 6 + f 7 + f 8 + f 9

theorem ssp_rk104_butcher_trees_order4_exact :
    (∀ i, i < 10 → sum10 (fun j => sspA30 i j) = 5 * sspC6 i)
    ∧ sum10 (fun _ => 1) = 10
    ∧ sum10 (fun i => sspC6 i) = 30
    ∧ sum10 (fun i => sspC6 i * sspC6 i) = 120
    ∧ sum10 (fun i => sum10 (fun j => sspA30 i j * sspC6 j)) = 300
    ∧ sum10 (fun i => sspC6 i * sspC6 i * sspC6 i) = 540
    ∧ sum10 (fun i => sspC6 i * sum10 (fun j => sspA30 i j * sspC6 j)) = 1350
    ∧ sum10 (fun i => sum10 (fun j => sspA30 i j * (sspC6 j * sspC6 j))) = 900
    ∧ sum10 (fun i => sum10 (fun j => sspA30 i j * sum10 (fun k => sspA30 j k * sspC6 k))) = 2250 := by
  decide

/-! ## Problem 3: Boosted Planck Tail Cancellation & Parseval Tail Nonnegativity -/

/-- Exact M3a polynomial cancellation identity for boosted Planck l >= 3 tail energy. -/
theorem boosted_planck_tail_cancellation (b : Int) :
    9 * (7 + 35 * b^2 + 21 * b^4 + b^6)
      - 7 * (1 - b^2) * ((3 + b^2)^2 + 3 * (4 * b)^2 + 5 * (4 * b^2)^2)
    = 576 * b^6 := by
  grind

/-- Parseval tail energy is nonnegative whenever low-order norm does not exceed total norm. -/
theorem parseval_tail_nonneg (total low : Int) (h0 : 0 ≤ low) (hle : low ≤ total) :
    0 ≤ total * total - low * low := by
  have hsq : low * low ≤ total * total :=
    Int.mul_le_mul hle hle h0 (Int.le_trans h0 hle)
  omega

#print axioms bianchi_shear_diag_s0_cleared
#print axioms bianchi_shear_diag_s2_cleared
#print axioms metzler_two_block_monotone
#print axioms stencil_fourth_moment_barrier
#print axioms fct_pairwise_mass_conservation
#print axioms fct_donor_step_nonneg
#print axioms ssp_rk104_weights_convex
#print axioms ssp_rk104_butcher_trees_order4_exact
#print axioms boosted_planck_tail_cancellation
#print axioms parseval_tail_nonneg

end VigilODES25Upgraded
