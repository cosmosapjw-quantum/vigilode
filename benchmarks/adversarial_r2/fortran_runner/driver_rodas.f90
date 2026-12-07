! Hairer RODAS driver for VIGILODE-ADV-BENCH-20261206.
! Supported arms:
!   rodas_dense (IJAC=1, MLJAC=N, IMAS=0, IOUT=1, SOLOUT+CONTRO, IWORK(1)=100000)
!   rodas_band  (IJAC=1, MLJAC=ml, MUJAC=mu, IMAS=0, IOUT=1, SOLOUT+CONTRO, IWORK(1)=100000)
!   rodas_mass  (IJAC=1, MLJAC=N, IMAS=1, IFCN/IDFX exact, IOUT=1, SOLOUT+CONTRO, IWORK(1)=100000)
module rodas_state_mod
  use, intrinsic :: iso_c_binding
  use adv_cases_mod
  implicit none

  type(ProblemCtx), pointer :: g_ctx => null()
  integer :: g_ifcn = 0, g_idfx = 0, g_mljac = 0, g_mujac = 0, g_imas = 0, g_mlmas = 0, g_mumas = 0
  integer :: g_lwork = 0, g_liwork = 0, g_idid = 0, g_next = 1
  logical :: g_banded = .false., g_bad = .false.
  real(c_double) :: g_x = 0.0d0, g_xend = 0.0d0, g_h = 0.0d0, g_rt(1) = 0.0d0, g_at(1) = 0.0d0
  real(c_double), pointer :: g_y(:) => null(), g_work(:) => null(), g_traj(:,:) => null()
  integer, pointer :: g_iwork(:) => null()
end module rodas_state_mod

subroutine rodas_fcn(n, x, y, f, rpar, ipar)
  use rodas_state_mod
  implicit none
  integer, intent(in) :: n, ipar(*)
  double precision, intent(in) :: x, y(n), rpar(*)
  double precision, intent(out) :: f(n)
  call check_wall_guard(g_ctx)
  call eval_rhs(g_ctx, x, y, f)
end subroutine rodas_fcn

subroutine rodas_jac(n, x, y, dfy, ldfy, rpar, ipar)
  use rodas_state_mod
  implicit none
  integer, intent(in) :: n, ldfy, ipar(*)
  double precision, intent(in) :: x, y(n), rpar(*)
  double precision, intent(out) :: dfy(ldfy, n)
  call check_wall_guard(g_ctx)
  if (g_banded) then
    call eval_jac_band(g_ctx, x, y, g_mljac, g_mujac, dfy, ldfy)
  else
    call eval_jac_dense(g_ctx, x, y, dfy, ldfy)
  end if
end subroutine rodas_jac

subroutine rodas_dfx(n, x, y, fx, rpar, ipar)
  use rodas_state_mod
  implicit none
  integer, intent(in) :: n, ipar(*)
  double precision, intent(in) :: x, y(n), rpar(*)
  double precision, intent(out) :: fx(n)
  call eval_dfdt(g_ctx, x, y, fx)
end subroutine rodas_dfx

subroutine rodas_mas(n, am, lmas, rpar, ipar)
  use rodas_state_mod
  implicit none
  integer, intent(in) :: n, lmas, ipar(*)
  double precision, intent(in) :: rpar(*)
  double precision, intent(out) :: am(lmas, n)
  call eval_mass(g_ctx, g_mlmas, am, lmas)
end subroutine rodas_mas

subroutine rodas_solout(nr, xold, x, y, cont, lrc, n, rpar, ipar, irtrn)
  use rodas_state_mod
  implicit none
  integer, intent(in) :: nr, lrc, n, ipar(*)
  double precision, intent(in) :: xold, x, y(n), cont(lrc), rpar(*)
  integer, intent(inout) :: irtrn
  double precision, external :: contro
  integer :: i
  double precision :: tk, tol_t

  if (.not. all_finite(y, n)) then
    g_bad = .true.
    irtrn = -1
    return
  end if
  if (g_ctx%wall_cap > 0.0d0 .and. (c_monotonic_sec() - g_ctx%solve_start_s > g_ctx%wall_cap)) then
    g_ctx%wall_cap_hit = .true.
    irtrn = -1
    return
  end if

  tol_t = 1.0d-13 * max(1.0d0, abs(g_ctx%t1), abs(g_ctx%t1 - g_ctx%t0))
  do while (g_next <= g_ctx%n_eval)
    tk = g_ctx%t_eval(g_next)
    if (tk > x + tol_t) exit
    if (nr == 1 .or. abs(tk - x) <= tol_t) then
      g_traj(:, g_next) = y
    else
      do i = 1, n
        g_traj(i, g_next) = contro(i, tk, cont, lrc)
      end do
    end if
    g_next = g_next + 1
  end do
end subroutine rodas_solout

subroutine f_tramp_rodas() bind(C, name='f_tramp_rodas')
  use rodas_state_mod
  implicit none
  external :: rodas, rodas_fcn, rodas_jac, rodas_dfx, rodas_mas, rodas_solout
  double precision :: rpar(1)
  integer :: ipar(1)
  rpar(1) = 0.0d0; ipar(1) = 0
  call rodas(g_ctx%n, rodas_fcn, g_ifcn, g_x, g_y, g_xend, g_h, &
             g_rt, g_at, 0, &
             rodas_jac, 1, g_mljac, g_mujac, &
             rodas_dfx, g_idfx, &
             rodas_mas, g_imas, g_mlmas, g_mumas, &
             rodas_solout, 1, &
             g_work, g_lwork, g_iwork, g_liwork, rpar, ipar, g_idid)
end subroutine f_tramp_rodas

program driver_rodas
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  use adv_cases_mod
  use rodas_state_mod
  implicit none

  interface
    subroutine f_tramp_rodas() bind(C, name='f_tramp_rodas')
    end subroutine f_tramp_rodas
  end interface

  character(len=512) :: req_path, out_path
  type(ProblemCtx), target :: ctx
  type(SolveResult) :: res
  integer :: ljac, lmas, le1, lwork, liwork, r, nw, nr, n_timed, n_reuse, mid_idx, alloc_ok
  integer(c_int64_t) :: pcalls, pbytes
  real(c_double), allocatable, target :: w_shared(:), y_shared(:), traj(:,:), ref_traj(:,:)
  integer, allocatable, target :: iw_shared(:)
  real(c_double) :: base_b, wall_s, diff_max
  logical :: ok_run, is_alloc_mode, is_reuse_mode

  if (command_argument_count() < 2) then
    write(0, '(a)') 'Usage: bin_rodas <req.bin> <res.bin>'
    stop 2
  end if
  call get_command_argument(1, req_path)
  call get_command_argument(2, out_path)
  call read_request_bin(req_path, ctx)

  g_ctx => ctx
  if (ctx%autonomous) then
    g_ifcn = 0; g_idfx = 0
  else
    g_ifcn = 1; g_idfx = 1
  end if

  select case (ctx%arm_code)
    case (ARM_RODAS_DENSE)
      g_banded = .false.; g_mljac = ctx%n; g_mujac = ctx%n
      g_imas = 0; g_mlmas = ctx%n; g_mumas = ctx%n
      ljac = ctx%n; lmas = 0; le1 = ctx%n
    case (ARM_RODAS_BAND)
      if (ctx%ml < 0 .or. ctx%mu < 0) then
        write(0, '(a)') 'Banded RODAS requires non-negative ml, mu'
        stop 2
      end if
      g_banded = .true.; g_mljac = ctx%ml; g_mujac = ctx%mu
      g_imas = 0; g_mlmas = ctx%n; g_mumas = ctx%n
      ljac = ctx%ml + ctx%mu + 1; lmas = 0; le1 = 2 * ctx%ml + ctx%mu + 1
    case (ARM_RODAS_MASS)
      g_banded = .false.; g_mljac = ctx%n; g_mujac = ctx%n
      g_imas = 1
      if (ctx%mass_full) then
        g_mlmas = ctx%n; g_mumas = ctx%n; lmas = ctx%n
      else
        g_mlmas = 0; g_mumas = 0; lmas = 1
      end if
      ljac = ctx%n; le1 = ctx%n
    case default
      write(0, '(a,i0)') 'Unsupported RODAS arm_code: ', ctx%arm_code
      stop 2
  end select

  lwork = ctx%n * (ljac + lmas + le1 + 14) + 20
  liwork = ctx%n + 20
  g_lwork = lwork
  g_liwork = liwork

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

  if (is_alloc_mode .or. ctx%mode_code == MODE_COLD) then
    nw = 0; nr = 1
  else
    nw = max(0, ctx%warmups); nr = max(1, ctx%repeats)
  end if

  if (is_reuse_mode) then
    allocate(w_shared(lwork), iw_shared(liwork), y_shared(ctx%n))
    base_b = ctx%params(2)
    if (nw > 0) allocate(res%warmup_times(nw))
    do r = 1, nw
      call run_rodas_reuse(w_shared, iw_shared, y_shared, traj, wall_s, ok_run)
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
        call run_rodas_reuse(w_shared, iw_shared, y_shared, traj, wall_s, ok_run)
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
        call run_rodas_reuse(w_shared, iw_shared, y_shared, traj, wall_s, ok_run)
        if (.not. ok_run) exit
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
      if (n_timed == nr) then
        res%workspace_reuse_s = median_vec(res%timed_times, n_timed)
      else
        if (allocated(res%timed_times)) deallocate(res%timed_times)
      end if
    end if
    deallocate(w_shared, iw_shared, y_shared)
  else
    if (nw > 0) allocate(res%warmup_times(nw))
    ok_run = .true.
    do r = 1, nw
      call run_rodas_fresh(traj, wall_s, .false., ok_run)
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
        call run_rodas_fresh(traj, wall_s, is_alloc_mode, ok_run)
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

  subroutine execute_rodas_core(w, iw, y, traj_out, audit_alloc, ok_out)
    real(c_double), target, intent(inout) :: w(lwork), y(ctx%n)
    integer, target, intent(inout) :: iw(liwork)
    real(c_double), target, intent(out) :: traj_out(ctx%n, ctx%n_eval)
    logical, intent(in) :: audit_alloc
    logical, intent(out) :: ok_out
    integer :: jmp_rc
    logical :: alloc_started

    ! Strict full reset before EVERY solve/repeat
    w = 0.0d0
    iw = 0
    iw(1) = 100000
    y = ctx%y0
    g_x = ctx%t0
    g_xend = ctx%t1
    g_h = 0.0d0
    g_rt(1) = ctx%rtol
    g_at(1) = ctx%atol
    g_idid = 0
    g_next = 1
    g_bad = .false.
    g_y => y; g_work => w; g_iwork => iw; g_traj => traj_out
    ctx%wall_cap_hit = .false.
    ctx%guard_cnt = 0_c_int64_t

    traj_out = ieee_value(0.0d0, ieee_quiet_nan)

    alloc_started = .false.
    if (audit_alloc) then
      call c_alloc_counter_start()
      alloc_started = .true.
    end if

    jmp_rc = c_run_guarded_trampoline(c_funloc(f_tramp_rodas))

    if (alloc_started) call c_alloc_counter_stop(res%alloc_calls, res%alloc_bytes)
    nullify(g_y, g_work, g_iwork, g_traj)

    if (jmp_rc == 0 .and. g_idid == 1 .and. g_next == ctx%n_eval .and. &
        clock_matches(g_x, ctx%t1, ctx%t1 - ctx%t0)) then
      traj_out(:, ctx%n_eval) = y
      g_next = ctx%n_eval + 1
    end if

    res%rhs_evals            = int(iw(14), c_int64_t)
    res%jac_evals            = int(iw(15), c_int64_t)
    res%accepted_steps       = int(iw(17), c_int64_t)
    res%rejected_steps       = int(iw(18), c_int64_t)
    res%factorizations       = int(iw(19), c_int64_t)
    res%linear_solves        = int(iw(20), c_int64_t)
    res%jvp_evals            = 0_c_int64_t
    res%linear_iters         = 0_c_int64_t
    res%output_clipped_steps = 0_c_int64_t
    res%extra_i1             = int(iw(16), c_int64_t) ! NSTEP
    res%extra_i2             = 0_c_int64_t
    res%extra_i3             = 0_c_int64_t
    res%t_reached            = g_x

    if (ctx%wall_cap_hit .or. jmp_rc == -20) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      res%solver_flag = -20
      ok_out = .false.
    else if (g_idid == -2) then
      res%terminal_code = TS_STEP_LIMIT_EXCEEDED
      res%reached_t_end = 0
      res%solver_flag = g_idid
      ok_out = .false.
    else if (g_idid < 0 .or. g_bad .or. .not. all_finite(y, ctx%n)) then
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = g_idid
      ok_out = .false.
    else if (g_idid == 1 .and. g_next > ctx%n_eval .and. &
             clock_matches(g_x, ctx%t1, ctx%t1 - ctx%t0) .and. &
             all_finite(traj_out, ctx%n * ctx%n_eval)) then
      res%terminal_code = TS_COMPLETE_OK
      res%reached_t_end = 1
      res%solver_flag = g_idid
      ok_out = .true.
    else
      res%terminal_code = TS_STAGNATION
      res%reached_t_end = 0
      res%solver_flag = g_idid
      ok_out = .false.
    end if
  end subroutine execute_rodas_core

  subroutine run_rodas_fresh(traj_out, elapsed_s, audit_alloc, ok_out)
    real(c_double), target, intent(out) :: traj_out(ctx%n, ctx%n_eval)
    real(c_double), intent(out) :: elapsed_s
    logical, intent(in) :: audit_alloc
    logical, intent(out) :: ok_out
    real(c_double), allocatable, target :: w(:), y(:)
    integer, allocatable, target :: iw(:)
    real(c_double) :: t_start

    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start
    allocate(w(lwork), iw(liwork), y(ctx%n))
    call execute_rodas_core(w, iw, y, traj_out, audit_alloc, ok_out)
    elapsed_s = c_monotonic_sec() - t_start
    res%attempt_wall_s = elapsed_s
    if (ctx%wall_cap > 0.0d0 .and. elapsed_s > ctx%wall_cap) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      ok_out = .false.
    end if
    deallocate(w, iw, y)
  end subroutine run_rodas_fresh

  subroutine run_rodas_reuse(w, iw, y, traj_out, elapsed_s, ok_out)
    real(c_double), target, intent(inout) :: w(lwork), y(ctx%n)
    integer, target, intent(inout) :: iw(liwork)
    real(c_double), target, intent(out) :: traj_out(ctx%n, ctx%n_eval)
    real(c_double), intent(out) :: elapsed_s
    logical, intent(out) :: ok_out
    real(c_double) :: t_start

    t_start = c_monotonic_sec()
    ctx%solve_start_s = t_start
    call execute_rodas_core(w, iw, y, traj_out, .false., ok_out)
    elapsed_s = c_monotonic_sec() - t_start
    res%attempt_wall_s = elapsed_s
    if (ctx%wall_cap > 0.0d0 .and. elapsed_s > ctx%wall_cap) then
      res%terminal_code = TS_TIMEOUT_INCOMPLETE
      res%reached_t_end = 0
      ok_out = .false.
    end if
  end subroutine run_rodas_reuse

end program driver_rodas
