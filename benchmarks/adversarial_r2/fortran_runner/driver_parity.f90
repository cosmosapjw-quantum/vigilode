! Parity verification binary for VIGILODE-ADV-BENCH-20261206 Fortran runner.
! Dumps exact f(t0, y0), f(probe_t, probe_y), J(probe_t, probe_y)*probe_v,
! df/dt(probe_t, probe_y), M*probe_v, plus internal self-checks (analytic Jac
! vs central FD, banded vs dense Jac, RKC/PIROCK split vs full RHS).
program driver_parity
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  use adv_cases_mod
  implicit none

  character(len=512) :: req_path, out_path
  type(ProblemCtx) :: ctx
  integer :: n, u, i, j, k, ml, mu, diag_row, mband, has_band, has_rkc, has_pirock, npdes, ix
  real(c_double), allocatable :: f0(:), fp(:), jv(:), dfdt(:), mv(:)
  real(c_double), allocatable :: j_dense(:,:), j_band(:,:), jv_band(:), jv_fd(:)
  real(c_double), allocatable :: y_plus(:), y_minus(:), f_plus(:), f_minus(:)
  real(c_double), allocatable :: fe(:), fd(:), fa(:), fr(:), am(:,:)
  real(c_double), allocatable :: fg(:), jloc(:,:)
  real(c_double) :: eps, vnorm, ynorm, jac_fd_err, band_err, rkc_err, pirock_err, denom, diff_v

  if (command_argument_count() < 2) then
    write(0, '(a)') 'Usage: bin_parity <req.bin> <par.bin>'
    stop 2
  end if
  call get_command_argument(1, req_path)
  call get_command_argument(2, out_path)
  call read_request_bin(req_path, ctx)
  n = ctx%n

  allocate(f0(n), fp(n), jv(n), dfdt(n), mv(n))
  call eval_rhs(ctx, ctx%t0, ctx%y0, f0)
  call eval_rhs(ctx, ctx%probe_t, ctx%probe_y, fp)
  call eval_dfdt(ctx, ctx%probe_t, ctx%probe_y, dfdt)

  ! Mass matrix * probe_v
  if (ctx%has_mass) then
    allocate(am(n, n))
    call eval_mass(ctx, n, am, n)
    mv = matmul(am, ctx%probe_v)
    deallocate(am)
  else
    mv = ctx%probe_v
  end if

  ! Compute J * probe_v cleanly (avoiding n*n allocation for huge banded/CSC cases > 2048)
  has_band = 0
  band_err = 0.0d0
  if (ctx%ml >= 0 .and. ctx%mu >= 0 .and. ctx%ml + ctx%mu + 1 < n) then
    has_band = 1
    ml = ctx%ml; mu = ctx%mu
    mband = ml + mu + 1; diag_row = mu + 1
    allocate(j_band(mband, n), jv_band(n))
    call eval_jac_band(ctx, ctx%probe_t, ctx%probe_y, ml, mu, j_band, mband)
    jv_band = 0.0d0
    do j = 1, n
      do i = max(1, j - mu), min(n, j + ml)
        jv_band(i) = jv_band(i) + j_band(i - j + diag_row, j) * ctx%probe_v(j)
      end do
    end do
    if (n <= 1024) then
      allocate(j_dense(n, n))
      call eval_jac_dense(ctx, ctx%probe_t, ctx%probe_y, j_dense, n)
      jv = matmul(j_dense, ctx%probe_v)
      denom = max(1.0d0, maxval(abs(jv)))
      band_err = maxval(abs(jv_band - jv)) / denom
      deallocate(j_dense)
    else
      jv = jv_band
      band_err = 0.0d0
    end if
    deallocate(j_band, jv_band)
  else
    allocate(j_dense(n, n))
    call eval_jac_dense(ctx, ctx%probe_t, ctx%probe_y, j_dense, n)
    jv = matmul(j_dense, ctx%probe_v)
    deallocate(j_dense)
  end if

  ! Directional central finite difference check: J*v vs (f(y+eps*v) - f(y-eps*v)) / (2*eps)
  allocate(y_plus(n), y_minus(n), f_plus(n), f_minus(n), jv_fd(n))
  ynorm = sqrt(sum(ctx%probe_y * ctx%probe_y))
  vnorm = sqrt(sum(ctx%probe_v * ctx%probe_v))
  eps = 1.0d-7 * max(1.0d0, ynorm) / max(1.0d-12, vnorm)
  if (ctx%case_kind == CID_A8_E5 .or. ctx%case_kind == CID_E2_AKZO_DAE .or. ctx%case_kind == CID_A1_ROBERTSON .or. &
      ctx%case_kind == CID_E1_ROB_DAE) then
    eps = 1.0d-8 * min(1.0d0, max(1.0d-6, minval(abs(ctx%probe_y) + 1.0d-12)))
  end if
  y_plus  = ctx%probe_y + eps * ctx%probe_v
  y_minus = ctx%probe_y - eps * ctx%probe_v
  call eval_rhs(ctx, ctx%probe_t, y_plus,  f_plus)
  call eval_rhs(ctx, ctx%probe_t, y_minus, f_minus)
  jv_fd = (f_plus - f_minus) / (2.0d0 * eps)
  denom = max(1.0d0, maxval(abs(jv)))
  jac_fd_err = maxval(abs(jv - jv_fd)) / denom
  deallocate(y_plus, y_minus, f_plus, f_minus, jv_fd)

  ! RKC / PIROCK split consistency check on supported PDE cases
  has_rkc = 0; has_pirock = 0; rkc_err = 0.0d0; pirock_err = 0.0d0
  if (ctx%case_kind == CID_B34_QUERY .or. ctx%case_kind == CID_C12_IMEX6 .or. &
      ctx%case_kind == CID_C3_BURGERS .or. ctx%case_kind == CID_C456_BRUSS2D .or. &
      ctx%case_kind == CID_D6_FISHER .or. ctx%case_kind == CID_D7_ADR2D .or. &
      ctx%case_kind == CID_MOL_CSC) then
    has_rkc = 1; has_pirock = 1
    npdes = ctx%npdes
    allocate(fe(n), fd(n), fa(n), fr(n), fg(npdes), jloc(npdes, npdes))
    call eval_rkc_fe(ctx, ctx%probe_y, fe)
    call eval_pirock_fd(ctx, ctx%probe_y, fd)
    call eval_pirock_fa(ctx, ctx%probe_y, fa)
    fr = 0.0d0
    do ix = 1, n, npdes
      call eval_local_reaction(ctx, npdes, ctx%probe_y(ix:ix+npdes-1), fg, .false., jloc)
      fr(ix:ix+npdes-1) = fg
    end do
    denom = max(1.0d0, maxval(abs(fp)))
    rkc_err = maxval(abs((fe + fr) - fp)) / denom
    pirock_err = maxval(abs((fd + fa + fr) - fp)) / denom
    deallocate(fe, fd, fa, fr, fg, jloc)
  end if

  open(newunit=u, file=trim(out_path), access='stream', form='unformatted', status='replace', action='write')
  write(u) PAR_MAGIC
  write(u) n, has_band, has_rkc, has_pirock
  write(u) jac_fd_err, band_err, rkc_err, pirock_err
  write(u) f0(1:n)
  write(u) fp(1:n)
  write(u) jv(1:n)
  write(u) dfdt(1:n)
  write(u) mv(1:n)
  close(u)
  deallocate(f0, fp, jv, dfdt, mv)
end program driver_parity
