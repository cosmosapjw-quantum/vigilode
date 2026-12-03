! --------------------------------------------------------------------------
! Shared callback state module for Fortran 77/90/2003 solver interfaces
! --------------------------------------------------------------------------
module fortran_solver_state
  use, intrinsic :: iso_c_binding
  use fortran_imex_cases
  implicit none

  type(CaseCtx), pointer :: g_ctx => null()
  integer(c_int64_t) :: g_reac_calls = 0
  integer(c_int64_t) :: g_reac_jac_calls = 0
  integer(c_int64_t) :: g_diff_calls = 0
  integer(c_int64_t) :: g_adv_calls = 0

  ! Preallocated RODAS scratch & trajectory capture buffers
  real(c_double), allocatable :: g_rodas_tmp(:)
  real(c_double), pointer :: g_traj_out(:,:) => null()
  integer :: g_next_eval = 1
  logical :: g_rodas_bad = .false.
  logical :: g_record_traj = .false.

  interface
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

    integer(c_int) function c_farkode_set_quiet_err_handler(arkmem) &
        bind(C, name='c_farkode_set_quiet_err_handler')
      import :: c_int, c_ptr
      type(c_ptr), value :: arkmem
    end function c_farkode_set_quiet_err_handler

    integer(c_int) function c_farkode_set_linear_solver_null_mat(arkmem, LS) &
        bind(C, name='c_farkode_set_linear_solver_null_mat')
      import :: c_int, c_ptr
      type(c_ptr), value :: arkmem, LS
    end function c_farkode_set_linear_solver_null_mat

    integer(c_int) function c_farkode_set_jactimes_null_setup(arkmem, jtimes) &
        bind(C, name='c_farkode_set_jactimes_null_setup')
      import :: c_int, c_ptr, c_funptr
      type(c_ptr), value :: arkmem
      type(c_funptr), value :: jtimes
    end function c_farkode_set_jactimes_null_setup

    type(c_ptr) function c_nvec_get_data_ptr(v) bind(C, name='c_nvec_get_data_ptr')
      import :: c_ptr
      type(c_ptr), value :: v
    end function c_nvec_get_data_ptr

    subroutine c_sunsparse_get_ptrs(A, data_out, colptr_out, rowidx_out) &
        bind(C, name='c_sunsparse_get_ptrs')
      import :: c_ptr
      type(c_ptr), value :: A
      type(c_ptr), intent(out) :: data_out, colptr_out, rowidx_out
    end subroutine c_sunsparse_get_ptrs

    type(c_ptr) function c_make_fortran_embedded_linsol(arkmem, sunctx, setup_cb, solve_cb, user_ctx) &
        bind(C, name='c_make_fortran_embedded_linsol')
      import :: c_ptr, c_funptr
      type(c_ptr), value :: arkmem, sunctx, user_ctx
      type(c_funptr), value :: setup_cb, solve_cb
    end function c_make_fortran_embedded_linsol
  end interface

contains

  logical function check_wall_cap_fe(ctx)
    type(CaseCtx), intent(inout) :: ctx
    if (ctx%wall_cap_hit) then
      check_wall_cap_fe = .true.
      return
    end if
    if (iand(ctx%fe_calls, 31_c_int64_t) == 0_c_int64_t .and. ctx%wall_cap_s > 0.0d0) then
      if (c_monotonic_sec() - ctx%solve_start_s > ctx%wall_cap_s) then
        ctx%wall_cap_hit = .true.
        check_wall_cap_fe = .true.
        return
      end if
    end if
    ctx%fe_calls = ctx%fe_calls + 1_c_int64_t
    check_wall_cap_fe = .false.
  end function check_wall_cap_fe

  logical function check_wall_cap_fi(ctx)
    type(CaseCtx), intent(inout) :: ctx
    if (ctx%wall_cap_hit) then
      check_wall_cap_fi = .true.
      return
    end if
    if (iand(ctx%fi_calls, 63_c_int64_t) == 0_c_int64_t .and. ctx%wall_cap_s > 0.0d0) then
      if (c_monotonic_sec() - ctx%solve_start_s > ctx%wall_cap_s) then
        ctx%wall_cap_hit = .true.
        check_wall_cap_fi = .true.
        return
      end if
    end if
    ctx%fi_calls = ctx%fi_calls + 1_c_int64_t
    check_wall_cap_fi = .false.
  end function check_wall_cap_fi

  ! --------------------------------------------------------------------------
  ! FARKode bind(C) callbacks
  ! --------------------------------------------------------------------------
  integer(c_int) function farkode_fe_cb(t, y_nv, ydot_nv, user_data) bind(C)
    real(c_double), value :: t
    type(c_ptr), value :: y_nv, ydot_nv, user_data
    type(CaseCtx), pointer :: ctx
    real(c_double), contiguous, pointer :: yp(:), dp(:)

    call c_f_pointer(user_data, ctx)
    if (check_wall_cap_fe(ctx)) then
      farkode_fe_cb = -1_c_int
      return
    end if
    call c_f_pointer(c_nvec_get_data_ptr(y_nv), yp, [ctx%n])
    call c_f_pointer(c_nvec_get_data_ptr(ydot_nv), dp, [ctx%n])
    call eval_nonlinear_raw(ctx, t, yp, dp)
    farkode_fe_cb = 0_c_int
  end function farkode_fe_cb

  integer(c_int) function farkode_fi_cb(t, y_nv, ydot_nv, user_data) bind(C)
    real(c_double), value :: t
    type(c_ptr), value :: y_nv, ydot_nv, user_data
    type(CaseCtx), pointer :: ctx
    real(c_double), contiguous, pointer :: yp(:), dp(:)

    call c_f_pointer(user_data, ctx)
    if (check_wall_cap_fi(ctx)) then
      farkode_fi_cb = -1_c_int
      return
    end if
    call c_f_pointer(c_nvec_get_data_ptr(y_nv), yp, [ctx%n])
    call c_f_pointer(c_nvec_get_data_ptr(ydot_nv), dp, [ctx%n])
    call apply_L_csc_raw(ctx, yp, dp)
    farkode_fi_cb = 0_c_int
  end function farkode_fi_cb

  integer(c_int) function farkode_linsys_klu_cb(t, y_nv, fy_nv, A_mat, M_mat, jok, jcur, &
      gamma, user_data, tmp1, tmp2, tmp3) bind(C)
    real(c_double), value :: t, gamma
    type(c_ptr), value :: y_nv, fy_nv, A_mat, M_mat, user_data, tmp1, tmp2, tmp3
    integer(c_int), value :: jok
    integer(c_int), intent(out) :: jcur
    type(CaseCtx), pointer :: ctx
    type(c_ptr) :: data_p, cp_p, ri_p
    real(c_double), contiguous, pointer :: ax(:)
    integer(c_int64_t) :: k, col

    call c_f_pointer(user_data, ctx)
    if (ctx%wall_cap_hit) then
      farkode_linsys_klu_cb = -1_c_int
      return
    end if
    call c_sunsparse_get_ptrs(A_mat, data_p, cp_p, ri_p)
    call c_f_pointer(data_p, ax, [ctx%a_nnz])
    do k = 1_c_int64_t, ctx%a_nnz
      ax(k) = -gamma * ctx%a_l_vals(k)
    end do
    do col = 1_c_int64_t, ctx%n
      ax(ctx%a_diag_pos(col)) = ax(ctx%a_diag_pos(col)) + 1.0d0
    end do
    jcur = 1_c_int
    farkode_linsys_klu_cb = 0_c_int
  end function farkode_linsys_klu_cb

  integer(c_int) function farkode_jtimes_cb(v_nv, jv_nv, t, y_nv, fy_nv, user_data, tmp_nv) bind(C)
    type(c_ptr), value :: v_nv, jv_nv, y_nv, fy_nv, user_data, tmp_nv
    real(c_double), value :: t
    type(CaseCtx), pointer :: ctx
    real(c_double), contiguous, pointer :: vp(:), jvp(:)

    call c_f_pointer(user_data, ctx)
    if (check_wall_cap_fi(ctx)) then
      farkode_jtimes_cb = -1_c_int
      return
    end if
    call c_f_pointer(c_nvec_get_data_ptr(v_nv), vp, [ctx%n])
    call c_f_pointer(c_nvec_get_data_ptr(jv_nv), jvp, [ctx%n])
    call apply_L_csc_raw(ctx, vp, jvp)
    farkode_jtimes_cb = 0_c_int
  end function farkode_jtimes_cb

  subroutine farkode_fftw_setup_cb(user_ctx, gamma) bind(C)
    type(c_ptr), value :: user_ctx
    real(c_double), value :: gamma
    type(CaseCtx), pointer :: ctx
    call c_f_pointer(user_ctx, ctx)
    call fftw_prepare_gamma(ctx%fftw, gamma)
  end subroutine farkode_fftw_setup_cb

  subroutine farkode_fftw_solve_cb(user_ctx, b_ptr, x_ptr) bind(C)
    type(c_ptr), value :: user_ctx, b_ptr, x_ptr
    type(CaseCtx), pointer :: ctx
    real(c_double), contiguous, pointer :: bp(:), xp(:)
    call c_f_pointer(user_ctx, ctx)
    call c_f_pointer(b_ptr, bp, [ctx%n])
    call c_f_pointer(x_ptr, xp, [ctx%n])
    call fftw_apply_solve(ctx%fftw, bp, xp)
  end subroutine farkode_fftw_solve_cb

end module fortran_solver_state

! --------------------------------------------------------------------------
! Top-level Fortran 77/90 external callbacks for IRKC, PIROCK, and Hairer RODAS
! (RHODIFF and RHOADV are resolved directly by symbol name from pirock.o)
! --------------------------------------------------------------------------
double precision function rhodiff(neqn, t, y)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  rhodiff = g_ctx%rho_diff
end function rhodiff

double precision function rhoadv(neqn, t, y)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  rhoadv = g_ctx%rho_adv
end function rhoadv

double precision function irkc_spcrad(neqn, t, y)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  irkc_spcrad = g_ctx%rho_diff
end function irkc_spcrad

subroutine irkc_fe(neqn, t, y, dy)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  call apply_L_interleaved(g_ctx, y, dy)
end subroutine irkc_fe

subroutine irkc_fi(grid_point, npdes, t, yg, dyg, want_jac, jac)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: grid_point, npdes
  double precision, intent(in) :: t, yg(npdes)
  double precision, intent(out) :: dyg(npdes), jac(npdes, npdes)
  logical, intent(in) :: want_jac
  g_reac_calls = g_reac_calls + 1_c_int64_t
  if (want_jac) g_reac_jac_calls = g_reac_jac_calls + 1_c_int64_t
  call eval_reaction_cell(g_ctx, grid_point, npdes, t, yg, dyg, want_jac, jac)
end subroutine irkc_fi

subroutine pirock_fd(neqn, t, y, dy)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  if (g_ctx%wall_cap_hit) then
    dy = 1.0d150
    return
  end if
  if (iand(g_diff_calls, 31_c_int64_t) == 0_c_int64_t .and. g_ctx%wall_cap_s > 0.0d0) then
    if (c_monotonic_sec() - g_ctx%solve_start_s > g_ctx%wall_cap_s) then
      g_ctx%wall_cap_hit = .true.
      dy = 1.0d150
      return
    end if
  end if
  g_diff_calls = g_diff_calls + 1_c_int64_t
  call eval_pirock_diffusion(g_ctx, y, dy)
end subroutine pirock_fd

subroutine pirock_fd2(neqn, t, y, dy)
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  dy = 0.0d0
end subroutine pirock_fd2

subroutine pirock_fa(neqn, t, y, dy)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  if (g_ctx%wall_cap_hit) then
    dy = 0.0d0
    return
  end if
  g_adv_calls = g_adv_calls + 1_c_int64_t
  call eval_pirock_advection(g_ctx, t, y, dy)
end subroutine pirock_fa

subroutine pirock_fr(neqn, npdes, ieqn, t, y, f, frjac, is_frjac)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: neqn, npdes, ieqn
  double precision, intent(in) :: t, y(npdes)
  double precision, intent(out) :: f(npdes), frjac(npdes, npdes)
  logical, intent(in) :: is_frjac
  g_reac_calls = g_reac_calls + 1_c_int64_t
  if (is_frjac) g_reac_jac_calls = g_reac_jac_calls + 1_c_int64_t
  call eval_reaction_cell(g_ctx, ieqn, npdes, t, y, f, is_frjac, frjac)
end subroutine pirock_fr

subroutine pirock_fw(neqn, t, y, dy)
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  dy = 0.0d0
end subroutine pirock_fw

subroutine rodas_fcn(n, x, y, f, rpar, ipar)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: n, ipar(*)
  double precision, intent(in) :: x, y(n), rpar(*)
  double precision, intent(out) :: f(n)
  call eval_full_rhs(g_ctx, x, y, f, g_rodas_tmp)
end subroutine rodas_fcn

subroutine rodas_jac(n, x, y, dfy, ldfy, rpar, ipar)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: n, ldfy, ipar(*)
  double precision, intent(in) :: x, y(n), rpar(*)
  double precision, intent(out) :: dfy(ldfy, n)
  call eval_full_jac_rodas(g_ctx, x, y, dfy, ldfy)
end subroutine rodas_jac

subroutine rodas_dfx(n, x, y, fx, rpar, ipar)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: n, ipar(*)
  double precision, intent(in) :: x, y(n), rpar(*)
  double precision, intent(out) :: fx(n)
  call eval_full_dfx(g_ctx, x, y, fx)
end subroutine rodas_dfx

subroutine rodas_mas(n, am, lmas, rpar, ipar)
  implicit none
  integer, intent(in) :: n, lmas, ipar(*)
  double precision, intent(in) :: rpar(*)
  double precision, intent(out) :: am(lmas, n)
  am = 0.0d0
end subroutine rodas_mas

subroutine rodas_solout(nr, xold, x, y, cont, lrc, n, rpar, ipar, irtrn)
  use fortran_solver_state
  implicit none
  integer, intent(in) :: nr, lrc, n, ipar(*)
  double precision, intent(in) :: xold, x, y(n), cont(lrc), rpar(*)
  integer, intent(inout) :: irtrn
  double precision, external :: contro
  integer :: i, k
  double precision :: tk, tol_t

  if (.not. all_finite(y, int(n, c_int64_t))) then
    g_rodas_bad = .true.
    irtrn = -1
    return
  end if
  if (g_ctx%wall_cap_s > 0.0d0) then
    if (c_monotonic_sec() - g_ctx%solve_start_s > g_ctx%wall_cap_s) then
      g_ctx%wall_cap_hit = .true.
      irtrn = -1
      return
    end if
  end if

  if (.not. g_record_traj) return

  tol_t = 1.0d-13 * max(1.0d0, g_ctx%tf)
  do while (g_next_eval <= NUM_EVAL)
    k  = g_next_eval
    tk = g_ctx%t_eval(k)
    if (tk > x + tol_t) exit
    if (nr == 1 .or. abs(tk - x) <= tol_t) then
      g_traj_out(1:n, k) = y(1:n)
    else
      do i = 1, n
        g_traj_out(i, k) = contro(i, tk, cont, lrc)
      end do
    end if
    g_next_eval = g_next_eval + 1
  end do
end subroutine rodas_solout

! --------------------------------------------------------------------------
! Main Fortran IMEX Adversarial Benchmark Harness (10 Arms, 4 Lineages)
! --------------------------------------------------------------------------
program fortran_imex_bench
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  use farkode_mod
  use farkode_arkstep_mod
  use fsundials_context_mod
  use fsundials_nvector_mod
  use fsundials_matrix_mod
  use fsundials_linearsolver_mod
  use fnvector_serial_mod
  use fsunmatrix_sparse_mod
  use fsunlinsol_klu_mod
  use fsunlinsol_spgmr_mod
  use irkc_m
  use fortran_imex_cases
  use fortran_solver_state
  implicit none

  integer, parameter :: NUM_ARMS     = 10
  integer, parameter :: NUM_RTOLS    = 14
  integer, parameter :: BENCH_WARMUPS = 2
  integer, parameter :: BENCH_BLOCKS  = 7
  real(c_double), parameter :: SOLVE_WALL_CAP_S = 3.0d0

  integer, parameter :: FAM_FARKODE_FFTW  = 1
  integer, parameter :: FAM_FARKODE_KLU   = 2
  integer, parameter :: FAM_FARKODE_SPGMR = 3
  integer, parameter :: FAM_IRKC          = 4
  integer, parameter :: FAM_PIROCK        = 5
  integer, parameter :: FAM_RODAS         = 6

  real(c_double), parameter :: RTOL_LADDER(NUM_RTOLS) = [ &
    1.0d-2, 3.0d-3, 1.0d-3, 3.0d-4, 1.0d-4, 3.0d-5, 1.0d-5, &
    3.0d-6, 1.0d-6, 3.0d-7, 1.0d-7, 3.0d-8, 1.0d-8, 1.0d-9 ]

  type :: ArmSpec
    character(len=36) :: name = ''
    integer :: family = 0
    integer(c_int) :: itable = 0_c_int
    integer(c_int) :: etable = 0_c_int
    character(len=20) :: backend = ''
    character(len=24) :: table_label = ''
    character(len=32) :: peer_tier = ''
  end type ArmSpec

  type :: SolveResult
    real(c_double) :: rtol = 0.0d0
    real(c_double) :: atol = 0.0d0
    logical :: success = .false.
    integer :: flag = 0
    logical :: wall_cap_hit = .false.
    logical :: max_steps_hit = .false.
    real(c_double) :: err_dense_l2 = 0.0d0
    real(c_double) :: err_endpoint_l2 = 0.0d0
    integer(c_int64_t) :: nsteps = 0
    integer(c_int64_t) :: nacc = 0
    integer(c_int64_t) :: netfails = 0
    integer(c_int64_t) :: nfe = 0
    integer(c_int64_t) :: nfi = 0
    integer(c_int64_t) :: nfa = 0
    integer(c_int64_t) :: nreac = 0
    integer(c_int64_t) :: nreac_jac = 0
    integer(c_int64_t) :: nlinsetups = 0
    integer(c_int64_t) :: nniters = 0
    integer(c_int64_t) :: nliters = 0
    integer(c_int64_t) :: njvevals = 0
    integer(c_int64_t) :: ndec = 0
    integer(c_int64_t) :: nsol = 0
    real(c_double) :: wall_ms = 0.0d0
  end type SolveResult

  type :: FarkodeRunner
    type(c_ptr) :: sunctx = c_null_ptr
    type(c_ptr) :: arkmem = c_null_ptr
    type(c_ptr) :: ls_cptr = c_null_ptr
    type(N_Vector), pointer :: yvec => null()
    type(SUNMatrix), pointer :: Amat => null()
    type(SUNLinearSolver), pointer :: LS => null()
    logical :: ls_is_c_embedded = .false.
    real(c_double), allocatable :: ybuf(:)
    real(c_double) :: setup_ms = 0.0d0
  end type FarkodeRunner

  type :: ArmCaseResult
    logical :: applicable = .false.
    real(c_double) :: setup_ms = 0.0d0
    logical :: has_alloc = .false.
    integer(c_int64_t) :: hot_alloc_calls = 0
    integer(c_int64_t) :: hot_alloc_bytes = 0
    integer :: n_sweep = 0
    type(SolveResult) :: sweep(NUM_RTOLS)

    integer :: dense_win_idx(MAX_TARGETS) = 0
    integer :: ep_win_idx(MAX_TARGETS) = 0

    real(c_double) :: dense_median_ms(MAX_TARGETS) = 0.0d0
    real(c_double) :: dense_min_ms(MAX_TARGETS) = 0.0d0
    real(c_double) :: dense_samples(BENCH_BLOCKS, MAX_TARGETS) = 0.0d0
    integer :: dense_sc(MAX_TARGETS) = 0

    real(c_double) :: ep_median_ms(MAX_TARGETS) = 0.0d0
    real(c_double) :: ep_min_ms(MAX_TARGETS) = 0.0d0
    real(c_double) :: ep_samples(BENCH_BLOCKS, MAX_TARGETS) = 0.0d0
    integer :: ep_sc(MAX_TARGETS) = 0
  end type ArmCaseResult

  type :: VerifyReport
    logical :: passed = .true.
    real(c_double) :: max_l_err = 0.0d0
    real(c_double) :: max_n_err = 0.0d0
    real(c_double) :: max_split_err = 0.0d0
    real(c_double) :: max_fftw_err = 0.0d0
    real(c_double) :: max_jac_fd_err = 0.0d0
    real(c_double) :: max_dfx_fd_err = 0.0d0
    real(c_double) :: fftw_vs_klu_imex3 = -1.0d0
    real(c_double) :: fftw_vs_klu_imex4 = -1.0d0
    integer(c_int64_t) :: pos_ctrl_calls = 0
    integer(c_int64_t) :: pos_ctrl_bytes = 0
    integer(c_int64_t) :: fftw_cb_alloc_calls = 0
  end type VerifyReport

  ! External Fortran solver procedures
  external :: pirock, rodas, irkc_fe, irkc_fi
  double precision, external :: irkc_spcrad
  external :: pirock_fd, pirock_fd2, pirock_fa, pirock_fr, pirock_fw
  external :: rodas_fcn, rodas_jac, rodas_dfx, rodas_mas, rodas_solout

  type(ArmSpec) :: arms(NUM_ARMS)
  type(CaseCtx), target :: cases(NUM_CASES)
  type(VerifyReport) :: vrep
  character(len=512) :: fixtures_dir, out_path, self_verify_json_path, arg
  logical :: alloc_audit, self_verify, preload_ok
  integer :: nargs, i, ci, ai, ti, ri, out_u, ios
  logical :: first_arm
  type(ArmCaseResult) :: arm_res(NUM_ARMS)
  real(c_double), allocatable, target :: traj_buf(:,:)
  real(c_double) :: min_tgt

  ! Redirect unit 17 (upstream pirock.f debug write(17,*)) to /dev/null cleanly
  open(unit=17, file='/dev/null', status='old', action='write', iostat=ios)

  ! Parse CLI arguments
  fixtures_dir = ''
  out_path = ''
  self_verify_json_path = ''
  alloc_audit = .false.
  self_verify = .false.

  nargs = command_argument_count()
  i = 1
  do while (i <= nargs)
    call get_command_argument(i, arg)
    if (trim(arg) == '--fixtures' .and. i < nargs) then
      i = i + 1; call get_command_argument(i, fixtures_dir)
    else if (trim(arg) == '--out' .and. i < nargs) then
      i = i + 1; call get_command_argument(i, out_path)
    else if (trim(arg) == '--self-verify-json' .and. i < nargs) then
      i = i + 1; call get_command_argument(i, self_verify_json_path)
    else if (trim(arg) == '--alloc-audit') then
      alloc_audit = .true.
    else if (trim(arg) == '--self-verify') then
      self_verify = .true.
    else
      write(0, '(a,a)') 'Unknown argument: ', trim(arg)
      stop 2
    end if
    i = i + 1
  end do

  if (len_trim(fixtures_dir) == 0) then
    write(0, '(a)') 'Usage: fortran_imex_bench --fixtures <dir> [--out <json>] ' // &
                    '[--alloc-audit] [--self-verify] [--self-verify-json <json>]'
    stop 2
  end if
  if (.not. self_verify .and. len_trim(out_path) == 0) then
    write(0, '(a)') 'ERROR: --out <json> is required unless --self-verify is used'
    stop 2
  end if

  preload_ok = (c_alloc_counter_init() /= 0_c_int)
  call init_arms(arms)
  call load_all_cases(fixtures_dir, cases)

  vrep = run_parity_and_verify(cases, arms, self_verify, preload_ok)
  if (self_verify) then
    write(*, '(a,l1,a,es11.3,a,es11.3,a,es11.3,a,es11.3,a,es11.3,a,es11.3,a,es11.3,a,es11.3,a,l1,a,i0,a,i0,a,i0)') &
      'SELF_VERIFY passed=', vrep%passed, &
      ' l_err=', vrep%max_l_err, &
      ' n_err=', vrep%max_n_err, &
      ' split_err=', vrep%max_split_err, &
      ' fftw_err=', vrep%max_fftw_err, &
      ' jac_fd=', vrep%max_jac_fd_err, &
      ' dfx_fd=', vrep%max_dfx_fd_err, &
      ' imex3_fk=', vrep%fftw_vs_klu_imex3, &
      ' imex4_fk=', vrep%fftw_vs_klu_imex4, &
      ' preload=', preload_ok, &
      ' pos_ctrl=(', vrep%pos_ctrl_calls, ',', vrep%pos_ctrl_bytes, &
      ') fftw_alloc=', vrep%fftw_cb_alloc_calls
  end if

  if (len_trim(self_verify_json_path) > 0) then
    call write_self_verify_json(self_verify_json_path, vrep, preload_ok)
  end if

  if (.not. vrep%passed) then
    call cleanup_all_cases(cases)
    close(17)
    stop 1
  end if

  if (len_trim(out_path) == 0) then
    call cleanup_all_cases(cases)
    close(17)
    stop 0
  end if

  open(newunit=out_u, file=trim(out_path), status='replace', action='write', iostat=ios)
  if (ios /= 0) then
    write(0, '(a,a)') 'FATAL: cannot open output JSON: ', trim(out_path)
    stop 2
  end if

  write(out_u, '(a)') '{'
  write(out_u, '(a)') '  "schema": "vigilode-imex-adversarial-fortran-v1",'
  write(out_u, '(a)') '  "ecosystem": "fortran_imex",'
  write(out_u, '(a)') '  "timing_authority": "diagnostic_only",'
  write(out_u, '(a,a,a)') '  "alloc_audit_enabled": ', trim(bool_json(alloc_audit)), ','
  write(out_u, '(a,a,a)') '  "alloc_preload_detected": ', trim(bool_json(preload_ok)), ','
  if (preload_ok) then
    write(out_u, '(a,i0,a,i0,a)') '  "alloc_positive_control": {"calls": ', vrep%pos_ctrl_calls, &
      ', "bytes": ', vrep%pos_ctrl_bytes, '},'
  else
    write(out_u, '(a)') '  "alloc_positive_control": null,'
  end if
  write(out_u, '(a,i0,a)') '  "warmups": ', BENCH_WARMUPS, ','
  write(out_u, '(a,i0,a)') '  "blocks": ', BENCH_BLOCKS, ','
  write(out_u, '(a)', advance='no') '  "rtol_ladder": ['
  do ri = 1, NUM_RTOLS
    if (ri > 1) write(out_u, '(a)', advance='no') ', '
    write(out_u, '(es10.3)', advance='no') RTOL_LADDER(ri)
  end do
  write(out_u, '(a)') '],'
  write(out_u, '(a)') '  "targets": [1.0e-4, 1.0e-6, 1.0e-8, 1.0e-9],'
  write(out_u, '(a)') '  "self_verify": {'
  write(out_u, '(a,a,a)') '    "passed": ', trim(bool_json(vrep%passed)), ','
  write(out_u, '(a,es13.6,a)') '    "max_l_csc_parity_err": ', vrep%max_l_err, ','
  write(out_u, '(a,es13.6,a)') '    "max_n_y0_parity_err": ', vrep%max_n_err, ','
  write(out_u, '(a,es13.6,a)') '    "max_split_roundtrip_err": ', vrep%max_split_err, ','
  write(out_u, '(a,es13.6,a)') '    "max_fftw_operator_parity_err": ', vrep%max_fftw_err, ','
  write(out_u, '(a,es13.6,a)') '    "max_rodas_jac_fd_err": ', vrep%max_jac_fd_err, ','
  write(out_u, '(a,es13.6,a)') '    "max_rodas_dfx_fd_err": ', vrep%max_dfx_fd_err, ','
  if (self_verify) then
    write(out_u, '(a,es13.6,a)') '    "fftw_vs_klu_imex3_rel_l2_diff": ', vrep%fftw_vs_klu_imex3, ','
    write(out_u, '(a,es13.6)')   '    "fftw_vs_klu_imex4_rel_l2_diff": ', vrep%fftw_vs_klu_imex4
  else
    write(out_u, '(a)') '    "fftw_vs_klu_imex3_rel_l2_diff": null,'
    write(out_u, '(a)') '    "fftw_vs_klu_imex4_rel_l2_diff": null'
  end if
  write(out_u, '(a)') '  },'
  write(out_u, '(a)') '  "cases": ['

  do ci = 1, NUM_CASES
    write(0, '(a,a,a,i0,a,a,a)') '[fortran_bench] running ', trim(cases(ci)%id), &
      ' (n=', cases(ci)%n, ', kind=', trim(linear_kind_str(cases(ci)%lin_kind)), ')...'

    allocate(traj_buf(cases(ci)%n, NUM_EVAL))
    call reset_arm_case_results(arm_res)

    do ai = 1, NUM_ARMS
      if (.not. arm_applicable(arms(ai), cases(ci))) then
        arm_res(ai)%applicable = .false.
        cycle
      end if
      arm_res(ai)%applicable = .true.

      if (alloc_audit .and. preload_ok) then
        call run_arm_alloc_audit(cases(ci), arms(ai), arm_res(ai))
        cycle
      end if

      if (cases(ci)%case_kind == CASE_ADV3) then
        min_tgt = 1.0d-9
      else
        min_tgt = 1.0d-8
      end if
      call run_arm_sweep(cases(ci), arms(ai), traj_buf, min_tgt, arm_res(ai))

      ! Pick coarsest rtol achieving err <= target
      do ti = 1, cases(ci)%ntargets
        do ri = 1, arm_res(ai)%n_sweep
          if (arm_res(ai)%sweep(ri)%success .and. &
              arm_res(ai)%sweep(ri)%err_dense_l2 <= cases(ci)%targets(ti)) then
            arm_res(ai)%dense_win_idx(ti) = ri
            exit
          end if
        end do
        do ri = 1, arm_res(ai)%n_sweep
          if (arm_res(ai)%sweep(ri)%success .and. &
              arm_res(ai)%sweep(ri)%err_endpoint_l2 <= cases(ci)%targets(ti)) then
            arm_res(ai)%ep_win_idx(ti) = ri
            exit
          end if
        end do
      end do
    end do

    deallocate(traj_buf)

    if (.not. alloc_audit) then
      call run_paired_timing(cases(ci), arms, arm_res, .false.)
      call run_paired_timing(cases(ci), arms, arm_res, .true.)
    end if

    write(out_u, '(a)') '    {'
    write(out_u, '(a,a,a)') '      "case_id": "', trim(cases(ci)%id), '",'
    write(out_u, '(a,i0,a)') '      "n": ', cases(ci)%n, ','
    write(out_u, '(a,i0,a)') '      "nnz": ', cases(ci)%nnz, ','
    write(out_u, '(a,es18.11,a)') '      "tf": ', cases(ci)%tf, ','
    write(out_u, '(a,a,a)') '      "linear_kind": "', trim(linear_kind_str(cases(ci)%lin_kind)), '",'
    write(out_u, '(a,a,a)') '      "supports_krylov_track": ', trim(bool_json(cases(ci)%supports_krylov)), ','
    write(out_u, '(a)') '      "arms": {'

    first_arm = .true.
    do ai = 1, NUM_ARMS
      if (.not. arm_res(ai)%applicable) cycle
      if (.not. first_arm) write(out_u, '(a)') ','
      first_arm = .false.
      call write_arm_json(out_u, cases(ci), arms(ai), arm_res(ai))
    end do
    write(out_u, '(a)') ''
    write(out_u, '(a)') '      }'
    if (ci < NUM_CASES) then
      write(out_u, '(a)') '    },'
    else
      write(out_u, '(a)') '    }'
    end if
  end do

  write(out_u, '(a)') '  ]'
  write(out_u, '(a)') '}'
  close(out_u)

  call cleanup_all_cases(cases)
  close(17)

contains

  character(len=5) function bool_json(flag)
    logical, intent(in) :: flag
    if (flag) then
      bool_json = 'true'
    else
      bool_json = 'false'
    end if
  end function bool_json

  subroutine init_arms(a)
    type(ArmSpec), intent(out) :: a(NUM_ARMS)
    a(1) = ArmSpec('fortran-farkode-ark324-fftw', FAM_FARKODE_FFTW, &
      ARKODE_ARK324L2SA_DIRK_4_2_3, ARKODE_ARK324L2SA_ERK_4_2_3, &
      'farkode_fftw', 'ARK324L2SA', 'same_backend_spectral_fft')
    a(2) = ArmSpec('fortran-farkode-ark436-fftw', FAM_FARKODE_FFTW, &
      ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4, &
      'farkode_fftw', 'ARK436L2SA', 'same_backend_spectral_fft')
    a(3) = ArmSpec('fortran-farkode-ark548-fftw', FAM_FARKODE_FFTW, &
      ARKODE_ARK548L2SA_DIRK_8_4_5, ARKODE_ARK548L2SA_ERK_8_4_5, &
      'farkode_fftw', 'ARK548L2SA', 'same_backend_spectral_fft')
    a(4) = ArmSpec('fortran-farkode-ark436-klu', FAM_FARKODE_KLU, &
      ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4, &
      'farkode_klu', 'ARK436L2SA', 'cross_backend_general_sparse')
    a(5) = ArmSpec('fortran-farkode-ark548-klu', FAM_FARKODE_KLU, &
      ARKODE_ARK548L2SA_DIRK_8_4_5, ARKODE_ARK548L2SA_ERK_8_4_5, &
      'farkode_klu', 'ARK548L2SA', 'cross_backend_general_sparse')
    a(6) = ArmSpec('fortran-farkode-ark436-spgmr', FAM_FARKODE_SPGMR, &
      ARKODE_ARK436L2SA_DIRK_6_3_4, ARKODE_ARK436L2SA_ERK_6_3_4, &
      'farkode_spgmr', 'ARK436L2SA', 'matrix_free_krylov')
    a(7) = ArmSpec('fortran-farkode-ark548-spgmr', FAM_FARKODE_SPGMR, &
      ARKODE_ARK548L2SA_DIRK_8_4_5, ARKODE_ARK548L2SA_ERK_8_4_5, &
      'farkode_spgmr', 'ARK548L2SA', 'matrix_free_krylov')
    a(8) = ArmSpec('fortran-irkc', FAM_IRKC, 0_c_int, 0_c_int, &
      'irkc_chebyshev', 'IRKC-2(1)', 'reversed_split_imex_chebyshev')
    a(9) = ArmSpec('fortran-pirock', FAM_PIROCK, 0_c_int, 0_c_int, &
      'pirock_chebyshev', 'PIROCK-2', 'reversed_split_imex_chebyshev')
    a(10) = ArmSpec('fortran-hairer-rodas', FAM_RODAS, 0_c_int, 0_c_int, &
      'hairer_rodas', 'RODAS-4(3)', 'non_peer_dense_scaling')
  end subroutine init_arms

  logical function arm_applicable(arm, ctx)
    type(ArmSpec), intent(in) :: arm
    type(CaseCtx), intent(in) :: ctx
    select case (arm%family)
      case (FAM_FARKODE_FFTW)
        arm_applicable = ctx%has_fftw
      case (FAM_FARKODE_KLU)
        arm_applicable = .true.
      case (FAM_FARKODE_SPGMR)
        arm_applicable = ctx%supports_krylov
      case (FAM_IRKC)
        arm_applicable = ctx%irkc_eligible
      case (FAM_PIROCK)
        arm_applicable = .true.
      case (FAM_RODAS)
        arm_applicable = ctx%rodas_eligible
      case default
        arm_applicable = .false.
    end select
  end function arm_applicable

  subroutine reset_arm_case_results(ar)
    type(ArmCaseResult), intent(out) :: ar(NUM_ARMS)
    integer :: a
    do a = 1, NUM_ARMS
      ar(a)%applicable = .false.
      ar(a)%setup_ms = 0.0d0
      ar(a)%has_alloc = .false.
      ar(a)%hot_alloc_calls = 0
      ar(a)%hot_alloc_bytes = 0
      ar(a)%n_sweep = 0
      ar(a)%dense_win_idx = 0
      ar(a)%ep_win_idx = 0
      ar(a)%dense_sc = 0
      ar(a)%ep_sc = 0
    end do
  end subroutine reset_arm_case_results

  subroutine cleanup_all_cases(cs)
    type(CaseCtx), intent(inout) :: cs(NUM_CASES)
    integer :: c
    do c = 1, NUM_CASES
      if (cs(c)%has_fftw) call free_fftw_plan_data(cs(c)%fftw)
    end do
  end subroutine cleanup_all_cases

  ! --------------------------------------------------------------------------
  ! FARKode Runner Creation, Execution, Destruction
  ! --------------------------------------------------------------------------
  subroutine farkode_runner_create(ctx, arm, rtol, atol, r)
    type(CaseCtx), target, intent(inout) :: ctx
    type(ArmSpec), intent(in) :: arm
    real(c_double), intent(in) :: rtol, atol
    type(FarkodeRunner), intent(out) :: r
    real(c_double) :: t0
    integer(c_int) :: ierr
    type(c_ptr) :: data_p, cp_p, ri_p
    integer(c_int64_t), pointer :: ap(:), ai(:)

    t0 = c_monotonic_sec()
    allocate(r%ybuf(ctx%n))
    r%ybuf = ctx%y0

    ierr = FSUNContext_Create(c_null_ptr, r%sunctx)
    if (ierr /= 0_c_int) then
      write(0, '(a)') 'FATAL: FSUNContext_Create failed'
      stop 2
    end if
    r%yvec => FN_VMake_Serial(ctx%n, r%ybuf, r%sunctx)
    r%arkmem = FARKStepCreate(c_funloc(farkode_fe_cb), c_funloc(farkode_fi_cb), &
                              0.0d0, r%yvec, r%sunctx)
    if (.not. c_associated(r%arkmem)) then
      write(0, '(a)') 'FATAL: FARKStepCreate failed'
      stop 2
    end if

    ierr = c_farkode_set_quiet_err_handler(r%arkmem)
    ierr = FARKStepSetUserData(r%arkmem, c_loc(ctx))
    ierr = FARKStepSetTableNum(r%arkmem, arm%itable, arm%etable)
    if (ierr /= ARK_SUCCESS) then
      write(0, '(a,a)') 'FATAL: FARKStepSetTableNum failed for ', trim(arm%name)
      stop 2
    end if
    ierr = FARKStepSetMaxNumSteps(r%arkmem, 50000_c_long)
    ierr = FARKStepSStolerances(r%arkmem, rtol, atol)

    if (arm%family == FAM_FARKODE_FFTW) then
      r%ls_cptr = c_make_fortran_embedded_linsol(r%arkmem, r%sunctx, &
        c_funloc(farkode_fftw_setup_cb), c_funloc(farkode_fftw_solve_cb), c_loc(ctx))
      r%ls_is_c_embedded = .true.
      ierr = c_farkode_set_linear_solver_null_mat(r%arkmem, r%ls_cptr)
      if (ierr /= ARK_SUCCESS) then
        write(0, '(a)') 'FATAL: FARKStepSetLinearSolver (FFTW) failed'
        stop 2
      end if
    else if (arm%family == FAM_FARKODE_KLU) then
      r%Amat => FSUNSparseMatrix(ctx%n, ctx%n, ctx%a_nnz, CSC_MAT, r%sunctx)
      call c_sunsparse_get_ptrs(c_loc(r%Amat), data_p, cp_p, ri_p)
      call c_f_pointer(cp_p, ap, [ctx%n + 1_c_int64_t])
      call c_f_pointer(ri_p, ai, [ctx%a_nnz])
      ap = ctx%a_col_ptr
      ai = ctx%a_row_idx
      r%LS => FSUNLinSol_KLU(r%yvec, r%Amat, r%sunctx)
      r%ls_is_c_embedded = .false.
      ierr = FARKStepSetLinearSolver(r%arkmem, r%LS, r%Amat)
      if (ierr /= ARK_SUCCESS) then
        write(0, '(a)') 'FATAL: FARKStepSetLinearSolver (KLU) failed'
        stop 2
      end if
      ierr = FARKStepSetLinSysFn(r%arkmem, c_funloc(farkode_linsys_klu_cb))
      if (ierr /= ARK_SUCCESS) then
        write(0, '(a)') 'FATAL: FARKStepSetLinSysFn failed'
        stop 2
      end if
    else
      r%LS => FSUNLinSol_SPGMR(r%yvec, SUN_PREC_NONE, 30_c_int, r%sunctx)
      r%ls_is_c_embedded = .false.
      ierr = c_farkode_set_linear_solver_null_mat(r%arkmem, c_loc(r%LS))
      if (ierr /= ARK_SUCCESS) then
        write(0, '(a)') 'FATAL: FARKStepSetLinearSolver (SPGMR) failed'
        stop 2
      end if
      ierr = c_farkode_set_jactimes_null_setup(r%arkmem, c_funloc(farkode_jtimes_cb))
      if (ierr /= ARK_SUCCESS) then
        write(0, '(a)') 'FATAL: FARKStepSetJacTimes failed'
        stop 2
      end if
    end if

    ierr = FARKStepSetLinear(r%arkmem, 0_c_int)
    if (ierr /= ARK_SUCCESS) then
      write(0, '(a)') 'FATAL: FARKStepSetLinear failed'
      stop 2
    end if

    r%setup_ms = (c_monotonic_sec() - t0) * 1000.0d0
    if (arm%family == FAM_FARKODE_FFTW .and. ctx%has_fftw) then
      r%setup_ms = r%setup_ms + ctx%fftw%setup_ms
    end if
  end subroutine farkode_runner_create

  subroutine farkode_runner_destroy(r)
    type(FarkodeRunner), intent(inout) :: r
    integer(c_int) :: ierr
    type(SUNLinearSolver), pointer :: ls_tmp

    if (c_associated(r%arkmem)) call FARKStepFree(r%arkmem)
    if (r%ls_is_c_embedded) then
      if (c_associated(r%ls_cptr)) then
        call c_f_pointer(r%ls_cptr, ls_tmp)
        ierr = FSUNLinSolFree(ls_tmp)
        r%ls_cptr = c_null_ptr
      end if
    else
      if (associated(r%LS)) then
        ierr = FSUNLinSolFree(r%LS)
        nullify(r%LS)
      end if
    end if
    if (associated(r%Amat)) then
      call FSUNMatDestroy(r%Amat)
      nullify(r%Amat)
    end if
    if (associated(r%yvec)) then
      call FN_VDestroy(r%yvec)
      nullify(r%yvec)
    end if
    if (c_associated(r%sunctx)) then
      ierr = FSUNContext_Free(r%sunctx)
      r%sunctx = c_null_ptr
    end if
    if (allocated(r%ybuf)) deallocate(r%ybuf)
  end subroutine farkode_runner_destroy

  function farkode_run_once(ctx, r, rtol, atol, traj_out, record_traj, audit_alloc, &
      alloc_calls, alloc_bytes) result(res)
    type(CaseCtx), target, intent(inout) :: ctx
    type(FarkodeRunner), intent(inout) :: r
    real(c_double), intent(in) :: rtol, atol
    real(c_double), intent(inout), optional :: traj_out(:,:)
    logical, intent(in) :: record_traj, audit_alloc
    integer(c_int64_t), intent(out), optional :: alloc_calls, alloc_bytes
    type(SolveResult) :: res
    integer :: k
    integer(c_int) :: flag, ierr
    real(c_double) :: tret(1), t_start, t_end
    integer(c_long) :: nsteps(1), nacc(1), netf(1), nfe(1), nfi(1), nls(1), nni(1), nli(1), njv(1)

    res%rtol = rtol
    res%atol = atol
    res%err_dense_l2 = ieee_value(0.0d0, ieee_positive_inf)
    res%err_endpoint_l2 = ieee_value(0.0d0, ieee_positive_inf)

    r%ybuf = ctx%y0
    ierr = FARKStepReInit(r%arkmem, c_funloc(farkode_fe_cb), c_funloc(farkode_fi_cb), 0.0d0, r%yvec)
    ierr = FARKStepSStolerances(r%arkmem, rtol, atol)
    ierr = FARKStepSetStopTime(r%arkmem, ctx%tf)

    ctx%wall_cap_s = SOLVE_WALL_CAP_S
    ctx%wall_cap_hit = .false.
    ctx%fe_calls = 0_c_int64_t
    ctx%fi_calls = 0_c_int64_t

    if (audit_alloc) call c_alloc_counter_start()
    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start

    res%success = .true.
    res%flag = ARK_SUCCESS
    do k = 1, NUM_EVAL
      if (k == 1 .and. ctx%t_eval(1) == 0.0d0) then
        if (record_traj .and. present(traj_out)) traj_out(:, 1) = ctx%y0
        cycle
      end if
      tret(1) = 0.0d0
      flag = FARKStepEvolve(r%arkmem, ctx%t_eval(k), r%yvec, tret, ARK_NORMAL)
      if (flag < 0_c_int) then
        res%success = .false.
        res%flag = int(flag)
        exit
      end if
      if (.not. all_finite(r%ybuf, ctx%n)) then
        res%success = .false.
        res%flag = -99
        exit
      end if
      if (record_traj .and. present(traj_out)) traj_out(:, k) = r%ybuf
    end do

    t_end = c_monotonic_sec()
    if (audit_alloc .and. present(alloc_calls) .and. present(alloc_bytes)) then
      call c_alloc_counter_stop(alloc_calls, alloc_bytes)
    end if

    res%wall_ms = (t_end - t_start) * 1000.0d0
    res%wall_cap_hit = ctx%wall_cap_hit
    if (res%flag == -1) res%max_steps_hit = .true. ! ARK_TOO_MUCH_WORK == -1

    ierr = FARKStepGetNumSteps(r%arkmem, nsteps)
    ierr = FARKStepGetNumAccSteps(r%arkmem, nacc)
    ierr = FARKStepGetNumErrTestFails(r%arkmem, netf)
    ierr = FARKStepGetNumRhsEvals(r%arkmem, nfe, nfi)
    ierr = FARKStepGetNumLinSolvSetups(r%arkmem, nls)
    ierr = FARKStepGetNumNonlinSolvIters(r%arkmem, nni)
    ierr = FARKStepGetNumLinIters(r%arkmem, nli)
    ierr = FARKStepGetNumJtimesEvals(r%arkmem, njv)

    res%nsteps     = int(nsteps(1), c_int64_t)
    res%nacc       = int(nacc(1), c_int64_t)
    res%netfails   = int(netf(1), c_int64_t)
    res%nfe        = int(nfe(1), c_int64_t)
    res%nfi        = int(nfi(1), c_int64_t)
    res%nlinsetups = int(nls(1), c_int64_t)
    res%nniters    = int(nni(1), c_int64_t)
    res%nliters    = int(nli(1), c_int64_t)
    res%njvevals   = int(njv(1), c_int64_t)

    if (res%success .and. record_traj .and. present(traj_out)) then
      call compute_traj_errors(ctx, traj_out, res%err_dense_l2, res%err_endpoint_l2)
    end if
  end function farkode_run_once

  ! --------------------------------------------------------------------------
  ! Netlib IRKC Runner (Pure Fortran 90 MODULE IRKC_M, Reversed-Split IMEX-Chebyshev)
  ! --------------------------------------------------------------------------
  function irkc_run_once(ctx, rtol, atol, traj_out, record_traj, audit_alloc, &
      alloc_calls, alloc_bytes) result(res)
    type(CaseCtx), target, intent(inout) :: ctx
    real(c_double), intent(in) :: rtol, atol
    real(c_double), intent(inout), optional :: traj_out(:,:)
    logical, intent(in) :: record_traj, audit_alloc
    integer(c_int64_t), intent(out), optional :: alloc_calls, alloc_bytes
    type(SolveResult) :: res
    type(irkc_sol) :: sol
    real(c_double), allocatable :: y_int(:), y_tmp(:), y_sm(:)
    real(c_double) :: t_start, t_end, tol_t, tk
    integer :: next_k
    integer(c_int64_t) :: ncell

    res%rtol = rtol
    res%atol = atol
    res%err_dense_l2 = ieee_value(0.0d0, ieee_positive_inf)
    res%err_endpoint_l2 = ieee_value(0.0d0, ieee_positive_inf)

    allocate(y_int(ctx%n), y_tmp(ctx%n), y_sm(ctx%n))
    call to_interleaved(ctx%npdes, ctx%n, ctx%y0, y_int)

    g_ctx => ctx
    g_reac_calls = 0_c_int64_t
    g_reac_jac_calls = 0_c_int64_t
    ctx%wall_cap_s = SOLVE_WALL_CAP_S
    ctx%wall_cap_hit = .false.
    tol_t = 1.0d-13 * max(1.0d0, ctx%tf)

    if (audit_alloc) call c_alloc_counter_start()
    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start

    sol = irkc_set(0.0d0, y_int, ctx%tf, re=rtol, ae=atol, one_step=.true., &
                   constant_j=.true., stop_on_error=.false., npdes=ctx%npdes)

    next_k = 1
    if (record_traj .and. present(traj_out) .and. ctx%t_eval(1) == 0.0d0) then
      traj_out(:, 1) = ctx%y0
      next_k = 2
    else if (ctx%t_eval(1) == 0.0d0) then
      next_k = 2
    end if

    res%success = .true.
    res%flag = 0
    do while (.not. sol%done)
      call irkc(sol, irkc_fe, irkc_fi, irkc_spcrad)
      if (sol%err_flag /= 0) then
        res%success = .false.
        res%flag = sol%err_flag
        exit
      end if
      if (.not. all_finite(sol%y, ctx%n)) then
        res%success = .false.
        res%flag = -99
        exit
      end if
      if (sol%nsteps >= 50000) then
        res%success = .false.
        res%max_steps_hit = .true.
        res%flag = -10
        exit
      end if
      if (c_monotonic_sec() - t_start > SOLVE_WALL_CAP_S) then
        res%success = .false.
        res%wall_cap_hit = .true.
        res%flag = -20
        exit
      end if

      if (record_traj .and. present(traj_out)) then
        do while (next_k <= NUM_EVAL)
          tk = ctx%t_eval(next_k)
          if (tk > sol%t + tol_t) exit
          if (abs(tk - sol%t) <= tol_t) then
            y_tmp = sol%y
          else
            y_tmp = irkc_val(sol, tk)
          end if
          call from_interleaved(ctx%npdes, ctx%n, y_tmp, y_sm)
          traj_out(:, next_k) = y_sm
          next_k = next_k + 1
        end do
      end if
    end do

    if (res%success .and. next_k <= NUM_EVAL) then
      do while (next_k <= NUM_EVAL)
        if (record_traj .and. present(traj_out)) then
          call from_interleaved(ctx%npdes, ctx%n, sol%y, y_sm)
          traj_out(:, next_k) = y_sm
        end if
        next_k = next_k + 1
      end do
    end if

    t_end = c_monotonic_sec()
    if (audit_alloc .and. present(alloc_calls) .and. present(alloc_bytes)) then
      call c_alloc_counter_stop(alloc_calls, alloc_bytes)
    end if

    ncell = ctx%n / int(ctx%npdes, c_int64_t)
    res%wall_ms    = (t_end - t_start) * 1000.0d0
    res%nsteps     = int(sol%nsteps, c_int64_t)
    res%nacc       = int(sol%naccpt, c_int64_t)
    res%netfails   = int(sol%nrejct, c_int64_t)
    res%nfi        = int(sol%nfe, c_int64_t)  ! Explicit Chebyshev diffusion L*y evals
    res%nreac      = g_reac_calls / ncell     ! Full-vector equivalent implicit reaction evals
    res%nfe        = res%nreac
    res%nreac_jac  = g_reac_jac_calls / ncell ! Full-vector equivalent cell-local reaction Jacobians
    res%nlinsetups = res%nreac_jac

    if (res%success .and. record_traj .and. present(traj_out)) then
      call compute_traj_errors(ctx, traj_out, res%err_dense_l2, res%err_endpoint_l2)
    end if
    deallocate(y_int, y_tmp, y_sm)
  end function irkc_run_once

  ! --------------------------------------------------------------------------
  ! Abdulle-Vilmart PIROCK Runner (Pure Fortran 77/90 3-Way Partitioned IMEX-Chebyshev)
  ! Uses native IWORK(3)=0 continuous controller across the 11 output intervals
  ! [t_eval(k), t_eval(k+1)] so rockcore retains full memory/facd/facmax control
  ! and produces exact nodal output with 0 heap allocations.
  ! --------------------------------------------------------------------------
  subroutine eval_total_rhs_interleaved(ctx, t, y_int, f_int, tmp_d, tmp_a)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t, y_int(*)
    real(c_double), intent(out) :: f_int(*)
    real(c_double), intent(inout) :: tmp_d(*), tmp_a(*)
    integer(c_int64_t) :: n
    integer :: ix
    real(c_double) :: yg1(1), dyg1(1), dummy_j1(1, 1)
    real(c_double) :: yg2(2), dyg2(2), dummy_j2(2, 2)

    n = ctx%n
    call eval_pirock_diffusion(ctx, y_int, tmp_d)
    if (ctx%pirock_has_adv) then
      call eval_pirock_advection(ctx, t, y_int, tmp_a)
      f_int(1:n) = tmp_d(1:n) + tmp_a(1:n)
    else
      f_int(1:n) = tmp_d(1:n)
    end if
    if (ctx%npdes == 1) then
      do ix = 1, int(n)
        yg1(1) = y_int(ix)
        call eval_reaction_cell(ctx, ix, 1, t, yg1, dyg1, .false., dummy_j1)
        f_int(ix) = f_int(ix) + dyg1(1)
      end do
    else
      do ix = 1, int(n), 2
        yg2(1) = y_int(ix)
        yg2(2) = y_int(ix + 1)
        call eval_reaction_cell(ctx, ix, 2, t, yg2, dyg2, .false., dummy_j2)
        f_int(ix)     = f_int(ix)     + dyg2(1)
        f_int(ix + 1) = f_int(ix + 1) + dyg2(2)
      end do
    end if
  end subroutine eval_total_rhs_interleaved

  function pirock_run_once(ctx, rtol, atol, work, frjac, ijac, y_int, y_old, f_old, f_new, &
      y_h, tmp_d, tmp_a, y_sm, traj_out, record_traj, audit_alloc, alloc_calls, alloc_bytes) result(res)
    type(CaseCtx), target, intent(inout) :: ctx
    real(c_double), intent(in) :: rtol, atol
    real(c_double), intent(inout) :: work(:), frjac(:), y_int(:), y_old(:), f_old(:), f_new(:)
    real(c_double), intent(inout) :: y_h(:), tmp_d(:), tmp_a(:), y_sm(:)
    integer, intent(inout) :: ijac(:)
    real(c_double), intent(inout), optional :: traj_out(:,:)
    logical, intent(in) :: record_traj, audit_alloc
    integer(c_int64_t), intent(out), optional :: alloc_calls, alloc_bytes
    type(SolveResult) :: res

    integer :: iwork(25), idid, k
    real(c_double) :: t, t_next, h, atol_arr(1), rtol_arr(1), t_start, t_end, tol_t
    integer(c_int64_t) :: tot_nsteps, tot_nacc, tot_nrej, ncell

    res%rtol = rtol
    res%atol = atol
    res%err_dense_l2 = ieee_value(0.0d0, ieee_positive_inf)
    res%err_endpoint_l2 = ieee_value(0.0d0, ieee_positive_inf)

    call to_interleaved(ctx%npdes, ctx%n, ctx%y0, y_int)
    g_ctx => ctx
    g_reac_calls = 0_c_int64_t
    g_reac_jac_calls = 0_c_int64_t
    g_diff_calls = 0_c_int64_t
    g_adv_calls = 0_c_int64_t
    ctx%wall_cap_s = SOLVE_WALL_CAP_S
    ctx%wall_cap_hit = .false.
    tol_t = 1.0d-13 * max(1.0d0, ctx%tf)

    iwork = 0
    iwork(1)  = 1 ! external RHODIFF / RHOADV
    iwork(2)  = 1 ! constant diffusion Jacobian
    iwork(3)  = 0 ! continuous integration over each [t_eval(k), t_eval(k+1)] interval
    iwork(4)  = 0 ! scalar tolerances
    iwork(19) = 2 ! adaptive stepsize control with memory
    if (ctx%pirock_has_adv) then
      iwork(20) = 1
    else
      iwork(20) = 0
    end if
    iwork(21) = 1 ! implicit cell-local stiff reaction FR
    iwork(22) = 0 ! no noise
    iwork(23) = 0 ! quiet
    iwork(24) = 0 ! symmetric diffusion (ADV-4 skew part is in FA)

    atol_arr(1) = atol
    rtol_arr(1) = rtol
    t = 0.0d0
    h = min(1.0d-4, 0.01d0 * ctx%tf)

    tot_nsteps = 0_c_int64_t
    tot_nacc = 0_c_int64_t
    tot_nrej = 0_c_int64_t

    if (audit_alloc) call c_alloc_counter_start()
    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start

    res%success = .true.
    res%flag = 1

    if (record_traj .and. present(traj_out) .and. ctx%t_eval(1) == 0.0d0) then
      traj_out(:, 1) = ctx%y0
    end if

    do k = 2, NUM_EVAL
      t_next = ctx%t_eval(k)
      if (t_next <= t + tol_t) then
        if (record_traj .and. present(traj_out)) then
          call from_interleaved(ctx%npdes, ctx%n, y_int, y_sm)
          traj_out(:, k) = y_sm
        end if
        cycle
      end if
      if (h > t_next - t) h = t_next - t
      if (h < 1.0d-12) h = min(1.0d-7, t_next - t)

      call pirock(int(ctx%n), ctx%npdes, t, t_next, h, y_int, &
                  pirock_fd, pirock_fd2, pirock_fa, pirock_fr, pirock_fw, &
                  atol_arr, rtol_arr, frjac, ijac, work, iwork, idid)

      tot_nsteps = tot_nsteps + int(iwork(6), c_int64_t)
      tot_nacc   = tot_nacc   + int(iwork(7), c_int64_t)
      tot_nrej   = tot_nrej   + int(iwork(8), c_int64_t)

      if (ctx%wall_cap_hit .or. (c_monotonic_sec() - t_start > SOLVE_WALL_CAP_S)) then
        res%success = .false.
        res%wall_cap_hit = .true.
        res%flag = -20
        exit
      end if
      if (idid < 0) then
        res%success = .false.
        res%flag = idid
        exit
      end if
      if (.not. all_finite(y_int, ctx%n)) then
        res%success = .false.
        res%flag = -99
        exit
      end if
      if (tot_nsteps >= 50000_c_int64_t) then
        res%success = .false.
        res%max_steps_hit = .true.
        res%flag = -10
        exit
      end if

      if (record_traj .and. present(traj_out)) then
        call from_interleaved(ctx%npdes, ctx%n, y_int, y_sm)
        traj_out(:, k) = y_sm
      end if
    end do

    t_end = c_monotonic_sec()
    if (audit_alloc .and. present(alloc_calls) .and. present(alloc_bytes)) then
      call c_alloc_counter_stop(alloc_calls, alloc_bytes)
    end if

    ncell = ctx%n / int(ctx%npdes, c_int64_t)
    res%wall_ms    = (t_end - t_start) * 1000.0d0
    res%nsteps     = tot_nsteps
    res%nacc       = tot_nacc
    res%netfails   = tot_nrej
    res%nfi        = g_diff_calls             ! Direct 64-bit count of Chebyshev diffusion FD calls
    res%nfa        = g_adv_calls              ! Direct 64-bit count of advection FA calls (incl. rkstep0)
    res%nreac      = g_reac_calls / ncell     ! Full-vector equivalent implicit reaction FR evals
    res%nfe        = res%nfa + res%nreac
    res%nreac_jac  = g_reac_jac_calls / ncell
    res%nlinsetups = res%nreac_jac

    if (res%success .and. record_traj .and. present(traj_out)) then
      call compute_traj_errors(ctx, traj_out, res%err_dense_l2, res%err_endpoint_l2)
    end if
  end function pirock_run_once

  ! --------------------------------------------------------------------------
  ! Hairer & Wanner RODAS Runner (Unsplit 4(3) Rosenbrock + LAPACK + CONTRO)
  ! --------------------------------------------------------------------------
  function rodas_run_once(ctx, rtol, atol, work, iwork, y_buf, traj_out, record_traj, &
      audit_alloc, alloc_calls, alloc_bytes) result(res)
    type(CaseCtx), target, intent(inout) :: ctx
    real(c_double), intent(in) :: rtol, atol
    real(c_double), intent(inout) :: work(:), y_buf(:)
    integer, intent(inout) :: iwork(:)
    real(c_double), target, intent(inout), optional :: traj_out(:,:)
    logical, intent(in) :: record_traj, audit_alloc
    integer(c_int64_t), intent(out), optional :: alloc_calls, alloc_bytes
    type(SolveResult) :: res

    integer :: n_int, ifcn, itol, ijac, mljac, mujac, idfx, imas, mlmas, mumas, iout, idid
    integer :: lwork, liwork, ipar(1)
    real(c_double) :: x, xend, h, rtol_arr(1), atol_arr(1), rpar(1), t_start, t_end

    res%rtol = rtol
    res%atol = atol
    res%err_dense_l2 = ieee_value(0.0d0, ieee_positive_inf)
    res%err_endpoint_l2 = ieee_value(0.0d0, ieee_positive_inf)

    n_int  = int(ctx%n)
    lwork  = size(work)
    liwork = size(iwork)
    y_buf  = ctx%y0
    work(1:20)  = 0.0d0
    iwork(1:20) = 0
    iwork(1) = 50000 ! max steps
    iwork(2) = 1     ! standard Hairer-Wanner RODAS
    iwork(3) = 1     ! Gustafsson predictive stepsize controller

    if (ctx%autonomous) then
      ifcn = 0
      idfx = 0
    else
      ifcn = 1
      idfx = 1
    end if
    itol = 0
    ijac = 1 ! analytical Jacobian
    if (ctx%case_kind == CASE_IMEX6) then
      mljac = 1
      mujac = 1
    else
      mljac = n_int
      mujac = n_int
    end if
    imas  = 0
    mlmas = 0
    mumas = 0
    iout  = 1

    x = 0.0d0
    xend = ctx%tf
    h = 1.0d-4
    rtol_arr(1) = rtol
    atol_arr(1) = atol
    rpar(1) = 0.0d0
    ipar(1) = 0

    g_ctx => ctx
    g_next_eval = 1
    g_rodas_bad = .false.
    g_record_traj = record_traj .and. present(traj_out)
    if (g_record_traj) then
      g_traj_out => traj_out
    else
      nullify(g_traj_out)
    end if
    ctx%wall_cap_s = SOLVE_WALL_CAP_S
    ctx%wall_cap_hit = .false.

    if (audit_alloc) call c_alloc_counter_start()
    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start

    call rodas(n_int, rodas_fcn, ifcn, x, y_buf, xend, h, &
               rtol_arr, atol_arr, itol, &
               rodas_jac, ijac, mljac, mujac, &
               rodas_dfx, idfx, &
               rodas_mas, imas, mlmas, mumas, &
               rodas_solout, iout, &
               work, lwork, iwork, liwork, rpar, ipar, idid)

    t_end = c_monotonic_sec()
    if (audit_alloc .and. present(alloc_calls) .and. present(alloc_bytes)) then
      call c_alloc_counter_stop(alloc_calls, alloc_bytes)
    end if

    res%wall_ms      = (t_end - t_start) * 1000.0d0
    res%flag         = idid
    res%wall_cap_hit = ctx%wall_cap_hit
    if (idid == -2) res%max_steps_hit = .true.
    res%success      = (idid == 1) .and. (.not. ctx%wall_cap_hit) .and. (.not. g_rodas_bad) .and. &
                       all_finite(y_buf, ctx%n)

    res%nfe        = int(iwork(14), c_int64_t) ! full unsplit RHS evals
    res%nfi        = res%nfe
    res%nreac_jac  = int(iwork(15), c_int64_t) ! full analytical Jacobian evals
    res%nsteps     = int(iwork(16), c_int64_t)
    res%nacc       = int(iwork(17), c_int64_t)
    res%netfails   = int(iwork(18), c_int64_t)
    res%ndec       = int(iwork(19), c_int64_t) ! LAPACK LU factorizations
    res%nsol       = int(iwork(20), c_int64_t) ! LAPACK triangular solves
    res%nlinsetups = res%ndec

    if (res%success .and. g_record_traj) then
      do while (g_next_eval <= NUM_EVAL)
        traj_out(:, g_next_eval) = y_buf
        g_next_eval = g_next_eval + 1
      end do
      call compute_traj_errors(ctx, traj_out, res%err_dense_l2, res%err_endpoint_l2)
    end if
    nullify(g_traj_out)
  end function rodas_run_once

  subroutine compute_traj_errors(ctx, traj, err_dense, err_ep)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: traj(:,:)
    real(c_double), intent(out) :: err_dense, err_ep
    integer :: k
    real(c_double) :: e
    err_dense = 0.0d0
    do k = 1, NUM_EVAL
      e = rel_l2_err_vec(traj(:, k), ctx%y_ref(:, k), ctx%n)
      if (e > err_dense) err_dense = e
    end do
    err_ep = rel_l2_err_vec(traj(:, NUM_EVAL), ctx%y_ref(:, NUM_EVAL), ctx%n)
  end subroutine compute_traj_errors

  ! --------------------------------------------------------------------------
  ! Sweep, Alloc Audit, and Paired Interleaved Timing Drivers
  ! --------------------------------------------------------------------------
  subroutine run_arm_alloc_audit(ctx, arm, ar)
    type(CaseCtx), target, intent(inout) :: ctx
    type(ArmSpec), intent(in) :: arm
    type(ArmCaseResult), intent(inout) :: ar
    type(FarkodeRunner) :: fr
    type(SolveResult) :: sr
    integer :: lwork, liwork, n_int
    real(c_double), allocatable :: work(:), frjac(:), y_int(:), y_old(:), f_old(:), f_new(:)
    real(c_double), allocatable :: y_h(:), tmp_d(:), tmp_a(:), y_sm(:), y_buf(:)
    integer, allocatable :: ijac(:), iwork(:)

    select case (arm%family)
      case (FAM_FARKODE_FFTW, FAM_FARKODE_KLU, FAM_FARKODE_SPGMR)
        call farkode_runner_create(ctx, arm, 1.0d-5, 1.0d-7, fr)
        ar%setup_ms = fr%setup_ms
        sr = farkode_run_once(ctx, fr, 1.0d-5, 1.0d-7, record_traj=.false., audit_alloc=.false.)
        sr = farkode_run_once(ctx, fr, 1.0d-5, 1.0d-7, record_traj=.false., audit_alloc=.true., &
                              alloc_calls=ar%hot_alloc_calls, alloc_bytes=ar%hot_alloc_bytes)
        ar%has_alloc = .true.
        call farkode_runner_destroy(fr)
      case (FAM_IRKC)
        ar%setup_ms = 0.0d0
        sr = irkc_run_once(ctx, 1.0d-5, 1.0d-7, record_traj=.false., audit_alloc=.false.)
        sr = irkc_run_once(ctx, 1.0d-5, 1.0d-7, record_traj=.false., audit_alloc=.true., &
                           alloc_calls=ar%hot_alloc_calls, alloc_bytes=ar%hot_alloc_bytes)
        ar%has_alloc = .true.
      case (FAM_PIROCK)
        ar%setup_ms = 0.0d0
        allocate(work(15 * ctx%n), frjac(ctx%n * ctx%npdes), ijac(ctx%n))
        allocate(y_int(ctx%n), y_old(ctx%n), f_old(ctx%n), f_new(ctx%n))
        allocate(y_h(ctx%n), tmp_d(ctx%n), tmp_a(ctx%n), y_sm(ctx%n))
        sr = pirock_run_once(ctx, 1.0d-5, 1.0d-7, work, frjac, ijac, y_int, y_old, f_old, f_new, &
                             y_h, tmp_d, tmp_a, y_sm, record_traj=.false., audit_alloc=.false.)
        sr = pirock_run_once(ctx, 1.0d-5, 1.0d-7, work, frjac, ijac, y_int, y_old, f_old, f_new, &
                             y_h, tmp_d, tmp_a, y_sm, record_traj=.false., audit_alloc=.true., &
                             alloc_calls=ar%hot_alloc_calls, alloc_bytes=ar%hot_alloc_bytes)
        ar%has_alloc = .true.
        deallocate(work, frjac, ijac, y_int, y_old, f_old, f_new, y_h, tmp_d, tmp_a, y_sm)
      case (FAM_RODAS)
        ar%setup_ms = 0.0d0
        n_int = int(ctx%n)
        if (ctx%case_kind == CASE_IMEX6) then
          lwork = n_int * (3 + 4 + 14) + 20
        else
          lwork = 2 * n_int * n_int + 14 * n_int + 20
        end if
        liwork = n_int + 20
        allocate(work(lwork), iwork(liwork), y_buf(n_int), g_rodas_tmp(n_int))
        sr = rodas_run_once(ctx, 1.0d-5, 1.0d-7, work, iwork, y_buf, record_traj=.false., audit_alloc=.false.)
        sr = rodas_run_once(ctx, 1.0d-5, 1.0d-7, work, iwork, y_buf, record_traj=.false., audit_alloc=.true., &
                            alloc_calls=ar%hot_alloc_calls, alloc_bytes=ar%hot_alloc_bytes)
        ar%has_alloc = .true.
        deallocate(work, iwork, y_buf, g_rodas_tmp)
    end select
  end subroutine run_arm_alloc_audit

  subroutine run_arm_sweep(ctx, arm, traj_buf, min_tgt, ar)
    type(CaseCtx), target, intent(inout) :: ctx
    type(ArmSpec), intent(in) :: arm
    real(c_double), target, intent(inout) :: traj_buf(:,:)
    real(c_double), intent(in) :: min_tgt
    type(ArmCaseResult), intent(inout) :: ar

    type(FarkodeRunner) :: fr
    type(SolveResult) :: sr
    integer :: ri, lwork, liwork, n_int
    real(c_double) :: rtol, atol, t0
    real(c_double), allocatable :: work(:), frjac(:), y_int(:), y_old(:), f_old(:), f_new(:)
    real(c_double), allocatable :: y_h(:), tmp_d(:), tmp_a(:), y_sm(:), y_buf(:)
    integer, allocatable :: ijac(:), iwork(:)

    select case (arm%family)
      case (FAM_FARKODE_FFTW, FAM_FARKODE_KLU, FAM_FARKODE_SPGMR)
        call farkode_runner_create(ctx, arm, RTOL_LADDER(1), 0.01d0 * RTOL_LADDER(1), fr)
        ar%setup_ms = fr%setup_ms
        do ri = 1, NUM_RTOLS
          rtol = RTOL_LADDER(ri); atol = 0.01d0 * rtol
          sr = farkode_run_once(ctx, fr, rtol, atol, traj_out=traj_buf, record_traj=.true., audit_alloc=.false.)
          ar%n_sweep = ar%n_sweep + 1
          ar%sweep(ar%n_sweep) = sr
          if (.not. sr%success) exit
          if (sr%err_dense_l2 <= min_tgt .and. sr%err_endpoint_l2 <= min_tgt) exit
        end do
        call farkode_runner_destroy(fr)

      case (FAM_IRKC)
        ar%setup_ms = 0.0d0
        do ri = 1, NUM_RTOLS
          rtol = RTOL_LADDER(ri); atol = 0.01d0 * rtol
          sr = irkc_run_once(ctx, rtol, atol, traj_out=traj_buf, record_traj=.true., audit_alloc=.false.)
          ar%n_sweep = ar%n_sweep + 1
          ar%sweep(ar%n_sweep) = sr
          if (.not. sr%success) exit
          if (sr%err_dense_l2 <= min_tgt .and. sr%err_endpoint_l2 <= min_tgt) exit
        end do

      case (FAM_PIROCK)
        t0 = c_monotonic_sec()
        allocate(work(15 * ctx%n), frjac(ctx%n * ctx%npdes), ijac(ctx%n))
        allocate(y_int(ctx%n), y_old(ctx%n), f_old(ctx%n), f_new(ctx%n))
        allocate(y_h(ctx%n), tmp_d(ctx%n), tmp_a(ctx%n), y_sm(ctx%n))
        ar%setup_ms = (c_monotonic_sec() - t0) * 1000.0d0
        do ri = 1, NUM_RTOLS
          rtol = RTOL_LADDER(ri); atol = 0.01d0 * rtol
          sr = pirock_run_once(ctx, rtol, atol, work, frjac, ijac, y_int, y_old, f_old, f_new, &
                               y_h, tmp_d, tmp_a, y_sm, traj_out=traj_buf, record_traj=.true., audit_alloc=.false.)
          ar%n_sweep = ar%n_sweep + 1
          ar%sweep(ar%n_sweep) = sr
          if (.not. sr%success) exit
          if (sr%err_dense_l2 <= min_tgt .and. sr%err_endpoint_l2 <= min_tgt) exit
        end do
        deallocate(work, frjac, ijac, y_int, y_old, f_old, f_new, y_h, tmp_d, tmp_a, y_sm)

      case (FAM_RODAS)
        t0 = c_monotonic_sec()
        n_int = int(ctx%n)
        if (ctx%case_kind == CASE_IMEX6) then
          lwork = n_int * (3 + 4 + 14) + 20
        else
          lwork = 2 * n_int * n_int + 14 * n_int + 20
        end if
        liwork = n_int + 20
        allocate(work(lwork), iwork(liwork), y_buf(n_int), g_rodas_tmp(n_int))
        ar%setup_ms = (c_monotonic_sec() - t0) * 1000.0d0
        do ri = 1, NUM_RTOLS
          rtol = RTOL_LADDER(ri); atol = 0.01d0 * rtol
          sr = rodas_run_once(ctx, rtol, atol, work, iwork, y_buf, traj_out=traj_buf, record_traj=.true., audit_alloc=.false.)
          ar%n_sweep = ar%n_sweep + 1
          ar%sweep(ar%n_sweep) = sr
          if (.not. sr%success) exit
          if (sr%err_dense_l2 <= min_tgt .and. sr%err_endpoint_l2 <= min_tgt) exit
        end do
        deallocate(work, iwork, y_buf, g_rodas_tmp)
    end select
  end subroutine run_arm_sweep

  subroutine run_paired_timing(ctx, arm_specs, ar, is_endpoint)
    type(CaseCtx), target, intent(inout) :: ctx
    type(ArmSpec), intent(in) :: arm_specs(NUM_ARMS)
    type(ArmCaseResult), intent(inout) :: ar(NUM_ARMS)
    logical, intent(in) :: is_endpoint

    integer :: ti, ai, k, m, w, b, off, idx, n_warm, n_blk, n_int, lwork, liwork
    integer :: active_arms(NUM_ARMS), active_win(NUM_ARMS), sc(NUM_ARMS)
    real(c_double) :: rtol_a(NUM_ARMS), atol_a(NUM_ARMS), samps(BENCH_BLOCKS, NUM_ARMS), max_ms
    logical :: all_same
    type(FarkodeRunner) :: fr(NUM_ARMS)
    logical :: fr_open(NUM_ARMS)
    type(SolveResult) :: tr

    ! Reusable workspaces for PIROCK & RODAS during paired timing
    real(c_double), allocatable :: p_work(:), p_frjac(:), y_int(:), y_old(:), f_old(:), f_new(:)
    real(c_double), allocatable :: y_h(:), tmp_d(:), tmp_a(:), y_sm(:)
    integer, allocatable :: p_ijac(:)
    real(c_double), allocatable :: r_work(:), r_ybuf(:)
    integer, allocatable :: r_iwork(:)
    logical :: has_pirock, has_rodas

    do ti = 1, ctx%ntargets
      k = 0
      all_same = is_endpoint
      max_ms = 0.0d0
      has_pirock = .false.
      has_rodas  = .false.

      do ai = 1, NUM_ARMS
        if (.not. ar(ai)%applicable) cycle
        if (is_endpoint) then
          w = ar(ai)%ep_win_idx(ti)
        else
          w = ar(ai)%dense_win_idx(ti)
        end if
        if (w > 0) then
          k = k + 1
          active_arms(k) = ai
          active_win(k)  = w
          if (ar(ai)%sweep(w)%wall_ms > max_ms) max_ms = ar(ai)%sweep(w)%wall_ms
          if (is_endpoint .and. ar(ai)%dense_win_idx(ti) /= w) all_same = .false.
          if (arm_specs(ai)%family == FAM_PIROCK) has_pirock = .true.
          if (arm_specs(ai)%family == FAM_RODAS)  has_rodas  = .true.
        end if
      end do
      if (k == 0) cycle

      if (is_endpoint .and. all_same) then
        do m = 1, k
          ai = active_arms(m)
          ar(ai)%ep_median_ms(ti) = ar(ai)%dense_median_ms(ti)
          ar(ai)%ep_min_ms(ti)    = ar(ai)%dense_min_ms(ti)
          ar(ai)%ep_sc(ti)        = ar(ai)%dense_sc(ti)
          ar(ai)%ep_samples(1:ar(ai)%ep_sc(ti), ti) = ar(ai)%dense_samples(1:ar(ai)%dense_sc(ti), ti)
        end do
        cycle
      end if

      fr_open = .false.
      sc = 0
      do m = 1, k
        ai = active_arms(m)
        rtol_a(m) = ar(ai)%sweep(active_win(m))%rtol
        atol_a(m) = ar(ai)%sweep(active_win(m))%atol
        if (arm_specs(ai)%family <= FAM_FARKODE_SPGMR) then
          call farkode_runner_create(ctx, arm_specs(ai), rtol_a(m), atol_a(m), fr(m))
          fr_open(m) = .true.
        end if
      end do

      if (has_pirock) then
        allocate(p_work(15 * ctx%n), p_frjac(ctx%n * ctx%npdes), p_ijac(ctx%n))
        allocate(y_int(ctx%n), y_old(ctx%n), f_old(ctx%n), f_new(ctx%n))
        allocate(y_h(ctx%n), tmp_d(ctx%n), tmp_a(ctx%n), y_sm(ctx%n))
      end if
      if (has_rodas) then
        n_int = int(ctx%n)
        if (ctx%case_kind == CASE_IMEX6) then
          lwork = n_int * (3 + 4 + 14) + 20
        else
          lwork = 2 * n_int * n_int + 14 * n_int + 20
        end if
        liwork = n_int + 20
        allocate(r_work(lwork), r_iwork(liwork), r_ybuf(n_int), g_rodas_tmp(n_int))
      end if

      if (max_ms >= 300.0d0) then
        n_warm = 1; n_blk = 3
      else
        n_warm = BENCH_WARMUPS; n_blk = BENCH_BLOCKS
      end if

      ! Warmups
      do w = 1, n_warm
        do m = 1, k
          ai = active_arms(m)
          select case (arm_specs(ai)%family)
            case (FAM_FARKODE_FFTW, FAM_FARKODE_KLU, FAM_FARKODE_SPGMR)
              tr = farkode_run_once(ctx, fr(m), rtol_a(m), atol_a(m), record_traj=.false., audit_alloc=.false.)
            case (FAM_IRKC)
              tr = irkc_run_once(ctx, rtol_a(m), atol_a(m), record_traj=.false., audit_alloc=.false.)
            case (FAM_PIROCK)
              tr = pirock_run_once(ctx, rtol_a(m), atol_a(m), p_work, p_frjac, p_ijac, &
                y_int, y_old, f_old, f_new, y_h, tmp_d, tmp_a, y_sm, record_traj=.false., audit_alloc=.false.)
            case (FAM_RODAS)
              tr = rodas_run_once(ctx, rtol_a(m), atol_a(m), r_work, r_iwork, r_ybuf, &
                record_traj=.false., audit_alloc=.false.)
          end select
        end do
      end do

      ! Paired interleaved rotated blocks
      do b = 1, n_blk
        do off = 0, k - 1
          idx = mod(b - 1 + off, k) + 1
          ai  = active_arms(idx)
          select case (arm_specs(ai)%family)
            case (FAM_FARKODE_FFTW, FAM_FARKODE_KLU, FAM_FARKODE_SPGMR)
              tr = farkode_run_once(ctx, fr(idx), rtol_a(idx), atol_a(idx), record_traj=.false., audit_alloc=.false.)
            case (FAM_IRKC)
              tr = irkc_run_once(ctx, rtol_a(idx), atol_a(idx), record_traj=.false., audit_alloc=.false.)
            case (FAM_PIROCK)
              tr = pirock_run_once(ctx, rtol_a(idx), atol_a(idx), p_work, p_frjac, p_ijac, &
                y_int, y_old, f_old, f_new, y_h, tmp_d, tmp_a, y_sm, record_traj=.false., audit_alloc=.false.)
            case (FAM_RODAS)
              tr = rodas_run_once(ctx, rtol_a(idx), atol_a(idx), r_work, r_iwork, r_ybuf, &
                record_traj=.false., audit_alloc=.false.)
          end select
          if (tr%success) then
            sc(idx) = sc(idx) + 1
            samps(sc(idx), idx) = tr%wall_ms
          end if
        end do
      end do

      do m = 1, k
        ai = active_arms(m)
        if (fr_open(m)) call farkode_runner_destroy(fr(m))
        if (is_endpoint) then
          ar(ai)%ep_sc(ti)        = sc(m)
          ar(ai)%ep_median_ms(ti) = median_f64(samps(1:sc(m), m), sc(m))
          ar(ai)%ep_min_ms(ti)    = min_f64(samps(1:sc(m), m), sc(m))
          ar(ai)%ep_samples(1:sc(m), ti) = samps(1:sc(m), m)
        else
          ar(ai)%dense_sc(ti)        = sc(m)
          ar(ai)%dense_median_ms(ti) = median_f64(samps(1:sc(m), m), sc(m))
          ar(ai)%dense_min_ms(ti)    = min_f64(samps(1:sc(m), m), sc(m))
          ar(ai)%dense_samples(1:sc(m), ti) = samps(1:sc(m), m)
        end if
      end do

      if (has_pirock) deallocate(p_work, p_frjac, p_ijac, y_int, y_old, f_old, f_new, y_h, tmp_d, tmp_a, y_sm)
      if (has_rodas)  deallocate(r_work, r_iwork, r_ybuf, g_rodas_tmp)
    end do
  end subroutine run_paired_timing

  real(c_double) function median_f64(vals, cnt)
    integer, intent(in) :: cnt
    real(c_double), intent(in) :: vals(*)
    real(c_double) :: tmp(64), key
    integer :: i, j, n
    if (cnt <= 0) then
      median_f64 = ieee_value(0.0d0, ieee_quiet_nan)
      return
    end if
    n = min(cnt, 64)
    tmp(1:n) = vals(1:n)
    do i = 2, n
      key = tmp(i)
      j = i - 1
      do while (j >= 1)
        if (tmp(j) <= key) exit
        tmp(j + 1) = tmp(j)
        j = j - 1
      end do
      tmp(j + 1) = key
    end do
    if (mod(n, 2) == 1) then
      median_f64 = tmp((n + 1) / 2)
    else
      median_f64 = 0.5d0 * (tmp(n / 2) + tmp(n / 2 + 1))
    end if
  end function median_f64

  real(c_double) function min_f64(vals, cnt)
    integer, intent(in) :: cnt
    real(c_double), intent(in) :: vals(*)
    integer :: i
    if (cnt <= 0) then
      min_f64 = ieee_value(0.0d0, ieee_quiet_nan)
      return
    end if
    min_f64 = vals(1)
    do i = 2, cnt
      if (vals(i) < min_f64) min_f64 = vals(i)
    end do
  end function min_f64

  ! --------------------------------------------------------------------------
  ! Parity & Self-Verification Gate
  ! --------------------------------------------------------------------------
  function run_parity_and_verify(cs, arm_specs, full_verify, pre_ok) result(rep)
    type(CaseCtx), target, intent(inout) :: cs(NUM_CASES)
    type(ArmSpec), intent(in) :: arm_specs(NUM_ARMS)
    logical, intent(in) :: full_verify, pre_ok
    type(VerifyReport) :: rep

    integer :: c, vi, k, ldfy, col_j, n_int, cidx
    integer(c_int64_t) :: n, fc, fb
    real(c_double), allocatable :: tmp(:), tmp2(:), y_int(:), f_int(:), y_sm(:), f_ref(:)
    real(c_double), allocatable :: dfy(:,:), f_p(:), f_m(:), y_pert(:), dfx_ana(:), dfx_fd(:)
    real(c_double), allocatable :: traj_f(:,:), traj_k(:,:)
    real(c_double) :: ln, ld, lr, nn, nd, nr, bn, od, ore, s_err, gamma, eps, jerr, jnrm, derr, dnrm, md, d
    type(FarkodeRunner) :: rf, rk
    type(SolveResult) :: res_f, res_k

    rep%passed = .true.
    if (pre_ok) then
      call c_alloc_positive_control(rep%pos_ctrl_calls, rep%pos_ctrl_bytes)
      if (rep%pos_ctrl_calls < 1_c_int64_t) then
        write(0, '(a,i0)') 'SELF-VERIFY FAIL: malloc positive control calls=', rep%pos_ctrl_calls
        rep%passed = .false.
      end if
    end if

    do c = 1, NUM_CASES
      n = cs(c)%n
      allocate(tmp(n), tmp2(n), y_int(n), f_int(n), y_sm(n), f_ref(n))

      ! 1. L_csc * y0 parity
      call apply_L_csc_raw(cs(c), cs(c)%y0, tmp)
      ln = vec_inf_norm(cs(c)%l_y0, n)
      ld = vec_diff_inf_norm(tmp, cs(c)%l_y0, n)
      lr = ld / (1.0d0 + ln)
      if (lr > rep%max_l_err) rep%max_l_err = lr
      if (.not. (ld <= 1.0d-11 * (1.0d0 + ln))) then
        write(0, '(a,a,a,es11.3)') 'PARITY FAIL [', trim(cs(c)%id), '] L_csc*y0 err=', ld
        rep%passed = .false.
      end if

      ! 2. N(0, y0) parity
      call eval_nonlinear_raw(cs(c), 0.0d0, cs(c)%y0, tmp)
      nn = vec_inf_norm(cs(c)%n_y0, n)
      nd = vec_diff_inf_norm(tmp, cs(c)%n_y0, n)
      nr = nd / (1.0d0 + nn)
      if (nr > rep%max_n_err) rep%max_n_err = nr
      if (.not. (nd <= 1.0d-12 * (1.0d0 + nn))) then
        write(0, '(a,a,a,es11.3)') 'PARITY FAIL [', trim(cs(c)%id), '] N(0,y0) err=', nd
        rep%passed = .false.
      end if

      ! 3. PIROCK/IRKC 3-way split (F_D + F_A + F_R) roundtrip parity vs L_y0 + N_y0
      call to_interleaved(cs(c)%npdes, n, cs(c)%y0, y_int)
      call eval_total_rhs_interleaved(cs(c), 0.0d0, y_int, f_int, tmp, tmp2)
      call from_interleaved(cs(c)%npdes, n, f_int, y_sm)
      f_ref = cs(c)%l_y0 + cs(c)%n_y0
      bn = vec_inf_norm(f_ref, n)
      od = vec_diff_inf_norm(y_sm, f_ref, n)
      s_err = od / (1.0d0 + bn)
      if (s_err > rep%max_split_err) rep%max_split_err = s_err
      if (.not. (od <= 1.0d-11 * (1.0d0 + bn))) then
        write(0, '(a,a,a,es11.3)') 'PARITY FAIL [', trim(cs(c)%id), '] F_D+F_A+F_R roundtrip err=', od
        rep%passed = .false.
      end if

      ! 4. Fortran FFTW3 operator inversion parity vs (I - gamma*L_csc) + zero-alloc check
      if (cs(c)%has_fftw) then
        gamma = 0.0137d0
        if (pre_ok) call c_alloc_counter_start()
        call fftw_prepare_gamma(cs(c)%fftw, gamma)
        call fftw_apply_solve(cs(c)%fftw, cs(c)%y0, tmp)
        if (pre_ok) then
          call c_alloc_counter_stop(fc, fb)
          rep%fftw_cb_alloc_calls = rep%fftw_cb_alloc_calls + fc
          if (fc /= 0_c_int64_t) then
            write(0, '(a,a,a,i0)') 'ALLOC FAIL [', trim(cs(c)%id), '] FFTW solve alloc calls=', fc
            rep%passed = .false.
          end if
        end if
        call apply_L_csc_raw(cs(c), tmp, tmp2)
        tmp2 = tmp - gamma * tmp2
        bn = vec_inf_norm(cs(c)%y0, n)
        od = vec_diff_inf_norm(tmp2, cs(c)%y0, n)
        ore = od / (1.0d0 + bn)
        if (ore > rep%max_fftw_err) rep%max_fftw_err = ore
        if (.not. (od <= 1.0d-11 * (1.0d0 + bn))) then
          write(0, '(a,a,a,es11.3)') 'PARITY FAIL [', trim(cs(c)%id), '] FFTW op parity err=', od
          rep%passed = .false.
        end if
      end if

      ! 5. Hairer RODAS analytical Jacobian & DFX finite-difference spot verification
      if (cs(c)%rodas_eligible) then
        n_int = int(n)
        if (cs(c)%case_kind == CASE_IMEX6) then
          ldfy = 3
        else
          ldfy = n_int
        end if
        allocate(dfy(ldfy, n_int), f_p(n_int), f_m(n_int), y_pert(n_int), dfx_ana(n_int), dfx_fd(n_int))
        call eval_full_jac_rodas(cs(c), 0.12d0, cs(c)%y0, dfy, ldfy)
        eps = 1.0d-7
        jerr = 0.0d0
        jnrm = 1.0d0
        do col_j = 1, min(n_int, 16)
          y_pert = cs(c)%y0
          y_pert(col_j) = y_pert(col_j) + eps
          call eval_full_rhs(cs(c), 0.12d0, y_pert, f_p, tmp)
          y_pert(col_j) = cs(c)%y0(col_j) - eps
          call eval_full_rhs(cs(c), 0.12d0, y_pert, f_m, tmp)
          f_p = (f_p - f_m) / (2.0d0 * eps)
          if (cs(c)%case_kind == CASE_IMEX6) then
            tmp2 = 0.0d0
            if (col_j > 1)     tmp2(col_j - 1) = dfy(1, col_j)
            tmp2(col_j)                        = dfy(2, col_j)
            if (col_j < n_int) tmp2(col_j + 1) = dfy(3, col_j)
            jerr = max(jerr, vec_diff_inf_norm(tmp2, f_p, n))
            jnrm = max(jnrm, vec_inf_norm(f_p, n))
          else
            jerr = max(jerr, vec_diff_inf_norm(dfy(:, col_j), f_p, n))
            jnrm = max(jnrm, vec_inf_norm(f_p, n))
          end if
        end do
        if (jerr / jnrm > rep%max_jac_fd_err) rep%max_jac_fd_err = jerr / jnrm
        if (.not. (jerr / jnrm < 1.0d-6)) then
          write(0, '(a,a,a,es11.3)') 'PARITY FAIL [', trim(cs(c)%id), '] RODAS analytical JAC fd err=', jerr / jnrm
          rep%passed = .false.
        end if

        if (.not. cs(c)%autonomous) then
          call eval_full_dfx(cs(c), 0.12d0, cs(c)%y0, dfx_ana)
          call eval_full_rhs(cs(c), 0.12d0 + eps, cs(c)%y0, f_p, tmp)
          call eval_full_rhs(cs(c), 0.12d0 - eps, cs(c)%y0, f_m, tmp)
          dfx_fd = (f_p - f_m) / (2.0d0 * eps)
          derr = vec_diff_inf_norm(dfx_ana, dfx_fd, n)
          dnrm = max(1.0d0, vec_inf_norm(dfx_fd, n))
          if (derr / dnrm > rep%max_dfx_fd_err) rep%max_dfx_fd_err = derr / dnrm
          if (.not. (derr / dnrm < 1.0d-6)) then
            write(0, '(a,a,a,es11.3)') 'PARITY FAIL [', trim(cs(c)%id), '] RODAS analytical DFX fd err=', derr / dnrm
            rep%passed = .false.
          end if
        end if
        deallocate(dfy, f_p, f_m, y_pert, dfx_ana, dfx_fd)
      end if

      deallocate(tmp, tmp2, y_int, f_int, y_sm, f_ref)
    end do

    ! 6. End-to-end FARKode FFTW vs KLU trajectory parity on IMEX-3 and IMEX-4
    if (full_verify) then
      do vi = 1, 2
        if (vi == 1) then
          cidx = CASE_IMEX3
        else
          cidx = CASE_IMEX4
        end if
        allocate(traj_f(cs(cidx)%n, NUM_EVAL), traj_k(cs(cidx)%n, NUM_EVAL))
        call farkode_runner_create(cs(cidx), arm_specs(2), 1.0d-8, 1.0d-10, rf) ! ark436-fftw
        call farkode_runner_create(cs(cidx), arm_specs(4), 1.0d-8, 1.0d-10, rk) ! ark436-klu
        res_f = farkode_run_once(cs(cidx), rf, 1.0d-8, 1.0d-10, traj_out=traj_f, record_traj=.true., audit_alloc=.false.)
        res_k = farkode_run_once(cs(cidx), rk, 1.0d-8, 1.0d-10, traj_out=traj_k, record_traj=.true., audit_alloc=.false.)
        md = ieee_value(0.0d0, ieee_positive_inf)
        if (res_f%success .and. res_k%success) then
          md = 0.0d0
          do k = 1, NUM_EVAL
            d = rel_l2_err_vec(traj_f(:, k), traj_k(:, k), cs(cidx)%n)
            if (d > md) md = d
          end do
        end if
        if (vi == 1) then
          rep%fftw_vs_klu_imex3 = md
        else
          rep%fftw_vs_klu_imex4 = md
        end if
        if (.not. res_f%success .or. .not. res_k%success .or. .not. (md < 1.0d-9)) then
          write(0, '(a,a,a,es11.3)') 'SELF-VERIFY FAIL [', trim(cs(cidx)%id), '] FARKode FFTW vs KLU diff=', md
          rep%passed = .false.
        end if
        call farkode_runner_destroy(rf)
        call farkode_runner_destroy(rk)
        deallocate(traj_f, traj_k)
      end do
    end if
  end function run_parity_and_verify

  ! --------------------------------------------------------------------------
  ! JSON Serialization Helpers
  ! --------------------------------------------------------------------------
  subroutine write_self_verify_json(path, rep, pre_ok)
    character(len=*), intent(in) :: path
    type(VerifyReport), intent(in) :: rep
    logical, intent(in) :: pre_ok
    integer :: u, io
    open(newunit=u, file=trim(path), status='replace', action='write', iostat=io)
    if (io /= 0) return
    write(u, '(a)') '{'
    write(u, '(a)') '  "schema": "vigilode-imex-adversarial-fortran-self-verify-v1",'
    write(u, '(a,a,a)') '  "passed": ', trim(bool_json(rep%passed)), ','
    write(u, '(a,es13.6,a)') '  "max_l_csc_parity_err": ', rep%max_l_err, ','
    write(u, '(a,es13.6,a)') '  "max_n_y0_parity_err": ', rep%max_n_err, ','
    write(u, '(a,es13.6,a)') '  "max_split_roundtrip_err": ', rep%max_split_err, ','
    write(u, '(a,es13.6,a)') '  "max_fftw_operator_parity_err": ', rep%max_fftw_err, ','
    write(u, '(a,es13.6,a)') '  "max_rodas_jac_fd_err": ', rep%max_jac_fd_err, ','
    write(u, '(a,es13.6,a)') '  "max_rodas_dfx_fd_err": ', rep%max_dfx_fd_err, ','
    write(u, '(a,es13.6,a)') '  "fftw_vs_klu_imex3_rel_l2_diff": ', rep%fftw_vs_klu_imex3, ','
    write(u, '(a,es13.6,a)') '  "fftw_vs_klu_imex4_rel_l2_diff": ', rep%fftw_vs_klu_imex4, ','
    write(u, '(a,a,a)') '  "alloc_preload_detected": ', trim(bool_json(pre_ok)), ','
    write(u, '(a,i0,a,i0,a)') '  "alloc_positive_control": {"calls": ', rep%pos_ctrl_calls, &
      ', "bytes": ', rep%pos_ctrl_bytes, '},'
    write(u, '(a,i0)') '  "fftw_cb_alloc_calls": ', rep%fftw_cb_alloc_calls
    write(u, '(a)') '}'
    close(u)
  end subroutine write_self_verify_json

  subroutine write_arm_json(u, ctx, arm, ar)
    integer, intent(in) :: u
    type(CaseCtx), intent(in) :: ctx
    type(ArmSpec), intent(in) :: arm
    type(ArmCaseResult), intent(in) :: ar
    integer :: s, ti
    character(len=16) :: st
    character(len=12) :: tkey(4)
    tkey = ['1e-04', '1e-06', '1e-08', '1e-09']

    write(u, '(a,a,a)') '        "', trim(arm%name), '": {'
    write(u, '(a,a,a)') '          "backend": "', trim(arm%backend), '",'
    write(u, '(a,a,a)') '          "table": "', trim(arm%table_label), '",'
    write(u, '(a,a,a)') '          "peer_tier": "', trim(arm%peer_tier), '",'
    write(u, '(a,f14.6,a)') '          "setup_ms": ', ar%setup_ms, ','
    if (ar%has_alloc) then
      write(u, '(a,i0,a)') '          "hot_loop_alloc_calls": ', ar%hot_alloc_calls, ','
      write(u, '(a,i0,a)') '          "hot_loop_alloc_bytes": ', ar%hot_alloc_bytes, ','
    else
      write(u, '(a)') '          "hot_loop_alloc_calls": null,'
      write(u, '(a)') '          "hot_loop_alloc_bytes": null,'
    end if

    write(u, '(a)') '          "sweep": ['
    do s = 1, ar%n_sweep
      if (ar%sweep(s)%success) then
        st = 'success'
      else if (ar%sweep(s)%wall_cap_hit) then
        st = 'timeout'
      else if (ar%sweep(s)%max_steps_hit) then
        st = 'max_steps'
      else
        st = 'failed'
      end if
      write(u, '(a,es12.5,a,es12.5,a,a,a,i0,a)', advance='no') &
        '            {"rtol": ', ar%sweep(s)%rtol, ', "atol": ', ar%sweep(s)%atol, &
        ', "status": "', trim(st), '", "flag": ', ar%sweep(s)%flag, ', '
      if (ieee_is_finite(ar%sweep(s)%err_dense_l2)) then
        write(u, '(a,es18.11,a)', advance='no') '"err_dense_l2": ', ar%sweep(s)%err_dense_l2, ', '
      else
        write(u, '(a)', advance='no') '"err_dense_l2": null, '
      end if
      if (ieee_is_finite(ar%sweep(s)%err_endpoint_l2)) then
        write(u, '(a,es18.11,a)', advance='no') '"err_endpoint_l2": ', ar%sweep(s)%err_endpoint_l2, ', '
      else
        write(u, '(a)', advance='no') '"err_endpoint_l2": null, '
      end if
      write(u, '(a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,f14.6,a)', advance='no') &
        '"nsteps": ', ar%sweep(s)%nsteps, ', "nacc": ', ar%sweep(s)%nacc, &
        ', "netfails": ', ar%sweep(s)%netfails, ', "nfe": ', ar%sweep(s)%nfe, &
        ', "nfi": ', ar%sweep(s)%nfi, ', "nfa": ', ar%sweep(s)%nfa, &
        ', "nreac": ', ar%sweep(s)%nreac, ', "nreac_jac": ', ar%sweep(s)%nreac_jac, &
        ', "nlinsetups": ', ar%sweep(s)%nlinsetups, ', "nniters": ', ar%sweep(s)%nniters, &
        ', "nliters": ', ar%sweep(s)%nliters, ', "njvevals": ', ar%sweep(s)%njvevals, &
        ', "ndec": ', ar%sweep(s)%ndec, ', "nsol": ', ar%sweep(s)%nsol, &
        ', "wall_ms": ', ar%sweep(s)%wall_ms, '}'
      if (s < ar%n_sweep) then
        write(u, '(a)') ','
      else
        write(u, '(a)') ''
      end if
    end do
    write(u, '(a)') '          ],'

    write(u, '(a)') '          "dense_frontier": {'
    do ti = 1, 4
      write(u, '(a,a,a)', advance='no') '            "', trim(tkey(ti)), '": '
      call write_frontier_entry(u, ar, ti, .false.)
      if (ti < 4) then
        write(u, '(a)') ','
      else
        write(u, '(a)') ''
      end if
    end do
    write(u, '(a)') '          },'

    write(u, '(a)') '          "endpoint_frontier": {'
    do ti = 1, 4
      write(u, '(a,a,a)', advance='no') '            "', trim(tkey(ti)), '": '
      call write_frontier_entry(u, ar, ti, .true.)
      if (ti < 4) then
        write(u, '(a)') ','
      else
        write(u, '(a)') ''
      end if
    end do
    write(u, '(a)') '          }'
    write(u, '(a)', advance='no') '        }'
  end subroutine write_arm_json

  subroutine write_frontier_entry(u, ar, ti, is_ep)
    integer, intent(in) :: u, ti
    type(ArmCaseResult), intent(in) :: ar
    logical, intent(in) :: is_ep
    integer :: w, s, sc, b
    real(c_double) :: best_err, e, med, mn
    type(SolveResult) :: sr

    if (is_ep) then
      w = ar%ep_win_idx(ti)
    else
      w = ar%dense_win_idx(ti)
    end if

    if (w <= 0) then
      best_err = ieee_value(0.0d0, ieee_positive_inf)
      do s = 1, ar%n_sweep
        if (ar%sweep(s)%success) then
          if (is_ep) then
            e = ar%sweep(s)%err_endpoint_l2
          else
            e = ar%sweep(s)%err_dense_l2
          end if
          if (e < best_err) best_err = e
        end if
      end do
      if (ieee_is_finite(best_err)) then
        write(u, '(a,es18.11,a)', advance='no') '{"status": "unmatched", "best_err": ', best_err, '}'
      else
        write(u, '(a)', advance='no') '{"status": "unmatched", "best_err": null}'
      end if
      return
    end if

    sr = ar%sweep(w)
    if (is_ep) then
      med = ar%ep_median_ms(ti); mn = ar%ep_min_ms(ti); sc = ar%ep_sc(ti)
    else
      med = ar%dense_median_ms(ti); mn = ar%dense_min_ms(ti); sc = ar%dense_sc(ti)
    end if

    write(u, '(a,es12.5,a,es12.5,a,es18.11,a,es18.11,a,f14.6,a)', advance='no') &
      '{"status": "matched", "rtol": ', sr%rtol, ', "atol": ', sr%atol, &
      ', "err_dense_l2": ', sr%err_dense_l2, ', "err_endpoint_l2": ', sr%err_endpoint_l2, &
      ', "setup_ms": ', ar%setup_ms, ', '
    if (ieee_is_finite(med) .and. sc > 0) then
      write(u, '(a,f14.6,a,f14.6,a)', advance='no') '"median_wall_ms": ', med, ', "min_wall_ms": ', mn, ', '
    else
      write(u, '(a)', advance='no') '"median_wall_ms": null, "min_wall_ms": null, '
    end if
    write(u, '(a)', advance='no') '"wall_ms_samples": ['
    do b = 1, sc
      if (b > 1) write(u, '(a)', advance='no') ', '
      if (is_ep) then
        write(u, '(f14.6)', advance='no') ar%ep_samples(b, ti)
      else
        write(u, '(f14.6)', advance='no') ar%dense_samples(b, ti)
      end if
    end do
    write(u, '(a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a,i0,a)', advance='no') &
      '], "nsteps": ', sr%nsteps, ', "nacc": ', sr%nacc, ', "netfails": ', sr%netfails, &
      ', "nfe": ', sr%nfe, ', "nfi": ', sr%nfi, ', "nfa": ', sr%nfa, &
      ', "nreac": ', sr%nreac, ', "nreac_jac": ', sr%nreac_jac, &
      ', "nlinsetups": ', sr%nlinsetups, ', "nniters": ', sr%nniters, &
      ', "nliters": ', sr%nliters, ', "njvevals": ', sr%njvevals, &
      ', "ndec": ', sr%ndec, ', "nsol": ', sr%nsol, ', '
    if (ar%has_alloc) then
      write(u, '(a,i0,a,i0,a)', advance='no') '"hot_loop_alloc_calls": ', ar%hot_alloc_calls, &
        ', "hot_loop_alloc_bytes": ', ar%hot_alloc_bytes, '}'
    else
      write(u, '(a)', advance='no') '"hot_loop_alloc_calls": null, "hot_loop_alloc_bytes": null}'
    end if
  end subroutine write_frontier_entry

end program fortran_imex_bench
