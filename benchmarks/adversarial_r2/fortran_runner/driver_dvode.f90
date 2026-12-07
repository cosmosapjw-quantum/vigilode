! Netlib DVODE driver for VIGILODE-ADV-BENCH-20261206.
! Supported arms:
!   dvode_mf10       (MF=10 Adams, IOPT=1, IW(6)=100000, ITASK=1)
!   dvode_mf21       (MF=21 BDF dense analytic Jac, IOPT=1, IW(6)=100000, ITASK=1)
!   dvode_mf22       (MF=22 BDF dense internal FD Jac, IOPT=1, IW(6)=100000, ITASK=1)
!   dvode_mf24       (MF=24 BDF banded analytic Jac, IOPT=1, IW(6)=100000, ITASK=1)
!   dvode_mf25       (MF=25 BDF banded internal FD Jac, IOPT=1, IW(6)=100000, ITASK=1)
!   dvode_mf21_iopt0 (MF=21 BDF dense analytic Jac, IOPT=0 default MXSTEP=500, ITASK=1)
module dvode_state_mod
  use, intrinsic :: iso_c_binding
  use adv_cases_mod
  implicit none

  type(ProblemCtx), pointer :: g_ctx => null()
  integer :: g_mf = 21, g_iopt = 1, g_lrw = 0, g_liw = 0, g_istate = 1
  real(c_double) :: g_t = 0.0d0, g_tout = 0.0d0, g_rt(1) = 0.0d0, g_at(1) = 0.0d0
  real(c_double), pointer :: g_y(:) => null(), g_rw(:) => null()
  integer, pointer :: g_iw(:) => null()
end module dvode_state_mod

subroutine dvode_fcn(neq, t, y, ydot, rpar, ipar)
  use dvode_state_mod
  implicit none
  integer, intent(in) :: neq, ipar(*)
  double precision, intent(in) :: t, y(neq), rpar(*)
  double precision, intent(out) :: ydot(neq)
  call check_wall_guard(g_ctx)
  call eval_rhs(g_ctx, t, y, ydot)
end subroutine dvode_fcn

subroutine dvode_jac(neq, t, y, ml, mu, pd, nrowpd, rpar, ipar)
  use dvode_state_mod
  implicit none
  integer, intent(in) :: neq, ml, mu, nrowpd, ipar(*)
  double precision, intent(in) :: t, y(neq), rpar(*)
  double precision, intent(out) :: pd(nrowpd, neq)
  call check_wall_guard(g_ctx)
  if (g_mf == 24) then
    call eval_jac_band(g_ctx, t, y, ml, mu, pd, nrowpd)
  else
    call eval_jac_dense(g_ctx, t, y, pd, nrowpd)
  end if
end subroutine dvode_jac

subroutine f_tramp_dvode() bind(C, name='f_tramp_dvode')
  use dvode_state_mod
  implicit none
  external :: dvode, dvode_fcn, dvode_jac
  double precision :: rpar(1)
  integer :: ipar(1)
  rpar(1) = 0.0d0
  ipar(1) = 0
  call dvode(dvode_fcn, g_ctx%n, g_y, g_t, g_tout, 1, g_rt, g_at, 5, g_istate, &
             g_iopt, g_rw, g_lrw, g_iw, g_liw, dvode_jac, g_mf, rpar, ipar)
end subroutine f_tramp_dvode

program driver_dvode
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  use adv_cases_mod
  use dvode_state_mod
  implicit none

  interface
    subroutine f_tramp_dvode() bind(C, name='f_tramp_dvode')
    end subroutine f_tramp_dvode
  end interface
  external :: xsetf

  character(len=512) :: req_path, out_path
  type(ProblemCtx), target :: ctx
  type(SolveResult) :: res
  integer :: mf, iopt, lrw, liw, k, r, nw, nr, n_timed, n_reuse, mid_idx
  integer :: alloc_ok
  integer(c_int64_t) :: pcalls, pbytes
  real(c_double), allocatable, target :: rw_shared(:), y_shared(:), traj(:,:), ref_traj(:,:)
  integer, allocatable, target :: iw_shared(:)
  real(c_double) :: base_b, wall_s, diff_max
  logical :: ok_run, is_alloc_mode, is_reuse_mode

  if (command_argument_count() < 2) then
    write(0, '(a)') 'Usage: bin_dvode <req.bin> <res.bin>'
    stop 2
  end if
  call get_command_argument(1, req_path)
  call get_command_argument(2, out_path)
  call read_request_bin(req_path, ctx)

  select case (ctx%arm_code)
    case (ARM_DVODE_MF10);       mf = 10; iopt = 1
    case (ARM_DVODE_MF21);       mf = 21; iopt = 1
    case (ARM_DVODE_MF22);       mf = 22; iopt = 1
    case (ARM_DVODE_MF24);       mf = 24; iopt = 1
    case (ARM_DVODE_MF25);       mf = 25; iopt = 1
    case (ARM_DVODE_MF21_IOPT0); mf = 21; iopt = 0
    case default
      write(0, '(a,i0)') 'Unsupported DVODE arm_code: ', ctx%arm_code
      stop 2
  end select

  if (mf == 10) then
    lrw = 20 + 16 * ctx%n
    liw = 30
  else if (mf == 21 .or. mf == 22) then
    lrw = 22 + 9 * ctx%n + 2 * ctx%n * ctx%n
    liw = 30 + ctx%n
  else
    if (ctx%ml < 0 .or. ctx%mu < 0) then
      write(0, '(a)') 'Banded DVODE requires non-negative ml, mu'
      stop 2
    end if
    lrw = 22 + 11 * ctx%n + (3 * ctx%ml + 2 * ctx%mu) * ctx%n
    liw = 30 + ctx%n
  end if

  g_ctx => ctx
  g_mf = mf
  g_iopt = iopt
  g_lrw = lrw
  g_liw = liw

  res%dense_interpolant = 1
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

  if (is_alloc_mode) then
    nw = 0; nr = 1
  else if (ctx%mode_code == MODE_COLD) then
    nw = 0; nr = 1
  else
    nw = max(0, ctx%warmups)
    nr = max(1, ctx%repeats)
  end if

  if (is_reuse_mode) then
    ! Allocate DVODE workspace ONCE outside the reuse loop
    allocate(rw_shared(lrw), iw_shared(liw), y_shared(ctx%n))
    base_b = ctx%params(2)
    if (nw > 0) allocate(res%warmup_times(nw))
    do r = 1, nw
      call run_dvode_reuse(rw_shared, iw_shared, y_shared, traj, wall_s, ok_run)
      res%warmup_times(r) = wall_s
      if (.not. ok_run) exit
    end do

    if (ctx%reuse_count > 0) then
      n_reuse = ctx%reuse_count
      mid_idx = (n_reuse + 1) / 2
      allocate(res%timed_times(n_reuse))
      n_timed = 0
      do r = 1, n_reuse
        ctx%params(2) = ctx%reuse_b_vals(r)
        call run_dvode_reuse(rw_shared, iw_shared, y_shared, traj, wall_s, ok_run)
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
      allocate(res%timed_times(nr))
      n_timed = 0
      do r = 1, nr
        call run_dvode_reuse(rw_shared, iw_shared, y_shared, traj, wall_s, ok_run)
        if (.not. ok_run) exit
        n_timed = n_timed + 1
        res%timed_times(n_timed) = wall_s
        if (n_timed == 1) then
          ref_traj = traj
          res%states = traj
        else
          diff_max = maxval(abs(traj - ref_traj))
          if (diff_max > res%repeat_max_diff) res%repeat_max_diff = diff_max
          if (diff_max > 0.0d0) res%reproducible_repeats = 0
        end if
      end do
      if (n_timed == nr) then
        res%workspace_reuse_s = median_vec(res%timed_times, n_timed)
      else
        if (allocated(res%timed_times)) deallocate(res%timed_times)
      end if
    end if
    deallocate(rw_shared, iw_shared, y_shared)
  else
    ! Standard solve / cold / alloc mode: full workspace allocate + setup + integrate + output inside timer
    if (nw > 0) allocate(res%warmup_times(nw))
    ok_run = .true.
    do r = 1, nw
      call run_dvode_fresh(traj, wall_s, .false., ok_run)
      res%warmup_times(r) = wall_s
      if (.not. ok_run) then
        res%states = traj
        ! Shrink warmup_times to actual completed count
        call shrink_vec(res%warmup_times, r)
        exit
      end if
    end do

    if (ok_run) then
      allocate(res%timed_times(nr))
      n_timed = 0
      do r = 1, nr
        call run_dvode_fresh(traj, wall_s, is_alloc_mode, ok_run)
        if (.not. ok_run) then
          res%states = traj
          deallocate(res%timed_times)
          exit
        end if
        n_timed = n_timed + 1
        res%timed_times(n_timed) = wall_s
        if (n_timed == 1) then
          ref_traj = traj
          res%states = traj
        else
          diff_max = maxval(abs(traj - ref_traj))
          if (diff_max > res%repeat_max_diff) res%repeat_max_diff = diff_max
          if (diff_max > 0.0d0) res%reproducible_repeats = 0
        end if
      end do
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
      allocate(tmp(m))
      tmp = a(1:m)
      call move_alloc(tmp, a)
    end if
  end subroutine shrink_vec

  real(c_double) function median_vec(a, m)
    real(c_double), intent(in) :: a(m)
    integer, intent(in) :: m
    real(c_double), allocatable :: s(:)
    real(c_double) :: v
    integer :: i, j
    allocate(s(m))
    s = a
    do i = 2, m
      v = s(i); j = i - 1
      do while (j >= 1)
        if (s(j) <= v) exit
        s(j + 1) = s(j); j = j - 1
      end do
      s(j + 1) = v
    end do
    if (mod(m, 2) == 1) then
      median_vec = s(m / 2 + 1)
    else
      median_vec = 0.5d0 * (s(m / 2) + s(m / 2 + 1))
    end if
    deallocate(s)
  end function median_vec

  subroutine execute_dvode_core(rw, iw, y, traj_out, audit_alloc, ok_out)
    real(c_double), target, intent(inout) :: rw(lrw), y(ctx%n)
    integer, target, intent(inout) :: iw(liw)
    real(c_double), intent(out) :: traj_out(ctx%n, ctx%n_eval)
    logical, intent(in) :: audit_alloc
    logical, intent(out) :: ok_out
    integer :: kk, jmp_rc, iflag, max_steps_cap
    real(c_double) :: eps_t, tk
    real(c_double), allocatable :: dky(:)
    logical :: alloc_started
    external :: dvindy

    ! Strict full reset before EVERY solve/repeat
    rw = 0.0d0
    iw = 0
    rw(1) = ctx%t1 ! TCRIT = t1 (ITASK=5 never overshoots t1)
    if (iopt == 1) then
      rw(5:10) = 0.0d0
      iw(5:10) = 0
      iw(6) = 100000
      max_steps_cap = 100000
    else
      max_steps_cap = 500
    end if
    if (mf == 24 .or. mf == 25) then
      iw(1) = ctx%ml
      iw(2) = ctx%mu
    end if
    y = ctx%y0
    g_t = ctx%t0
    g_tout = ctx%t1
    g_istate = 1
    g_rt(1) = ctx%rtol
    g_at(1) = ctx%atol
    g_y => y
    g_rw => rw
    g_iw => iw
    ctx%wall_cap_hit = .false.
    ctx%guard_cnt = 0_c_int64_t

    allocate(dky(ctx%n))
    eps_t = 64.0d0 * epsilon(1.0d0) * max(1.0d0, max(abs(ctx%t0), abs(ctx%t1)))
    traj_out = ieee_value(0.0d0, ieee_quiet_nan)
    traj_out(:, 1) = y
    kk = 2
    do while (kk <= ctx%n_eval)
      if (ctx%t_eval(kk) <= ctx%t0 + eps_t) then
        traj_out(:, kk) = y
        kk = kk + 1
      else
        exit
      end if
    end do
    call xsetf(0)

    alloc_started = .false.
    if (audit_alloc) then
      call c_alloc_counter_start()
      alloc_started = .true.
    end if

    jmp_rc = 0
    do while (g_t < ctx%t1 - eps_t)
      jmp_rc = c_run_guarded_trampoline(c_funloc(f_tramp_dvode))
      if (jmp_rc /= 0) then
        if (jmp_rc == -20) ctx%wall_cap_hit = .true.
        exit
      end if
      if (ctx%wall_cap > 0.0d0 .and. (c_monotonic_sec() - ctx%solve_start_s > ctx%wall_cap)) then
        ctx%wall_cap_hit = .true.
        jmp_rc = -20
        exit
      end if
      if (g_istate < 0 .or. .not. all_finite(y, ctx%n)) exit

      do while (kk <= ctx%n_eval)
        tk = ctx%t_eval(kk)
        if (tk > g_t + eps_t) exit
        if (abs(tk - g_t) <= eps_t) then
          traj_out(:, kk) = y
        else
          iflag = 0
          call dvindy(tk, 0, rw(21), ctx%n, dky, iflag)
          if (iflag /= 0) then
            g_istate = -9
            exit
          end if
          traj_out(:, kk) = dky
        end if
        kk = kk + 1
      end do
      if (g_istate < 0) exit

      if (g_t >= ctx%t1 - eps_t) exit
      if (iw(11) >= max_steps_cap) then
        g_istate = -1
        exit
      end if
    end do

    if (alloc_started) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    deallocate(dky)
    nullify(g_y, g_rw, g_iw)

    ! Record counters & classify terminal state fail-closed
    res%accepted_steps = int(iw(11), c_int64_t)
    res%rejected_steps = int(iw(22) + iw(21), c_int64_t) ! NETF + NCFN (matches CVODE)
    res%rhs_evals      = int(iw(12), c_int64_t)
    res%jac_evals      = int(iw(13), c_int64_t)
    res%jvp_evals      = 0_c_int64_t
    res%factorizations = int(iw(19), c_int64_t)
    if (mf == 10) then
      res%linear_solves = 0_c_int64_t
    else
      res%linear_solves = int(iw(20), c_int64_t)
    end if
    res%linear_iters         = 0_c_int64_t
    res%output_clipped_steps = 0_c_int64_t
    res%extra_i1 = int(iw(17), c_int64_t) ! LENRW actual workspace used
    res%extra_i2 = int(iw(21), c_int64_t) ! NCFN
    res%extra_i3 = int(iw(18), c_int64_t) ! LENIW actual int workspace used
    res%t_reached = g_t

    if (ctx%wall_cap_hit .or. jmp_rc == -20) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      res%solver_flag = -20
      ok_out = .false.
    else if (g_istate == -1) then
      res%terminal_code = TS_STEP_LIMIT_EXCEEDED
      res%reached_t_end = 0
      res%solver_flag = g_istate
      ok_out = .false.
    else if (g_istate == -2) then
      res%terminal_code = TS_ACCURACY_REJECTED
      res%reached_t_end = 0
      res%solver_flag = g_istate
      ok_out = .false.
    else if (g_istate < 0 .or. .not. all_finite(y, ctx%n)) then
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = g_istate
      ok_out = .false.
    else if (clock_matches(g_t, ctx%t1, ctx%t1 - ctx%t0) .and. all_finite(traj_out, ctx%n * ctx%n_eval)) then
      res%terminal_code = TS_COMPLETE_OK
      res%reached_t_end = 1
      res%solver_flag = g_istate
      ok_out = .true.
    else
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = g_istate
      ok_out = .false.
    end if
  end subroutine execute_dvode_core

  subroutine run_dvode_fresh(traj_out, elapsed_s, audit_alloc, ok_out)
    real(c_double), intent(out) :: traj_out(ctx%n, ctx%n_eval), elapsed_s
    logical, intent(in) :: audit_alloc
    logical, intent(out) :: ok_out
    real(c_double), allocatable, target :: rw(:), y(:)
    integer, allocatable, target :: iw(:)
    real(c_double) :: t_start

    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start
    allocate(rw(lrw), iw(liw), y(ctx%n))
    call execute_dvode_core(rw, iw, y, traj_out, audit_alloc, ok_out)
    elapsed_s = c_monotonic_sec() - t_start
    res%attempt_wall_s = elapsed_s
    if (ctx%wall_cap > 0.0d0 .and. elapsed_s > ctx%wall_cap) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      ok_out = .false.
    end if
    deallocate(rw, iw, y)
  end subroutine run_dvode_fresh

  subroutine run_dvode_reuse(rw, iw, y, traj_out, elapsed_s, ok_out)
    real(c_double), target, intent(inout) :: rw(lrw), y(ctx%n)
    integer, target, intent(inout) :: iw(liw)
    real(c_double), intent(out) :: traj_out(ctx%n, ctx%n_eval), elapsed_s
    logical, intent(out) :: ok_out
    real(c_double) :: t_start

    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start
    call execute_dvode_core(rw, iw, y, traj_out, .false., ok_out)
    elapsed_s = c_monotonic_sec() - t_start
    res%attempt_wall_s = elapsed_s
    if (ctx%wall_cap > 0.0d0 .and. elapsed_s > ctx%wall_cap) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      ok_out = .false.
    end if
  end subroutine run_dvode_reuse

end program driver_dvode
