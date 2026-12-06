! Canonical mathematical definitions, exact analytic Jacobians (dense & banded),
! mass matrices, df/dt, RKC/PIROCK splittings, CSC MOL operators, and binary I/O
! for VIGILODE-ADV-BENCH-20261206.
!
! All formulas match spec/EQUATIONS.md and spec/MOL_EXPORT_FORMAT.md bit-for-bit.
module adv_cases_mod
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  implicit none

  ! Case kind IDs
  integer(c_int), parameter :: CID_A1_ROBERTSON = 1
  integer(c_int), parameter :: CID_A2_HIRES     = 2
  integer(c_int), parameter :: CID_A3_OREGON    = 3
  integer(c_int), parameter :: CID_VDP          = 4
  integer(c_int), parameter :: CID_A7_POLLUT    = 5
  integer(c_int), parameter :: CID_A8_E5        = 6
  integer(c_int), parameter :: CID_A9_BURST     = 7
  integer(c_int), parameter :: CID_A10_KREISS   = 8
  integer(c_int), parameter :: CID_B1_PROTHERO  = 9
  integer(c_int), parameter :: CID_B34_QUERY    = 10
  integer(c_int), parameter :: CID_C12_IMEX6    = 11
  integer(c_int), parameter :: CID_C3_BURGERS   = 12
  integer(c_int), parameter :: CID_C456_BRUSS2D = 13
  integer(c_int), parameter :: CID_D6_FISHER    = 14
  integer(c_int), parameter :: CID_D7_ADR2D     = 15
  integer(c_int), parameter :: CID_E1_ROB_DAE   = 16
  integer(c_int), parameter :: CID_E2_AKZO_DAE  = 17
  integer(c_int), parameter :: CID_E3_TRANS_DAE = 18
  integer(c_int), parameter :: CID_E4_OSC_EVT   = 19
  integer(c_int), parameter :: CID_E5_GRAZING   = 20
  integer(c_int), parameter :: CID_MOL_CSC      = 21

  ! Arm codes
  integer(c_int), parameter :: ARM_DVODE_MF10       = 1
  integer(c_int), parameter :: ARM_DVODE_MF21       = 2
  integer(c_int), parameter :: ARM_DVODE_MF22       = 3
  integer(c_int), parameter :: ARM_DVODE_MF24       = 4
  integer(c_int), parameter :: ARM_DVODE_MF25       = 5
  integer(c_int), parameter :: ARM_DVODE_MF21_IOPT0 = 6
  integer(c_int), parameter :: ARM_RADAU5_DENSE     = 7
  integer(c_int), parameter :: ARM_RADAU5_BAND      = 8
  integer(c_int), parameter :: ARM_RADAU5_MASS      = 9
  integer(c_int), parameter :: ARM_RODAS_DENSE      = 10
  integer(c_int), parameter :: ARM_RODAS_BAND       = 11
  integer(c_int), parameter :: ARM_RODAS_MASS       = 12
  integer(c_int), parameter :: ARM_FORTRAN_IRKC     = 13
  integer(c_int), parameter :: ARM_FORTRAN_PIROCK   = 14

  ! Mode codes
  integer(c_int), parameter :: MODE_PARITY = 1
  integer(c_int), parameter :: MODE_SOLVE  = 2
  integer(c_int), parameter :: MODE_REUSE  = 3
  integer(c_int), parameter :: MODE_COLD   = 4
  integer(c_int), parameter :: MODE_ALLOC  = 5

  ! Terminal state codes
  integer(c_int), parameter :: TS_COMPLETE_OK         = 1
  integer(c_int), parameter :: TS_KRYLOV_EXHAUSTED    = 2
  integer(c_int), parameter :: TS_STEP_LIMIT_EXCEEDED = 3
  integer(c_int), parameter :: TS_STAGNATION          = 4
  integer(c_int), parameter :: TS_ACCURACY_REJECTED   = 5
  integer(c_int), parameter :: TS_TIMEOUT_INCOMPLETE  = 6

  ! MOL reaction kinds
  integer(c_int), parameter :: MOL_NONE       = 0
  integer(c_int), parameter :: MOL_LIN_FORCED = 1
  integer(c_int), parameter :: MOL_ALLEN_CAHN = 2
  integer(c_int), parameter :: MOL_GRAY_SCOTT = 3
  integer(c_int), parameter :: MOL_SPHERE_LIN = 4

  integer(c_int), parameter :: REQ_MAGIC = 1448035397_c_int ! 0x564F4445 'VODE'
  integer(c_int), parameter :: RES_MAGIC = 1380274993_c_int ! 0x52455331 'RES1'
  integer(c_int), parameter :: PAR_MAGIC = 1346458161_c_int ! 0x50415231 'PAR1'

  double precision, parameter :: PI_D = 3.1415926535897932384626433832795d0

  type :: ProblemCtx
    integer(c_int) :: case_kind = 0
    integer(c_int) :: arm_code = 0
    integer(c_int) :: mode_code = 0
    integer(c_int) :: n = 0
    integer(c_int) :: nx = 0
    integer(c_int) :: ny = 0
    integer(c_int) :: ml = -1
    integer(c_int) :: mu = -1
    integer(c_int) :: n_eval = 0
    integer(c_int) :: warmups = 0
    integer(c_int) :: repeats = 1
    integer(c_int) :: reuse_count = 0
    integer(c_int) :: mol_reac_kind = 0
    integer(c_int) :: has_forcing = 0
    integer(c_int64_t) :: nnz = 0

    real(c_double) :: t0 = 0.0d0
    real(c_double) :: t1 = 1.0d0
    real(c_double) :: rtol = 1.0d-6
    real(c_double) :: atol = 1.0d-8
    real(c_double) :: wall_cap = 15.0d0
    real(c_double) :: probe_t = 0.0d0
    real(c_double) :: params(16) = 0.0d0

    ! Derived problem properties
    integer :: npdes = 1
    logical :: autonomous = .true.
    logical :: has_mass = .false.
    logical :: mass_full = .false.
    logical :: rkc_const_j = .true.
    logical :: pirock_has_adv = .false.
    logical :: pirock_has_reac = .false.
    logical :: pirock_const_jac = .true.
    real(c_double) :: rho_diff = 1.0d0
    real(c_double) :: rho_adv = 0.0d0

    ! Arrays
    real(c_double), allocatable :: y0(:)
    real(c_double), allocatable :: t_eval(:)
    real(c_double), allocatable :: probe_y(:)
    real(c_double), allocatable :: probe_v(:)
    real(c_double), allocatable :: reuse_b_vals(:)

    ! Precomputed C1/C2 arrays
    real(c_double), allocatable :: c_dplus(:)
    real(c_double), allocatable :: c_dminus(:)
    real(c_double), allocatable :: c_adv(:)

    ! Exported Suite D CSC operator arrays (1-based)
    integer(c_int64_t), allocatable :: col_ptr(:)
    integer(c_int64_t), allocatable :: row_idx(:)
    real(c_double), allocatable :: vals(:)
    real(c_double), allocatable :: forcing(:)

    ! Wall-cap runtime state
    real(c_double) :: solve_start_s = 0.0d0
    logical :: wall_cap_hit = .false.
    integer(c_int64_t) :: guard_cnt = 0
  end type ProblemCtx

  type :: SolveResult
    integer(c_int) :: terminal_code = TS_STAGNATION
    integer(c_int) :: reached_t_end = 0
    integer(c_int) :: solver_flag = 0
    integer(c_int) :: dense_interpolant = 1
    integer(c_int) :: alloc_preload_ok = 0
    integer(c_int) :: alloc_pos_ctrl_ok = 0
    integer(c_int) :: reproducible_repeats = 1
    integer(c_int64_t) :: accepted_steps = 0
    integer(c_int64_t) :: rejected_steps = 0
    integer(c_int64_t) :: rhs_evals = 0
    integer(c_int64_t) :: jac_evals = 0
    integer(c_int64_t) :: jvp_evals = 0
    integer(c_int64_t) :: factorizations = 0
    integer(c_int64_t) :: linear_solves = 0
    integer(c_int64_t) :: linear_iters = 0
    integer(c_int64_t) :: output_clipped_steps = 0
    integer(c_int64_t) :: alloc_calls = -1
    integer(c_int64_t) :: alloc_bytes = -1
    integer(c_int64_t) :: extra_i1 = 0
    integer(c_int64_t) :: extra_i2 = 0
    integer(c_int64_t) :: extra_i3 = 0
    real(c_double) :: t_reached = 0.0d0
    real(c_double) :: attempt_wall_s = 0.0d0
    real(c_double) :: workspace_reuse_s = -1.0d0
    real(c_double) :: repeat_max_diff = 0.0d0
    real(c_double), allocatable :: warmup_times(:)
    real(c_double), allocatable :: timed_times(:)
    real(c_double), allocatable :: states(:,:)
  end type SolveResult

  interface
    real(c_double) function c_monotonic_sec() bind(C, name='c_monotonic_sec')
      import :: c_double
    end function c_monotonic_sec
    integer(c_int) function c_alloc_counter_init() bind(C, name='c_alloc_counter_init')
      import :: c_int
    end function c_alloc_counter_init
    subroutine c_alloc_counter_start() bind(C, name='c_alloc_counter_start')
    end subroutine c_alloc_counter_start
    subroutine c_alloc_counter_stop(calls_out, bytes_out) bind(C, name='c_alloc_counter_stop')
      import :: c_int64_t
      integer(c_int64_t), intent(out) :: calls_out, bytes_out
    end subroutine c_alloc_counter_stop
    subroutine c_alloc_positive_control(calls_out, bytes_out) bind(C, name='c_alloc_positive_control')
      import :: c_int64_t
      integer(c_int64_t), intent(out) :: calls_out, bytes_out
    end subroutine c_alloc_positive_control
    integer(c_int) function c_run_guarded_trampoline(fn) bind(C, name='c_run_guarded_trampoline')
      import :: c_int, c_funptr
      type(c_funptr), value :: fn
    end function c_run_guarded_trampoline
    subroutine c_abort_guarded(code) bind(C, name='c_abort_guarded')
      import :: c_int
      integer(c_int), value :: code
    end subroutine c_abort_guarded
  end interface

contains

  logical function all_finite(v, n)
    integer, intent(in) :: n
    real(c_double), intent(in) :: v(n)
    integer :: i
    all_finite = .true.
    do i = 1, n
      if (.not. ieee_is_finite(v(i))) then
        all_finite = .false.
        return
      end if
    end do
  end function all_finite

  logical function clock_matches(a, b, span)
    real(c_double), intent(in) :: a, b, span
    real(c_double) :: scale
    scale = max(1.0d0, abs(b), abs(span))
    clock_matches = ieee_is_finite(a) .and. abs(a - b) <= 1.0d-11 * scale
  end function clock_matches

  subroutine check_wall_guard(ctx)
    type(ProblemCtx), intent(inout) :: ctx
    if (ctx%wall_cap_hit) call c_abort_guarded(-20_c_int)
    ctx%guard_cnt = ctx%guard_cnt + 1_c_int64_t
    if (iand(ctx%guard_cnt, 63_c_int64_t) == 0_c_int64_t .and. ctx%wall_cap > 0.0d0) then
      if (c_monotonic_sec() - ctx%solve_start_s > ctx%wall_cap) then
        ctx%wall_cap_hit = .true.
        call c_abort_guarded(-20_c_int)
      end if
    end if
  end subroutine check_wall_guard

  subroutine read_request_bin(path, ctx)
    character(len=*), intent(in) :: path
    type(ProblemCtx), intent(out) :: ctx
    integer :: u, i, ml_c, mu_c
    integer(c_int) :: magic
    integer(c_int64_t) :: k, r, j
    real(c_double) :: dx, dy, xi, rsum_max, csum_max, csum
    real(c_double), allocatable :: rsums(:)

    open(newunit=u, file=trim(path), access='stream', form='unformatted', status='old', action='read')
    read(u) magic
    if (magic /= REQ_MAGIC) then
      write(0, '(a,i0)') 'Invalid request magic: ', magic
      stop 2
    end if
    read(u) ctx%case_kind, ctx%arm_code, ctx%mode_code, ctx%n, ctx%nx, ctx%ny, &
            ctx%ml, ctx%mu, ctx%n_eval, ctx%warmups, ctx%repeats, ctx%reuse_count, &
            ctx%mol_reac_kind, ctx%has_forcing
    read(u) ctx%nnz
    read(u) ctx%t0, ctx%t1, ctx%rtol, ctx%atol, ctx%wall_cap, ctx%probe_t
    read(u) ctx%params

    allocate(ctx%y0(ctx%n), ctx%t_eval(ctx%n_eval), ctx%probe_y(ctx%n), ctx%probe_v(ctx%n))
    read(u) ctx%y0
    read(u) ctx%t_eval
    read(u) ctx%probe_y
    read(u) ctx%probe_v

    if (ctx%reuse_count > 0) then
      allocate(ctx%reuse_b_vals(ctx%reuse_count))
      read(u) ctx%reuse_b_vals
    end if

    if (ctx%case_kind == CID_MOL_CSC) then
      allocate(ctx%col_ptr(ctx%n + 1), ctx%row_idx(max(1_c_int64_t, ctx%nnz)), ctx%vals(max(1_c_int64_t, ctx%nnz)))
      read(u) ctx%col_ptr
      if (ctx%nnz > 0) then
        read(u) ctx%row_idx(1:ctx%nnz)
        read(u) ctx%vals(1:ctx%nnz)
      end if
      ! Convert 0-based CSC to 1-based Fortran indices
      ctx%col_ptr = ctx%col_ptr + 1_c_int64_t
      if (ctx%nnz > 0) ctx%row_idx(1:ctx%nnz) = ctx%row_idx(1:ctx%nnz) + 1_c_int64_t
      if (ctx%has_forcing == 1) then
        allocate(ctx%forcing(ctx%n))
        read(u) ctx%forcing
      end if
    end if
    close(u)

    ! Derive metadata and precompute static arrays
    ctx%npdes = 1
    ctx%autonomous = .true.
    ctx%has_mass = .false.
    ctx%mass_full = .false.
    ctx%rkc_const_j = .true.
    ctx%pirock_has_adv = .false.
    ctx%pirock_has_reac = .false.
    ctx%pirock_const_jac = .true.
    ctx%rho_diff = 1.0d0
    ctx%rho_adv = 0.0d0

    select case (ctx%case_kind)
      case (CID_B34_QUERY)
        dx = 1.0d0 / dble(ctx%n + 1)
        ctx%ml = 1; ctx%mu = 1
        ctx%rho_diff = 4.0d0 * ctx%params(1) / (dx * dx)
        ctx%pirock_has_reac = .true.

      case (CID_C12_IMEX6)
        dx = 1.0d0 / dble(ctx%n + 1)
        ctx%ml = 1; ctx%mu = 1
        allocate(ctx%c_dplus(ctx%n), ctx%c_dminus(ctx%n), ctx%c_adv(ctx%n))
        do i = 1, ctx%n
          xi = dble(i) * dx
          ctx%c_dplus(i)  = ctx%params(1) + ctx%params(2) * (sin(PI_D * (xi + 0.5d0 * dx))**2)
          ctx%c_dminus(i) = ctx%params(1) + ctx%params(2) * (sin(PI_D * (xi - 0.5d0 * dx))**2)
          ctx%c_adv(i)    = ctx%params(3) * cos(2.0d0 * PI_D * xi)
        end do
        ctx%rho_diff = 4.0d0 * (ctx%params(1) + ctx%params(2)) / (dx * dx)
        ctx%rho_adv  = abs(ctx%params(3)) / dx
        ctx%pirock_has_adv = .true.
        ctx%pirock_has_reac = .true.

      case (CID_C3_BURGERS)
        dx = 2.0d0 * PI_D / dble(ctx%n)
        ctx%rho_diff = 4.0d0 * ctx%params(1) / (dx * dx)
        ctx%rho_adv  = 1.0d0 / dx
        ctx%rkc_const_j = .false.
        ctx%pirock_has_adv = .true.
        ctx%pirock_has_reac = .true.
        ctx%pirock_const_jac = .false.

      case (CID_C456_BRUSS2D)
        ctx%npdes = 2
        ctx%ml = 2 * ctx%nx
        ctx%mu = 2 * ctx%nx
        dx = 1.0d0 / dble(ctx%nx)
        dy = 1.0d0 / dble(ctx%ny)
        ctx%rho_diff = 4.0d0 * ctx%params(3) * (1.0d0 / (dx * dx) + 1.0d0 / (dy * dy))
        ctx%pirock_has_reac = .true.

      case (CID_D6_FISHER)
        dx = 1.0d0 / dble(ctx%n + 1)
        ctx%ml = 1; ctx%mu = 1
        ctx%rho_diff = 4.0d0 / (dx * dx)
        ctx%pirock_has_reac = .true.

      case (CID_D7_ADR2D)
        dx = 1.0d0 / dble(ctx%nx + 1)
        dy = 1.0d0 / dble(ctx%ny + 1)
        ctx%ml = ctx%nx; ctx%mu = ctx%nx
        ctx%rho_diff = 4.0d0 * (ctx%params(1) / (dx * dx) + ctx%params(2) / (dy * dy))
        ctx%rho_adv  = abs(ctx%params(3)) / dx + abs(ctx%params(4)) / dy
        ctx%pirock_has_adv = .true.
        ctx%pirock_has_reac = .true.

      case (CID_E1_ROB_DAE)
        ctx%has_mass = .true.
        ctx%mass_full = .false.

      case (CID_E2_AKZO_DAE)
        ctx%has_mass = .true.
        ctx%mass_full = .false.

      case (CID_E3_TRANS_DAE)
        ctx%autonomous = .false.
        ctx%has_mass = .true.
        ctx%mass_full = .true.

      case (CID_MOL_CSC)
        if (ctx%mol_reac_kind == MOL_GRAY_SCOTT) then
          ctx%npdes = 2
          ctx%pirock_has_reac = .true.
        else if (ctx%mol_reac_kind == MOL_ALLEN_CAHN) then
          ctx%npdes = 1
          ctx%pirock_has_reac = .true.
        else
          ctx%npdes = 1
          ctx%pirock_has_reac = .false.
        end if
        ! Compute exact bandwidth and rigorous Gershgorin spectral radius bound
        ml_c = 0; mu_c = 0
        allocate(rsums(ctx%n))
        rsums = 0.0d0
        csum_max = 0.0d0
        do j = 1_c_int64_t, int(ctx%n, c_int64_t)
          csum = 0.0d0
          do k = ctx%col_ptr(j), ctx%col_ptr(j + 1) - 1_c_int64_t
            r = ctx%row_idx(k)
            if (int(r - j) > ml_c) ml_c = int(r - j)
            if (int(j - r) > mu_c) mu_c = int(j - r)
            rsums(r) = rsums(r) + abs(ctx%vals(k))
            csum = csum + abs(ctx%vals(k))
          end do
          if (csum > csum_max) csum_max = csum
        end do
        if (ctx%mol_reac_kind == MOL_GRAY_SCOTT) then
          if (ml_c < 1) ml_c = 1
          if (mu_c < 1) mu_c = 1
        end if
        ctx%ml = ml_c
        ctx%mu = mu_c
        rsum_max = maxval(rsums)
        ctx%rho_diff = max(1.0d0, min(rsum_max, csum_max))
        deallocate(rsums)
    end select
  end subroutine read_request_bin

  subroutine write_result_bin(path, n, n_eval, res)
    character(len=*), intent(in) :: path
    integer(c_int), intent(in) :: n, n_eval
    type(SolveResult), intent(in) :: res
    integer :: u
    integer(c_int) :: nw, nt

    nw = 0; if (allocated(res%warmup_times)) nw = size(res%warmup_times)
    nt = 0; if (allocated(res%timed_times))  nt = size(res%timed_times)

    open(newunit=u, file=trim(path), access='stream', form='unformatted', status='replace', action='write')
    write(u) RES_MAGIC
    write(u) res%terminal_code, res%reached_t_end, res%solver_flag, n, n_eval, nw, nt, &
             res%dense_interpolant, res%alloc_preload_ok, res%alloc_pos_ctrl_ok, res%reproducible_repeats
    write(u) res%accepted_steps, res%rejected_steps, res%rhs_evals, res%jac_evals, &
             res%jvp_evals, res%factorizations, res%linear_solves, res%linear_iters, &
             res%output_clipped_steps, res%alloc_calls, res%alloc_bytes, &
             res%extra_i1, res%extra_i2, res%extra_i3
    write(u) res%t_reached, res%attempt_wall_s, res%workspace_reuse_s, res%repeat_max_diff
    if (nw > 0) write(u) res%warmup_times(1:nw)
    if (nt > 0) write(u) res%timed_times(1:nt)
    write(u) res%states(1:n, 1:n_eval)
    close(u)
  end subroutine write_result_bin

  ! ==========================================================================
  ! CSC Sparse Matrix-Vector Multiply: z = L * y
  ! ==========================================================================
  subroutine apply_mol_L(ctx, y, z)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double), intent(out) :: z(ctx%n)
    integer(c_int64_t) :: j, k
    real(c_double) :: yj
    z = 0.0d0
    do j = 1_c_int64_t, int(ctx%n, c_int64_t)
      yj = y(j)
      if (yj /= 0.0d0) then
        do k = ctx%col_ptr(j), ctx%col_ptr(j + 1) - 1_c_int64_t
          z(ctx%row_idx(k)) = z(ctx%row_idx(k)) + ctx%vals(k) * yj
        end do
      end if
    end do
  end subroutine apply_mol_L

  ! ==========================================================================
  ! Full Right-Hand Side f(t, y) for ALL Suites A..E
  ! ==========================================================================
  subroutine eval_rhs(ctx, t, y, f)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double), intent(out) :: f(ctx%n)

    integer :: i, ix, iy, nx, ny, p, p_xm, p_xp, p_ym, p_yp, iu, iv, im, ip, n, xm, xp, ym, yp
    real(c_double) :: s, w, q, mu_v, a_c, b_c, c_c, m_c
    real(c_double) :: z, wd, inv_w2, amp, g1, g2, g3, sig, kick, wk
    real(c_double) :: di, shear, om, cub, lam
    real(c_double) :: dx, dy, inv_dx2, inv_dy2, inv_2dx, inv_2dy, uL, uR, uD, uU, diff, react, thresh, nu
    real(c_double) :: u, v, lap_u, lap_v, alpha, feed, kill
    real(c_double) :: r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13
    real(c_double) :: r14, r15, r16, r17, r18, r19, r20, r21, r22, r23, r24, r25
    real(c_double) :: sq, fin, ub, uf, alp, bet, r0, rk, ue, g_1, g_2, zeta

    n = ctx%n
    select case (ctx%case_kind)
      case (CID_A1_ROBERTSON)
        f(1) = -0.04d0 * y(1) + 1.0d4 * y(2) * y(3)
        f(2) =  0.04d0 * y(1) - 1.0d4 * y(2) * y(3) - 3.0d7 * y(2) * y(2)
        f(3) =  3.0d7 * y(2) * y(2)

      case (CID_A2_HIRES)
        f(1) = -1.71d0 * y(1) + 0.43d0 * y(2) + 8.32d0 * y(3) + 0.0007d0
        f(2) =  1.71d0 * y(1) - 8.75d0 * y(2)
        f(3) = -10.03d0 * y(3) + 0.43d0 * y(4) + 0.035d0 * y(5)
        f(4) =  8.32d0 * y(2) + 1.71d0 * y(3) - 1.12d0 * y(4)
        f(5) = -1.745d0 * y(5) + 0.43d0 * y(6) + 0.43d0 * y(7)
        f(6) = -280.0d0 * y(6) * y(8) + 0.69d0 * y(4) + 1.71d0 * y(5) - 0.43d0 * y(6) + 0.69d0 * y(7)
        f(7) =  280.0d0 * y(6) * y(8) - 1.81d0 * y(7)
        f(8) = -280.0d0 * y(6) * y(8) + 1.81d0 * y(7)

      case (CID_A3_OREGON)
        s = 77.27d0; w = 0.161d0; q = 8.375d-6
        f(1) = s * (y(2) - y(1) * y(2) + y(1) - q * y(1) * y(1))
        f(2) = (-y(2) - y(1) * y(2) + y(3)) / s
        f(3) = w * (y(1) - y(3))

      case (CID_VDP)
        mu_v = ctx%params(1)
        f(1) = y(2)
        f(2) = mu_v * (1.0d0 - y(1) * y(1)) * y(2) - y(1)

      case (CID_A7_POLLUT)
        r1  = 0.350d0   * y(1)
        r2  = 0.266d2   * y(2) * y(4)
        r3  = 0.123d5   * y(5) * y(2)
        r4  = 0.860d-3  * y(7)
        r5  = 0.820d-3  * y(7)
        r6  = 0.150d5   * y(7) * y(6)
        r7  = 0.130d-3  * y(9)
        r8  = 0.240d5   * y(9) * y(6)
        r9  = 0.165d5   * y(11) * y(2)
        r10 = 0.900d4   * y(11) * y(1)
        r11 = 0.220d-1  * y(13)
        r12 = 0.120d5   * y(10) * y(2)
        r13 = 0.188d1   * y(14)
        r14 = 0.163d5   * y(1) * y(6)
        r15 = 0.480d7   * y(3)
        r16 = 0.350d-3  * y(4)
        r17 = 0.175d-1  * y(4)
        r18 = 0.100d9   * y(16)
        r19 = 0.444d12  * y(16)
        r20 = 0.124d4   * y(17) * y(6)
        r21 = 0.210d1   * y(19)
        r22 = 0.578d1   * y(19)
        r23 = 0.474d-1  * y(1) * y(4)
        r24 = 0.178d4   * y(19) * y(1)
        r25 = 0.312d1   * y(20)

        f(1)  = -(r1 + r10 + r14 + r23 + r24) + (r2 + r3 + r9 + r11 + r12 + r22 + r25)
        f(2)  = -(r2 + r3 + r9 + r12) + (r1 + r21)
        f(3)  = -r15 + (r1 + r17 + r19 + r22)
        f(4)  = -(r2 + r16 + r17 + r23) + r15
        f(5)  = -r3 + 2.0d0 * r4 + r6 + r7 + r13 + r20
        f(6)  = -(r6 + r8 + r14 + r20) + (r3 + 2.0d0 * r18)
        f(7)  = -(r4 + r5 + r6) + r13
        f(8)  = r4 + r5 + r6 + r7
        f(9)  = -(r7 + r8)
        f(10) = -r12 + r7 + r9
        f(11) = -(r9 + r10) + r8 + r11
        f(12) = r9
        f(13) = -r11 + r10
        f(14) = -r13 + r12
        f(15) = r14
        f(16) = -(r18 + r19) + r16
        f(17) = -r20
        f(18) = r20
        f(19) = -(r21 + r22 + r24) + r23 + r25
        f(20) = -r25 + r24

      case (CID_A8_E5)
        a_c = 7.89d-10; b_c = 1.1d7; c_c = 1.13d3; m_c = 1.0d6
        f(1) = -a_c * y(1) - b_c * y(1) * y(3)
        f(2) =  a_c * y(1) - m_c * c_c * y(2) * y(3)
        f(3) =  a_c * y(1) - b_c * y(1) * y(3) - m_c * c_c * y(2) * y(3) + c_c * y(4)
        f(4) =  b_c * y(1) * y(3) - c_c * y(4)

      case (CID_A9_BURST)
        amp = ctx%params(1); wd = ctx%params(2)
        kick = ctx%params(6); wk = ctx%params(7)
        inv_w2 = 1.0d0 / (wd * wd)
        z = y(3)
        g1 = exp(-((z - ctx%params(3))**2) * inv_w2)
        g2 = exp(-((z - ctx%params(4))**2) * inv_w2)
        g3 = exp(-((z - ctx%params(5))**2) * inv_w2)
        sig = 1.0d0 + amp * (g1 + g2 + g3)
        f(1) = y(2)
        f(2) = -y(1) - sig * (y(2) - cos(z)) - sin(z) + kick * sin(wk * z)
        f(3) = 1.0d0

      case (CID_A10_KREISS)
        shear = ctx%params(1); om = ctx%params(2); cub = ctx%params(3)
        do i = 1, n
          di = -0.5d0 - 3.0d0 * ((dble(i - 1) / 15.0d0)**2)
          f(i) = di * y(i) - cub * (y(i)**3)
          if (i < n) f(i) = f(i) + shear * y(i + 1)
          if (mod(i - 1, 2) == 0) then
            f(i) = f(i) + om * y(i + 1)
          else
            f(i) = f(i) - om * y(i - 1)
          end if
        end do

      case (CID_B1_PROTHERO)
        lam = ctx%params(1)
        f(1) = lam * (y(1) - cos(y(2))) - sin(y(2))
        f(2) = 1.0d0

      case (CID_B34_QUERY)
        diff = ctx%params(1); react = ctx%params(2)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          f(i) = diff * inv_dx2 * (uL - 2.0d0 * y(i) + uR) + react * y(i) * (1.0d0 - y(i))
        end do

      case (CID_C12_IMEX6)
        react = ctx%params(4); thresh = ctx%params(5)
        dx = 1.0d0 / dble(n + 1)
        inv_dx2 = 1.0d0 / (dx * dx)
        inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          f(i) = (ctx%c_dplus(i) * (uR - y(i)) - ctx%c_dminus(i) * (y(i) - uL)) * inv_dx2 &
               - ctx%c_adv(i) * (uR - uL) * inv_2dx &
               + react * y(i) * (1.0d0 - y(i)) * (y(i) - thresh)
        end do

      case (CID_C3_BURGERS)
        nu = ctx%params(1); react = ctx%params(2)
        dx = 2.0d0 * PI_D / dble(n)
        inv_dx2 = 1.0d0 / (dx * dx)
        inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          im = i - 1; if (im == 0) im = n
          ip = i + 1; if (ip > n) ip = 1
          f(i) = nu * (y(im) - 2.0d0 * y(i) + y(ip)) * inv_dx2 &
               - y(i) * (y(ip) - y(im)) * inv_2dx &
               + react * y(i) * (1.0d0 - y(i))
        end do

      case (CID_C456_BRUSS2D)
        nx = ctx%nx; ny = ctx%ny
        a_c = ctx%params(1); b_c = ctx%params(2); alpha = ctx%params(3)
        dx = 1.0d0 / dble(nx); dy = 1.0d0 / dble(ny)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy * dy)
        do iy = 0, ny - 1
          ym = max(iy - 1, 0); yp = min(iy + 1, ny - 1)
          do ix = 0, nx - 1
            xm = max(ix - 1, 0); xp = min(ix + 1, nx - 1)
            p    = iy * nx + ix
            p_xm = iy * nx + xm
            p_xp = iy * nx + xp
            p_ym = ym * nx + ix
            p_yp = yp * nx + ix
            iu = 2 * p + 1; iv = 2 * p + 2
            u = y(iu); v = y(iv)
            lap_u = (y(2*p_xm+1) - 2.0d0*u + y(2*p_xp+1)) * inv_dx2 &
                  + (y(2*p_ym+1) - 2.0d0*u + y(2*p_yp+1)) * inv_dy2
            lap_v = (y(2*p_xm+2) - 2.0d0*v + y(2*p_xp+2)) * inv_dx2 &
                  + (y(2*p_ym+2) - 2.0d0*v + y(2*p_yp+2)) * inv_dy2
            f(iu) = alpha * lap_u + a_c + u * u * v - (b_c + 1.0d0) * u
            f(iv) = alpha * lap_v + b_c * u - u * u * v
          end do
        end do

      case (CID_D6_FISHER)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          f(i) = (uL - 2.0d0 * y(i) + uR) * inv_dx2 + y(i) * (1.0d0 - y(i))
        end do

      case (CID_D7_ADR2D)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx + 1); dy = 1.0d0 / dble(ny + 1)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy * dy)
        inv_2dx = 1.0d0 / (2.0d0 * dx); inv_2dy = 1.0d0 / (2.0d0 * dy)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix + 1
            if (ix > 0) then; uL = y(p - 1); else; uL = 0.0d0; end if
            if (ix < nx - 1) then; uR = y(p + 1); else; uR = 0.0d0; end if
            if (iy > 0) then; uD = y(p - nx); else; uD = 0.0d0; end if
            if (iy < ny - 1) then; uU = y(p + nx); else; uU = 0.0d0; end if
            f(p) = ctx%params(1) * (uL - 2.0d0 * y(p) + uR) * inv_dx2 &
                 + ctx%params(2) * (uD - 2.0d0 * y(p) + uU) * inv_dy2 &
                 - ctx%params(3) * (uR - uL) * inv_2dx &
                 - ctx%params(4) * (uU - uD) * inv_2dy &
                 + ctx%params(5) * y(p) * (1.0d0 - y(p))
          end do
        end do

      case (CID_E1_ROB_DAE)
        f(1) = -0.04d0 * y(1) + 1.0d4 * y(2) * y(3)
        f(2) =  0.04d0 * y(1) - 1.0d4 * y(2) * y(3) - 3.0d7 * y(2) * y(2)
        f(3) =  y(1) + y(2) + y(3) - 1.0d0

      case (CID_E2_AKZO_DAE)
        sq = sqrt(max(y(2), 0.0d0))
        r1 = 18.7d0 * (y(1)**4) * sq
        r2 = 0.58d0 * y(3) * y(4)
        r3 = (0.58d0 / 34.4d0) * y(1) * y(5)
        r4 = 0.09d0 * y(1) * y(4) * y(4)
        r5 = 0.42d0 * y(6) * y(6) * sq
        fin = 3.3d0 * (0.9d0 / 737.0d0 - y(2))
        f(1) = -2.0d0 * r1 + r2 - r3 - r4
        f(2) = -0.5d0 * r1 - r4 - 0.5d0 * r5 + fin
        f(3) =  r1 - r2 + r3
        f(4) = -r2 + r3 - 2.0d0 * r4
        f(5) =  r2 - r3 + r5
        f(6) =  115.83d0 * y(1) * y(4) - y(6)

      case (CID_E3_TRANS_DAE)
        ub = 6.0d0; uf = 0.026d0; alp = 0.99d0; bet = 1.0d-6; r0 = 1000.0d0; rk = 9000.0d0
        ue = 0.1d0 * sin(200.0d0 * PI_D * t)
        g_1 = bet * (exp((y(2) - y(3)) / uf) - 1.0d0)
        g_2 = bet * (exp((y(5) - y(6)) / uf) - 1.0d0)
        f(1) = (y(1) - ue) / r0
        f(2) = y(2) / rk + (y(2) - ub) / rk + (1.0d0 - alp) * g_1
        f(3) = y(3) / rk - g_1
        f(4) = (y(4) - ub) / rk + alp * g_1
        f(5) = y(5) / rk + (y(5) - ub) / rk + (1.0d0 - alp) * g_2
        f(6) = y(6) / rk - g_2
        f(7) = (y(7) - ub) / rk + alp * g_2
        f(8) = y(8) / rk

      case (CID_E4_OSC_EVT)
        om = ctx%params(1); zeta = ctx%params(2)
        f(1) = y(2)
        f(2) = -om * om * y(1) - 2.0d0 * zeta * om * y(2)

      case (CID_E5_GRAZING)
        om = ctx%params(1)
        f(1) = y(2)
        f(2) = -om * om * y(1)

      case (CID_MOL_CSC)
        call apply_mol_L(ctx, y, f)
        if (ctx%mol_reac_kind == MOL_LIN_FORCED) then
          if (ctx%has_forcing == 1) f = f + ctx%forcing
        else if (ctx%mol_reac_kind == MOL_ALLEN_CAHN) then
          do i = 1, n
            f(i) = f(i) + y(i) - y(i) * y(i) * y(i)
          end do
        else if (ctx%mol_reac_kind == MOL_GRAY_SCOTT) then
          feed = ctx%params(1); kill = ctx%params(2)
          do i = 1, n, 2
            u = y(i); v = y(i + 1)
            f(i)     = f(i)     - u * v * v + feed * (1.0d0 - u)
            f(i + 1) = f(i + 1) + u * v * v - (feed + kill) * v
          end do
        end if

      case default
        f = 0.0d0
    end select
  end subroutine eval_rhs

  ! ==========================================================================
  ! Exact Analytic Dense Jacobian: PD(i, j) = df_i / dy_j
  ! ==========================================================================
  subroutine eval_jac_dense(ctx, t, y, pd, ld)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in) :: y(ctx%n)
    integer, intent(in) :: ld
    real(c_double), intent(out) :: pd(ld, ctx%n)

    integer :: i, j, ix, iy, nx, ny, p, p_xm, p_xp, p_ym, p_yp, iu, iv, im, ip, n
    integer(c_int64_t) :: jj, kk, rr
    real(c_double) :: s, w, q, mu_v, a_c, b_c, c_c, m_c
    real(c_double) :: z, wd, inv_w2, amp, g1, g2, g3, sig, dsig, kick, wk
    real(c_double) :: di, shear, om, cub, lam
    real(c_double) :: dx, dy, inv_dx2, inv_dy2, inv_2dx, inv_2dy, diff, react, thresh, nu
    real(c_double) :: u, v, alpha, diag_d, feed, kill
    real(c_double) :: sq_j, dr1_1, dr1_2, dr2_3, dr2_4, dr3_1, dr3_5, dr4_1, dr4_4, dr5_2, dr5_6
    real(c_double) :: uf, alp, bet, r0, rk, dg1, dg2, zeta
    real(c_double) :: k1,k2,k3,k4,k5,k6,k7,k8,k9,k10,k11,k12,k13
    real(c_double) :: k14,k15,k16,k17,k18,k19,k20,k21,k22,k23,k24,k25

    n = ctx%n
    pd(1:n, 1:n) = 0.0d0

    select case (ctx%case_kind)
      case (CID_A1_ROBERTSON)
        pd(1,1) = -0.04d0
        pd(1,2) =  1.0d4 * y(3)
        pd(1,3) =  1.0d4 * y(2)
        pd(2,1) =  0.04d0
        pd(2,2) = -1.0d4 * y(3) - 6.0d7 * y(2)
        pd(2,3) = -1.0d4 * y(2)
        pd(3,2) =  6.0d7 * y(2)

      case (CID_A2_HIRES)
        pd(1,1) = -1.71d0;  pd(1,2) = 0.43d0; pd(1,3) = 8.32d0
        pd(2,1) =  1.71d0;  pd(2,2) = -8.75d0
        pd(3,3) = -10.03d0; pd(3,4) = 0.43d0; pd(3,5) = 0.035d0
        pd(4,2) =  8.32d0;  pd(4,3) = 1.71d0; pd(4,4) = -1.12d0
        pd(5,5) = -1.745d0; pd(5,6) = 0.43d0; pd(5,7) = 0.43d0
        pd(6,4) =  0.69d0;  pd(6,5) = 1.71d0; pd(6,6) = -280.0d0 * y(8) - 0.43d0
        pd(6,7) =  0.69d0;  pd(6,8) = -280.0d0 * y(6)
        pd(7,6) =  280.0d0 * y(8); pd(7,7) = -1.81d0; pd(7,8) = 280.0d0 * y(6)
        pd(8,6) = -280.0d0 * y(8); pd(8,7) =  1.81d0; pd(8,8) = -280.0d0 * y(6)

      case (CID_A3_OREGON)
        s = 77.27d0; w = 0.161d0; q = 8.375d-6
        pd(1,1) = s * (-y(2) + 1.0d0 - 2.0d0 * q * y(1))
        pd(1,2) = s * (1.0d0 - y(1))
        pd(2,1) = -y(2) / s
        pd(2,2) = (-1.0d0 - y(1)) / s
        pd(2,3) =  1.0d0 / s
        pd(3,1) =  w
        pd(3,3) = -w

      case (CID_VDP)
        mu_v = ctx%params(1)
        pd(1,2) = 1.0d0
        pd(2,1) = -2.0d0 * mu_v * y(1) * y(2) - 1.0d0
        pd(2,2) =  mu_v * (1.0d0 - y(1) * y(1))

      case (CID_A7_POLLUT)
        k1=0.350d0;   k2=0.266d2;  k3=0.123d5;  k4=0.860d-3; k5=0.820d-3
        k6=0.150d5;   k7=0.130d-3; k8=0.240d5;  k9=0.165d5;  k10=0.900d4
        k11=0.220d-1; k12=0.120d5; k13=0.188d1; k14=0.163d5; k15=0.480d7
        k16=0.350d-3; k17=0.175d-1;k18=0.100d9; k19=0.444d12;k20=0.124d4
        k21=0.210d1;  k22=0.578d1; k23=0.474d-1;k24=0.178d4; k25=0.312d1

        ! Row 1: -(r1+r10+r14+r23+r24) + (r2+r3+r9+r11+r12+r22+r25)
        pd(1,1)  = -k1 - k10*y(11) - k14*y(6) - k23*y(4) - k24*y(19)
        pd(1,2)  =  k2*y(4) + k3*y(5) + k9*y(11) + k12*y(10)
        pd(1,4)  =  k2*y(2) - k23*y(1)
        pd(1,5)  =  k3*y(2)
        pd(1,6)  = -k14*y(1)
        pd(1,10) =  k12*y(2)
        pd(1,11) = -k10*y(1) + k9*y(2)
        pd(1,13) =  k11
        pd(1,19) = -k24*y(1) + k22
        pd(1,20) =  k25

        ! Row 2: -(r2+r3+r9+r12) + (r1+r21)
        pd(2,1)  =  k1
        pd(2,2)  = -k2*y(4) - k3*y(5) - k9*y(11) - k12*y(10)
        pd(2,4)  = -k2*y(2)
        pd(2,5)  = -k3*y(2)
        pd(2,10) = -k12*y(2)
        pd(2,11) = -k9*y(2)
        pd(2,19) =  k21

        ! Row 3: -r15 + (r1+r17+r19+r22)
        pd(3,1)  =  k1
        pd(3,3)  = -k15
        pd(3,4)  =  k17
        pd(3,16) =  k19
        pd(3,19) =  k22

        ! Row 4: -(r2+r16+r17+r23) + r15
        pd(4,1)  = -k23*y(4)
        pd(4,2)  = -k2*y(4)
        pd(4,3)  =  k15
        pd(4,4)  = -k2*y(2) - k16 - k17 - k23*y(1)

        ! Row 5: -r3 + 2*r4 + r6 + r7 + r13 + r20
        pd(5,2)  = -k3*y(5)
        pd(5,5)  = -k3*y(2)
        pd(5,6)  =  k6*y(7) + k20*y(17)
        pd(5,7)  =  2.0d0*k4 + k6*y(6)
        pd(5,9)  =  k7
        pd(5,14) =  k13
        pd(5,17) =  k20*y(6)

        ! Row 6: -(r6+r8+r14+r20) + (r3+2*r18)
        pd(6,1)  = -k14*y(6)
        pd(6,2)  =  k3*y(5)
        pd(6,5)  =  k3*y(2)
        pd(6,6)  = -k6*y(7) - k8*y(9) - k14*y(1) - k20*y(17)
        pd(6,7)  = -k6*y(6)
        pd(6,9)  = -k8*y(6)
        pd(6,16) =  2.0d0*k18
        pd(6,17) = -k20*y(6)

        ! Row 7: -(r4+r5+r6) + r13
        pd(7,6)  = -k6*y(7)
        pd(7,7)  = -k4 - k5 - k6*y(6)
        pd(7,14) =  k13

        ! Row 8: r4 + r5 + r6 + r7
        pd(8,6)  =  k6*y(7)
        pd(8,7)  =  k4 + k5 + k6*y(6)
        pd(8,9)  =  k7

        ! Row 9: -(r7+r8)
        pd(9,6)  = -k8*y(9)
        pd(9,9)  = -k7 - k8*y(6)

        ! Row 10: -r12 + r7 + r9
        pd(10,2)  = -k12*y(10) + k9*y(11)
        pd(10,9)  =  k7
        pd(10,10) = -k12*y(2)
        pd(10,11) =  k9*y(2)

        ! Row 11: -(r9+r10) + r8 + r11
        pd(11,1)  = -k10*y(11)
        pd(11,2)  = -k9*y(11)
        pd(11,6)  =  k8*y(9)
        pd(11,9)  =  k8*y(6)
        pd(11,11) = -k9*y(2) - k10*y(1)
        pd(11,13) =  k11

        ! Row 12: r9
        pd(12,2)  =  k9*y(11)
        pd(12,11) =  k9*y(2)

        ! Row 13: -r11 + r10
        pd(13,1)  =  k10*y(11)
        pd(13,11) =  k10*y(1)
        pd(13,13) = -k11

        ! Row 14: -r13 + r12
        pd(14,2)  =  k12*y(10)
        pd(14,10) =  k12*y(2)
        pd(14,14) = -k13

        ! Row 15: r14
        pd(15,1)  =  k14*y(6)
        pd(15,6)  =  k14*y(1)

        ! Row 16: -(r18+r19) + r16
        pd(16,4)  =  k16
        pd(16,16) = -k18 - k19

        ! Row 17: -r20
        pd(17,6)  = -k20*y(17)
        pd(17,17) = -k20*y(6)

        ! Row 18: r20
        pd(18,6)  =  k20*y(17)
        pd(18,17) =  k20*y(6)

        ! Row 19: -(r21+r22+r24) + r23 + r25
        pd(19,1)  = -k24*y(19) + k23*y(4)
        pd(19,4)  =  k23*y(1)
        pd(19,19) = -k21 - k22 - k24*y(1)
        pd(19,20) =  k25

        ! Row 20: -r25 + r24
        pd(20,1)  =  k24*y(19)
        pd(20,19) =  k24*y(1)
        pd(20,20) = -k25

      case (CID_A8_E5)
        a_c = 7.89d-10; b_c = 1.1d7; c_c = 1.13d3; m_c = 1.0d6
        pd(1,1) = -a_c - b_c * y(3);                pd(1,3) = -b_c * y(1)
        pd(2,1) =  a_c;  pd(2,2) = -m_c * c_c * y(3); pd(2,3) = -m_c * c_c * y(2)
        pd(3,1) =  a_c - b_c * y(3); pd(3,2) = -m_c * c_c * y(3)
        pd(3,3) = -b_c * y(1) - m_c * c_c * y(2);   pd(3,4) = c_c
        pd(4,1) =  b_c * y(3); pd(4,3) = b_c * y(1); pd(4,4) = -c_c

      case (CID_A9_BURST)
        amp = ctx%params(1); wd = ctx%params(2)
        kick = ctx%params(6); wk = ctx%params(7)
        inv_w2 = 1.0d0 / (wd * wd)
        z = y(3)
        g1 = exp(-((z - ctx%params(3))**2) * inv_w2)
        g2 = exp(-((z - ctx%params(4))**2) * inv_w2)
        g3 = exp(-((z - ctx%params(5))**2) * inv_w2)
        sig = 1.0d0 + amp * (g1 + g2 + g3)
        dsig = amp * (-2.0d0 * inv_w2) * (g1 * (z - ctx%params(3)) &
             + g2 * (z - ctx%params(4)) + g3 * (z - ctx%params(5)))
        pd(1,2) = 1.0d0
        pd(2,1) = -1.0d0
        pd(2,2) = -sig
        pd(2,3) = -dsig * (y(2) - cos(z)) - sig * sin(z) - cos(z) + kick * wk * cos(wk * z)

      case (CID_A10_KREISS)
        shear = ctx%params(1); om = ctx%params(2); cub = ctx%params(3)
        do i = 1, n
          di = -0.5d0 - 3.0d0 * ((dble(i - 1) / 15.0d0)**2)
          pd(i, i) = di - 3.0d0 * cub * y(i) * y(i)
          if (i < n) pd(i, i + 1) = pd(i, i + 1) + shear
          if (mod(i - 1, 2) == 0) then
            pd(i, i + 1) = pd(i, i + 1) + om
          else
            pd(i, i - 1) = pd(i, i - 1) - om
          end if
        end do

      case (CID_B1_PROTHERO)
        lam = ctx%params(1)
        pd(1,1) = lam
        pd(1,2) = lam * sin(y(2)) - cos(y(2))

      case (CID_B34_QUERY)
        diff = ctx%params(1); react = ctx%params(2)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) pd(i, i - 1) = diff * inv_dx2
          pd(i, i) = -2.0d0 * diff * inv_dx2 + react * (1.0d0 - 2.0d0 * y(i))
          if (i < n) pd(i, i + 1) = diff * inv_dx2
        end do

      case (CID_C12_IMEX6)
        react = ctx%params(4); thresh = ctx%params(5)
        dx = 1.0d0 / dble(n + 1)
        inv_dx2 = 1.0d0 / (dx * dx)
        inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          if (i > 1) pd(i, i - 1) = ctx%c_dminus(i) * inv_dx2 + ctx%c_adv(i) * inv_2dx
          pd(i, i) = -(ctx%c_dplus(i) + ctx%c_dminus(i)) * inv_dx2 &
                   + react * (-3.0d0 * y(i) * y(i) + 2.0d0 * (1.0d0 + thresh) * y(i) - thresh)
          if (i < n) pd(i, i + 1) = ctx%c_dplus(i) * inv_dx2 - ctx%c_adv(i) * inv_2dx
        end do

      case (CID_C3_BURGERS)
        nu = ctx%params(1); react = ctx%params(2)
        dx = 2.0d0 * PI_D / dble(n)
        inv_dx2 = 1.0d0 / (dx * dx)
        inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          im = i - 1; if (im == 0) im = n
          ip = i + 1; if (ip > n) ip = 1
          pd(i, im) = nu * inv_dx2 + y(i) * inv_2dx
          pd(i, i)  = -2.0d0 * nu * inv_dx2 - (y(ip) - y(im)) * inv_2dx + react * (1.0d0 - 2.0d0 * y(i))
          pd(i, ip) = nu * inv_dx2 - y(i) * inv_2dx
        end do

      case (CID_C456_BRUSS2D)
        nx = ctx%nx; ny = ctx%ny
        b_c = ctx%params(2); alpha = ctx%params(3)
        dx = 1.0d0 / dble(nx); dy = 1.0d0 / dble(ny)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy * dy)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix
            iu = 2 * p + 1; iv = 2 * p + 2
            u = y(iu); v = y(iv)
            diag_d = 0.0d0
            if (ix > 0) then
              p_xm = p - 1
              pd(iu, 2*p_xm+1) = alpha * inv_dx2
              pd(iv, 2*p_xm+2) = alpha * inv_dx2
              diag_d = diag_d - alpha * inv_dx2
            end if
            if (ix < nx - 1) then
              p_xp = p + 1
              pd(iu, 2*p_xp+1) = alpha * inv_dx2
              pd(iv, 2*p_xp+2) = alpha * inv_dx2
              diag_d = diag_d - alpha * inv_dx2
            end if
            if (iy > 0) then
              p_ym = p - nx
              pd(iu, 2*p_ym+1) = alpha * inv_dy2
              pd(iv, 2*p_ym+2) = alpha * inv_dy2
              diag_d = diag_d - alpha * inv_dy2
            end if
            if (iy < ny - 1) then
              p_yp = p + nx
              pd(iu, 2*p_yp+1) = alpha * inv_dy2
              pd(iv, 2*p_yp+2) = alpha * inv_dy2
              diag_d = diag_d - alpha * inv_dy2
            end if
            pd(iu, iu) = diag_d + 2.0d0 * u * v - (b_c + 1.0d0)
            pd(iu, iv) = u * u
            pd(iv, iu) = b_c - 2.0d0 * u * v
            pd(iv, iv) = diag_d - u * u
          end do
        end do

      case (CID_D6_FISHER)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) pd(i, i - 1) = inv_dx2
          pd(i, i) = -2.0d0 * inv_dx2 + 1.0d0 - 2.0d0 * y(i)
          if (i < n) pd(i, i + 1) = inv_dx2
        end do

      case (CID_D7_ADR2D)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx + 1); dy = 1.0d0 / dble(ny + 1)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy * dy)
        inv_2dx = 1.0d0 / (2.0d0 * dx); inv_2dy = 1.0d0 / (2.0d0 * dy)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix + 1
            pd(p, p) = -2.0d0 * ctx%params(1) * inv_dx2 - 2.0d0 * ctx%params(2) * inv_dy2 &
                     + ctx%params(5) * (1.0d0 - 2.0d0 * y(p))
            if (ix > 0)      pd(p, p - 1)  = ctx%params(1) * inv_dx2 + ctx%params(3) * inv_2dx
            if (ix < nx - 1) pd(p, p + 1)  = ctx%params(1) * inv_dx2 - ctx%params(3) * inv_2dx
            if (iy > 0)      pd(p, p - nx) = ctx%params(2) * inv_dy2 + ctx%params(4) * inv_2dy
            if (iy < ny - 1) pd(p, p + nx) = ctx%params(2) * inv_dy2 - ctx%params(4) * inv_2dy
          end do
        end do

      case (CID_E1_ROB_DAE)
        pd(1,1) = -0.04d0; pd(1,2) =  1.0d4 * y(3); pd(1,3) =  1.0d4 * y(2)
        pd(2,1) =  0.04d0; pd(2,2) = -1.0d4 * y(3) - 6.0d7 * y(2); pd(2,3) = -1.0d4 * y(2)
        pd(3,1) =  1.0d0;  pd(3,2) =  1.0d0; pd(3,3) = 1.0d0

      case (CID_E2_AKZO_DAE)
        sq_j = sqrt(max(y(2), 1.0d-30))
        dr1_1 = 4.0d0 * 18.7d0 * (y(1)**3) * sq_j
        dr1_2 = 18.7d0 * (y(1)**4) * 0.5d0 / sq_j
        dr2_3 = 0.58d0 * y(4)
        dr2_4 = 0.58d0 * y(3)
        dr3_1 = (0.58d0 / 34.4d0) * y(5)
        dr3_5 = (0.58d0 / 34.4d0) * y(1)
        dr4_1 = 0.09d0 * y(4) * y(4)
        dr4_4 = 2.0d0 * 0.09d0 * y(1) * y(4)
        dr5_2 = 0.42d0 * y(6) * y(6) * 0.5d0 / sq_j
        dr5_6 = 2.0d0 * 0.42d0 * y(6) * sq_j

        pd(1,1) = -2.0d0 * dr1_1 - dr3_1 - dr4_1
        pd(1,2) = -2.0d0 * dr1_2
        pd(1,3) =  dr2_3
        pd(1,4) =  dr2_4 - dr4_4
        pd(1,5) = -dr3_5

        pd(2,1) = -0.5d0 * dr1_1 - dr4_1
        pd(2,2) = -0.5d0 * dr1_2 - 0.5d0 * dr5_2 - 3.3d0
        pd(2,4) = -dr4_4
        pd(2,6) = -0.5d0 * dr5_6

        pd(3,1) =  dr1_1 + dr3_1
        pd(3,2) =  dr1_2
        pd(3,3) = -dr2_3
        pd(3,4) = -dr2_4
        pd(3,5) =  dr3_5

        pd(4,1) =  dr3_1 - 2.0d0 * dr4_1
        pd(4,3) = -dr2_3
        pd(4,4) = -dr2_4 - 2.0d0 * dr4_4
        pd(4,5) =  dr3_5

        pd(5,1) = -dr3_1
        pd(5,2) =  dr5_2
        pd(5,3) =  dr2_3
        pd(5,4) =  dr2_4
        pd(5,5) = -dr3_5
        pd(5,6) =  dr5_6

        pd(6,1) =  115.83d0 * y(4)
        pd(6,4) =  115.83d0 * y(1)
        pd(6,6) = -1.0d0

      case (CID_E3_TRANS_DAE)
        uf = 0.026d0; alp = 0.99d0; bet = 1.0d-6; r0 = 1000.0d0; rk = 9000.0d0
        dg1 = (bet / uf) * exp((y(2) - y(3)) / uf)
        dg2 = (bet / uf) * exp((y(5) - y(6)) / uf)
        pd(1,1) =  1.0d0 / r0
        pd(2,2) =  2.0d0 / rk + (1.0d0 - alp) * dg1
        pd(2,3) = -(1.0d0 - alp) * dg1
        pd(3,2) = -dg1
        pd(3,3) =  1.0d0 / rk + dg1
        pd(4,2) =  alp * dg1
        pd(4,3) = -alp * dg1
        pd(4,4) =  1.0d0 / rk
        pd(5,5) =  2.0d0 / rk + (1.0d0 - alp) * dg2
        pd(5,6) = -(1.0d0 - alp) * dg2
        pd(6,5) = -dg2
        pd(6,6) =  1.0d0 / rk + dg2
        pd(7,5) =  alp * dg2
        pd(7,6) = -alp * dg2
        pd(7,7) =  1.0d0 / rk
        pd(8,8) =  1.0d0 / rk

      case (CID_E4_OSC_EVT)
        om = ctx%params(1); zeta = ctx%params(2)
        pd(1,2) =  1.0d0
        pd(2,1) = -om * om
        pd(2,2) = -2.0d0 * zeta * om

      case (CID_E5_GRAZING)
        om = ctx%params(1)
        pd(1,2) =  1.0d0
        pd(2,1) = -om * om

      case (CID_MOL_CSC)
        do jj = 1_c_int64_t, int(n, c_int64_t)
          do kk = ctx%col_ptr(jj), ctx%col_ptr(jj + 1) - 1_c_int64_t
            rr = ctx%row_idx(kk)
            pd(int(rr), int(jj)) = pd(int(rr), int(jj)) + ctx%vals(kk)
          end do
        end do
        if (ctx%mol_reac_kind == MOL_ALLEN_CAHN) then
          do i = 1, n
            pd(i, i) = pd(i, i) + 1.0d0 - 3.0d0 * y(i) * y(i)
          end do
        else if (ctx%mol_reac_kind == MOL_GRAY_SCOTT) then
          feed = ctx%params(1); kill = ctx%params(2)
          do i = 1, n, 2
            u = y(i); v = y(i + 1)
            pd(i,     i)     = pd(i,     i)     - v * v - feed
            pd(i,     i + 1) = pd(i,     i + 1) - 2.0d0 * u * v
            pd(i + 1, i)     = pd(i + 1, i)     + v * v
            pd(i + 1, i + 1) = pd(i + 1, i + 1) + 2.0d0 * u * v - (feed + kill)
          end do
        end if
    end select
  end subroutine eval_jac_dense

  ! ==========================================================================
  ! Exact Analytic Banded Jacobian: PD(i - j + mu + 1, j) = df_i / dy_j
  ! IMPORTANT: Only zeros rows 1 .. ml + mu + 1 so DVODE WM(ML3) bounds are
  ! strictly respected!
  ! ==========================================================================
  subroutine eval_jac_band(ctx, t, y, ml, mu, pd, ld)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in) :: y(ctx%n)
    integer, intent(in) :: ml, mu, ld
    real(c_double), intent(out) :: pd(ld, ctx%n)

    integer :: i, ix, iy, nx, ny, p, p_xm, p_xp, p_ym, p_yp, iu, iv, n, mband, diag_row
    integer(c_int64_t) :: jj, kk, rr
    integer :: r_idx
    real(c_double) :: dx, dy, inv_dx2, inv_dy2, inv_2dx, inv_2dy
    real(c_double) :: diff, react, thresh, b_c, alpha, u, v, diag_d, feed, kill

    n = ctx%n
    mband = ml + mu + 1
    diag_row = mu + 1
    pd(1:mband, 1:n) = 0.0d0

    select case (ctx%case_kind)
      case (CID_B34_QUERY)
        diff = ctx%params(1); react = ctx%params(2)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) pd(diag_row + 1, i - 1) = diff * inv_dx2
          pd(diag_row, i) = -2.0d0 * diff * inv_dx2 + react * (1.0d0 - 2.0d0 * y(i))
          if (i < n) pd(diag_row - 1, i + 1) = diff * inv_dx2
        end do

      case (CID_C12_IMEX6)
        react = ctx%params(4); thresh = ctx%params(5)
        dx = 1.0d0 / dble(n + 1)
        inv_dx2 = 1.0d0 / (dx * dx)
        inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          if (i > 1) pd(diag_row + 1, i - 1) = ctx%c_dminus(i) * inv_dx2 + ctx%c_adv(i) * inv_2dx
          pd(diag_row, i) = -(ctx%c_dplus(i) + ctx%c_dminus(i)) * inv_dx2 &
                          + react * (-3.0d0 * y(i) * y(i) + 2.0d0 * (1.0d0 + thresh) * y(i) - thresh)
          if (i < n) pd(diag_row - 1, i + 1) = ctx%c_dplus(i) * inv_dx2 - ctx%c_adv(i) * inv_2dx
        end do

      case (CID_C456_BRUSS2D)
        nx = ctx%nx; ny = ctx%ny
        b_c = ctx%params(2); alpha = ctx%params(3)
        dx = 1.0d0 / dble(nx); dy = 1.0d0 / dble(ny)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy * dy)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix
            iu = 2 * p + 1; iv = 2 * p + 2
            u = y(iu); v = y(iv)
            diag_d = 0.0d0
            if (ix > 0) then
              p_xm = p - 1
              pd(iu - (2*p_xm+1) + diag_row, 2*p_xm+1) = alpha * inv_dx2
              pd(iv - (2*p_xm+2) + diag_row, 2*p_xm+2) = alpha * inv_dx2
              diag_d = diag_d - alpha * inv_dx2
            end if
            if (ix < nx - 1) then
              p_xp = p + 1
              pd(iu - (2*p_xp+1) + diag_row, 2*p_xp+1) = alpha * inv_dx2
              pd(iv - (2*p_xp+2) + diag_row, 2*p_xp+2) = alpha * inv_dx2
              diag_d = diag_d - alpha * inv_dx2
            end if
            if (iy > 0) then
              p_ym = p - nx
              pd(iu - (2*p_ym+1) + diag_row, 2*p_ym+1) = alpha * inv_dy2
              pd(iv - (2*p_ym+2) + diag_row, 2*p_ym+2) = alpha * inv_dy2
              diag_d = diag_d - alpha * inv_dy2
            end if
            if (iy < ny - 1) then
              p_yp = p + nx
              pd(iu - (2*p_yp+1) + diag_row, 2*p_yp+1) = alpha * inv_dy2
              pd(iv - (2*p_yp+2) + diag_row, 2*p_yp+2) = alpha * inv_dy2
              diag_d = diag_d - alpha * inv_dy2
            end if
            pd(diag_row,     iu) = diag_d + 2.0d0 * u * v - (b_c + 1.0d0)
            pd(diag_row - 1, iv) = u * u
            pd(diag_row + 1, iu) = b_c - 2.0d0 * u * v
            pd(diag_row,     iv) = diag_d - u * u
          end do
        end do

      case (CID_D6_FISHER)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) pd(diag_row + 1, i - 1) = inv_dx2
          pd(diag_row, i) = -2.0d0 * inv_dx2 + 1.0d0 - 2.0d0 * y(i)
          if (i < n) pd(diag_row - 1, i + 1) = inv_dx2
        end do

      case (CID_D7_ADR2D)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx + 1); dy = 1.0d0 / dble(ny + 1)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy * dy)
        inv_2dx = 1.0d0 / (2.0d0 * dx); inv_2dy = 1.0d0 / (2.0d0 * dy)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix + 1
            pd(diag_row, p) = -2.0d0 * ctx%params(1) * inv_dx2 - 2.0d0 * ctx%params(2) * inv_dy2 &
                            + ctx%params(5) * (1.0d0 - 2.0d0 * y(p))
            if (ix > 0)      pd(diag_row + 1,  p - 1)  = ctx%params(1) * inv_dx2 + ctx%params(3) * inv_2dx
            if (ix < nx - 1) pd(diag_row - 1,  p + 1)  = ctx%params(1) * inv_dx2 - ctx%params(3) * inv_2dx
            if (iy > 0)      pd(diag_row + nx, p - nx) = ctx%params(2) * inv_dy2 + ctx%params(4) * inv_2dy
            if (iy < ny - 1) pd(diag_row - nx, p + nx) = ctx%params(2) * inv_dy2 - ctx%params(4) * inv_2dy
          end do
        end do

      case (CID_MOL_CSC)
        do jj = 1_c_int64_t, int(n, c_int64_t)
          do kk = ctx%col_ptr(jj), ctx%col_ptr(jj + 1) - 1_c_int64_t
            rr = ctx%row_idx(kk)
            r_idx = int(rr - jj) + diag_row
            if (r_idx >= 1 .and. r_idx <= mband) then
              pd(r_idx, int(jj)) = pd(r_idx, int(jj)) + ctx%vals(kk)
            end if
          end do
        end do
        if (ctx%mol_reac_kind == MOL_ALLEN_CAHN) then
          do i = 1, n
            pd(diag_row, i) = pd(diag_row, i) + 1.0d0 - 3.0d0 * y(i) * y(i)
          end do
        else if (ctx%mol_reac_kind == MOL_GRAY_SCOTT) then
          feed = ctx%params(1); kill = ctx%params(2)
          do i = 1, n, 2
            u = y(i); v = y(i + 1)
            pd(diag_row,     i)     = pd(diag_row,     i)     - v * v - feed
            pd(diag_row - 1, i + 1) = pd(diag_row - 1, i + 1) - 2.0d0 * u * v
            pd(diag_row + 1, i)     = pd(diag_row + 1, i)     + v * v
            pd(diag_row,     i + 1) = pd(diag_row,     i + 1) + 2.0d0 * u * v - (feed + kill)
          end do
        end if

      case default
        ! Fallback for small ODEs if banded ever requested
        block
          real(c_double), allocatable :: full_j(:,:)
          integer :: ii, jc, row_b
          allocate(full_j(n, n))
          call eval_jac_dense(ctx, t, y, full_j, n)
          do jc = 1, n
            do ii = max(1, jc - mu), min(n, jc + ml)
              row_b = ii - jc + diag_row
              pd(row_b, jc) = full_j(ii, jc)
            end do
          end do
          deallocate(full_j)
        end block
    end select
  end subroutine eval_jac_band

  ! ==========================================================================
  ! Exact df/dt(t, y) for non-autonomous systems (E3 transistor amplifier)
  ! ==========================================================================
  subroutine eval_dfdt(ctx, t, y, fx)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double), intent(out) :: fx(ctx%n)
    real(c_double) :: due
    fx = 0.0d0
    if (ctx%case_kind == CID_E3_TRANS_DAE) then
      due = 20.0d0 * PI_D * cos(200.0d0 * PI_D * t)
      fx(1) = -due / 1000.0d0
    end if
  end subroutine eval_dfdt

  ! ==========================================================================
  ! Exact Mass Matrix M for Suite E DAEs (full MLMAS=N or diagonal MLMAS=0)
  ! ==========================================================================
  subroutine eval_mass(ctx, mlmas, am, lmas)
    type(ProblemCtx), intent(in) :: ctx
    integer, intent(in) :: mlmas, lmas
    real(c_double), intent(out) :: am(lmas, ctx%n)
    real(c_double) :: c1, c2, c3, c4, c5
    integer :: i
    am = 0.0d0
    select case (ctx%case_kind)
      case (CID_E1_ROB_DAE)
        if (mlmas == ctx%n) then
          am(1,1) = 1.0d0; am(2,2) = 1.0d0; am(3,3) = 0.0d0
        else
          am(1,1) = 1.0d0; am(1,2) = 1.0d0; am(1,3) = 0.0d0
        end if
      case (CID_E2_AKZO_DAE)
        if (mlmas == ctx%n) then
          do i = 1, 5; am(i, i) = 1.0d0; end do
          am(6, 6) = 0.0d0
        else
          do i = 1, 5; am(1, i) = 1.0d0; end do
          am(1, 6) = 0.0d0
        end if
      case (CID_E3_TRANS_DAE)
        c1 = 1.0d-6; c2 = 2.0d-6; c3 = 3.0d-6; c4 = 4.0d-6; c5 = 5.0d-6
        ! Full 8x8 mass matrix (MLMAS = N = 8)
        am(1,1) = -c1; am(1,2) =  c1; am(2,1) =  c1; am(2,2) = -c1
        am(3,3) = -c2
        am(4,4) = -c3; am(4,5) =  c3; am(5,4) =  c3; am(5,5) = -c3
        am(6,6) = -c4
        am(7,7) = -c5; am(7,8) =  c5; am(8,7) =  c5; am(8,8) = -c5
      case default
        if (mlmas == ctx%n) then
          do i = 1, ctx%n; am(i, i) = 1.0d0; end do
        else
          do i = 1, ctx%n; am(1, i) = 1.0d0; end do
        end if
    end select
  end subroutine eval_mass

  ! ==========================================================================
  ! RKC / PIROCK Partitioned Evaluators
  !   IRKC:   y' = F_E(t,y) + F_I(t,y)  [F_E = diff + adv + forcing, F_I = local reac]
  !   PIROCK: y' = F_D(t,y) + F_A(t,y) + F_R(t,y) [F_D = diff + forcing, F_A = adv, F_R = local reac]
  ! ==========================================================================
  subroutine eval_pirock_fd(ctx, y, dy)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double), intent(out) :: dy(ctx%n)
    integer :: i, ix, iy, nx, ny, p, p_xm, p_xp, p_ym, p_yp, iu, iv, im, ip, n, xm, xp, ym, yp
    real(c_double) :: dx, dy_s, inv_dx2, inv_dy2, uL, uR, uD, uU, diff, alpha, nu, u, v, lap_u, lap_v

    n = ctx%n
    select case (ctx%case_kind)
      case (CID_B34_QUERY)
        diff = ctx%params(1); dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          dy(i) = diff * inv_dx2 * (uL - 2.0d0 * y(i) + uR)
        end do

      case (CID_C12_IMEX6)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          dy(i) = (ctx%c_dplus(i) * (uR - y(i)) - ctx%c_dminus(i) * (y(i) - uL)) * inv_dx2
        end do

      case (CID_C3_BURGERS)
        nu = ctx%params(1); dx = 2.0d0 * PI_D / dble(n); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          im = i - 1; if (im == 0) im = n
          ip = i + 1; if (ip > n) ip = 1
          dy(i) = nu * (y(im) - 2.0d0 * y(i) + y(ip)) * inv_dx2
        end do

      case (CID_C456_BRUSS2D)
        nx = ctx%nx; ny = ctx%ny; alpha = ctx%params(3)
        dx = 1.0d0 / dble(nx); dy_s = 1.0d0 / dble(ny)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy_s * dy_s)
        do iy = 0, ny - 1
          ym = max(iy - 1, 0); yp = min(iy + 1, ny - 1)
          do ix = 0, nx - 1
            xm = max(ix - 1, 0); xp = min(ix + 1, nx - 1)
            p    = iy * nx + ix
            p_xm = iy * nx + xm; p_xp = iy * nx + xp
            p_ym = ym * nx + ix; p_yp = yp * nx + ix
            iu = 2 * p + 1; iv = 2 * p + 2
            u = y(iu); v = y(iv)
            lap_u = (y(2*p_xm+1) - 2.0d0*u + y(2*p_xp+1)) * inv_dx2 &
                  + (y(2*p_ym+1) - 2.0d0*u + y(2*p_yp+1)) * inv_dy2
            lap_v = (y(2*p_xm+2) - 2.0d0*v + y(2*p_xp+2)) * inv_dx2 &
                  + (y(2*p_ym+2) - 2.0d0*v + y(2*p_yp+2)) * inv_dy2
            dy(iu) = alpha * lap_u
            dy(iv) = alpha * lap_v
          end do
        end do

      case (CID_D6_FISHER)
        dx = 1.0d0 / dble(n + 1); inv_dx2 = 1.0d0 / (dx * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          dy(i) = (uL - 2.0d0 * y(i) + uR) * inv_dx2
        end do

      case (CID_D7_ADR2D)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx + 1); dy_s = 1.0d0 / dble(ny + 1)
        inv_dx2 = 1.0d0 / (dx * dx); inv_dy2 = 1.0d0 / (dy_s * dy_s)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix + 1
            if (ix > 0) then; uL = y(p - 1); else; uL = 0.0d0; end if
            if (ix < nx - 1) then; uR = y(p + 1); else; uR = 0.0d0; end if
            if (iy > 0) then; uD = y(p - nx); else; uD = 0.0d0; end if
            if (iy < ny - 1) then; uU = y(p + nx); else; uU = 0.0d0; end if
            dy(p) = ctx%params(1) * (uL - 2.0d0 * y(p) + uR) * inv_dx2 &
                  + ctx%params(2) * (uD - 2.0d0 * y(p) + uU) * inv_dy2
          end do
        end do

      case (CID_MOL_CSC)
        call apply_mol_L(ctx, y, dy)
        if (ctx%mol_reac_kind == MOL_LIN_FORCED .and. ctx%has_forcing == 1) then
          dy = dy + ctx%forcing
        end if

      case default
        dy = 0.0d0
    end select
  end subroutine eval_pirock_fd

  subroutine eval_pirock_fa(ctx, y, dy)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double), intent(out) :: dy(ctx%n)
    integer :: i, ix, iy, nx, ny, p, im, ip, n
    real(c_double) :: dx, dy_s, inv_2dx, inv_2dy, uL, uR, uD, uU

    n = ctx%n
    select case (ctx%case_kind)
      case (CID_C12_IMEX6)
        dx = 1.0d0 / dble(n + 1); inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          if (i > 1) then; uL = y(i - 1); else; uL = 0.0d0; end if
          if (i < n) then; uR = y(i + 1); else; uR = 0.0d0; end if
          dy(i) = -ctx%c_adv(i) * (uR - uL) * inv_2dx
        end do

      case (CID_C3_BURGERS)
        dx = 2.0d0 * PI_D / dble(n); inv_2dx = 1.0d0 / (2.0d0 * dx)
        do i = 1, n
          im = i - 1; if (im == 0) im = n
          ip = i + 1; if (ip > n) ip = 1
          dy(i) = -y(i) * (y(ip) - y(im)) * inv_2dx
        end do

      case (CID_D7_ADR2D)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx + 1); dy_s = 1.0d0 / dble(ny + 1)
        inv_2dx = 1.0d0 / (2.0d0 * dx); inv_2dy = 1.0d0 / (2.0d0 * dy_s)
        do iy = 0, ny - 1
          do ix = 0, nx - 1
            p = iy * nx + ix + 1
            if (ix > 0) then; uL = y(p - 1); else; uL = 0.0d0; end if
            if (ix < nx - 1) then; uR = y(p + 1); else; uR = 0.0d0; end if
            if (iy > 0) then; uD = y(p - nx); else; uD = 0.0d0; end if
            if (iy < ny - 1) then; uU = y(p + nx); else; uU = 0.0d0; end if
            dy(p) = -ctx%params(3) * (uR - uL) * inv_2dx &
                  - ctx%params(4) * (uU - uD) * inv_2dy
          end do
        end do

      case default
        dy = 0.0d0
    end select
  end subroutine eval_pirock_fa

  subroutine eval_rkc_fe(ctx, y, dy)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double), intent(out) :: dy(ctx%n)
    real(c_double) :: adv(ctx%n)
    call eval_pirock_fd(ctx, y, dy)
    if (ctx%pirock_has_adv) then
      call eval_pirock_fa(ctx, y, adv)
      dy = dy + adv
    end if
  end subroutine eval_rkc_fe

  subroutine eval_local_reaction(ctx, npdes, yg, fg, want_jac, jac)
    type(ProblemCtx), intent(in) :: ctx
    integer, intent(in) :: npdes
    real(c_double), intent(in) :: yg(npdes)
    real(c_double), intent(out) :: fg(npdes)
    logical, intent(in) :: want_jac
    real(c_double), intent(inout) :: jac(npdes, npdes)
    real(c_double) :: u, v, r, th, a_c, b_c, feed, kill

    select case (ctx%case_kind)
      case (CID_B34_QUERY)
        u = yg(1); r = ctx%params(2)
        fg(1) = r * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = r * (1.0d0 - 2.0d0 * u)

      case (CID_C12_IMEX6)
        u = yg(1); r = ctx%params(4); th = ctx%params(5)
        fg(1) = r * u * (1.0d0 - u) * (u - th)
        if (want_jac) jac(1, 1) = r * (-3.0d0 * u * u + 2.0d0 * (1.0d0 + th) * u - th)

      case (CID_C3_BURGERS)
        u = yg(1); r = ctx%params(2)
        fg(1) = r * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = r * (1.0d0 - 2.0d0 * u)

      case (CID_C456_BRUSS2D)
        u = yg(1); v = yg(2); a_c = ctx%params(1); b_c = ctx%params(2)
        fg(1) = a_c + u * u * v - (b_c + 1.0d0) * u
        fg(2) = b_c * u - u * u * v
        if (want_jac) then
          jac(1, 1) = 2.0d0 * u * v - (b_c + 1.0d0)
          jac(1, 2) = u * u
          jac(2, 1) = b_c - 2.0d0 * u * v
          jac(2, 2) = -u * u
        end if

      case (CID_D6_FISHER)
        u = yg(1)
        fg(1) = u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = 1.0d0 - 2.0d0 * u

      case (CID_D7_ADR2D)
        u = yg(1); r = ctx%params(5)
        fg(1) = r * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = r * (1.0d0 - 2.0d0 * u)

      case (CID_MOL_CSC)
        if (ctx%mol_reac_kind == MOL_ALLEN_CAHN) then
          u = yg(1)
          fg(1) = u - u * u * u
          if (want_jac) jac(1, 1) = 1.0d0 - 3.0d0 * u * u
        else if (ctx%mol_reac_kind == MOL_GRAY_SCOTT) then
          u = yg(1); v = yg(2); feed = ctx%params(1); kill = ctx%params(2)
          fg(1) = -u * v * v + feed * (1.0d0 - u)
          fg(2) =  u * v * v - (feed + kill) * v
          if (want_jac) then
            jac(1, 1) = -v * v - feed
            jac(1, 2) = -2.0d0 * u * v
            jac(2, 1) =  v * v
            jac(2, 2) =  2.0d0 * u * v - (feed + kill)
          end if
        else
          fg = 0.0d0
          if (want_jac) jac = 0.0d0
        end if

      case default
        fg = 0.0d0
        if (want_jac) jac = 0.0d0
    end select
  end subroutine eval_local_reaction

  real(c_double) function eval_pirock_rhoadv_val(ctx, y)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: y(ctx%n)
    real(c_double) :: dx, umax
    if (ctx%case_kind == CID_C3_BURGERS) then
      dx = 2.0d0 * PI_D / dble(ctx%n)
      umax = max(1.0d-6, maxval(abs(y)))
      eval_pirock_rhoadv_val = umax / dx
    else
      eval_pirock_rhoadv_val = ctx%rho_adv
    end if
  end function eval_pirock_rhoadv_val

  real(c_double) function eval_rkc_spcrad_val(ctx, y)
    type(ProblemCtx), intent(in) :: ctx
    real(c_double), intent(in) :: y(ctx%n)
    if (ctx%pirock_has_adv) then
      eval_rkc_spcrad_val = ctx%rho_diff + eval_pirock_rhoadv_val(ctx, y)
    else
      eval_rkc_spcrad_val = ctx%rho_diff
    end if
  end function eval_rkc_spcrad_val

end module adv_cases_mod
