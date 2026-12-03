module rdi_fortran_cases
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  implicit none
  include '/usr/include/fftw3.f03'

  integer, parameter :: NUM_CASES = 20
  integer, parameter :: NUM_EVAL  = 12
  real(c_double), parameter :: V_PI = 3.14159265358979323846264338327950288d0

  integer, parameter :: CK_H01=1,  CK_H02=2,  CK_H03=3,  CK_H04=4,  CK_H05=5
  integer, parameter :: CK_H06=6,  CK_H07=7,  CK_H08=8,  CK_H09=9,  CK_H10=10
  integer, parameter :: CK_IMEX1=11, CK_IMEX2=12, CK_IMEX3=13, CK_IMEX4=14, CK_IMEX5=15, CK_IMEX6=16
  integer, parameter :: CK_ADV1=17,  CK_ADV2=18,  CK_ADV3=19,  CK_ADV4=20

  interface
    real(c_double) function c_monotonic_sec() bind(C, name='c_monotonic_sec')
      import :: c_double
    end function c_monotonic_sec
  end interface

  type :: FftData
    logical :: enabled = .false.
    integer :: nx = 0, ny = 0, nspec = 0, ncell = 0, nmodes = 0
    real(c_double), allocatable :: lam(:,:)   ! (nmodes, nspec)
    real(c_double), allocatable :: scale(:,:) ! (nmodes, nspec)
    type(c_ptr) :: p_r2c = c_null_ptr, p_c2r = c_null_ptr
    type(c_ptr) :: r_cptr = c_null_ptr, c_cptr = c_null_ptr
    real(c_double), pointer :: r1d(:) => null()
    real(c_double), pointer :: r2d(:,:) => null()
    complex(c_double_complex), pointer :: c1d(:) => null()
    complex(c_double_complex), pointer :: c2d(:,:) => null()
  end type FftData

  type :: CaseCtx
    character(len=16) :: id = ''
    character(len=16) :: cohort = ''
    integer :: kind = 0
    integer(c_int64_t) :: n = 0, nnz = 0, extra_len = 0
    real(c_double) :: tf = 0.0d0, diag_t = 0.0d0, ref_proxy = 0.0d0
    logical :: supported_fixed_l = .true.
    logical :: autonomous = .true.
    logical :: rodas_eligible = .false.
    logical :: irkc_eligible = .false.
    logical :: pirock_eligible = .false.
    logical :: pirock_has_adv = .false.
    integer :: npdes = 1
    real(c_double) :: t_eval(NUM_EVAL) = 0.0d0
    real(c_double), allocatable :: y0(:), F0(:), G0(:), y_ref(:,:), extra(:)
    real(c_double), allocatable :: diag_y(:), diag_F(:), diag_G(:)
    integer(c_int64_t), allocatable :: col_ptr(:), row_idx(:)
    real(c_double), allocatable :: values(:)
    ! Augmented CSC with explicit diagonal for FARKode KLU (I - gamma*L)
    integer(c_int64_t) :: a_nnz = 0
    integer(c_int64_t), allocatable :: a_col_ptr(:), a_row_idx(:), a_diag_pos(:)
    real(c_double), allocatable :: a_l_vals(:)
    ! Interleaved 1-based CSC for IRKC / PIROCK
    integer(c_int64_t), allocatable :: li_col_ptr(:), li_row_idx(:)
    real(c_double), allocatable :: li_vals(:)
    ! Spectral radius bounds for IRKC / PIROCK
    real(c_double) :: rho_diff = 0.0d0, rho_adv = 0.0d0
    real(c_double) :: adv4_diag = 0.0d0, adv4_diff_off = 0.0d0, adv4_adv_rate = 0.0d0
    ! Wall cap state
    real(c_double) :: solve_start_s = 0.0d0, wall_cap_s = 8.0d0
    logical :: wall_cap_hit = .false.
    integer(c_int64_t) :: fe_calls = 0, fi_calls = 0
    type(FftData) :: fft
  end type CaseCtx

contains

  logical function all_finite(a, n)
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in) :: a(n)
    integer(c_int64_t) :: i
    all_finite = .true.
    do i = 1_c_int64_t, n
      if (.not. ieee_is_finite(a(i))) then
        all_finite = .false.
        return
      end if
    end do
  end function all_finite

  subroutine read_f64_file(path, arr, expected_n)
    character(len=*), intent(in) :: path
    real(c_double), allocatable, intent(out) :: arr(:)
    integer(c_int64_t), intent(in) :: expected_n
    integer :: u, ios
    integer(c_int64_t) :: fsize, nelem
    inquire(file=trim(path), size=fsize)
    nelem = fsize / 8_c_int64_t
    if (expected_n >= 0_c_int64_t .and. nelem /= expected_n) then
      write(0, '(a,a,a,i0,a,i0)') 'FATAL size mismatch ', trim(path), ' got ', nelem, ' want ', expected_n
      stop 2
    end if
    allocate(arr(max(1_c_int64_t, nelem)))
    arr = 0.0d0
    if (nelem > 0_c_int64_t) then
      open(newunit=u, file=trim(path), access='stream', form='unformatted', status='old', action='read', iostat=ios)
      read(u) arr(1:nelem)
      close(u)
    end if
  end subroutine read_f64_file

  subroutine read_i64_file(path, arr, expected_n)
    character(len=*), intent(in) :: path
    integer(c_int64_t), allocatable, intent(out) :: arr(:)
    integer(c_int64_t), intent(in) :: expected_n
    integer :: u, ios
    integer(c_int64_t) :: fsize, nelem
    inquire(file=trim(path), size=fsize)
    nelem = fsize / 8_c_int64_t
    if (expected_n >= 0_c_int64_t .and. nelem /= expected_n) then
      write(0, '(a,a,a,i0,a,i0)') 'FATAL i64 size mismatch ', trim(path), ' got ', nelem, ' want ', expected_n
      stop 2
    end if
    allocate(arr(max(1_c_int64_t, nelem)))
    arr = 0_c_int64_t
    if (nelem > 0_c_int64_t) then
      open(newunit=u, file=trim(path), access='stream', form='unformatted', status='old', action='read', iostat=ios)
      read(u) arr(1:nelem)
      close(u)
    end if
  end subroutine read_i64_file

  real(c_double) function get_csc_entry(c, row0, col0)
    type(CaseCtx), intent(in) :: c
    integer(c_int64_t), intent(in) :: row0, col0
    integer(c_int64_t) :: k
    get_csc_entry = 0.0d0
    do k = c%col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t, c%col_ptr(col0 + 2_c_int64_t)
      if (c%row_idx(k) == row0) then
        get_csc_entry = c%values(k)
        return
      end if
    end do
  end function get_csc_entry

  subroutine build_augmented_A(c)
    type(CaseCtx), intent(inout) :: c
    integer(c_int64_t) :: col0, k, ks, ke, missing, pos, r0
    logical :: found, inserted
    missing = 0_c_int64_t
    do col0 = 0_c_int64_t, c%n - 1_c_int64_t
      found = .false.
      ks = c%col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t
      ke = c%col_ptr(col0 + 2_c_int64_t)
      do k = ks, ke
        if (c%row_idx(k) == col0) then; found = .true.; exit; end if
      end do
      if (.not. found) missing = missing + 1_c_int64_t
    end do
    c%a_nnz = c%nnz + missing
    allocate(c%a_col_ptr(c%n + 1_c_int64_t), c%a_row_idx(c%a_nnz), c%a_l_vals(c%a_nnz), c%a_diag_pos(c%n))
    pos = 0_c_int64_t
    c%a_col_ptr(1) = 0_c_int64_t
    do col0 = 0_c_int64_t, c%n - 1_c_int64_t
      inserted = .false.
      ks = c%col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t
      ke = c%col_ptr(col0 + 2_c_int64_t)
      do k = ks, ke
        r0 = c%row_idx(k)
        if (.not. inserted .and. r0 > col0) then
          pos = pos + 1_c_int64_t
          c%a_row_idx(pos) = col0; c%a_l_vals(pos) = 0.0d0; c%a_diag_pos(col0 + 1_c_int64_t) = pos
          inserted = .true.
        end if
        pos = pos + 1_c_int64_t
        c%a_row_idx(pos) = r0; c%a_l_vals(pos) = c%values(k)
        if (r0 == col0) then; c%a_diag_pos(col0 + 1_c_int64_t) = pos; inserted = .true.; end if
      end do
      if (.not. inserted) then
        pos = pos + 1_c_int64_t
        c%a_row_idx(pos) = col0; c%a_l_vals(pos) = 0.0d0; c%a_diag_pos(col0 + 1_c_int64_t) = pos
      end if
      c%a_col_ptr(col0 + 2_c_int64_t) = pos
    end do
  end subroutine build_augmented_A

  subroutine build_interleaved_csc(c)
    type(CaseCtx), intent(inout) :: c
    integer(c_int64_t) :: n, ncell, col1, old_col0, k, ks, ke, pos, old_r0, new_r1
    n = c%n
    allocate(c%li_col_ptr(n + 1_c_int64_t), c%li_row_idx(max(1_c_int64_t, c%nnz)), c%li_vals(max(1_c_int64_t, c%nnz)))
    if (c%npdes == 1) then
      c%li_col_ptr = c%col_ptr + 1_c_int64_t
      if (c%nnz > 0_c_int64_t) then
        c%li_row_idx = c%row_idx + 1_c_int64_t
        c%li_vals = c%values
      end if
      return
    end if
    ncell = n / 2_c_int64_t
    pos = 1_c_int64_t
    c%li_col_ptr(1) = 1_c_int64_t
    do col1 = 1_c_int64_t, n
      if (mod(col1, 2_c_int64_t) == 1_c_int64_t) then
        old_col0 = (col1 - 1_c_int64_t) / 2_c_int64_t
      else
        old_col0 = ncell + (col1 / 2_c_int64_t) - 1_c_int64_t
      end if
      ks = c%col_ptr(old_col0 + 1_c_int64_t) + 1_c_int64_t
      ke = c%col_ptr(old_col0 + 2_c_int64_t)
      do k = ks, ke
        old_r0 = c%row_idx(k)
        if (old_r0 < ncell) then
          new_r1 = 2_c_int64_t * old_r0 + 1_c_int64_t
        else
          new_r1 = 2_c_int64_t * (old_r0 - ncell) + 2_c_int64_t
        end if
        c%li_row_idx(pos) = new_r1
        c%li_vals(pos) = c%values(k)
        pos = pos + 1_c_int64_t
      end do
      c%li_col_ptr(col1 + 1_c_int64_t) = pos
    end do
  end subroutine build_interleaved_csc

  subroutine init_fft_case(c)
    type(CaseCtx), intent(inout) :: c
    integer :: nx, ny, nspec, ncell, nmodes, s, off, m
    integer(c_int64_t) :: k, ks, ke, r
    ! Remember Fortran column-major (nx = fastest axis, ny = slowest axis) matches C/Rust row-major (ny, nx)!
    nx = 0; ny = 0; nspec = 0
    select case (c%kind)
      case (CK_H07);   nx = 192; ny = 1;  nspec = 1
      case (CK_H08);   nx = 36;  ny = 28; nspec = 1
      case (CK_IMEX1); nx = 64;  ny = 64; nspec = 2
      case (CK_IMEX2); nx = 64;  ny = 64; nspec = 2
      case (CK_IMEX3); nx = 64;  ny = 64; nspec = 1
      case (CK_ADV2);  nx = 48;  ny = 48; nspec = 1
      case (CK_ADV3);  nx = 48;  ny = 48; nspec = 1
      case default;    c%fft%enabled = .false.; return
    end select
    ncell = nx * ny
    if (ny == 1) then
      nmodes = nx / 2 + 1
    else
      nmodes = (nx / 2 + 1) * ny
    end if
    c%fft%enabled = .true.; c%fft%nx = nx; c%fft%ny = ny; c%fft%nspec = nspec
    c%fft%ncell = ncell; c%fft%nmodes = nmodes
    allocate(c%fft%lam(nmodes, nspec), c%fft%scale(nmodes, nspec))
    c%fft%r_cptr = fftw_alloc_real(int(ncell, c_size_t))
    c%fft%c_cptr = fftw_alloc_complex(int(nmodes, c_size_t))
    call c_f_pointer(c%fft%r_cptr, c%fft%r1d, [ncell])
    call c_f_pointer(c%fft%c_cptr, c%fft%c1d, [nmodes])
    if (ny == 1) then
      c%fft%p_r2c = fftw_plan_dft_r2c_1d(nx, c%fft%r1d, c%fft%c1d, FFTW_ESTIMATE)
      c%fft%p_c2r = fftw_plan_dft_c2r_1d(nx, c%fft%c1d, c%fft%r1d, FFTW_ESTIMATE)
    else
      call c_f_pointer(c%fft%r_cptr, c%fft%r2d, [nx, ny])
      call c_f_pointer(c%fft%c_cptr, c%fft%c2d, [nx / 2 + 1, ny])
      ! fftw_plan_dft_r2c_2d(n0, n1, ...) takes row-major (n0=slow=ny, n1=fast=nx)
      c%fft%p_r2c = fftw_plan_dft_r2c_2d(ny, nx, c%fft%r2d, c%fft%c2d, FFTW_ESTIMATE)
      c%fft%p_c2r = fftw_plan_dft_c2r_2d(ny, nx, c%fft%c2d, c%fft%r2d, FFTW_ESTIMATE)
    end if
    do s = 1, nspec
      off = (s - 1) * ncell
      c%fft%r1d = 0.0d0
      ks = c%col_ptr(off + 1) + 1_c_int64_t
      ke = c%col_ptr(off + 2)
      do k = ks, ke
        r = c%row_idx(k) - int(off, c_int64_t)
        if (r >= 0_c_int64_t .and. r < int(ncell, c_int64_t)) then
          c%fft%r1d(r + 1_c_int64_t) = c%values(k)
        end if
      end do
      if (ny == 1) then
        call fftw_execute_dft_r2c(c%fft%p_r2c, c%fft%r1d, c%fft%c1d)
      else
        call fftw_execute_dft_r2c(c%fft%p_r2c, c%fft%r2d, c%fft%c2d)
      end if
      do m = 1, nmodes
        c%fft%lam(m, s) = real(c%fft%c1d(m), c_double)
      end do
    end do
  end subroutine init_fft_case

  subroutine free_fft_case(c)
    type(CaseCtx), intent(inout) :: c
    if (c_associated(c%fft%p_r2c)) call fftw_destroy_plan(c%fft%p_r2c)
    if (c_associated(c%fft%p_c2r)) call fftw_destroy_plan(c%fft%p_c2r)
    if (c_associated(c%fft%r_cptr)) call fftw_free(c%fft%r_cptr)
    if (c_associated(c%fft%c_cptr)) call fftw_free(c%fft%c_cptr)
    c%fft%p_r2c=c_null_ptr; c%fft%p_c2r=c_null_ptr
    c%fft%r_cptr=c_null_ptr; c%fft%c_cptr=c_null_ptr
    nullify(c%fft%r1d,c%fft%r2d,c%fft%c1d,c%fft%c2d)
    if (allocated(c%fft%lam)) deallocate(c%fft%lam)
    if (allocated(c%fft%scale)) deallocate(c%fft%scale)
    ! Keep eligibility metadata; the next measured solve builds fresh plans.
  end subroutine free_fft_case

  subroutine fft_prepare_gamma(fd, gamma)
    type(FftData), intent(inout) :: fd
    real(c_double), intent(in) :: gamma
    real(c_double) :: inv_n
    integer :: s, m
    inv_n = 1.0d0 / dble(fd%ncell)
    do s = 1, fd%nspec
      do m = 1, fd%nmodes
        fd%scale(m, s) = inv_n / (1.0d0 - gamma * fd%lam(m, s))
      end do
    end do
  end subroutine fft_prepare_gamma

  subroutine fft_apply_solve(fd, b_vec, x_vec)
    type(FftData), intent(inout) :: fd
    real(c_double), intent(in) :: b_vec(:)
    real(c_double), intent(out) :: x_vec(:)
    integer :: s, off, m
    do s = 1, fd%nspec
      off = (s - 1) * fd%ncell
      fd%r1d(1:fd%ncell) = b_vec(off + 1 : off + fd%ncell)
      if (fd%ny == 1) then
        call fftw_execute_dft_r2c(fd%p_r2c, fd%r1d, fd%c1d)
      else
        call fftw_execute_dft_r2c(fd%p_r2c, fd%r2d, fd%c2d)
      end if
      do m = 1, fd%nmodes
        fd%c1d(m) = fd%c1d(m) * fd%scale(m, s)
      end do
      if (fd%ny == 1) then
        call fftw_execute_dft_c2r(fd%p_c2r, fd%c1d, fd%r1d)
      else
        call fftw_execute_dft_c2r(fd%p_c2r, fd%c2d, fd%r2d)
      end if
      x_vec(off + 1 : off + fd%ncell) = fd%r1d(1:fd%ncell)
    end do
  end subroutine fft_apply_solve

  subroutine apply_L_csc(c, x, out)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: x(c%n)
    real(c_double), intent(out) :: out(c%n)
    integer(c_int64_t) :: j, k
    real(c_double) :: xj
    out = 0.0d0
    do j = 1_c_int64_t, c%n
      xj = x(j)
      do k = c%col_ptr(j) + 1_c_int64_t, c%col_ptr(j + 1_c_int64_t)
        out(c%row_idx(k) + 1_c_int64_t) = out(c%row_idx(k) + 1_c_int64_t) + c%values(k) * xj
      end do
    end do
  end subroutine apply_L_csc

  subroutine apply_L_interleaved(c, x, out)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: x(c%n)
    real(c_double), intent(out) :: out(c%n)
    integer(c_int64_t) :: j, k
    real(c_double) :: xj
    out = 0.0d0
    do j = 1_c_int64_t, c%n
      xj = x(j)
      do k = c%li_col_ptr(j), c%li_col_ptr(j + 1_c_int64_t) - 1_c_int64_t
        out(c%li_row_idx(k)) = out(c%li_row_idx(k)) + c%li_vals(k) * xj
      end do
    end do
  end subroutine apply_L_interleaved

  subroutine to_interleaved(npdes, n, src, dst)
    integer, intent(in) :: npdes
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in) :: src(n)
    real(c_double), intent(out) :: dst(n)
    integer(c_int64_t) :: nc, i
    if (npdes == 1) then
      dst = src
    else
      nc = n / 2_c_int64_t
      do i = 1_c_int64_t, nc
        dst(2*i - 1) = src(i)
        dst(2*i)     = src(nc + i)
      end do
    end if
  end subroutine to_interleaved

  subroutine from_interleaved(npdes, n, src, dst)
    integer, intent(in) :: npdes
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in) :: src(n)
    real(c_double), intent(out) :: dst(n)
    integer(c_int64_t) :: nc, i
    if (npdes == 1) then
      dst = src
    else
      nc = n / 2_c_int64_t
      do i = 1_c_int64_t, nc
        dst(i)      = src(2*i - 1)
        dst(nc + i) = src(2*i)
      end do
    end if
  end subroutine from_interleaved

  subroutine eval_F(c, t, y, out)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: t, y(c%n)
    real(c_double), intent(out) :: out(c%n)
    integer(c_int64_t) :: i, j, nc, n
    integer :: r, col, base, idx, p, m, ix, iy, row, ym, yp
    real(c_double) :: yi, inv_nm1, g, gp, ldiag, lg, q, s, fac, w, uv2, u2v
    real(c_double) :: adv_c, burg, ph, ys, dys, lys, cx, cy, dt, pt, dx

    n = c%n
    select case (c%kind)
      case (CK_H01)
        do i = 1, n
          yi = y(i)
          out(i) = -0.4d0 * yi + 0.2d0 * sin(t + 0.1d0 * dble(i - 1)) - 0.05d0 * yi * yi * yi
        end do
      case (CK_H02)
        out = -0.2d0 * y
      case (CK_H03)
        do i = 1, n - 1; out(i) = 70.0d0 * y(i + 1); end do
        out(n) = 0.0d0
      case (CK_H04)
        do j = 0, n / 2 - 1
          w = 15.0d0 + 2.0d0 * dble(j)
          out(2*j + 1) = -w * y(2*j + 2)
          out(2*j + 2) =  w * y(2*j + 1)
        end do
      case (CK_H05)
        inv_nm1 = 1.0d0 / dble(n - 1)
        do i = 1, n
          g = 1.0d0 + 0.2d0 * sin(3.0d0 * t + 0.11d0 * dble(i - 1))
          gp = 0.6d0 * cos(3.0d0 * t + 0.11d0 * dble(i - 1))
          ldiag = -(10.0d0 + 100000.0d0 * dble(i - 1) * inv_nm1)
          lg = ldiag * g
          if (i < n) lg = lg + 20.0d0 * (1.0d0 + 0.2d0 * sin(3.0d0 * t + 0.11d0 * dble(i)))
          q = 1.0d0 + 0.3d0 * sin(0.19d0 * dble(i - 1))
          yi = y(i)
          out(i) = gp - lg - q * (yi * yi * yi - g * g * g)
        end do
      case (CK_H06)
        inv_nm1 = 1.0d0 / dble(n - 1)
        s = sin(V_PI * t); fac = 1.0d0 + 99.0d0 * s * s
        do i = 1, n
          g = 1.0d0 + 0.2d0 * sin(4.0d0 * t + 0.11d0 * dble(i - 1))
          gp = 0.8d0 * cos(4.0d0 * t + 0.11d0 * dble(i - 1))
          q = 1.0d0 + 0.3d0 * sin(0.19d0 * dble(i - 1))
          yi = y(i)
          out(i) = gp + fac * (1.0d0 + 9.0d0 * dble(i - 1) * inv_nm1) * g - q * (yi * yi * yi - g * g * g)
        end do
      case (CK_H07)
        do i = 1, n; out(i) = 2.0d0 * y(i) * (1.0d0 - y(i)); end do
      case (CK_H08)
        do r = 0, 27
          base = r * 36
          do col = 0, 35
            idx = base + col + 1
            p = base + mod(col + 1, 36) + 1
            m = base + mod(col + 35, 36) + 1
            out(idx) = -5.4d0 * (y(p) - y(m)) + 1.2d0 * y(idx) * (1.0d0 - y(idx))
          end do
        end do
      case (CK_H09)
        do i = 1, n; out(i) = 0.8d0 * y(i) * (1.0d0 - y(i)); end do
      case (CK_H10)
        do i = 1, n
          out(i) = 0.1d0 * cos(t + 0.1d0 * dble(i - 1))
          if (i < n) out(i) = out(i) + 0.3d0 * y(i + 1)
        end do
      case (CK_IMEX1)
        nc = n / 2
        do i = 1, nc
          uv2 = y(i) * y(nc + i) * y(nc + i)
          out(i) = -uv2 + 0.04d0; out(nc + i) = uv2
        end do
      case (CK_IMEX2)
        nc = n / 2
        do i = 1, nc
          u2v = y(i) * y(i) * y(nc + i)
          out(i) = 1.0d0 + u2v; out(nc + i) = 2.5d0 * y(i) - u2v
        end do
      case (CK_IMEX3)
        do i = 1, n; yi = y(i); out(i) = 5.0d0 * (yi - yi * yi * yi); end do
      case (CK_IMEX4)
        adv_c = 0.5d0 / (2.0d0 * (2.0d0 * V_PI / 96.0d0))
        do r = 0, 47
          base = r * 96
          do col = 0, 95
            idx = base + col + 1
            p = base + mod(col + 1, 96) + 1
            m = base + mod(col + 95, 96) + 1
            out(idx) = -adv_c * (y(p) - y(m)) + c%extra(idx) * y(idx) * (1.0d0 - y(idx))
          end do
        end do
      case (CK_IMEX5)
        burg = 0.5d0 / (2.0d0 / 512.0d0)
        do i = 1, n
          p = int(mod(i, n) + 1)
          m = int(mod(i + n - 2, n) + 1)
          out(i) = -burg * (y(p) * y(p) - y(m) * y(m)) + y(i) * (1.0d0 - y(i))
        end do
      case (CK_IMEX6)
        do i = 1, n
          ph = 2.0d0 * t + 0.1d0 * dble(i - 1)
          ys = 1.0d0 + 0.2d0 * sin(ph); dys = 0.4d0 * cos(ph)
          lys = c%extra(n + i) * ys
          if (i > 1) lys = lys + c%extra(2*n + i - 1) * (1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(i - 2)))
          if (i < n) lys = lys + c%extra(2*n + i)     * (1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(i)))
          yi = y(i)
          out(i) = dys - lys - c%extra(i) * (yi * yi * yi - ys * ys * ys)
        end do
      case (CK_ADV1)
        nc = n / 2
        do i = 1, nc
          u2v = y(i) * y(i) * y(nc + i)
          out(i) = 60.0d0 * (1.0d0 + u2v - 4.4d0 * y(i))
          out(nc + i) = 60.0d0 * (3.4d0 * y(i) - u2v)
        end do
      case (CK_ADV2)
        cx = 2.5d0 * 24.0d0; cy = -1.75d0 * 24.0d0
        do iy = 0, 47
          row = iy * 48; ym = mod(iy + 47, 48) * 48; yp = mod(iy + 1, 48) * 48
          do ix = 0, 47
            idx = row + ix + 1
            p = row + mod(ix + 1, 48) + 1
            m = row + mod(ix + 47, 48) + 1
            out(idx) = -cx * (y(p) - y(m)) - cy * (y(yp + ix + 1) - y(ym + ix + 1)) + y(idx) * (1.0d0 - y(idx))
          end do
        end do
      case (CK_ADV3)
        do i = 1, n; out(i) = 0.5d0 * sin(y(i)); end do
      case (CK_ADV4)
        dt = t - 0.15d0; pt = 18.0d0 * exp(-400.0d0 * dt * dt)
        do i = 1, n
          dx = dble(i - 1) / 512.0d0 - 0.5d0
          out(i) = y(i) * (1.0d0 - y(i)) * (y(i) - 0.25d0) + pt * exp(-80.0d0 * dx * dx) * (1.2d0 - y(i))
        end do
    end select
  end subroutine eval_F

  subroutine eval_G(c, t, y, out)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: t, y(c%n)
    real(c_double), intent(out) :: out(c%n)
    integer(c_int64_t) :: i
    real(c_double) :: s, fac, inv_n, yi
    if (c%kind == CK_H06) then
      call apply_L_csc(c, y, out)
      s = sin(V_PI * t); fac = 1.0d0 + 99.0d0 * s * s
      out = out * fac
    else if (c%kind == CK_H10) then
      inv_n = 1.0d0 / dble(c%n)
      do i = 1, c%n
        yi = y(i)
        out(i) = -40.0d0 * (1.0d0 + dble(i - 1) * inv_n) * (yi - yi * yi * yi / 3.0d0)
      end do
    else
      call apply_L_csc(c, y, out)
    end if
  end subroutine eval_G

  subroutine eval_full_rhs(c, t, y, f, tmp)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: t, y(c%n)
    real(c_double), intent(out) :: f(c%n), tmp(c%n)
    call eval_F(c, t, y, f)
    call eval_G(c, t, y, tmp)
    f = f + tmp
  end subroutine eval_full_rhs

  subroutine eval_full_dfx(c, t, y, fx)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: t, y(c%n)
    real(c_double), intent(out) :: fx(c%n)
    integer(c_int64_t) :: i, n
    real(c_double) :: inv_nm1, g, gp, gpp, ldiag, lgp, q, s, co, fac, fp, a, ph, ys, dys, ddys, ldys, dt, dpt, dx
    n = c%n
    fx = 0.0d0
    select case (c%kind)
      case (CK_H01)
        do i = 1, n; fx(i) = 0.2d0 * cos(t + 0.1d0 * dble(i - 1)); end do
      case (CK_H05)
        inv_nm1 = 1.0d0 / dble(n - 1)
        do i = 1, n
          g = 1.0d0 + 0.2d0 * sin(3.0d0 * t + 0.11d0 * dble(i - 1))
          gp = 0.6d0 * cos(3.0d0 * t + 0.11d0 * dble(i - 1))
          gpp = -1.8d0 * sin(3.0d0 * t + 0.11d0 * dble(i - 1))
          ldiag = -(10.0d0 + 100000.0d0 * dble(i - 1) * inv_nm1)
          lgp = ldiag * gp
          if (i < n) lgp = lgp + 20.0d0 * (0.6d0 * cos(3.0d0 * t + 0.11d0 * dble(i)))
          q = 1.0d0 + 0.3d0 * sin(0.19d0 * dble(i - 1))
          fx(i) = gpp - lgp + 3.0d0 * q * g * g * gp
        end do
      case (CK_H06)
        inv_nm1 = 1.0d0 / dble(n - 1)
        s = sin(V_PI * t); co = cos(V_PI * t); fac = 1.0d0 + 99.0d0 * s * s; fp = 198.0d0 * V_PI * s * co
        do i = 1, n
          a = 1.0d0 + 9.0d0 * dble(i - 1) * inv_nm1
          g = 1.0d0 + 0.2d0 * sin(4.0d0 * t + 0.11d0 * dble(i - 1))
          gp = 0.8d0 * cos(4.0d0 * t + 0.11d0 * dble(i - 1))
          gpp = -3.2d0 * sin(4.0d0 * t + 0.11d0 * dble(i - 1))
          q = 1.0d0 + 0.3d0 * sin(0.19d0 * dble(i - 1))
          fx(i) = gpp - fp * a * (y(i) - g) + fac * a * gp + 3.0d0 * q * g * g * gp
        end do
      case (CK_H10)
        do i = 1, n; fx(i) = -0.1d0 * sin(t + 0.1d0 * dble(i - 1)); end do
      case (CK_IMEX6)
        do i = 1, n
          ph = 2.0d0 * t + 0.1d0 * dble(i - 1)
          ys = 1.0d0 + 0.2d0 * sin(ph); dys = 0.4d0 * cos(ph); ddys = -0.8d0 * sin(ph)
          ldys = c%extra(n + i) * dys
          if (i > 1) ldys = ldys + c%extra(2*n + i - 1) * (0.4d0 * cos(2.0d0 * t + 0.1d0 * dble(i - 2)))
          if (i < n) ldys = ldys + c%extra(2*n + i)     * (0.4d0 * cos(2.0d0 * t + 0.1d0 * dble(i)))
          fx(i) = ddys - ldys + 3.0d0 * c%extra(i) * ys * ys * dys
        end do
      case (CK_ADV4)
        dt = t - 0.15d0; dpt = 18.0d0 * exp(-400.0d0 * dt * dt) * (-800.0d0 * dt)
        do i = 1, n
          dx = dble(i - 1) / 512.0d0 - 0.5d0
          fx(i) = dpt * exp(-80.0d0 * dx * dx) * (1.2d0 - y(i))
        end do
    end select
  end subroutine eval_full_dfx

  subroutine eval_full_jac_rodas(c, t, y, dfy, ldfy)
    type(CaseCtx), intent(in) :: c
    integer, intent(in) :: ldfy
    real(c_double), intent(in) :: t, y(c%n)
    real(c_double), intent(out) :: dfy(ldfy, c%n)
    integer(c_int64_t) :: j, k, i, n, nc
    integer :: r, col, base, idx, p, m
    real(c_double) :: s, fac, inv_n, w, q, burg, u2, tuv, dt, pt, dx, f
    n = c%n
    dfy = 0.0d0
    if (c%kind == CK_IMEX6) then
      ! Banded mljac=1, mujac=1 => row (i - j + 2, j)
      do j = 1, n
        do k = c%col_ptr(j) + 1_c_int64_t, c%col_ptr(j + 1_c_int64_t)
          i = c%row_idx(k) + 1_c_int64_t
          dfy(int(i - j + 2), j) = dfy(int(i - j + 2), j) + c%values(k)
        end do
        dfy(2, j) = dfy(2, j) - 3.0d0 * c%extra(j) * y(j) * y(j)
      end do
      return
    end if
    ! Dense Jacobian for all other RODAS-eligible cases (H01..H10, IMEX-5, ADV-1, ADV-4)
    if (c%kind == CK_H06) then
      s = sin(V_PI * t); fac = 1.0d0 + 99.0d0 * s * s
      do j = 1, n
        do k = c%col_ptr(j) + 1_c_int64_t, c%col_ptr(j + 1_c_int64_t)
          dfy(c%row_idx(k) + 1_c_int64_t, j) = dfy(c%row_idx(k) + 1_c_int64_t, j) + fac * c%values(k)
        end do
      end do
    else if (c%kind == CK_H10) then
      inv_n = 1.0d0 / dble(n)
      do i = 1, n
        dfy(i, i) = -40.0d0 * (1.0d0 + dble(i - 1) * inv_n) * (1.0d0 - y(i) * y(i))
      end do
    else
      do j = 1, n
        do k = c%col_ptr(j) + 1_c_int64_t, c%col_ptr(j + 1_c_int64_t)
          dfy(c%row_idx(k) + 1_c_int64_t, j) = dfy(c%row_idx(k) + 1_c_int64_t, j) + c%values(k)
        end do
      end do
    end if
    select case (c%kind)
      case (CK_H01)
        do i = 1, n; dfy(i, i) = dfy(i, i) - 0.4d0 - 0.15d0 * y(i) * y(i); end do
      case (CK_H02)
        do i = 1, n; dfy(i, i) = dfy(i, i) - 0.2d0; end do
      case (CK_H03)
        do i = 1, n - 1; dfy(i, i + 1) = dfy(i, i + 1) + 70.0d0; end do
      case (CK_H04)
        do j = 0, n / 2 - 1
          w = 15.0d0 + 2.0d0 * dble(j)
          dfy(2*j + 1, 2*j + 2) = dfy(2*j + 1, 2*j + 2) - w
          dfy(2*j + 2, 2*j + 1) = dfy(2*j + 2, 2*j + 1) + w
        end do
      case (CK_H05, CK_H06)
        do i = 1, n
          q = 1.0d0 + 0.3d0 * sin(0.19d0 * dble(i - 1))
          dfy(i, i) = dfy(i, i) - 3.0d0 * q * y(i) * y(i)
        end do
      case (CK_H07)
        do i = 1, n; dfy(i, i) = dfy(i, i) + 2.0d0 * (1.0d0 - 2.0d0 * y(i)); end do
      case (CK_H08)
        do r = 0, 27
          base = r * 36
          do col = 0, 35
            idx = base + col + 1
            p = base + mod(col + 1, 36) + 1
            m = base + mod(col + 35, 36) + 1
            dfy(idx, idx) = dfy(idx, idx) + 1.2d0 * (1.0d0 - 2.0d0 * y(idx))
            dfy(idx, p) = dfy(idx, p) - 5.4d0
            dfy(idx, m) = dfy(idx, m) + 5.4d0
          end do
        end do
      case (CK_H09)
        do i = 1, n; dfy(i, i) = dfy(i, i) + 0.8d0 * (1.0d0 - 2.0d0 * y(i)); end do
      case (CK_H10)
        do i = 1, n - 1; dfy(i, i + 1) = dfy(i, i + 1) + 0.3d0; end do
      case (CK_IMEX5)
        burg = 0.5d0 / (2.0d0 / 512.0d0)
        do i = 1, n
          p = int(mod(i, n) + 1); m = int(mod(i + n - 2, n) + 1)
          dfy(i, i) = dfy(i, i) + 1.0d0 - 2.0d0 * y(i)
          dfy(i, p) = dfy(i, p) - 2.0d0 * burg * y(p)
          dfy(i, m) = dfy(i, m) + 2.0d0 * burg * y(m)
        end do
      case (CK_ADV1)
        nc = n / 2
        do i = 1, nc
          u2 = y(i) * y(i); tuv = 2.0d0 * y(i) * y(nc + i)
          dfy(i, i)           = dfy(i, i)           + 60.0d0 * (tuv - 4.4d0)
          dfy(i, nc + i)      = dfy(i, nc + i)      + 60.0d0 * u2
          dfy(nc + i, i)      = dfy(nc + i, i)      + 60.0d0 * (3.4d0 - tuv)
          dfy(nc + i, nc + i) = dfy(nc + i, nc + i) - 60.0d0 * u2
        end do
      case (CK_ADV4)
        dt = t - 0.15d0; pt = 18.0d0 * exp(-400.0d0 * dt * dt)
        do i = 1, n
          dx = dble(i - 1) / 512.0d0 - 0.5d0
          f = pt * exp(-80.0d0 * dx * dx)
          dfy(i, i) = dfy(i, i) - 3.0d0 * y(i) * y(i) + 2.5d0 * y(i) - 0.25d0 - f
        end do
    end select
  end subroutine eval_full_jac_rodas

  ! Cell-local reaction and advection callbacks for IRKC / PIROCK (interleaved indexing)
  subroutine eval_reaction_cell(c, grid_point, npdes, t, yg, dyg, want_jac, jac)
    type(CaseCtx), intent(in) :: c
    integer, intent(in) :: grid_point, npdes
    real(c_double), intent(in) :: t, yg(npdes)
    real(c_double), intent(out) :: dyg(npdes)
    real(c_double), intent(inout) :: jac(npdes, npdes)
    logical, intent(in) :: want_jac
    integer :: idx
    real(c_double) :: u, v, uv2, u2v, ph, ys, dys, lys, dt, pt, dx, f
    idx = (grid_point - 1) / npdes + 1
    if (want_jac) jac = 0.0d0
    select case (c%kind)
      case (CK_H02)
        dyg(1) = -0.2d0 * yg(1)
        if (want_jac) jac(1, 1) = -0.2d0
      case (CK_H07)
        u = yg(1); dyg(1) = 2.0d0 * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = 2.0d0 * (1.0d0 - 2.0d0 * u)
      case (CK_H08)
        u = yg(1); dyg(1) = 1.2d0 * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = 1.2d0 * (1.0d0 - 2.0d0 * u)
      case (CK_H09)
        u = yg(1); dyg(1) = 0.8d0 * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = 0.8d0 * (1.0d0 - 2.0d0 * u)
      case (CK_IMEX1)
        u = yg(1); v = yg(2); uv2 = u * v * v
        dyg(1) = -uv2 + 0.04d0; dyg(2) = uv2
        if (want_jac) then
          jac(1, 1) = -v * v; jac(1, 2) = -2.0d0 * u * v
          jac(2, 1) =  v * v; jac(2, 2) =  2.0d0 * u * v
        end if
      case (CK_IMEX2)
        u = yg(1); v = yg(2); u2v = u * u * v
        dyg(1) = 1.0d0 + u2v; dyg(2) = 2.5d0 * u - u2v
        if (want_jac) then
          jac(1, 1) = 2.0d0 * u * v; jac(1, 2) = u * u
          jac(2, 1) = 2.5d0 - 2.0d0 * u * v; jac(2, 2) = -u * u
        end if
      case (CK_IMEX3)
        u = yg(1); dyg(1) = 5.0d0 * (u - u * u * u)
        if (want_jac) jac(1, 1) = 5.0d0 * (1.0d0 - 3.0d0 * u * u)
      case (CK_IMEX4)
        u = yg(1); dyg(1) = c%extra(idx) * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = c%extra(idx) * (1.0d0 - 2.0d0 * u)
      case (CK_IMEX5, CK_ADV2)
        u = yg(1); dyg(1) = u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = 1.0d0 - 2.0d0 * u
      case (CK_IMEX6)
        u = yg(1); ph = 2.0d0 * t + 0.1d0 * dble(idx - 1)
        ys = 1.0d0 + 0.2d0 * sin(ph); dys = 0.4d0 * cos(ph)
        lys = c%extra(c%n + idx) * ys
        if (idx > 1) lys = lys + c%extra(2*c%n + idx - 1) * (1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(idx - 2)))
        if (idx < c%n) lys = lys + c%extra(2*c%n + idx) * (1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(idx)))
        dyg(1) = dys - lys - c%extra(idx) * (u * u * u - ys * ys * ys)
        if (want_jac) jac(1, 1) = -3.0d0 * c%extra(idx) * u * u
      case (CK_ADV1)
        u = yg(1); v = yg(2); u2v = u * u * v
        dyg(1) = 60.0d0 * (1.0d0 + u2v - 4.4d0 * u)
        dyg(2) = 60.0d0 * (3.4d0 * u - u2v)
        if (want_jac) then
          jac(1, 1) = 60.0d0 * (2.0d0 * u * v - 4.4d0); jac(1, 2) = 60.0d0 * u * u
          jac(2, 1) = 60.0d0 * (3.4d0 - 2.0d0 * u * v); jac(2, 2) = -60.0d0 * u * u
        end if
      case (CK_ADV3)
        u = yg(1); dyg(1) = 0.5d0 * sin(u)
        if (want_jac) jac(1, 1) = 0.5d0 * cos(u)
      case (CK_ADV4)
        u = yg(1); dt = t - 0.15d0; pt = 18.0d0 * exp(-400.0d0 * dt * dt)
        dx = dble(idx - 1) / 512.0d0 - 0.5d0
        f = pt * exp(-80.0d0 * dx * dx)
        dyg(1) = u * (1.0d0 - u) * (u - 0.25d0) + f * (1.2d0 - u)
        if (want_jac) jac(1, 1) = -3.0d0 * u * u + 2.5d0 * u - 0.25d0 - f
      case default
        dyg = 0.0d0
    end select
  end subroutine eval_reaction_cell

  subroutine eval_pirock_diffusion(c, y, dy)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: y(c%n)
    real(c_double), intent(out) :: dy(c%n)
    integer(c_int64_t) :: i, p, m
    if (c%kind == CK_ADV4) then
      do i = 1, c%n
        p = mod(i, c%n) + 1; m = mod(i + c%n - 2, c%n) + 1
        dy(i) = c%adv4_diag * y(i) + c%adv4_diff_off * (y(p) + y(m))
      end do
    else
      call apply_L_interleaved(c, y, dy)
    end if
  end subroutine eval_pirock_diffusion

  subroutine eval_pirock_advection(c, t, y, dy)
    type(CaseCtx), intent(in) :: c
    real(c_double), intent(in) :: t, y(c%n)
    real(c_double), intent(out) :: dy(c%n)
    integer :: r, col, base, idx, p, m, ix, iy, row, ym, yp
    integer(c_int64_t) :: i
    real(c_double) :: adv_c, burg, cx, cy
    dy = 0.0d0
    select case (c%kind)
      case (CK_H08)
        do r = 0, 27
          base = r * 36
          do col = 0, 35
            idx = base + col + 1
            dy(idx) = -5.4d0 * (y(base + mod(col + 1, 36) + 1) - y(base + mod(col + 35, 36) + 1))
          end do
        end do
      case (CK_IMEX4)
        adv_c = 0.5d0 / (2.0d0 * (2.0d0 * V_PI / 96.0d0))
        do r = 0, 47
          base = r * 96
          do col = 0, 95
            idx = base + col + 1
            dy(idx) = -adv_c * (y(base + mod(col + 1, 96) + 1) - y(base + mod(col + 95, 96) + 1))
          end do
        end do
      case (CK_IMEX5)
        burg = 0.5d0 / (2.0d0 / 512.0d0)
        do i = 1, c%n
          p = int(mod(i, c%n) + 1); m = int(mod(i + c%n - 2, c%n) + 1)
          dy(i) = -burg * (y(p) * y(p) - y(m) * y(m))
        end do
      case (CK_ADV2)
        cx = 2.5d0 * 24.0d0; cy = -1.75d0 * 24.0d0
        do iy = 0, 47
          row = iy * 48; ym = mod(iy + 47, 48) * 48; yp = mod(iy + 1, 48) * 48
          do ix = 0, 47
            idx = row + ix + 1
            p = row + mod(ix + 1, 48) + 1; m = row + mod(ix + 47, 48) + 1
            dy(idx) = -cx * (y(p) - y(m)) - cy * (y(yp + ix + 1) - y(ym + ix + 1))
          end do
        end do
      case (CK_ADV4)
        do i = 1, c%n
          p = int(mod(i, c%n) + 1); m = int(mod(i + c%n - 2, c%n) + 1)
          dy(i) = c%adv4_adv_rate * (y(m) - y(p))
        end do
    end select
  end subroutine eval_pirock_advection

  subroutine load_all_cases(fdir, cases)
    character(len=*), intent(in) :: fdir
    type(CaseCtx), intent(out) :: cases(NUM_CASES)
    integer :: u, ci, sup_int
    integer(c_int64_t) :: j, ks, ke
    character(len=512) :: path
    real(c_double), allocatable :: yref_flat(:), te_tmp(:)
    real(c_double) :: gmax, gsum, vp, vm

    open(newunit=u, file=trim(fdir)//'/manifest.tsv', status='old', action='read')
    do ci = 1, NUM_CASES
      read(u, *) cases(ci)%id, cases(ci)%cohort, cases(ci)%n, cases(ci)%tf, &
                 cases(ci)%nnz, cases(ci)%extra_len, cases(ci)%diag_t, cases(ci)%ref_proxy, sup_int
      cases(ci)%kind = ci
      cases(ci)%supported_fixed_l = (sup_int == 1)
      cases(ci)%autonomous = .not. (ci == CK_H01 .or. ci == CK_H05 .or. ci == CK_H06 .or. ci == CK_H10 &
                               .or. ci == CK_IMEX6 .or. ci == CK_ADV4)
      cases(ci)%npdes = 1
      if (ci == CK_IMEX1 .or. ci == CK_IMEX2 .or. ci == CK_ADV1) cases(ci)%npdes = 2
      cases(ci)%rodas_eligible = (ci <= CK_H10 .or. ci == CK_IMEX5 .or. ci == CK_IMEX6 &
                                  .or. ci == CK_ADV1 .or. ci == CK_ADV4)
      cases(ci)%irkc_eligible = (ci == CK_H02 .or. ci == CK_H07 .or. ci == CK_H09 &
                                 .or. ci == CK_IMEX1 .or. ci == CK_IMEX2 .or. ci == CK_IMEX3 &
                                 .or. ci == CK_IMEX6 .or. ci == CK_ADV1 .or. ci == CK_ADV3)
      cases(ci)%pirock_eligible = (ci == CK_H07 .or. ci == CK_H08 .or. ci == CK_H09 .or. ci >= CK_IMEX1)
      cases(ci)%pirock_has_adv = (ci == CK_H08 .or. ci == CK_IMEX4 .or. ci == CK_IMEX5 &
                                  .or. ci == CK_ADV2 .or. ci == CK_ADV4)

      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_t_eval.f64'
      call read_f64_file(path, te_tmp, int(NUM_EVAL, c_int64_t))
      cases(ci)%t_eval = te_tmp(1:NUM_EVAL); deallocate(te_tmp)

      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_y0.f64'
      call read_f64_file(path, cases(ci)%y0, cases(ci)%n)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_n_y0.f64'
      call read_f64_file(path, cases(ci)%F0, cases(ci)%n)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_l_y0.f64'
      call read_f64_file(path, cases(ci)%G0, cases(ci)%n)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_y_ref.f64'
      call read_f64_file(path, yref_flat, cases(ci)%n * int(NUM_EVAL, c_int64_t))
      allocate(cases(ci)%y_ref(cases(ci)%n, NUM_EVAL))
      cases(ci)%y_ref = reshape(yref_flat, [int(cases(ci)%n), NUM_EVAL]); deallocate(yref_flat)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_col_ptr.i64'
      call read_i64_file(path, cases(ci)%col_ptr, cases(ci)%n + 1_c_int64_t)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_row_idx.i64'
      call read_i64_file(path, cases(ci)%row_idx, cases(ci)%nnz)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_values.f64'
      call read_f64_file(path, cases(ci)%values, cases(ci)%nnz)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_extra.f64'
      call read_f64_file(path, cases(ci)%extra, cases(ci)%extra_len)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_diag_y.f64'
      call read_f64_file(path, cases(ci)%diag_y, cases(ci)%n)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_diag_F.f64'
      call read_f64_file(path, cases(ci)%diag_F, cases(ci)%n)
      write(path, '(a,a,a,a)') trim(fdir), '/', trim(cases(ci)%id), '_diag_G.f64'
      call read_f64_file(path, cases(ci)%diag_G, cases(ci)%n)

      call build_augmented_A(cases(ci))
      call build_interleaved_csc(cases(ci))
      call init_fft_case(cases(ci))

      gmax = 0.0d0
      do j = 1_c_int64_t, cases(ci)%n
        ks = cases(ci)%col_ptr(j) + 1_c_int64_t
        ke = cases(ci)%col_ptr(j + 1_c_int64_t)
        if (ke >= ks) then
          gsum = sum(abs(cases(ci)%values(ks:ke)))
          if (gsum > gmax) gmax = gsum
        end if
      end do
      cases(ci)%rho_diff = 1.02d0 * gmax
      if (ci == CK_H08) then
        cases(ci)%rho_adv = 1.02d0 * 10.8d0
      else if (ci == CK_IMEX4) then
        cases(ci)%rho_adv = 1.02d0 * (0.5d0 / (2.0d0 * V_PI / 96.0d0))
      else if (ci == CK_IMEX5) then
        cases(ci)%rho_adv = 1.1d0 * 512.0d0
      else if (ci == CK_ADV2) then
        cases(ci)%rho_adv = 1.02d0 * (2.5d0 * 48.0d0 + 1.75d0 * 48.0d0)
      else if (ci == CK_ADV4) then
        cases(ci)%adv4_diag = get_csc_entry(cases(ci), 0_c_int64_t, 0_c_int64_t)
        vp = get_csc_entry(cases(ci), 1_c_int64_t, 0_c_int64_t)
        vm = get_csc_entry(cases(ci), cases(ci)%n - 1_c_int64_t, 0_c_int64_t)
        cases(ci)%adv4_diff_off = 0.5d0 * (vp + vm)
        cases(ci)%adv4_adv_rate = 0.5d0 * (vp - vm)
        cases(ci)%rho_diff = 1.02d0 * (abs(cases(ci)%adv4_diag) + 2.0d0 * abs(cases(ci)%adv4_diff_off))
        cases(ci)%rho_adv  = 1.02d0 * (2.0d0 * abs(cases(ci)%adv4_adv_rate))
      end if
    end do
    close(u)
  end subroutine load_all_cases

end module rdi_fortran_cases
