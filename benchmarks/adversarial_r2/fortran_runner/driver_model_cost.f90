! Isolated model-cost probe for VIGILODE-ADV-BENCH-R2-20261207 (RL-N12 B3).
program driver_model_cost
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: int64
  use adv_cases_mod
  implicit none

  character(len=512) :: req_path
  type(ProblemCtx) :: ctx
  integer :: n, ml, mu, mband, k, r, w, iters_rhs, iters_jac, i, j
  integer(int64) :: c0, c1, crate
  real(c_double), allocatable :: dy(:), j_band(:,:), j_dense(:,:)
  real(c_double) :: one_s, dt_s, rhs_ns(7), jac_ns(7), rhs_min, jac_min, tmp, sink
  character(len=16) :: jac_kind

  if (command_argument_count() < 1) then
    write(0, '(a)') 'Usage: bin_model_cost <req.bin>'
    stop 2
  end if
  call get_command_argument(1, req_path)
  call read_request_bin(req_path, ctx)
  n = ctx%n
  call system_clock(count_rate=crate)
  allocate(dy(n))
  sink = 0.0d0

  call system_clock(c0)
  call eval_rhs(ctx, ctx%probe_t, ctx%probe_y, dy)
  sink = sink + dy(1)
  call system_clock(c1)
  one_s = max(1.0d-8, dble(c1 - c0) / dble(crate))
  iters_rhs = max(20, min(200000, int(0.005d0 / one_s)))

  do w = 1, 2
    do k = 1, iters_rhs
      call eval_rhs(ctx, ctx%probe_t, ctx%probe_y, dy)
      sink = sink + dy(1)
    end do
  end do
  rhs_min = 1.0d300
  do r = 1, 7
    call system_clock(c0)
    do k = 1, iters_rhs
      call eval_rhs(ctx, ctx%probe_t, ctx%probe_y, dy)
      sink = sink + dy(1)
    end do
    call system_clock(c1)
    dt_s = dble(c1 - c0) / dble(crate)
    rhs_ns(r) = dt_s * 1.0d9 / dble(iters_rhs)
    if (rhs_ns(r) < rhs_min) rhs_min = rhs_ns(r)
  end do

  if ((ctx%ml > 0 .or. ctx%mu > 0) .and. (ctx%ml + ctx%mu + 1 < n)) then
    jac_kind = 'banded'
    ml = ctx%ml; mu = ctx%mu; mband = ml + mu + 1
    allocate(j_band(mband, n))
    call system_clock(c0)
    call eval_jac_band(ctx, ctx%probe_t, ctx%probe_y, ml, mu, j_band, mband)
    sink = sink + j_band(1, 1)
    call system_clock(c1)
    one_s = max(1.0d-8, dble(c1 - c0) / dble(crate))
    iters_jac = max(10, min(100000, int(0.005d0 / one_s)))
    do w = 1, 2
      do k = 1, iters_jac
        call eval_jac_band(ctx, ctx%probe_t, ctx%probe_y, ml, mu, j_band, mband)
        sink = sink + j_band(1, 1)
      end do
    end do
    jac_min = 1.0d300
    do r = 1, 7
      call system_clock(c0)
      do k = 1, iters_jac
        call eval_jac_band(ctx, ctx%probe_t, ctx%probe_y, ml, mu, j_band, mband)
        sink = sink + j_band(1, 1)
      end do
      call system_clock(c1)
      dt_s = dble(c1 - c0) / dble(crate)
      jac_ns(r) = dt_s * 1.0d9 / dble(iters_jac)
      if (jac_ns(r) < jac_min) jac_min = jac_ns(r)
    end do
    deallocate(j_band)
  else if (n <= 64) then
    jac_kind = 'dense'
    allocate(j_dense(n, n))
    call system_clock(c0)
    call eval_jac_dense(ctx, ctx%probe_t, ctx%probe_y, j_dense, n)
    sink = sink + j_dense(1, 1)
    call system_clock(c1)
    one_s = max(1.0d-8, dble(c1 - c0) / dble(crate))
    iters_jac = max(10, min(100000, int(0.005d0 / one_s)))
    do w = 1, 2
      do k = 1, iters_jac
        call eval_jac_dense(ctx, ctx%probe_t, ctx%probe_y, j_dense, n)
        sink = sink + j_dense(1, 1)
      end do
    end do
    jac_min = 1.0d300
    do r = 1, 7
      call system_clock(c0)
      do k = 1, iters_jac
        call eval_jac_dense(ctx, ctx%probe_t, ctx%probe_y, j_dense, n)
        sink = sink + j_dense(1, 1)
      end do
      call system_clock(c1)
      dt_s = dble(c1 - c0) / dble(crate)
      jac_ns(r) = dt_s * 1.0d9 / dble(iters_jac)
      if (jac_ns(r) < jac_min) jac_min = jac_ns(r)
    end do
    deallocate(j_dense)
  else
    jac_kind = 'unavailable'
    iters_jac = 0
    jac_ns = -1.0d0
    jac_min = -1.0d0
  end if

  ! Sort 7 samples for median
  do i = 1, 7
    do j = i + 1, 7
      if (rhs_ns(j) < rhs_ns(i)) then
        tmp = rhs_ns(i); rhs_ns(i) = rhs_ns(j); rhs_ns(j) = tmp
      end if
      if (jac_ns(j) < jac_ns(i)) then
        tmp = jac_ns(i); jac_ns(i) = jac_ns(j); jac_ns(j) = tmp
      end if
    end do
  end do

  if (sink == 1.23456789d300) write(0, *) sink
  write(*, '(a,i0,a,i0,a,f16.6,a,f16.6,a,a,a,i0,a,f16.6,a,f16.6,a)') &
    '{"n":', n, ',"iters_rhs":', iters_rhs, ',"rhs_ns_median":', rhs_ns(4), &
    ',"rhs_ns_min":', rhs_min, ',"jac_kind":"', trim(jac_kind), '","iters_jac":', iters_jac, &
    ',"jac_ns_median":', jac_ns(4), ',"jac_ns_min":', jac_min, '}'
  deallocate(dy)
end program driver_model_cost
