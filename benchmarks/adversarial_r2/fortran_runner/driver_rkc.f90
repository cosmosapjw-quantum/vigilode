! Stabilized Explicit RKC driver for VIGILODE-ADV-BENCH-20261206.
! Supported arms:
!   fortran_irkc   (Netlib IRKC + IRKC_VAL native continuous output, NO step clipping)
!   fortran_pirock (Abdulle-Vilmart PIROCK 3-way partitioned, guarded via sigsetjmp/siglongjmp,
!                   explicitly marks dense_interpolant = false and output_clipped_steps > 0)
module rkc_state_mod
  use, intrinsic :: iso_c_binding
  use irkc_m
  use adv_cases_mod
  implicit none

  type(ProblemCtx), pointer :: g_ctx => null()
  integer(c_int64_t) :: g_diff_calls = 0, g_adv_calls = 0, g_reac_calls = 0, g_reac_jac_calls = 0

  ! IRKC trampoline state
  type(irkc_sol) :: g_sol
  real(c_double), pointer :: g_irkc_traj(:,:) => null(), g_irkc_ytmp(:) => null()
  integer :: g_irkc_nk = 2, g_irkc_flg = 0

  ! PIROCK trampoline state
  integer :: g_pr_n = 0, g_pr_npdes = 0, g_pr_idid = 0
  real(c_double) :: g_pr_t = 0.0d0, g_pr_tn = 0.0d0, g_pr_h = 0.0d0
  real(c_double) :: g_pr_rt(1) = 0.0d0, g_pr_at(1) = 0.0d0
  real(c_double), pointer :: g_pr_y(:) => null(), g_pr_work(:) => null(), g_pr_frjac(:) => null()
  integer, pointer :: g_pr_ijac(:) => null(), g_pr_iwork(:) => null()
end module rkc_state_mod

! External F77/F90 callbacks for PIROCK and IRKC
double precision function rhodiff(neqn, t, y)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  rhodiff = g_ctx%rho_diff
end function rhodiff

double precision function rhoadv(neqn, t, y)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  rhoadv = eval_pirock_rhoadv_val(g_ctx, y)
end function rhoadv

double precision function irkc_spcrad_cb(neqn, t, y)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  irkc_spcrad_cb = eval_rkc_spcrad_val(g_ctx, y)
end function irkc_spcrad_cb

subroutine irkc_fe_cb(neqn, t, y, dy)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  call check_wall_guard(g_ctx)
  call eval_rkc_fe(g_ctx, y, dy)
end subroutine irkc_fe_cb

subroutine irkc_fi_cb(gp, npdes, t, yg, dyg, want_jac, jac)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: gp, npdes
  double precision, intent(in) :: t, yg(npdes)
  double precision, intent(out) :: dyg(npdes)
  double precision, intent(inout) :: jac(npdes, npdes)
  logical, intent(in) :: want_jac
  g_reac_calls = g_reac_calls + 1_c_int64_t
  if (want_jac) g_reac_jac_calls = g_reac_jac_calls + 1_c_int64_t
  call eval_local_reaction(g_ctx, npdes, yg, dyg, want_jac, jac)
end subroutine irkc_fi_cb

subroutine pirock_fd_cb(neqn, t, y, dy)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  if (.not. all_finite(y, neqn)) call c_abort_guarded(-99_c_int)
  call check_wall_guard(g_ctx)
  if (g_diff_calls > 2000000_c_int64_t) call c_abort_guarded(-10_c_int)
  g_diff_calls = g_diff_calls + 1_c_int64_t
  call eval_pirock_fd(g_ctx, y, dy)
end subroutine pirock_fd_cb

subroutine pirock_fd2_cb(neqn, t, y, dy)
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  dy = 0.0d0
end subroutine pirock_fd2_cb

subroutine pirock_fa_cb(neqn, t, y, dy)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  if (.not. all_finite(y, neqn)) call c_abort_guarded(-99_c_int)
  call check_wall_guard(g_ctx)
  g_adv_calls = g_adv_calls + 1_c_int64_t
  call eval_pirock_fa(g_ctx, y, dy)
end subroutine pirock_fa_cb

subroutine pirock_fr_cb(neqn, npdes, ieqn, t, y, f, frjac, is_frjac)
  use rkc_state_mod
  implicit none
  integer, intent(in) :: neqn, npdes, ieqn
  double precision, intent(in) :: t, y(npdes)
  double precision, intent(out) :: f(npdes)
  double precision, intent(inout) :: frjac(npdes, npdes)
  logical, intent(in) :: is_frjac
  if (.not. all_finite(y, npdes)) call c_abort_guarded(-99_c_int)
  g_reac_calls = g_reac_calls + 1_c_int64_t
  if (is_frjac) g_reac_jac_calls = g_reac_jac_calls + 1_c_int64_t
  call eval_local_reaction(g_ctx, npdes, y, f, is_frjac, frjac)
end subroutine pirock_fr_cb

subroutine pirock_fw_cb(neqn, t, y, dy)
  implicit none
  integer, intent(in) :: neqn
  double precision, intent(in) :: t, y(neqn)
  double precision, intent(out) :: dy(neqn)
  dy = 0.0d0
end subroutine pirock_fw_cb

subroutine f_tramp_irkc() bind(C, name='f_tramp_irkc')
  use rkc_state_mod
  implicit none
  external :: irkc_fe_cb, irkc_fi_cb
  double precision, external :: irkc_spcrad_cb
  double precision :: tol_t, tk

  tol_t = 1.0d-13 * max(1.0d0, abs(g_ctx%t1), abs(g_ctx%t1 - g_ctx%t0))
  g_irkc_flg = 0
  do while (.not. g_sol%done)
    call irkc(g_sol, irkc_fe_cb, irkc_fi_cb, irkc_spcrad_cb)
    if (g_sol%err_flag /= 0) then
      g_irkc_flg = g_sol%err_flag
      exit
    end if
    if (.not. all_finite(g_sol%y, g_ctx%n)) then
      g_irkc_flg = -99
      exit
    end if
    if (g_sol%nsteps >= 100000) then
      g_irkc_flg = -10
      exit
    end if
    if (g_ctx%wall_cap > 0.0d0 .and. (c_monotonic_sec() - g_ctx%solve_start_s > g_ctx%wall_cap)) then
      g_ctx%wall_cap_hit = .true.
      g_irkc_flg = -20
      exit
    end if
    do while (g_irkc_nk <= g_ctx%n_eval)
      tk = g_ctx%t_eval(g_irkc_nk)
      if (tk > g_sol%t + tol_t) exit
      if (abs(tk - g_sol%t) <= tol_t) then
        g_irkc_traj(:, g_irkc_nk) = g_sol%y
      else
        g_irkc_ytmp = irkc_val(g_sol, tk)
        g_irkc_traj(:, g_irkc_nk) = g_irkc_ytmp
      end if
      g_irkc_nk = g_irkc_nk + 1
    end do
  end do
end subroutine f_tramp_irkc

subroutine f_tramp_pirock() bind(C, name='f_tramp_pirock')
  use rkc_state_mod
  implicit none
  external :: pirock, pirock_fd_cb, pirock_fd2_cb, pirock_fa_cb, pirock_fr_cb, pirock_fw_cb
  call pirock(g_pr_n, g_pr_npdes, g_pr_t, g_pr_tn, g_pr_h, g_pr_y, &
              pirock_fd_cb, pirock_fd2_cb, pirock_fa_cb, pirock_fr_cb, pirock_fw_cb, &
              g_pr_at, g_pr_rt, g_pr_frjac, g_pr_ijac, g_pr_work, g_pr_iwork, g_pr_idid)
end subroutine f_tramp_pirock

program driver_rkc
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  use irkc_m
  use adv_cases_mod
  use rkc_state_mod
  implicit none

  interface
    subroutine f_tramp_irkc() bind(C, name='f_tramp_irkc')
    end subroutine f_tramp_irkc
    subroutine f_tramp_pirock() bind(C, name='f_tramp_pirock')
    end subroutine f_tramp_pirock
  end interface

  character(len=512) :: req_path, out_path
  type(ProblemCtx), target :: ctx
  type(SolveResult) :: res
  integer :: r, nw, nr, n_timed, n_reuse, mid_idx, alloc_ok
  integer(c_int64_t) :: pcalls, pbytes
  real(c_double), allocatable, target :: traj(:,:), ref_traj(:,:)
  real(c_double) :: base_b, wall_s, diff_max
  logical :: ok_run, is_alloc_mode, is_reuse_mode, is_irkc

  if (command_argument_count() < 2) then
    write(0, '(a)') 'Usage: bin_rkc <req.bin> <res.bin>'
    stop 2
  end if
  call get_command_argument(1, req_path)
  call get_command_argument(2, out_path)
  call read_request_bin(req_path, ctx)

  g_ctx => ctx
  if (ctx%arm_code == ARM_FORTRAN_IRKC) then
    is_irkc = .true.
    res%dense_interpolant = 1
  else if (ctx%arm_code == ARM_FORTRAN_PIROCK) then
    is_irkc = .false.
    res%dense_interpolant = 0
  else
    write(0, '(a,i0)') 'Unsupported RKC arm_code: ', ctx%arm_code
    stop 2
  end if

  is_alloc_mode = (ctx%mode_code == MODE_ALLOC)
  is_reuse_mode = (ctx%mode_code == MODE_REUSE)

  alloc_ok = c_alloc_counter_init()
  res%alloc_preload_ok = alloc_ok
  if (is_alloc_mode .and. alloc_ok == 1) then
    call c_alloc_positive_control(pcalls, pbytes)
    if (pcalls >= 1_c_int64_t .and. pbytes >= 64_c_int64_t) res%alloc_pos_ctrl_ok = 1
  end if

  allocate(traj(ctx%n, ctx%n_eval), ref_traj(ctx%n, ctx%n_eval))
  allocate(res%states(ctx%n, ctx%n_eval))
  res%states = ieee_value(0.0d0, ieee_quiet_nan)

  if (is_alloc_mode .or. ctx%mode_code == MODE_COLD) then
    nw = 0; nr = 1
  else
    nw = max(0, ctx%warmups); nr = max(1, ctx%repeats)
  end if

  if (is_reuse_mode .and. ctx%reuse_count > 0) then
    base_b = ctx%params(2)
    if (nw > 0) allocate(res%warmup_times(nw))
    do r = 1, nw
      if (is_irkc) then
        call run_irkc_once(traj, wall_s, .false., ok_run)
      else
        call run_pirock_once(traj, wall_s, .false., ok_run)
      end if
      res%warmup_times(r) = wall_s
      if (.not. ok_run) exit
    end do
    n_reuse = ctx%reuse_count
    mid_idx = (n_reuse + 1) / 2
    allocate(res%timed_times(n_reuse))
    n_timed = 0
    do r = 1, n_reuse
      ctx%params(2) = ctx%reuse_b_vals(r)
      if (is_irkc) then
        call run_irkc_once(traj, wall_s, .false., ok_run)
      else
        call run_pirock_once(traj, wall_s, .false., ok_run)
      end if
      if (.not. ok_run) exit
      n_timed = n_timed + 1
      res%timed_times(n_timed) = wall_s
      if (r == mid_idx .or. n_timed == 1) res%states = traj
    end do
    ctx%params(2) = base_b
    if (n_timed == n_reuse) then
      res%workspace_reuse_s = median_vec(res%timed_times, n_timed)
    else
      if (allocated(res%timed_times)) deallocate(res%timed_times)
    end if
  else
    if (nw > 0) allocate(res%warmup_times(nw))
    ok_run = .true.
    do r = 1, nw
      if (is_irkc) then
        call run_irkc_once(traj, wall_s, .false., ok_run)
      else
        call run_pirock_once(traj, wall_s, .false., ok_run)
      end if
      res%warmup_times(r) = wall_s
      if (.not. ok_run) then
        res%states = traj
        call shrink_vec(res%warmup_times, r)
        exit
      end if
    end do

    if (ok_run) then
      allocate(res%timed_times(nr))
      n_timed = 0
      do r = 1, nr
        if (is_irkc) then
          call run_irkc_once(traj, wall_s, is_alloc_mode, ok_run)
        else
          call run_pirock_once(traj, wall_s, is_alloc_mode, ok_run)
        end if
        if (.not. ok_run) then
          res%states = traj
          deallocate(res%timed_times)
          exit
        end if
        n_timed = n_timed + 1
        res%timed_times(n_timed) = wall_s
        if (n_timed == 1) then
          ref_traj = traj; res%states = traj
        else
          diff_max = maxval(abs(traj - ref_traj))
          if (diff_max > res%repeat_max_diff) res%repeat_max_diff = diff_max
          if (diff_max > 0.0d0) res%reproducible_repeats = 0
        end if
      end do
      if (is_reuse_mode .and. n_timed == nr) then
        res%workspace_reuse_s = median_vec(res%timed_times, n_timed)
      end if
    end if
  end if

  call write_result_bin(out_path, ctx%n, ctx%n_eval, res)
  deallocate(traj, ref_traj)

contains

  subroutine shrink_vec(a, m)
    real(c_double), allocatable, intent(inout) :: a(:)
    integer, intent(in) :: m
    real(c_double), allocatable :: tmp(:)
    if (.not. allocated(a)) return
    if (m <= 0) then
      deallocate(a)
    else if (m < size(a)) then
      allocate(tmp(m)); tmp = a(1:m); call move_alloc(tmp, a)
    end if
  end subroutine shrink_vec

  real(c_double) function median_vec(a, m)
    real(c_double), intent(in) :: a(m)
    integer, intent(in) :: m
    real(c_double), allocatable :: s(:)
    real(c_double) :: v
    integer :: i, j
    allocate(s(m)); s = a
    do i = 2, m
      v = s(i); j = i - 1
      do while (j >= 1)
        if (s(j) <= v) exit
        s(j + 1) = s(j); j = j - 1
      end do
      s(j + 1) = v
    end do
    if (mod(m, 2) == 1) then; median_vec = s(m / 2 + 1)
    else; median_vec = 0.5d0 * (s(m / 2) + s(m / 2 + 1))
    end if
    deallocate(s)
  end function median_vec

  subroutine run_irkc_once(traj_out, elapsed_s, audit_alloc, ok_out)
    real(c_double), target, intent(out) :: traj_out(ctx%n, ctx%n_eval)
    real(c_double), intent(out) :: elapsed_s
    logical, intent(in) :: audit_alloc
    logical, intent(out) :: ok_out
    real(c_double), allocatable, target :: y_init(:), y_tmp(:)
    real(c_double) :: t_start
    integer :: jmp_rc, ncell
    logical :: alloc_started

    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start
    ctx%wall_cap_hit = .false.
    ctx%guard_cnt = 0_c_int64_t
    g_reac_calls = 0_c_int64_t
    g_reac_jac_calls = 0_c_int64_t
    ncell = max(1, ctx%n / ctx%npdes)

    allocate(y_init(ctx%n), y_tmp(ctx%n))
    y_init = ctx%y0
    traj_out = ieee_value(0.0d0, ieee_quiet_nan)
    traj_out(:, 1) = ctx%y0
    g_irkc_nk = 2
    g_irkc_flg = 0
    g_irkc_traj => traj_out
    g_irkc_ytmp => y_tmp

    g_sol = irkc_set(ctx%t0, y_init, ctx%t1, re=ctx%rtol, ae=ctx%atol, &
                     one_step=.true., constant_j=ctx%rkc_const_j, &
                     stop_on_error=.false., npdes=ctx%npdes)

    alloc_started = .false.
    if (audit_alloc) then
      call c_alloc_counter_start()
      alloc_started = .true.
    end if

    jmp_rc = c_run_guarded_trampoline(c_funloc(f_tramp_irkc))

    if (alloc_started) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    elapsed_s = c_monotonic_sec() - t_start
    res%attempt_wall_s = elapsed_s
    nullify(g_irkc_traj, g_irkc_ytmp)

    ! Catch exact final endpoint if rounding left nk == n_eval
    if (jmp_rc == 0 .and. g_irkc_flg == 0 .and. g_sol%done .and. g_irkc_nk == ctx%n_eval .and. &
        clock_matches(g_sol%t, ctx%t1, ctx%t1 - ctx%t0)) then
      traj_out(:, ctx%n_eval) = g_sol%y
      g_irkc_nk = ctx%n_eval + 1
    end if

    res%accepted_steps       = int(g_sol%naccpt, c_int64_t)
    res%rejected_steps       = int(g_sol%nrejct, c_int64_t)
    res%rhs_evals            = int(g_sol%nfe, c_int64_t)
    res%jac_evals            = g_reac_jac_calls / int(ncell, c_int64_t)
    res%jvp_evals            = 0_c_int64_t
    res%factorizations       = res%jac_evals
    res%linear_solves        = g_reac_calls / int(ncell, c_int64_t)
    res%linear_iters         = 0_c_int64_t
    res%output_clipped_steps = 0_c_int64_t
    res%extra_i1             = int(g_sol%nfi, c_int64_t)
    res%extra_i2             = int(g_sol%maxm, c_int64_t)
    res%extra_i3             = int(g_sol%nsteps, c_int64_t)
    res%t_reached            = g_sol%t

    if (ctx%wall_cap_hit .or. jmp_rc == -20 .or. (ctx%wall_cap > 0.0d0 .and. elapsed_s > ctx%wall_cap)) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      res%solver_flag = -20
      ok_out = .false.
    else if (g_irkc_flg == -10) then
      res%terminal_code = TS_STEP_LIMIT_EXCEEDED
      res%reached_t_end = 0
      res%solver_flag = -10
      ok_out = .false.
    else if (g_irkc_flg == 1 .or. g_irkc_flg == 2) then
      res%terminal_code = TS_ACCURACY_REJECTED
      res%reached_t_end = 0
      res%solver_flag = g_irkc_flg
      ok_out = .false.
    else if (g_irkc_flg /= 0 .or. jmp_rc /= 0) then
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = merge(jmp_rc, g_irkc_flg, jmp_rc /= 0)
      ok_out = .false.
    else if (g_sol%done .and. g_irkc_nk > ctx%n_eval .and. &
             clock_matches(g_sol%t, ctx%t1, ctx%t1 - ctx%t0) .and. &
             all_finite(traj_out, ctx%n * ctx%n_eval)) then
      res%terminal_code = TS_COMPLETE_OK
      res%reached_t_end = 1
      res%solver_flag = 0
      ok_out = .true.
    else
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = g_irkc_flg
      ok_out = .false.
    end if

    ! Explicitly free IRKC_SOL POINTER arrays to guarantee zero leaks across repeats!
    if (associated(g_sol%y))      deallocate(g_sol%y)
    if (associated(g_sol%yp))     deallocate(g_sol%yp)
    if (associated(g_sol%ylast))  deallocate(g_sol%ylast)
    if (associated(g_sol%yplast)) deallocate(g_sol%yplast)
    nullify(g_sol%y, g_sol%yp, g_sol%ylast, g_sol%yplast)
    deallocate(y_init, y_tmp)
  end subroutine run_irkc_once

  subroutine run_pirock_once(traj_out, elapsed_s, audit_alloc, ok_out)
    real(c_double), target, intent(out) :: traj_out(ctx%n, ctx%n_eval)
    real(c_double), intent(out) :: elapsed_s
    logical, intent(in) :: audit_alloc
    logical, intent(out) :: ok_out
    real(c_double), allocatable, target :: work(:), frjac(:), y(:)
    integer, allocatable, target :: ijac(:)
    integer, target :: iwork(25)
    real(c_double) :: t_start, t_cur, tn, h
    integer :: k, ncell, idid, jmp_rc, max_stages
    integer(c_int64_t) :: nacc, nrej
    logical :: alloc_started

    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start
    ctx%wall_cap_hit = .false.
    ctx%guard_cnt = 0_c_int64_t
    g_diff_calls = 0_c_int64_t; g_adv_calls = 0_c_int64_t
    g_reac_calls = 0_c_int64_t; g_reac_jac_calls = 0_c_int64_t

    ncell = max(1, ctx%n / ctx%npdes)
    allocate(work(15 * ctx%n + 100), frjac(ctx%npdes * ctx%npdes * ncell), &
             ijac(ctx%npdes * ncell), y(ctx%n))
    work = 0.0d0; frjac = 0.0d0; ijac = 0
    y = ctx%y0
    traj_out = ieee_value(0.0d0, ieee_quiet_nan)
    traj_out(:, 1) = ctx%y0

    iwork = 0
    iwork(1) = 1
    iwork(2) = merge(1, 0, ctx%pirock_const_jac)
    iwork(3) = 0
    iwork(4) = 0
    iwork(19) = 2
    iwork(20) = merge(1, 0, ctx%pirock_has_adv)
    iwork(21) = merge(1, 0, ctx%pirock_has_reac)
    iwork(22) = 0; iwork(23) = 0; iwork(24) = 0

    t_cur = ctx%t0
    h = min(1.0d-4, 0.01d0 * max(1.0d-12, abs(ctx%t1 - ctx%t0)))
    nacc = 0_c_int64_t; nrej = 0_c_int64_t; max_stages = 0
    idid = 1

    alloc_started = .false.
    if (audit_alloc) then
      call c_alloc_counter_start()
      alloc_started = .true.
    end if

    do k = 2, ctx%n_eval
      tn = ctx%t_eval(k)
      if (abs(tn - t_cur) <= 0.0d0) then
        traj_out(:, k) = y
        cycle
      end if
      if (h > tn - t_cur) h = tn - t_cur
      if (h < 1.0d-12) h = min(1.0d-7, tn - t_cur)

      ! Reset per-interval statistics slots in iwork(5:18) while keeping config slots
      iwork(5:18) = 0
      g_pr_n = ctx%n; g_pr_npdes = ctx%npdes
      g_pr_t = t_cur; g_pr_tn = tn; g_pr_h = h
      g_pr_rt(1) = ctx%rtol; g_pr_at(1) = ctx%atol; g_pr_idid = 1
      g_pr_y => y; g_pr_work => work; g_pr_frjac => frjac; g_pr_ijac => ijac; g_pr_iwork => iwork

      jmp_rc = c_run_guarded_trampoline(c_funloc(f_tramp_pirock))
      t_cur = g_pr_t; h = g_pr_h
      if (jmp_rc /= 0) then
        idid = jmp_rc
        if (jmp_rc == -20) ctx%wall_cap_hit = .true.
      else
        idid = g_pr_idid
      end if
      nacc = nacc + int(iwork(7), c_int64_t)
      nrej = nrej + int(iwork(8), c_int64_t)
      if (iwork(10) > max_stages) max_stages = iwork(10)
      if (nacc + nrej >= 100000_c_int64_t) then
        idid = -10
        exit
      end if
      if (ctx%wall_cap_hit .or. (ctx%wall_cap > 0.0d0 .and. (c_monotonic_sec() - t_start > ctx%wall_cap))) then
        ctx%wall_cap_hit = .true.; idid = -20; exit
      end if
      if (idid < 0 .or. .not. all_finite(y, ctx%n)) then
        if (idid >= 0) idid = -99
        exit
      end if
      if (.not. clock_matches(t_cur, tn, ctx%t1 - ctx%t0)) then
        idid = -98
        exit
      end if
      traj_out(:, k) = y
    end do

    nullify(g_pr_y, g_pr_work, g_pr_frjac, g_pr_ijac, g_pr_iwork)
    if (alloc_started) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    elapsed_s = c_monotonic_sec() - t_start
    res%attempt_wall_s = elapsed_s

    res%accepted_steps       = nacc
    res%rejected_steps       = nrej
    res%rhs_evals            = g_diff_calls
    res%jac_evals            = g_reac_jac_calls / int(ncell, c_int64_t)
    res%jvp_evals            = 0_c_int64_t
    res%factorizations       = res%jac_evals
    res%linear_solves        = g_reac_calls / int(ncell, c_int64_t)
    res%linear_iters         = 0_c_int64_t
    res%output_clipped_steps = int(max(0, ctx%n_eval - 2), c_int64_t)
    res%extra_i1             = g_adv_calls
    res%extra_i2             = g_reac_calls / int(ncell, c_int64_t)
    res%extra_i3             = int(max_stages, c_int64_t)
    res%t_reached            = t_cur

    if (ctx%wall_cap_hit .or. idid == -20 .or. (ctx%wall_cap > 0.0d0 .and. elapsed_s > ctx%wall_cap)) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      res%solver_flag = -20
      ok_out = .false.
    else if (idid == -10) then
      res%terminal_code = TS_STEP_LIMIT_EXCEEDED
      res%reached_t_end = 0
      res%solver_flag = -10
      ok_out = .false.
    else if (idid == -1) then
      res%terminal_code = TS_ACCURACY_REJECTED
      res%reached_t_end = 0
      res%solver_flag = idid
      ok_out = .false.
    else if (idid < 0 .or. .not. all_finite(y, ctx%n)) then
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = idid
      ok_out = .false.
    else if (clock_matches(t_cur, ctx%t1, ctx%t1 - ctx%t0) .and. &
             all_finite(traj_out, ctx%n * ctx%n_eval)) then
      res%terminal_code = TS_COMPLETE_OK
      res%reached_t_end = 1
      res%solver_flag = idid
      ok_out = .true.
    else
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = idid
      ok_out = .false.
    end if

    deallocate(work, frjac, ijac, y)
  end subroutine run_pirock_once

end program driver_rkc
