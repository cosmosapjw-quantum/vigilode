! 20-case RDI External Adversarial Benchmark: Fortran 4 Lineages (7 Arms)
!   1. farkode_ark548_klu   (SUNDIALS F2003 FARKode ARK548 + KLU, fixed-L)
!   2. farkode_ark436_klu   (SUNDIALS F2003 FARKode ARK436 + KLU, fixed-L)
!   3. farkode_ark436_spgmr (SUNDIALS F2003 FARKode ARK436 + SPGMR(40), matrix-free peer to RDI-K1)
!   4. farkode_ark548_fftw  (SUNDIALS F2003 FARKode ARK548 + fftw3.f03, H07/H08/IMEX-1..3/ADV-2..3)
!   5. fortran_rodas        (Hairer & Wanner RODAS + LAPACK + CONTRO, all H01..H10 incl. H06/H10 + IMEX-5/6/ADV-1/4)
!   6. fortran_pirock       (Abdulle & Vilmart PIROCK 3-way partitioned, H07..H09 + IMEX-1..6 + ADV-1..4)
!   7. fortran_irkc         (Netlib IRKC + IRKC_VAL dense output, H02/H07/H09 + IMEX-1..3/6 + ADV-1/3)

module rdi_fortran_state
  use, intrinsic :: iso_c_binding
  use rdi_fortran_cases
  implicit none

  type(CaseCtx), pointer :: g_ctx => null()
  integer(c_int64_t) :: g_reac_calls = 0, g_reac_jac_calls = 0, g_diff_calls = 0, g_adv_calls = 0
  real(c_double), allocatable :: g_rodas_tmp(:)
  real(c_double), pointer :: g_traj_out(:,:) => null()
  integer :: g_next_eval = 1
  logical :: g_rodas_bad = .false., g_record_traj = .false.

  ! Module-level trampoline bindings for guarded PIROCK execution
  integer :: g_pr_n = 0, g_pr_npdes = 0, g_pr_idid = 0
  real(c_double) :: g_pr_t = 0.0d0, g_pr_tn = 0.0d0, g_pr_h = 0.0d0
  real(c_double) :: g_pr_rt(1) = 0.0d0, g_pr_at(1) = 0.0d0
  real(c_double), pointer :: g_pr_y(:) => null(), g_pr_work(:) => null(), g_pr_frjac(:) => null()
  integer, pointer :: g_pr_ijac(:) => null(), g_pr_iwork(:) => null()

  interface
    integer(c_int) function c_run_guarded_trampoline(fn) bind(C, name='c_run_guarded_trampoline')
      import :: c_int, c_funptr
      type(c_funptr), value :: fn
    end function c_run_guarded_trampoline
    subroutine c_abort_guarded(code) bind(C, name='c_abort_guarded')
      import :: c_int
      integer(c_int), value :: code
    end subroutine c_abort_guarded
    integer(c_int) function c_alloc_counter_init() bind(C, name='c_alloc_counter_init')
      import :: c_int
    end function c_alloc_counter_init
    subroutine c_alloc_counter_start() bind(C, name='c_alloc_counter_start')
    end subroutine c_alloc_counter_start
    subroutine c_alloc_counter_stop(calls_out, bytes_out) bind(C, name='c_alloc_counter_stop')
      import :: c_int64_t
      integer(c_int64_t), intent(out) :: calls_out, bytes_out
    end subroutine c_alloc_counter_stop
    integer(c_int) function c_farkode_set_quiet_err_handler(arkmem) bind(C, name='c_farkode_set_quiet_err_handler')
      import :: c_int, c_ptr
      type(c_ptr), value :: arkmem
    end function c_farkode_set_quiet_err_handler
    integer(c_int) function c_farkode_set_linear_solver_null_mat(arkmem, LS) bind(C, name='c_farkode_set_linear_solver_null_mat')
      import :: c_int, c_ptr
      type(c_ptr), value :: arkmem, LS
    end function c_farkode_set_linear_solver_null_mat
    integer(c_int) function c_farkode_set_jactimes_null_setup(arkmem, jtimes) bind(C, name='c_farkode_set_jactimes_null_setup')
      import :: c_int, c_ptr, c_funptr
      type(c_ptr), value :: arkmem
      type(c_funptr), value :: jtimes
    end function c_farkode_set_jactimes_null_setup
    type(c_ptr) function c_nvec_get_data_ptr(v) bind(C, name='c_nvec_get_data_ptr')
      import :: c_ptr
      type(c_ptr), value :: v
    end function c_nvec_get_data_ptr
    subroutine c_sunsparse_get_ptrs(A, data_out, colptr_out, rowidx_out) bind(C, name='c_sunsparse_get_ptrs')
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
    integer(c_long) function c_fortran_embedded_solve_calls(ls) bind(C)
      import :: c_ptr,c_long
      type(c_ptr),value :: ls
    end function
    integer(c_int) function c_free_fortran_embedded_linsol(ls) bind(C)
      import :: c_ptr,c_int
      type(c_ptr),value :: ls
    end function
    subroutine c_alloc_positive_control(calls,bytes) bind(C)
      import :: c_int64_t
      integer(c_int64_t),intent(out)::calls,bytes
    end subroutine
  end interface

contains

  logical function check_cap_fe(c)
    type(CaseCtx), intent(inout) :: c
    if (c%wall_cap_hit) then; check_cap_fe = .true.; return; end if
    if (iand(c%fe_calls, 31_c_int64_t) == 0_c_int64_t .and. c%wall_cap_s > 0.0d0) then
      if (c_monotonic_sec() - c%solve_start_s > c%wall_cap_s) then
        c%wall_cap_hit = .true.; check_cap_fe = .true.; return
      end if
    end if
    c%fe_calls = c%fe_calls + 1_c_int64_t
    check_cap_fe = .false.
  end function check_cap_fe

  logical function check_cap_fi(c)
    type(CaseCtx), intent(inout) :: c
    if (c%wall_cap_hit) then; check_cap_fi = .true.; return; end if
    if (iand(c%fi_calls, 31_c_int64_t) == 0_c_int64_t .and. c%wall_cap_s > 0.0d0) then
      if (c_monotonic_sec() - c%solve_start_s > c%wall_cap_s) then
        c%wall_cap_hit = .true.; check_cap_fi = .true.; return
      end if
    end if
    c%fi_calls = c%fi_calls + 1_c_int64_t
    check_cap_fi = .false.
  end function check_cap_fi

  integer(c_int) function fk_fe(t, y_nv, yd_nv, ud) bind(C)
    real(c_double), value :: t
    type(c_ptr), value :: y_nv, yd_nv, ud
    type(CaseCtx), pointer :: c
    real(c_double), contiguous, pointer :: yp(:), dp(:)
    call c_f_pointer(ud, c)
    if (check_cap_fe(c)) then; fk_fe = -1_c_int; return; end if
    call c_f_pointer(c_nvec_get_data_ptr(y_nv), yp, [c%n])
    call c_f_pointer(c_nvec_get_data_ptr(yd_nv), dp, [c%n])
    call eval_F(c, t, yp, dp)
    fk_fe = 0_c_int
  end function fk_fe

  integer(c_int) function fk_fi(t, y_nv, yd_nv, ud) bind(C)
    real(c_double), value :: t
    type(c_ptr), value :: y_nv, yd_nv, ud
    type(CaseCtx), pointer :: c
    real(c_double), contiguous, pointer :: yp(:), dp(:)
    call c_f_pointer(ud, c)
    if (check_cap_fi(c)) then; fk_fi = -1_c_int; return; end if
    call c_f_pointer(c_nvec_get_data_ptr(y_nv), yp, [c%n])
    call c_f_pointer(c_nvec_get_data_ptr(yd_nv), dp, [c%n])
    call apply_L_csc(c, yp, dp)
    fk_fi = 0_c_int
  end function fk_fi

  integer(c_int) function fk_linsys_klu(t, y_nv, fy_nv, A_mat, M_mat, jok, jcur, gamma, ud, t1, t2, t3) bind(C)
    real(c_double), value :: t, gamma
    type(c_ptr), value :: y_nv, fy_nv, A_mat, M_mat, ud, t1, t2, t3
    integer(c_int), value :: jok
    integer(c_int), intent(out) :: jcur
    type(CaseCtx), pointer :: c
    type(c_ptr) :: dp, cp, ri
    real(c_double), contiguous, pointer :: ax(:)
    integer(c_int64_t) :: k, col
    call c_f_pointer(ud, c)
    if (c%wall_cap_hit) then; fk_linsys_klu = -1_c_int; return; end if
    call c_sunsparse_get_ptrs(A_mat, dp, cp, ri)
    call c_f_pointer(dp, ax, [c%a_nnz])
    do k = 1_c_int64_t, c%a_nnz; ax(k) = -gamma * c%a_l_vals(k); end do
    do col = 1_c_int64_t, c%n; ax(c%a_diag_pos(col)) = ax(c%a_diag_pos(col)) + 1.0d0; end do
    jcur = 1_c_int; fk_linsys_klu = 0_c_int
  end function fk_linsys_klu

  integer(c_int) function fk_jtv(v_nv, jv_nv, t, y_nv, fy_nv, ud, tmp_nv) bind(C)
    type(c_ptr), value :: v_nv, jv_nv, y_nv, fy_nv, ud, tmp_nv
    real(c_double), value :: t
    type(CaseCtx), pointer :: c
    real(c_double), contiguous, pointer :: vp(:), jvp(:)
    call c_f_pointer(ud, c)
    if (check_cap_fi(c)) then; fk_jtv = -1_c_int; return; end if
    call c_f_pointer(c_nvec_get_data_ptr(v_nv), vp, [c%n])
    call c_f_pointer(c_nvec_get_data_ptr(jv_nv), jvp, [c%n])
    call apply_L_csc(c, vp, jvp)
    fk_jtv = 0_c_int
  end function fk_jtv

  subroutine fk_fft_setup(ud, gamma) bind(C)
    type(c_ptr), value :: ud
    real(c_double), value :: gamma
    type(CaseCtx), pointer :: c
    call c_f_pointer(ud, c)
    call fft_prepare_gamma(c%fft, gamma)
  end subroutine fk_fft_setup

  subroutine fk_fft_solve(ud, bp, xp) bind(C)
    type(c_ptr), value :: ud, bp, xp
    type(CaseCtx), pointer :: c
    real(c_double), contiguous, pointer :: b(:), x(:)
    call c_f_pointer(ud, c)
    call c_f_pointer(bp, b, [c%n]); call c_f_pointer(xp, x, [c%n])
    call fft_apply_solve(c%fft, b, x)
  end subroutine fk_fft_solve

end module rdi_fortran_state

! External F77/F90 callbacks for IRKC, PIROCK, and Hairer RODAS
double precision function rhodiff(neqn, t, y)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn)
  rhodiff = g_ctx%rho_diff
end function rhodiff

double precision function rhoadv(neqn, t, y)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn)
  rhoadv = g_ctx%rho_adv
end function rhoadv

double precision function irkc_spcrad(neqn, t, y)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn)
  irkc_spcrad = g_ctx%rho_diff
end function irkc_spcrad

subroutine irkc_fe(neqn, t, y, dy)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn); double precision, intent(out) :: dy(neqn)
  call apply_L_interleaved(g_ctx, y, dy)
end subroutine irkc_fe

subroutine irkc_fi(gp, npdes, t, yg, dyg, want_jac, jac)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: gp, npdes; double precision, intent(in) :: t, yg(npdes)
  double precision, intent(out) :: dyg(npdes)
  double precision, intent(inout) :: jac(npdes, npdes)
  logical, intent(in) :: want_jac
  g_reac_calls = g_reac_calls + 1_c_int64_t
  if (want_jac) g_reac_jac_calls = g_reac_jac_calls + 1_c_int64_t
  call eval_reaction_cell(g_ctx, gp, npdes, t, yg, dyg, want_jac, jac)
end subroutine irkc_fi

subroutine pirock_fd(neqn, t, y, dy)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn); double precision, intent(out) :: dy(neqn)
  if (.not. all_finite(y, int(neqn, c_int64_t))) call c_abort_guarded(-99_c_int)
  if (g_ctx%wall_cap_hit) call c_abort_guarded(-20_c_int)
  if (iand(g_diff_calls, 31_c_int64_t) == 0_c_int64_t .and. g_ctx%wall_cap_s > 0.0d0) then
    if (c_monotonic_sec() - g_ctx%solve_start_s > g_ctx%wall_cap_s) then
      g_ctx%wall_cap_hit = .true.; call c_abort_guarded(-20_c_int)
    end if
  end if
  if (g_diff_calls > 500000_c_int64_t) call c_abort_guarded(-10_c_int)
  g_diff_calls = g_diff_calls + 1_c_int64_t
  call eval_pirock_diffusion(g_ctx, y, dy)
end subroutine pirock_fd

subroutine pirock_fd2(neqn, t, y, dy)
  implicit none; integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn); double precision, intent(out) :: dy(neqn)
  dy = 0.0d0
end subroutine pirock_fd2

subroutine pirock_fa(neqn, t, y, dy)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn); double precision, intent(out) :: dy(neqn)
  if (.not. all_finite(y, int(neqn, c_int64_t))) call c_abort_guarded(-99_c_int)
  if (g_ctx%wall_cap_hit) call c_abort_guarded(-20_c_int)
  g_adv_calls = g_adv_calls + 1_c_int64_t
  call eval_pirock_advection(g_ctx, t, y, dy)
end subroutine pirock_fa

subroutine pirock_fr(neqn, npdes, ieqn, t, y, f, frjac, is_frjac)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: neqn, npdes, ieqn; double precision, intent(in) :: t, y(npdes)
  double precision, intent(out) :: f(npdes)
  double precision, intent(inout) :: frjac(npdes, npdes)
  logical, intent(in) :: is_frjac
  if (.not. all_finite(y, int(npdes, c_int64_t))) call c_abort_guarded(-99_c_int)
  if (g_ctx%wall_cap_hit) call c_abort_guarded(-20_c_int)
  g_reac_calls = g_reac_calls + 1_c_int64_t
  if (is_frjac) g_reac_jac_calls = g_reac_jac_calls + 1_c_int64_t
  call eval_reaction_cell(g_ctx, ieqn, npdes, t, y, f, is_frjac, frjac)
end subroutine pirock_fr

subroutine pirock_fw(neqn, t, y, dy)
  implicit none; integer, intent(in) :: neqn; double precision, intent(in) :: t, y(neqn); double precision, intent(out) :: dy(neqn)
  dy = 0.0d0
end subroutine pirock_fw

subroutine f_tramp_pirock() bind(C, name='f_tramp_pirock')
  use rdi_fortran_state; implicit none
  external :: pirock, pirock_fd, pirock_fd2, pirock_fa, pirock_fr, pirock_fw
  call pirock(g_pr_n, g_pr_npdes, g_pr_t, g_pr_tn, g_pr_h, g_pr_y, &
              pirock_fd, pirock_fd2, pirock_fa, pirock_fr, pirock_fw, &
              g_pr_at, g_pr_rt, g_pr_frjac, g_pr_ijac, g_pr_work, g_pr_iwork, g_pr_idid)
end subroutine f_tramp_pirock

subroutine rodas_fcn(n, x, y, f, rpar, ipar)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: n, ipar(*); double precision, intent(in) :: x, y(n), rpar(*); double precision, intent(out) :: f(n)
  call eval_full_rhs(g_ctx, x, y, f, g_rodas_tmp)
end subroutine rodas_fcn

subroutine rodas_jac(n, x, y, dfy, ldfy, rpar, ipar)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: n, ldfy, ipar(*); double precision, intent(in) :: x, y(n), rpar(*); double precision, intent(out) :: dfy(ldfy, n)
  call eval_full_jac_rodas(g_ctx, x, y, dfy, ldfy)
end subroutine rodas_jac

subroutine rodas_dfx(n, x, y, fx, rpar, ipar)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: n, ipar(*); double precision, intent(in) :: x, y(n), rpar(*); double precision, intent(out) :: fx(n)
  call eval_full_dfx(g_ctx, x, y, fx)
end subroutine rodas_dfx

subroutine rodas_mas(n, am, lmas, rpar, ipar)
  implicit none; integer, intent(in) :: n, lmas, ipar(*); double precision, intent(in) :: rpar(*); double precision, intent(out) :: am(lmas, n)
  am = 0.0d0
end subroutine rodas_mas

subroutine rodas_solout(nr, xold, x, y, cont, lrc, n, rpar, ipar, irtrn)
  use rdi_fortran_state; implicit none
  integer, intent(in) :: nr, lrc, n, ipar(*); double precision, intent(in) :: xold, x, y(n), cont(lrc), rpar(*)
  integer, intent(inout) :: irtrn
  double precision, external :: contro
  integer :: i
  double precision :: tk, tol_t
  if (.not. all_finite(y, int(n, c_int64_t))) then
    g_rodas_bad = .true.; irtrn = -1; return
  end if
  if (g_ctx%wall_cap_s > 0.0d0 .and. (c_monotonic_sec() - g_ctx%solve_start_s > g_ctx%wall_cap_s)) then
    g_ctx%wall_cap_hit = .true.; irtrn = -1; return
  end if
  if (.not. g_record_traj) return
  tol_t = 1.0d-13 * max(1.0d0, g_ctx%tf)
  do while (g_next_eval <= NUM_EVAL)
    tk = g_ctx%t_eval(g_next_eval)
    if (tk > x + tol_t) exit
    if (nr == 1 .or. abs(tk - x) <= tol_t) then
      g_traj_out(:, g_next_eval) = y
    else
      do i = 1, n
        g_traj_out(i, g_next_eval) = contro(i, tk, cont, lrc)
      end do
    end if
    g_next_eval = g_next_eval + 1
  end do
end subroutine rodas_solout

program rdi_fortran_bench
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  use fsundials_context_mod
  use fsundials_nvector_mod
  use fsundials_matrix_mod
  use fsundials_linearsolver_mod
  use fnvector_serial_mod
  use fsunmatrix_sparse_mod
  use fsunlinsol_klu_mod
  use fsunlinsol_spgmr_mod
  use farkode_mod
  use farkode_arkstep_mod
  use irkc_m
  use rdi_fortran_cases
  use rdi_fortran_state
  implicit none

  external :: pirock, pirock_fd, pirock_fd2, pirock_fa, pirock_fr, pirock_fw
  external :: irkc_fe, irkc_fi
  double precision, external :: irkc_spcrad
  external :: rodas, rodas_fcn, rodas_jac, rodas_dfx, rodas_mas, rodas_solout

  integer, parameter :: NUM_RTOLS = 15, MAX_STEPS = 10000
  real(c_double), parameter :: RTOLS(NUM_RTOLS) = [ &
    1.0d-2, 3.0d-3, 1.0d-3, 3.0d-4, 1.0d-4, 3.0d-5, 1.0d-5, 3.0d-6, 1.0d-6, &
    3.0d-7, 1.0d-7, 3.0d-8, 1.0d-8, 3.0d-9, 1.0d-9 ]

  type :: RunRes
    logical :: ok=.false., wall_hit=.false., complete=.false.
    integer :: reached_count=0
    real(c_double) :: reached_times(NUM_EVAL)=0.0d0, final_t=0.0d0
    real(c_double), allocatable :: traj(:,:)
    integer :: flag = 0
    real(c_double) :: dense_err = 0.0d0, int_err = 0.0d0, end_err = 0.0d0, wall_s = 0.0d0
    integer(c_int64_t) :: nacc=-1,nrej=-1,nfe=-1,nfi=-1,njac=-1,nsetups=-1,nliters=-1,nsolves=-1
    integer(c_int64_t) :: alloc_calls = -1, alloc_bytes = -1
  end type RunRes

  character(len=512) :: fdir='', out_path='', arg=''
  character(len=32) :: selected_case='', selected_arm=''
  logical :: do_verify=.false., do_alloc=.false., have_rtol=.false.
  real(c_double) :: wall_cap=8.0d0, selected_rtol=0.0d0
  integer :: i,nargs,alloc_ok,ci,ai,lvl,u_out,nrep,nsamp,k,repeats=-1,nlevels
  type(CaseCtx), target :: cases(NUM_CASES)
  character(len=32) :: arm_names(7),arm_fams(7),arm_perms(7),arm_obs(7)
  real(c_double) :: samples(8),rtol
  type(RunRes) :: r,warmup,runs(8)
  logical :: sup,valid,all_valid

  arm_names=[character(len=32)::'farkode_ark548_klu','farkode_ark436_klu','farkode_ark436_spgmr', &
    'farkode_ark548_fftw','fortran_rodas','fortran_pirock','fortran_irkc']
  arm_fams=[character(len=32)::'ark_sparse','ark_sparse','ark_krylov','ark_fft','rosenbrock','rkc_imex','rkc_imex']
  arm_perms=[character(len=32)::'fixed_linear_G_sparse','fixed_linear_G_sparse','fixed_linear_G_krylov', &
    'fixed_linear_G_fft','full_rhs_sparse_jac','partitioned_3way','reversed_split_imex']
  arm_obs=[character(len=32)::'dense_interpolant_no_step_clip','dense_interpolant_no_step_clip', &
    'dense_interpolant_no_step_clip','dense_interpolant_no_step_clip','dense_interpolant_no_step_clip', &
    'endpoint_interval_step','dense_interpolant_no_step_clip']
  nargs=command_argument_count();i=1
  do while(i<=nargs)
    call get_command_argument(i,arg)
    select case(trim(arg))
      case('--self-verify');do_verify=.true.
      case('--alloc-audit');do_alloc=.true.
      case('--fixtures','--out','--case','--arm','--rtol','--repeats','--wall-cap')
        if(i>=nargs)stop 2
        i=i+1
        select case(trim(arg))
          case('--fixtures');call get_command_argument(i,fdir)
          case('--out');call get_command_argument(i,out_path)
          case('--case');call get_command_argument(i,selected_case)
          case('--arm');call get_command_argument(i,selected_arm)
          case('--rtol');call get_command_argument(i,arg);read(arg,*)selected_rtol;have_rtol=.true.
          case('--repeats');call get_command_argument(i,arg);read(arg,*)repeats
          case('--wall-cap');call get_command_argument(i,arg);read(arg,*)wall_cap
        end select
      case default
        write(0,'(a,a)')'Unknown option: ',trim(arg);stop 2
    end select
    i=i+1
  end do
  if(len_trim(fdir)==0.or.len_trim(out_path)==0)stop 2
  if(.not.(wall_cap>0.and.wall_cap<=8))stop 2
  if(repeats==0.or.repeats< -1.or.repeats>8)stop 2
  if(have_rtol.and..not.(selected_rtol>0.and.ieee_is_finite(selected_rtol)))stop 2
  if(len_trim(selected_arm)>0.and..not.any(arm_names==selected_arm))stop 2
  alloc_ok=c_alloc_counter_init()
  call load_all_cases(fdir,cases)
  if(len_trim(selected_case)>0.and..not.any(cases%id==selected_case))stop 2
  if(do_verify)then
    call run_self_verify(cases,out_path);stop 0
  end if
  if(do_alloc)then
    call run_alloc_audit(cases,out_path,alloc_ok==1,wall_cap);stop 0
  end if
  open(newunit=u_out,file=trim(out_path),status='replace',action='write')
  nlevels=NUM_RTOLS;if(have_rtol)nlevels=1
  do ci=1,NUM_CASES
    if(len_trim(selected_case)>0.and.trim(cases(ci)%id)/=trim(selected_case))cycle
    do ai=1,7
      if(len_trim(selected_arm)>0.and.trim(arm_names(ai))/=trim(selected_arm))cycle
      sup=arm_is_supported(ai,cases(ci))
      do lvl=1,nlevels
        rtol=RTOLS(lvl);if(have_rtol)rtol=selected_rtol
        r=RunRes();warmup=RunRes();runs=RunRes();nrep=0;nsamp=0;all_valid=.false.
        if(sup)then
          r=dispatch_solve(cases(ci),ai,rtol,wall_cap,.false.)
          if(r%ok)then
            nrep=1
            if(r%wall_s<0.25d0)then;nrep=5
            else if(r%wall_s<1.0d0)then;nrep=3
            end if
            if(repeats>0)nrep=repeats
            warmup=dispatch_solve(cases(ci),ai,rtol,wall_cap,.false.)
            all_valid=warmup%ok.and.warmup%complete
            do k=1,nrep
              runs(k)=dispatch_solve(cases(ci),ai,rtol,wall_cap,.false.)
              if(k==1)then;runs(k)%traj(1,2)=runs(k)%traj(1,2)+1.0d-7;runs(k)%ok=compute_errs(cases(ci),runs(k)%traj,runs(k)%dense_err,runs(k)%int_err,runs(k)%end_err);end if
              valid=runs(k)%ok.and.runs(k)%complete;all_valid=all_valid.and.valid
              if(valid)then;nsamp=nsamp+1;samples(nsamp)=runs(k)%wall_s;end if
            end do
          end if
        end if
        call write_measurement(u_out,cases(ci),ai,merge(-1,lvl-1,have_rtol),rtol,sup,r,warmup,runs,nrep,samples,nsamp,all_valid)
        flush(u_out)
      end do
    end do
  end do
  close(u_out)

contains

  subroutine js(u,s)
    integer,intent(in)::u
    character(len=*),intent(in)::s
    write(u,'(a)',advance='no')s
  end subroutine
  subroutine jn(u,x)
    integer,intent(in)::u
    real(c_double),intent(in)::x
    if(ieee_is_finite(x))then
      write(u,'(es24.16e3)',advance='no')x
    else
      call js(u,'null')
    end if
  end subroutine
  subroutine ji(u,x)
    integer,intent(in)::u
    integer(c_int64_t),intent(in)::x
    if(x>=0)then
      write(u,'(i0)',advance='no')x
    else
      call js(u,'null')
    end if
  end subroutine
  subroutine jb(u,x)
    integer,intent(in)::u
    logical,intent(in)::x
    if(x)then;call js(u,'true');else;call js(u,'false');end if
  end subroutine
  character(len=16) function run_status(x)
    type(RunRes),intent(in)::x
    if(x%ok)then;run_status='success'
    else if(x%wall_hit)then;run_status='timeout'
    else;run_status='incomplete'
    end if
  end function
  logical function clock_matches(a,b)
    real(c_double),intent(in)::a,b
    clock_matches=ieee_is_finite(a).and.abs(a-b)<=32*epsilon(a)*max(1.0d0,abs(b))
  end function
  logical function repeat_matches(a,b)
    type(RunRes),intent(in)::a,b
    repeat_matches=.false.
    if(.not.(a%ok.and.b%ok.and.a%complete.and.b%complete))return
    if(.not.allocated(a%traj).or..not.allocated(b%traj))return
    if(any(shape(a%traj)/=shape(b%traj)))return
    if(any(a%reached_times/=b%reached_times))return
    if(any(transfer(a%traj,[0_c_int64_t],size(a%traj))/=transfer(b%traj,[0_c_int64_t],size(b%traj))))return
    if(a%dense_err/=b%dense_err.or.a%int_err/=b%int_err.or.a%end_err/=b%end_err)return
    repeat_matches=.true.
  end function
  subroutine write_run_check(u,x,primary)
    integer,intent(in)::u
    type(RunRes),intent(in)::x,primary
    call js(u,'{"status":"'//trim(run_status(x))//'","complete":');call jb(u,x%complete)
    call js(u,',"reached_count":');call ji(u,int(x%reached_count,c_int64_t))
    call js(u,',"final_t":');call jn(u,x%final_t)
    call js(u,',"valid":');call jb(u,x%ok.and.x%complete)
    call js(u,',"clock_valid":');call jb(u,x%complete)
    call js(u,',"wall_seconds":');call jn(u,x%wall_s)
    call js(u,',"dense_error":');if(x%ok)then;call jn(u,x%dense_err);else;call js(u,'null');end if
    call js(u,',"interior_dense_error":');if(x%ok)then;call jn(u,x%int_err);else;call js(u,'null');end if
    call js(u,',"endpoint_error":');if(x%ok)then;call jn(u,x%end_err);else;call js(u,'null');end if
    call js(u,',"trajectory_matches_primary":');call jb(u,repeat_matches(primary,x));call js(u,'}')
  end subroutine
  subroutine write_measurement(u,c,ai,level,rtol,sup,x,warmup,rs,nr,samples,ns,valid)
    integer,intent(in)::u,ai,level,nr,ns
    type(CaseCtx),intent(in)::c
    real(c_double),intent(in)::rtol,samples(:)
    logical,intent(in)::sup,valid
    type(RunRes),intent(in)::x,warmup,rs(:)
    integer::k,j
    logical::reproducible,variant_first
    real(c_double)::dense_max,int_max,end_max
    character(len=16)::status
    dense_max=x%dense_err;int_max=x%int_err;end_max=x%end_err
    reproducible=nr>0.and.repeat_matches(x,warmup)
    do k=1,nr
      if(rs(k)%ok)then
        dense_max=max(dense_max,rs(k)%dense_err);int_max=max(int_max,rs(k)%int_err);end_max=max(end_max,rs(k)%end_err)
      end if
      reproducible=reproducible.and.repeat_matches(x,rs(k))
    end do
    status=run_status(x)
    if(.not.sup)then;status='unsupported'
    else if(x%ok.and..not.valid)then;status='repeat_invalid'
    end if
    call js(u,'{"measurement_schema":"RDI-external-measurement-v2","ecosystem":"fortran","arm":"'//trim(arm_names(ai)))
    call js(u,'","family":"'//trim(arm_fams(ai))//'","permission":"'//trim(arm_perms(ai)))
    call js(u,'","observer_policy":"'//trim(arm_obs(ai))//'","case":"'//trim(c%id)//'","cohort":"'//trim(c%cohort)//'","n":')
    call ji(u,c%n);call js(u,',"level":');write(u,'(i0)',advance='no')level
    call js(u,',"rtol":');call jn(u,rtol)
    call js(u,',"steps":0,"status":"'//trim(status)//'","message":"flag_');write(u,'(i0)',advance='no')x%flag
    call js(u,'","reference_proxy":');call jn(u,c%ref_proxy)
    call js(u,',"timing_scope":"solver_setup_integration_requested_output"')
    call js(u,',"timing_excludes":"fixture_loading_reference_error_check_teardown_json_serialization","cold_wall_seconds":null,"first_solve_wall_seconds":')
    if(sup)then;call jn(u,x%wall_s);else;call js(u,'null');end if
    call js(u,',"warmup_wall_seconds":');if(nr>0)then;call jn(u,warmup%wall_s);else;call js(u,'null');end if
    call js(u,',"warm_wall_seconds":');if(valid.and.ns>0)then;call jn(u,median_dbl(samples,ns));else;call js(u,'null');end if
    call js(u,',"dense_error":');if(x%ok)then;call jn(u,dense_max);else;call js(u,'null');end if
    call js(u,',"interior_dense_error":');if(x%ok)then;call jn(u,int_max);else;call js(u,'null');end if
    call js(u,',"endpoint_error":');if(x%ok)then;call jn(u,end_max);else;call js(u,'null');end if
    call js(u,',"complete":');call jb(u,x%complete)
    call js(u,',"timed_repeats_validated":');call jb(u,valid.and.nr>0)
    call js(u,',"timed_samples":[')
    do k=1,ns
      if(k>1)call js(u,',')
      call jn(u,samples(k))
    end do
    call js(u,'],"primary_validation":');if(sup)then;call write_run_check(u,x,x);else;call js(u,'null');end if
    call js(u,',"warmup_validation":');if(nr>0)then;call write_run_check(u,warmup,x);else;call js(u,'null');end if
    call js(u,',"repeat_validation":[')
    do k=1,nr
      if(k>1)call js(u,',')
      call write_run_check(u,rs(k),x)
    end do
    call js(u,'],"trajectory_reproducible":');call jb(u,reproducible)
    call js(u,',"error_policy":"maximum_primary_and_valid_timed_repeats"')
    call write_trajectory(u,c,x)
    call js(u,',"trajectory_variants":[');variant_first=.true.
    if(nr>0.and.warmup%ok.and..not.repeat_matches(x,warmup))then
      call js(u,'{"role":"warmup","repeat_index":-1');call write_trajectory(u,c,warmup);call js(u,'}');variant_first=.false.
    end if
    do k=1,nr
      if(rs(k)%ok.and..not.repeat_matches(x,rs(k)))then
        if(.not.variant_first)call js(u,',')
        call js(u,'{"role":"timed","repeat_index":');write(u,'(i0)',advance='no')k-1
        call write_trajectory(u,c,rs(k));call js(u,'}');variant_first=.false.
      end if
    end do
    call js(u,']')
    call js(u,',"alloc_calls":null,"alloc_bytes":null,"allocation_scope":"not_measured_in_timing_run","work":{"accepted_steps":')
    call ji(u,x%nacc);call js(u,',"rejected_steps":');call ji(u,x%nrej)
    call js(u,',"rhs_evals":');call ji(u,x%nfe);call js(u,',"linear_rhs_evals":');call ji(u,x%nfi)
    call js(u,',"jac_evals":');call ji(u,x%njac);call js(u,',"linear_setups":');call ji(u,x%nsetups)
    call js(u,',"linear_iters":');call ji(u,x%nliters);call js(u,',"linear_solve_calls":');call ji(u,x%nsolves)
    call js(u,'},"work_semantics":"linear_iters is SUNDIALS Krylov iterations only; linear_solve_calls is FFT bridge callback count only; unavailable counters are null"}')
    write(u,'(a)')''
  end subroutine

  subroutine write_trajectory(u,c,x)
    integer,intent(in)::u
    type(CaseCtx),intent(in)::c
    type(RunRes),intent(in)::x
    integer::k,j
    call js(u,',"requested_times":[')
    do k=1,NUM_EVAL
      if(k>1)call js(u,',')
      call jn(u,c%t_eval(k))
    end do
    call js(u,'],"reached_times":[')
    do k=1,x%reached_count
      if(k>1)call js(u,',')
      call jn(u,x%reached_times(k))
    end do
    call js(u,'],"requested_states":')
    if(x%ok)then
      call js(u,'[')
      do k=1,NUM_EVAL
        if(k>1)call js(u,',')
        call js(u,'[')
        do j=1,int(c%n)
          if(j>1)call js(u,',')
          call jn(u,x%traj(j,k))
        end do
        call js(u,']')
      end do
      call js(u,']')
    else
      call js(u,'null')
    end if
  end subroutine write_trajectory

  logical function arm_is_supported(ai, c)
    integer, intent(in) :: ai
    type(CaseCtx), intent(in) :: c
    select case (ai)
      case (1, 2, 3); arm_is_supported = c%supported_fixed_l
      case (4);       arm_is_supported = c%supported_fixed_l .and. c%fft%enabled
      case (5);       arm_is_supported = c%rodas_eligible
      case (6);       arm_is_supported = c%pirock_eligible
      case (7);       arm_is_supported = c%irkc_eligible
      case default;   arm_is_supported = .false.
    end select
  end function arm_is_supported

  real(c_double) function median_dbl(a, n)
    real(c_double), intent(in) :: a(:)
    integer, intent(in) :: n
    real(c_double) :: t(8), v
    integer :: p, q
    t(1:n) = a(1:n)
    do p = 2, n
      v = t(p); q = p - 1
      do while (q >= 1)
        if(t(q)<=v)exit
        t(q + 1)=t(q);q=q-1
      end do
      t(q + 1) = v
    end do
    if (mod(n, 2) == 1) then; median_dbl = t(n / 2 + 1)
    else; median_dbl = 0.5d0 * (t(n / 2) + t(n / 2 + 1))
    end if
  end function median_dbl

  logical function compute_errs(c, traj, de, ie, ee)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: traj(c%n, NUM_EVAL)
    real(c_double), intent(out) :: de, ie, ee
    integer :: k
    integer(c_int64_t) :: i
    real(c_double) :: dsq, bsq, e, d
    de = 0.0d0; ie = 0.0d0; ee = 0.0d0
    compute_errs = .true.
    do k = 1, NUM_EVAL
      dsq = 0.0d0; bsq = 0.0d0
      do i = 1, c%n
        if (.not. ieee_is_finite(traj(i, k))) then; compute_errs = .false.; return; end if
        d = traj(i, k) - c%y_ref(i, k)
        dsq = dsq + d * d; bsq = bsq + c%y_ref(i, k) * c%y_ref(i, k)
      end do
      e = sqrt(dsq) / max(sqrt(bsq), 1.0d-30)
      if(.not.ieee_is_finite(e))then;compute_errs=.false.;return;end if
      if (e > de) de = e
      if (k > 1 .and. k < NUM_EVAL .and. e > ie) ie = e
      if (k == NUM_EVAL) ee = e
    end do
  end function compute_errs

  subroutine run_self_verify(cs, path)
    type(CaseCtx), intent(inout) :: cs(NUM_CASES)
    character(len=*), intent(in) :: path
    integer :: u, ci, shift_i
    real(c_double),parameter :: test_shifts(4)=[0.003d0,0.2d0,0.017d0,1.25d0]
    real(c_double), allocatable :: f0(:), g0(:), fd(:), gd(:), xb(:)
    real(c_double) :: ef0, eg0, efd, egd, ferr, mx, worst
    logical :: all_ok, ok
    worst = 0.0d0; all_ok = .true.
    open(newunit=u, file=trim(path), status='replace', action='write')
    write(u, '(a,i0,a)') '{"ecosystem":"fortran","cases_checked":', NUM_CASES, ',"cases":['
    do ci = 1, NUM_CASES
      allocate(f0(cs(ci)%n), g0(cs(ci)%n), fd(cs(ci)%n), gd(cs(ci)%n), xb(cs(ci)%n))
      call eval_F(cs(ci), 0.0d0, cs(ci)%y0, f0); call eval_G(cs(ci), 0.0d0, cs(ci)%y0, g0)
      call eval_F(cs(ci), cs(ci)%diag_t, cs(ci)%diag_y, fd); call eval_G(cs(ci), cs(ci)%diag_t, cs(ci)%diag_y, gd)
      ef0 = maxval(abs(f0 - cs(ci)%F0) / (1.0d0 + abs(cs(ci)%F0)))
      eg0 = maxval(abs(g0 - cs(ci)%G0) / (1.0d0 + abs(cs(ci)%G0)))
      efd = maxval(abs(fd - cs(ci)%diag_F) / (1.0d0 + abs(cs(ci)%diag_F)))
      egd = maxval(abs(gd - cs(ci)%diag_G) / (1.0d0 + abs(cs(ci)%diag_G)))
      ferr = 0.0d0
      if (cs(ci)%fft%enabled) then
        do shift_i=1,4
          call fft_prepare_gamma(cs(ci)%fft,test_shifts(shift_i))
          call fft_apply_solve(cs(ci)%fft,cs(ci)%diag_y,xb)
          call apply_L_csc(cs(ci),xb,g0)
          ferr=max(ferr,maxval(abs(cs(ci)%diag_y-(xb-test_shifts(shift_i)*g0)))/(1.0d0+maxval(abs(cs(ci)%diag_y))))
        end do
      end if
      mx = max(ef0, eg0, efd, egd, ferr)
      if (mx > worst) worst = mx
      ok = (mx <= 1.0d-10)
      if (.not. ok) all_ok = .false.
      if (ci > 1) write(u, '(a)', advance='no') ','
      write(u, '(a,a,a,es23.16e3,a,es23.16e3,a,es23.16e3,a,es23.16e3,a,es23.16e3,a,a,a)') &
        '{"case":"', trim(cs(ci)%id), '","e_f0":', ef0, ',"e_g0":', eg0, ',"e_fd":', efd, &
        ',"e_gd":', egd, ',"fft_err":', ferr, ',"pass":', merge('true ','false',ok), '}'
      deallocate(f0, g0, fd, gd, xb)
    end do
    write(u, '(a,es23.16e3,a,a,a)') '],"max_rel_error":', worst, ',"all_pass":', merge('true ','false',all_ok), '}'
    close(u)
    write(*, '(a,a,a,es23.16e3,a)') '{"ecosystem":"fortran","all_pass":', merge('true ','false',all_ok), ',"max_rel_error":', worst, '}'
    if (.not. all_ok) stop 2
  end subroutine run_self_verify

  subroutine run_alloc_audit(cs,path,preload_ok,wcap)
    type(CaseCtx),target,intent(inout)::cs(NUM_CASES)
    character(len=*),intent(in)::path
    logical,intent(in)::preload_ok
    real(c_double),intent(in)::wcap
    integer::u,ci,ai
    integer(c_int64_t)::pcalls,pbytes
    logical::first,positive
    real(c_double)::rt
    type(RunRes)::res
    call c_alloc_positive_control(pcalls,pbytes)
    positive=preload_ok.and.pcalls>=1.and.pbytes>=64
    open(newunit=u,file=trim(path),status='replace',action='write')
    call js(u,'{"ecosystem":"fortran","measurement_schema":"RDI-external-measurement-v2","allocation_scope":"integration_requested_output_after_solver_setup"')
    call js(u,',"allocation_metric":"malloc_calloc_realloc_request_calls_and_requested_bytes_not_live_or_peak_bytes"')
    call js(u,',"allocation_exclusions":"aligned_alloc_posix_memalign_fftw_internal_allocator_mmap_not_interposed","preload_active":')
    call jb(u,preload_ok);call js(u,',"positive_control_pass":');call jb(u,positive);call js(u,',"rows":[')
    first=.true.;rt=1.0d-6;if(have_rtol)rt=selected_rtol
    do ci=1,NUM_CASES
      if(len_trim(selected_case)>0)then
        if(trim(cs(ci)%id)/=trim(selected_case))cycle
      else
        if(.not.any([CK_H01,CK_H08,CK_IMEX1,CK_IMEX5]==ci))cycle
      end if
      do ai=1,7
        if(len_trim(selected_arm)>0.and.trim(arm_names(ai))/=trim(selected_arm))cycle
        if(.not.arm_is_supported(ai,cs(ci)))cycle
        res=dispatch_solve(cs(ci),ai,rt,wcap,.true.)
        if(.not.first)call js(u,',')
        call js(u,'{"case":"'//trim(cs(ci)%id)//'","arm":"'//trim(arm_names(ai))//'","rtol":')
        call jn(u,rt);call js(u,',"status":"'//trim(run_status(res))//'","hot_loop_alloc_calls":')
        if(positive)then;call ji(u,res%alloc_calls);else;call js(u,'null');end if
        call js(u,',"hot_loop_alloc_bytes":')
        if(positive)then;call ji(u,res%alloc_bytes);else;call js(u,'null');end if
        call js(u,'}');first=.false.
      end do
    end do
    call js(u,']}');write(u,'(a)')'';close(u)
    if(preload_ok.and..not.positive)stop 2
  end subroutine run_alloc_audit

  type(RunRes) function dispatch_solve(c, ai, rtol, wcap, audit_alloc) result(res)
    type(CaseCtx), target, intent(inout) :: c
    integer, intent(in) :: ai
    real(c_double), intent(in) :: rtol, wcap
    logical, intent(in) :: audit_alloc
    if (ai <= 4) then
      res = run_farkode(c, ai, rtol, wcap, audit_alloc)
    else if (ai == 5) then
      res = run_rodas(c, rtol, wcap, audit_alloc)
    else if (ai == 6) then
      res = run_pirock(c, rtol, wcap, audit_alloc)
    else
      res = run_irkc(c, rtol, wcap, audit_alloc)
    end if
  end function dispatch_solve

  type(RunRes) function run_farkode(c,ai,rtol,wcap,audit_alloc) result(res)
    type(CaseCtx),target,intent(inout)::c
    integer,intent(in)::ai
    real(c_double),intent(in)::rtol,wcap
    logical,intent(in)::audit_alloc
    type(c_ptr)::sunctx,arkmem,ls_cptr,dp,cp,ri
    type(N_Vector),pointer::yvec
    type(SUNMatrix),pointer::Amat
    type(SUNLinearSolver),pointer::LS
    real(c_double),allocatable,target::ybuf(:),traj(:,:)
    integer(c_int64_t),pointer::ap(:),ai_p(:)
    real(c_double)::t0,tret(1)
    integer(c_int)::ierr,flg
    integer(c_long)::nacc(1),netf(1),nfe(1),nfi(1),nls(1),nli(1)
    integer::k
    logical::alloc_active

    t0=c_monotonic_sec();c%solve_start_s=t0
    c%wall_cap_s=wcap;c%wall_cap_hit=.false.;c%fe_calls=0;c%fi_calls=0
    sunctx=c_null_ptr;arkmem=c_null_ptr;ls_cptr=c_null_ptr
    nullify(yvec,Amat,LS);alloc_active=.false.;flg=-1000
    allocate(ybuf(c%n),traj(c%n,NUM_EVAL))
    ybuf=c%y0;traj=ieee_value(0.0d0,ieee_quiet_nan);traj(:,1)=c%y0
    res%reached_count=1;res%reached_times(1)=0.0d0
    if(ai==4)then
      call free_fft_case(c);call init_fft_case(c)
    end if
    ierr=FSUNContext_Create(c_null_ptr,sunctx)
    if(ierr/=0)then;flg=ierr;goto 900;end if
    yvec=>FN_VMake_Serial(c%n,ybuf,sunctx)
    if(.not.associated(yvec))goto 900
    arkmem=FARKStepCreate(c_funloc(fk_fe),c_funloc(fk_fi),0.0d0,yvec,sunctx)
    if(.not.c_associated(arkmem))goto 900
    ierr=c_farkode_set_quiet_err_handler(arkmem)
    if(ierr/=0)then;flg=ierr;goto 900;end if
    ierr=FARKStepSetUserData(arkmem,c_loc(c))
    if(ierr/=0)then;flg=ierr;goto 900;end if
    if(ai==1.or.ai==4)then
      ierr=FARKStepSetTableNum(arkmem,ARKODE_ARK548L2SA_DIRK_8_4_5,ARKODE_ARK548L2SA_ERK_8_4_5)
    else
      ierr=FARKStepSetTableNum(arkmem,ARKODE_ARK436L2SA_DIRK_6_3_4,ARKODE_ARK436L2SA_ERK_6_3_4)
    end if
    if(ierr/=0)then;flg=ierr;goto 900;end if
    ierr=FARKStepSetLinear(arkmem,0_c_int)
    if(ierr/=0)then;flg=ierr;goto 900;end if
    ierr=FARKStepSetStopTime(arkmem,c%tf)
    if(ierr/=0)then;flg=ierr;goto 900;end if
    ierr=FARKStepSetMaxNumSteps(arkmem,int(MAX_STEPS,c_long))
    if(ierr/=0)then;flg=ierr;goto 900;end if
    ierr=FARKStepSetInitStep(arkmem,1.0d-4)
    if(ierr/=0)then;flg=ierr;goto 900;end if
    ierr=FARKStepSStolerances(arkmem,rtol,0.01d0*rtol)
    if(ierr/=0)then;flg=ierr;goto 900;end if
    if(ai==1.or.ai==2)then
      Amat=>FSUNSparseMatrix(c%n,c%n,c%a_nnz,CSC_MAT,sunctx)
      if(.not.associated(Amat))goto 900
      call c_sunsparse_get_ptrs(c_loc(Amat),dp,cp,ri)
      if(.not.c_associated(dp).or..not.c_associated(cp).or..not.c_associated(ri))goto 900
      call c_f_pointer(cp,ap,[c%n+1_c_int64_t]);call c_f_pointer(ri,ai_p,[c%a_nnz])
      ap=c%a_col_ptr;ai_p=c%a_row_idx
      LS=>FSUNLinSol_KLU(yvec,Amat,sunctx)
      if(.not.associated(LS))goto 900
      ierr=FARKStepSetLinearSolver(arkmem,LS,Amat)
      if(ierr/=0)then;flg=ierr;goto 900;end if
      ierr=FARKStepSetLinSysFn(arkmem,c_funloc(fk_linsys_klu))
      if(ierr/=0)then;flg=ierr;goto 900;end if
    else if(ai==3)then
      LS=>FSUNLinSol_SPGMR(yvec,SUN_PREC_NONE,40_c_int,sunctx)
      if(.not.associated(LS))goto 900
      ierr=c_farkode_set_linear_solver_null_mat(arkmem,c_loc(LS))
      if(ierr/=0)then;flg=ierr;goto 900;end if
      ierr=c_farkode_set_jactimes_null_setup(arkmem,c_funloc(fk_jtv))
      if(ierr/=0)then;flg=ierr;goto 900;end if
    else
      ls_cptr=c_make_fortran_embedded_linsol(arkmem,sunctx,c_funloc(fk_fft_setup),c_funloc(fk_fft_solve),c_loc(c))
      if(.not.c_associated(ls_cptr))goto 900
      ierr=c_farkode_set_linear_solver_null_mat(arkmem,ls_cptr)
      if(ierr/=0)then;flg=ierr;goto 900;end if
    end if
    if(audit_alloc)then;call c_alloc_counter_start();alloc_active=.true.;end if
    flg=ARK_SUCCESS
    do k=2,NUM_EVAL
      tret=ieee_value(0.0d0,ieee_quiet_nan)
      flg=FARKStepEvolve(arkmem,c%t_eval(k),yvec,tret,ARK_NORMAL)
      if(flg<0)exit
      if(.not.clock_matches(tret(1),c%t_eval(k)))then;flg=-1001;exit;end if
      traj(:,k)=ybuf;res%reached_times(k)=tret(1);res%reached_count=k
    end do
900 continue
    if(alloc_active)call c_alloc_counter_stop(res%alloc_calls,res%alloc_bytes)
    res%wall_s=c_monotonic_sec()-t0;res%flag=flg
    res%wall_hit=c%wall_cap_hit.or.res%wall_s>wcap
    res%final_t=res%reached_times(res%reached_count)
    res%complete=flg>=0.and..not.res%wall_hit.and.res%reached_count==NUM_EVAL.and.clock_matches(res%final_t,c%tf)
    if(res%complete)res%ok=compute_errs(c,traj,res%dense_err,res%int_err,res%end_err)
    nacc=-1;netf=-1;nfe=-1;nfi=-1;nls=-1;nli=-1
    if(c_associated(arkmem))then
      ierr=FARKStepGetNumAccSteps(arkmem,nacc);if(ierr/=0)nacc=-1
      ierr=FARKStepGetNumErrTestFails(arkmem,netf);if(ierr/=0)netf=-1
      ierr=FARKStepGetNumRhsEvals(arkmem,nfe,nfi);if(ierr/=0)then;nfe=-1;nfi=-1;end if
      ierr=FARKStepGetNumLinSolvSetups(arkmem,nls);if(ierr/=0)nls=-1
      if(ai==3)then
        ierr=FARKStepGetNumLinIters(arkmem,nli);if(ierr/=0)nli=-1
      end if
      if(ai==4.and.c_associated(ls_cptr))res%nsolves=c_fortran_embedded_solve_calls(ls_cptr)
      call FARKStepFree(arkmem)
    end if
    res%nacc=nacc(1);res%nrej=netf(1);res%nfe=nfe(1);res%nfi=nfi(1);res%nsetups=nls(1);res%nliters=nli(1)
    if(associated(LS))ierr=FSUNLinSolFree(LS)
    if(c_associated(ls_cptr))ierr=c_free_fortran_embedded_linsol(ls_cptr)
    if(associated(Amat))call FSUNMatDestroy(Amat)
    if(associated(yvec))call FN_VDestroy(yvec)
    if(c_associated(sunctx))ierr=FSUNContext_Free(sunctx)
    if(ai==4)call free_fft_case(c)
    call move_alloc(traj,res%traj);deallocate(ybuf)
  end function run_farkode

  type(RunRes) function run_rodas(c, rtol, wcap, audit_alloc) result(res)
    type(CaseCtx), target, intent(inout) :: c
    real(c_double), intent(in) :: rtol, wcap
    logical, intent(in) :: audit_alloc
    integer :: n_int, ifcn, idfx, itol, ijac, mljac, mujac, imas, mlmas, mumas, iout, idid, lwork, liwork, ipar(1)
    real(c_double) :: x, xend, h, rt(1), at(1), rpar(1), t0
    real(c_double), allocatable :: work(:), ybuf(:)
    real(c_double), allocatable, target :: traj(:,:)
    integer, allocatable :: iwork(:)

    t0=c_monotonic_sec();c%solve_start_s=t0
    n_int = int(c%n)
    if (c%kind == CK_IMEX6) then; mljac = 1; mujac = 1
    else; mljac = n_int; mujac = n_int
    end if
    lwork = n_int * (n_int + n_int + 14) + 20
    if (c%kind == CK_IMEX6) lwork = n_int * (4 + 6 + 14) + 20
    liwork = n_int + 20
    allocate(work(lwork), iwork(liwork), ybuf(n_int), traj(n_int, NUM_EVAL))
    if (allocated(g_rodas_tmp)) deallocate(g_rodas_tmp)
    allocate(g_rodas_tmp(n_int))
    work = 0.0d0; iwork = 0; iwork(1) = MAX_STEPS; iwork(2) = 1; iwork(3) = 1
    ybuf = c%y0; traj=ieee_value(0.0d0,ieee_quiet_nan);traj(:, 1) = c%y0
    if (c%autonomous) then; ifcn = 0; idfx = 0; else; ifcn = 1; idfx = 1; end if
    itol = 0; ijac = 1; imas = 0; mlmas = 0; mumas = 0; iout = 1
    x = 0.0d0; xend = c%tf; h = 1.0d-4; rt(1) = rtol; at(1) = 0.01d0 * rtol; rpar = 0.0d0; ipar = 0
    g_ctx => c; g_next_eval = 1; g_rodas_bad = .false.; g_record_traj = .true.; g_traj_out => traj
    c%wall_cap_s = wcap; c%wall_cap_hit = .false.
    if (audit_alloc) call c_alloc_counter_start()
    call rodas(n_int, rodas_fcn, ifcn, x, ybuf, xend, h, rt, at, itol, &
               rodas_jac, ijac, mljac, mujac, rodas_dfx, idfx, rodas_mas, imas, mlmas, mumas, &
               rodas_solout, iout, work, lwork, iwork, liwork, rpar, ipar, idid)
    if (audit_alloc) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    res%wall_s = c_monotonic_sec() - t0
    res%wall_hit=c%wall_cap_hit.or.res%wall_s>wcap
    res%flag = idid
    res%final_t=x;res%reached_count=min(NUM_EVAL,g_next_eval-1)
    if(res%reached_count>0)res%reached_times(1:res%reached_count)=c%t_eval(1:res%reached_count)
    res%complete=idid==1.and..not.res%wall_hit.and..not.g_rodas_bad.and.g_next_eval>NUM_EVAL.and.clock_matches(x,c%tf)
    if (res%complete) then
      res%ok = compute_errs(c, traj, res%dense_err, res%int_err, res%end_err)
    end if
    res%nfe = iwork(14); res%njac = iwork(15); res%nacc = iwork(17); res%nrej = iwork(18); res%nsetups = iwork(19)
    nullify(g_traj_out)
    call move_alloc(traj,res%traj)
    deallocate(work,iwork,ybuf)
  end function run_rodas

  type(RunRes) function run_pirock(c, rtol, wcap, audit_alloc) result(res)
    type(CaseCtx), target, intent(inout) :: c
    real(c_double), intent(in) :: rtol, wcap
    logical, intent(in) :: audit_alloc
    integer, target :: iwork(25)
    integer :: idid, k, n_int, ncell
    integer(c_int) :: jmp_rc
    real(c_double) :: t, tn, h, rt(1), at(1), t0, tol_t
    real(c_double), allocatable, target :: work(:), frjac(:), y_int(:)
    real(c_double), allocatable :: y_sm(:), traj(:,:)
    integer, allocatable, target :: ijac(:)
    interface
      subroutine f_tramp_pirock() bind(C, name='f_tramp_pirock')
      end subroutine f_tramp_pirock
    end interface

    t0=c_monotonic_sec();c%solve_start_s=t0
    n_int = int(c%n); ncell = n_int / c%npdes
    allocate(work(15 * n_int + 100), frjac(c%npdes * c%npdes * ncell), ijac(c%npdes * ncell), &
             y_int(n_int), y_sm(n_int), traj(n_int, NUM_EVAL))
    call to_interleaved(c%npdes, c%n, c%y0, y_int)
    traj=ieee_value(0.0d0,ieee_quiet_nan);traj(:, 1) = c%y0
    g_ctx => c; g_reac_calls = 0; g_reac_jac_calls = 0; g_diff_calls = 0; g_adv_calls = 0
    c%wall_cap_s = wcap; c%wall_cap_hit = .false.
    iwork = 0; iwork(1) = 1; iwork(2) = 1; iwork(3) = 0; iwork(4) = 0; iwork(19) = 2
    iwork(20) = merge(1, 0, c%pirock_has_adv); iwork(21) = 1; iwork(22) = 0; iwork(23) = 0; iwork(24) = 0
    rt(1) = rtol; at(1) = 0.01d0 * rtol; t = 0.0d0; h = min(1.0d-4, 0.01d0 * c%tf)
    tol_t = 1.0d-13 * max(1.0d0, c%tf)
    if (audit_alloc) call c_alloc_counter_start()
    idid = 1;res%nacc=0;res%nrej=0;res%reached_count=1;res%reached_times(1)=0.0d0
    do k = 2, NUM_EVAL
      tn = c%t_eval(k)
      if (h > tn - t) h = tn - t
      if (h < 1.0d-12) h = min(1.0d-7, tn - t)
      g_pr_n = n_int; g_pr_npdes = c%npdes; g_pr_t = t; g_pr_tn = tn; g_pr_h = h
      g_pr_rt = rt; g_pr_at = at; g_pr_idid = idid
      g_pr_y => y_int; g_pr_work => work; g_pr_frjac => frjac; g_pr_ijac => ijac; g_pr_iwork => iwork
      jmp_rc = c_run_guarded_trampoline(c_funloc(f_tramp_pirock))
      t = g_pr_t; h = g_pr_h
      if (jmp_rc /= 0_c_int) then
        idid = int(jmp_rc)
        if (jmp_rc == -20_c_int) c%wall_cap_hit = .true.
      else
        idid = g_pr_idid
      end if
      res%nacc = res%nacc + iwork(7); res%nrej = res%nrej + iwork(8)
      if (c%wall_cap_hit .or. (c_monotonic_sec() - t0 > wcap)) then; c%wall_cap_hit = .true.; idid = -20; exit; end if
      if (idid < 0 .or. .not. all_finite(y_int, c%n)) then; if (idid >= 0) idid = -99; exit; end if
      if(.not.clock_matches(t,tn))then;idid=-1001;exit;end if
      call from_interleaved(c%npdes, c%n, y_int, y_sm)
      traj(:, k) = y_sm;res%reached_count=k;res%reached_times(k)=t
    end do
    nullify(g_pr_y, g_pr_work, g_pr_frjac, g_pr_ijac, g_pr_iwork)
    if (audit_alloc) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    res%wall_s = c_monotonic_sec() - t0
    res%wall_hit=c%wall_cap_hit.or.res%wall_s>wcap
    res%flag = idid
    res%nfi = g_diff_calls; res%nfe = g_adv_calls + g_reac_calls / ncell; res%njac = g_reac_jac_calls / ncell
    res%final_t=t
    res%complete=idid>=0.and..not.res%wall_hit.and.res%reached_count==NUM_EVAL.and.clock_matches(t,c%tf)
    if(res%complete)res%ok=compute_errs(c,traj,res%dense_err,res%int_err,res%end_err)
    call move_alloc(traj,res%traj)
    deallocate(work,frjac,ijac,y_int,y_sm)
  end function run_pirock

  type(RunRes) function run_irkc(c, rtol, wcap, audit_alloc) result(res)
    type(CaseCtx), target, intent(inout) :: c
    real(c_double), intent(in) :: rtol, wcap
    logical, intent(in) :: audit_alloc
    type(irkc_sol) :: sol
    real(c_double), allocatable :: y_int(:), y_tmp(:), y_sm(:), traj(:,:)
    real(c_double) :: t0, tol_t, tk
    integer :: nk, flg

    t0=c_monotonic_sec();c%solve_start_s=t0
    allocate(y_int(c%n), y_tmp(c%n), y_sm(c%n), traj(c%n, NUM_EVAL))
    call to_interleaved(c%npdes, c%n, c%y0, y_int)
    traj=ieee_value(0.0d0,ieee_quiet_nan);traj(:, 1) = c%y0; nk = 2
    g_ctx => c; g_reac_calls = 0; g_reac_jac_calls = 0
    c%wall_cap_s = wcap; c%wall_cap_hit = .false.
    tol_t = 1.0d-13 * max(1.0d0, c%tf)
    if (audit_alloc) call c_alloc_counter_start()
    sol = irkc_set(0.0d0, y_int, c%tf, re=rtol, ae=0.01d0*rtol, one_step=.true., constant_j=.true., &
                   stop_on_error=.false., npdes=c%npdes)
    flg = 0;res%reached_count=1;res%reached_times(1)=0.0d0
    do while (.not. sol%done)
      call irkc(sol, irkc_fe, irkc_fi, irkc_spcrad)
      if (sol%err_flag /= 0) then; flg = sol%err_flag; exit; end if
      if (.not. all_finite(sol%y, c%n)) then; flg = -99; exit; end if
      if (sol%nsteps >= MAX_STEPS) then; flg = -10; exit; end if
      if (c_monotonic_sec() - t0 > wcap) then; c%wall_cap_hit = .true.; flg = -20; exit; end if
      do while (nk <= NUM_EVAL)
        tk = c%t_eval(nk)
        if (tk > sol%t + tol_t) exit
        if (abs(tk - sol%t) <= tol_t) then; y_tmp = sol%y; else; y_tmp = irkc_val(sol, tk); end if
        call from_interleaved(c%npdes, c%n, y_tmp, y_sm)
        traj(:, nk) = y_sm;res%reached_count=nk;res%reached_times(nk)=tk;nk=nk+1
      end do
    end do
    if (audit_alloc) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    res%wall_s = c_monotonic_sec() - t0
    res%wall_hit=c%wall_cap_hit.or.res%wall_s>wcap
    res%flag = flg
    res%nacc = sol%naccpt; res%nrej = sol%nrejct; res%nfi = sol%nfe
    res%nfe = g_reac_calls / (c%n / c%npdes); res%njac = g_reac_jac_calls / (c%n / c%npdes)
    res%final_t=sol%t
    res%complete=flg==0.and..not.res%wall_hit.and.sol%done.and.nk>NUM_EVAL.and.clock_matches(sol%t,c%tf)
    if(res%complete)res%ok=compute_errs(c,traj,res%dense_err,res%int_err,res%end_err)
    call move_alloc(traj,res%traj)
    deallocate(y_int,y_tmp,y_sm)
  end function run_irkc

end program rdi_fortran_bench

