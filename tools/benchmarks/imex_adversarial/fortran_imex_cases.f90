module fortran_imex_cases
  use, intrinsic :: iso_c_binding
  use, intrinsic :: ieee_arithmetic
  implicit none
  include '/usr/include/fftw3.f03'

  integer, parameter :: NUM_CASES = 10
  integer, parameter :: NUM_EVAL  = 12
  integer, parameter :: MAX_TARGETS = 4

  integer, parameter :: CASE_IMEX1 = 1
  integer, parameter :: CASE_IMEX2 = 2
  integer, parameter :: CASE_IMEX3 = 3
  integer, parameter :: CASE_IMEX4 = 4
  integer, parameter :: CASE_IMEX5 = 5
  integer, parameter :: CASE_IMEX6 = 6
  integer, parameter :: CASE_ADV1  = 7
  integer, parameter :: CASE_ADV2  = 8
  integer, parameter :: CASE_ADV3  = 9
  integer, parameter :: CASE_ADV4  = 10

  integer, parameter :: LIN_SPARSE     = 0
  integer, parameter :: LIN_SEP_2D     = 1
  integer, parameter :: LIN_SEP_BLK2D  = 2
  integer, parameter :: LIN_SEP_SPHERE = 3

  real(c_double), parameter :: V_PI = 3.14159265358979323846264338327950288d0

  interface
    real(c_double) function c_monotonic_sec() bind(C, name='c_monotonic_sec')
      import :: c_double
    end function c_monotonic_sec
  end interface

  type :: Block2DData
    integer :: nx = 0
    integer :: ny = 0
    integer :: np_freq = 0
    real(c_double) :: rate_x = 0.0d0
    real(c_double) :: rate_y = 0.0d0
    real(c_double) :: linear_rate = 0.0d0
    real(c_double), allocatable :: lambda(:,:) ! (np_freq, ny)
    real(c_double), allocatable :: scale(:,:)  ! (np_freq, ny)
  end type Block2DData

  type :: FftwPlanData
    integer :: kind = LIN_SPARSE
    integer :: n = 0
    integer :: nblocks = 0
    integer :: nx = 0
    integer :: ny = 0
    integer :: nt = 0
    integer :: np = 0
    integer :: np_freq = 0

    type(Block2DData) :: blocks(2)
    type(c_ptr) :: plan_2d_r2c = c_null_ptr
    type(c_ptr) :: plan_2d_c2r = c_null_ptr

    real(c_double), allocatable :: azimuth(:)
    real(c_double), allocatable :: north(:)
    real(c_double), allocatable :: south(:)
    real(c_double), allocatable :: diag_sum(:)
    real(c_double), allocatable :: sin2_m(:)
    real(c_double), allocatable :: l_mult(:,:)     ! (np_freq, nt)
    real(c_double), allocatable :: inv_u_diag(:,:) ! (np_freq, nt)
    real(c_double), allocatable :: sup_gamma(:)    ! (nt)
    type(c_ptr) :: plan_sph_r2c = c_null_ptr
    type(c_ptr) :: plan_sph_c2r = c_null_ptr

    type(c_ptr) :: real_cptr = c_null_ptr
    type(c_ptr) :: freq_cptr = c_null_ptr
    real(c_double), pointer :: real_1d(:) => null()
    real(c_double), pointer :: real_2d(:,:) => null()
    complex(c_double_complex), pointer :: freq_2d(:,:) => null()
    real(c_double) :: setup_ms = 0.0d0
  end type FftwPlanData

  type :: CaseCtx
    character(len=16) :: id = ''
    integer :: case_kind = 0
    integer :: lin_kind  = LIN_SPARSE
    integer(c_int64_t) :: n = 0
    integer(c_int64_t) :: nnz = 0
    real(c_double) :: tf = 0.0d0
    logical :: autonomous = .true.
    logical :: supports_krylov = .false.
    logical :: irkc_eligible = .false.
    logical :: rodas_eligible = .false.
    logical :: pirock_has_adv = .false.
    integer :: npdes = 1
    integer :: nx = 0, ny = 0, nt = 0, np = 0
    integer :: ntargets = 3
    real(c_double) :: targets(MAX_TARGETS) = [1.0d-4, 1.0d-6, 1.0d-8, 1.0d-9]
    real(c_double) :: t_eval(NUM_EVAL) = 0.0d0

    ! Raw fixture arrays (species-major, 0-based CSC col_ptr/row_idx)
    real(c_double), allocatable :: y0(:)
    real(c_double), allocatable :: l_y0(:)
    real(c_double), allocatable :: n_y0(:)
    real(c_double), allocatable :: y_ref(:,:) ! (n, NUM_EVAL)
    integer(c_int64_t), allocatable :: col_ptr(:) ! (n + 1), 0-based
    integer(c_int64_t), allocatable :: row_idx(:) ! (nnz), 0-based
    real(c_double), allocatable :: values(:)      ! (nnz)
    real(c_double), allocatable :: extra(:)
    integer(c_int64_t) :: extra_len = 0

    ! Augmented CSC for A = I - gamma*L (guarantees diagonal entry in every col)
    integer(c_int64_t) :: a_nnz = 0
    integer(c_int64_t), allocatable :: a_col_ptr(:) ! (n + 1), 0-based
    integer(c_int64_t), allocatable :: a_row_idx(:) ! (a_nnz), 0-based
    real(c_double), allocatable :: a_l_vals(:)      ! (a_nnz)
    integer(c_int64_t), allocatable :: a_diag_pos(:)! (n), 1-based position in a_l_vals

    ! Interleaved 1-based CSC for IRKC / PIROCK diffusion operator (zero permute in hot loop)
    integer(c_int64_t), allocatable :: li_col_ptr(:) ! (n + 1), 1-based
    integer(c_int64_t), allocatable :: li_row_idx(:) ! (nnz), 1-based
    real(c_double), allocatable :: li_vals(:)        ! (nnz)

    ! Spectral radius upper bounds for Chebyshev solvers (IRKC / PIROCK)
    real(c_double) :: rho_diff = 0.0d0
    real(c_double) :: rho_adv  = 0.0d0
    ! ADV-4 exact symmetric/skew decomposition of L_csc for PIROCK
    real(c_double) :: adv4_diag = 0.0d0
    real(c_double) :: adv4_diff_off = 0.0d0
    real(c_double) :: adv4_adv_rate = 0.0d0

    ! Precomputed ADV-4 spatial Gaussian factor exp(-80*(x_i - 0.5)^2)
    real(c_double), allocatable :: adv4_gauss(:)

    ! Prebuilt FFTW data (allocated iff lin_kind /= LIN_SPARSE)
    logical :: has_fftw = .false.
    type(FftwPlanData) :: fftw

    ! Runtime solve wall cap & callback counters
    real(c_double) :: wall_cap_s = 3.0d0
    real(c_double) :: solve_start_s = 0.0d0
    logical :: wall_cap_hit = .false.
    integer(c_int64_t) :: fe_calls = 0
    integer(c_int64_t) :: fi_calls = 0
  end type CaseCtx

contains

  character(len=20) function linear_kind_str(lk)
    integer, intent(in) :: lk
    select case (lk)
      case (LIN_SEP_2D)
        linear_kind_str = 'separable_2d'
      case (LIN_SEP_BLK2D)
        linear_kind_str = 'separable_block_2d'
      case (LIN_SEP_SPHERE)
        linear_kind_str = 'separable_sphere'
      case default
        linear_kind_str = 'sparse_1d'
    end select
  end function linear_kind_str

  subroutine read_f64_file(path, arr, expected_n)
    character(len=*), intent(in) :: path
    real(c_double), allocatable, intent(out) :: arr(:)
    integer(c_int64_t), intent(in) :: expected_n
    integer :: u, ios
    integer(c_int64_t) :: fsize, nelem
    logical :: ex

    inquire(file=trim(path), exist=ex, size=fsize)
    if (.not. ex) then
      write(0, '(a,a)') 'FATAL: missing binary fixture: ', trim(path)
      stop 2
    end if
    nelem = fsize / 8_c_int64_t
    if (expected_n >= 0_c_int64_t .and. nelem /= expected_n) then
      write(0, '(a,a,a,i0,a,i0)') 'FATAL: size mismatch in ', trim(path), &
        ' got ', nelem, ' expected ', expected_n
      stop 2
    end if
    allocate(arr(max(1_c_int64_t, nelem)))
    if (nelem > 0_c_int64_t) then
      open(newunit=u, file=trim(path), access='stream', form='unformatted', status='old', action='read', iostat=ios)
      if (ios /= 0) then
        write(0, '(a,a)') 'FATAL: cannot open ', trim(path)
        stop 2
      end if
      read(u, iostat=ios) arr(1:nelem)
      close(u)
      if (ios /= 0) then
        write(0, '(a,a)') 'FATAL: short read on ', trim(path)
        stop 2
      end if
    end if
  end subroutine read_f64_file

  subroutine read_i64_file(path, arr, expected_n)
    character(len=*), intent(in) :: path
    integer(c_int64_t), allocatable, intent(out) :: arr(:)
    integer(c_int64_t), intent(in) :: expected_n
    integer :: u, ios
    integer(c_int64_t) :: fsize, nelem
    logical :: ex

    inquire(file=trim(path), exist=ex, size=fsize)
    if (.not. ex) then
      write(0, '(a,a)') 'FATAL: missing binary fixture: ', trim(path)
      stop 2
    end if
    nelem = fsize / 8_c_int64_t
    if (expected_n >= 0_c_int64_t .and. nelem /= expected_n) then
      write(0, '(a,a,a,i0,a,i0)') 'FATAL: size mismatch in ', trim(path), &
        ' got ', nelem, ' expected ', expected_n
      stop 2
    end if
    allocate(arr(max(1_c_int64_t, nelem)))
    if (nelem > 0_c_int64_t) then
      open(newunit=u, file=trim(path), access='stream', form='unformatted', status='old', action='read', iostat=ios)
      if (ios /= 0) then
        write(0, '(a,a)') 'FATAL: cannot open ', trim(path)
        stop 2
      end if
      read(u, iostat=ios) arr(1:nelem)
      close(u)
      if (ios /= 0) then
        write(0, '(a,a)') 'FATAL: short read on ', trim(path)
        stop 2
      end if
    end if
  end subroutine read_i64_file

  real(c_double) function get_csc_entry(ctx, row0, col0)
    type(CaseCtx), intent(in) :: ctx
    integer(c_int64_t), intent(in) :: row0, col0
    integer(c_int64_t) :: k, kstart, kend
    get_csc_entry = 0.0d0
    kstart = ctx%col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t
    kend   = ctx%col_ptr(col0 + 2_c_int64_t)
    do k = kstart, kend
      if (ctx%row_idx(k) == row0) then
        get_csc_entry = ctx%values(k)
        return
      end if
    end do
  end function get_csc_entry

  subroutine build_augmented_A_csc(ctx)
    type(CaseCtx), intent(inout) :: ctx
    integer(c_int64_t) :: col0, k, kstart, kend, missing, pos, r0
    logical :: found, inserted

    missing = 0_c_int64_t
    do col0 = 0_c_int64_t, ctx%n - 1_c_int64_t
      found = .false.
      kstart = ctx%col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t
      kend   = ctx%col_ptr(col0 + 2_c_int64_t)
      do k = kstart, kend
        if (ctx%row_idx(k) == col0) then
          found = .true.
          exit
        end if
      end do
      if (.not. found) missing = missing + 1_c_int64_t
    end do

    ctx%a_nnz = ctx%nnz + missing
    allocate(ctx%a_col_ptr(ctx%n + 1_c_int64_t))
    allocate(ctx%a_row_idx(ctx%a_nnz))
    allocate(ctx%a_l_vals(ctx%a_nnz))
    allocate(ctx%a_diag_pos(ctx%n))

    if (missing == 0_c_int64_t) then
      ctx%a_col_ptr = ctx%col_ptr
      ctx%a_row_idx = ctx%row_idx
      ctx%a_l_vals  = ctx%values
      do col0 = 0_c_int64_t, ctx%n - 1_c_int64_t
        kstart = ctx%a_col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t
        kend   = ctx%a_col_ptr(col0 + 2_c_int64_t)
        do k = kstart, kend
          if (ctx%a_row_idx(k) == col0) then
            ctx%a_diag_pos(col0 + 1_c_int64_t) = k
            exit
          end if
        end do
      end do
      return
    end if

    pos = 0_c_int64_t
    ctx%a_col_ptr(1) = 0_c_int64_t
    do col0 = 0_c_int64_t, ctx%n - 1_c_int64_t
      inserted = .false.
      kstart = ctx%col_ptr(col0 + 1_c_int64_t) + 1_c_int64_t
      kend   = ctx%col_ptr(col0 + 2_c_int64_t)
      do k = kstart, kend
        r0 = ctx%row_idx(k)
        if (.not. inserted .and. r0 > col0) then
          pos = pos + 1_c_int64_t
          ctx%a_row_idx(pos) = col0
          ctx%a_l_vals(pos)  = 0.0d0
          ctx%a_diag_pos(col0 + 1_c_int64_t) = pos
          inserted = .true.
        end if
        pos = pos + 1_c_int64_t
        ctx%a_row_idx(pos) = r0
        ctx%a_l_vals(pos)  = ctx%values(k)
        if (r0 == col0) then
          ctx%a_diag_pos(col0 + 1_c_int64_t) = pos
          inserted = .true.
        end if
      end do
      if (.not. inserted) then
        pos = pos + 1_c_int64_t
        ctx%a_row_idx(pos) = col0
        ctx%a_l_vals(pos)  = 0.0d0
        ctx%a_diag_pos(col0 + 1_c_int64_t) = pos
      end if
      ctx%a_col_ptr(col0 + 2_c_int64_t) = pos
    end do
  end subroutine build_augmented_A_csc

  subroutine build_interleaved_csc(ctx)
    type(CaseCtx), intent(inout) :: ctx
    integer(c_int64_t) :: n, ncell, col1, old_col0, k, kstart, kend, pos, old_r1, new_r1

    n = ctx%n
    allocate(ctx%li_col_ptr(n + 1_c_int64_t))
    allocate(ctx%li_row_idx(ctx%nnz))
    allocate(ctx%li_vals(ctx%nnz))

    if (ctx%npdes == 1) then
      ctx%li_col_ptr = ctx%col_ptr + 1_c_int64_t
      ctx%li_row_idx = ctx%row_idx + 1_c_int64_t
      ctx%li_vals    = ctx%values
      return
    end if

    ! npdes == 2: interleaved col1 -> old species-major index
    ! col1 = 2*j - 1 => old = j (u_j); col1 = 2*j => old = ncell + j (v_j)
    ncell = n / 2_c_int64_t
    pos = 1_c_int64_t
    ctx%li_col_ptr(1) = 1_c_int64_t
    do col1 = 1_c_int64_t, n
      if (mod(col1, 2_c_int64_t) == 1_c_int64_t) then
        old_col0 = (col1 - 1_c_int64_t) / 2_c_int64_t
      else
        old_col0 = ncell + (col1 / 2_c_int64_t) - 1_c_int64_t
      end if
      kstart = ctx%col_ptr(old_col0 + 1_c_int64_t) + 1_c_int64_t
      kend   = ctx%col_ptr(old_col0 + 2_c_int64_t)
      do k = kstart, kend
        old_r1 = ctx%row_idx(k) + 1_c_int64_t
        if (old_r1 <= ncell) then
          new_r1 = 2_c_int64_t * old_r1 - 1_c_int64_t
        else
          new_r1 = 2_c_int64_t * (old_r1 - ncell)
        end if
        ctx%li_row_idx(pos) = new_r1
        ctx%li_vals(pos)    = ctx%values(k)
        pos = pos + 1_c_int64_t
      end do
      ctx%li_col_ptr(col1 + 1_c_int64_t) = pos
    end do
  end subroutine build_interleaved_csc

  subroutine build_fftw_plan_data(ctx)
    type(CaseCtx), intent(inout) :: ctx
    real(c_double) :: t0, s, diag0, rx, ry, lr, diag_r, az, no_v, so_v
    real(c_double), allocatable :: sin2_x(:), sin2_y(:)
    integer :: b, kx, ky, r, m, ncell
    integer(c_int64_t) :: off, rc
    integer(c_int) :: n_arr(1), inemb_r2c(1), onemb_r2c(1)

    if (ctx%lin_kind == LIN_SPARSE) then
      ctx%has_fftw = .false.
      return
    end if

    t0 = c_monotonic_sec()
    ctx%has_fftw = .true.
    ctx%fftw%kind = ctx%lin_kind
    ctx%fftw%n = int(ctx%n)

    if (ctx%lin_kind == LIN_SEP_2D .or. ctx%lin_kind == LIN_SEP_BLK2D) then
      if (ctx%lin_kind == LIN_SEP_BLK2D) then
        ctx%fftw%nblocks = 2
      else
        ctx%fftw%nblocks = 1
      end if
      ctx%fftw%nx = ctx%nx
      ctx%fftw%ny = ctx%ny
      ctx%fftw%np_freq = ctx%nx / 2 + 1
      ncell = ctx%nx * ctx%ny

      ctx%fftw%real_cptr = fftw_alloc_real(int(ncell, c_size_t))
      ctx%fftw%freq_cptr = fftw_alloc_complex(int(ctx%ny * ctx%fftw%np_freq, c_size_t))
      call c_f_pointer(ctx%fftw%real_cptr, ctx%fftw%real_1d, [ncell])
      call c_f_pointer(ctx%fftw%real_cptr, ctx%fftw%real_2d, [ctx%nx, ctx%ny])
      call c_f_pointer(ctx%fftw%freq_cptr, ctx%fftw%freq_2d, [ctx%fftw%np_freq, ctx%ny])

      ! Fortran column-major (nx, ny) == C row-major [ny][nx] => plan takes (ny, nx)
      ctx%fftw%plan_2d_r2c = fftw_plan_dft_r2c_2d(int(ctx%ny, c_int), int(ctx%nx, c_int), &
        ctx%fftw%real_2d, ctx%fftw%freq_2d, FFTW_MEASURE)
      ctx%fftw%plan_2d_c2r = fftw_plan_dft_c2r_2d(int(ctx%ny, c_int), int(ctx%nx, c_int), &
        ctx%fftw%freq_2d, ctx%fftw%real_2d, FFTW_MEASURE)

      allocate(sin2_x(ctx%fftw%np_freq), sin2_y(ctx%ny))
      do kx = 1, ctx%fftw%np_freq
        s = sin(V_PI * dble(kx - 1) / dble(ctx%nx))
        sin2_x(kx) = s * s
      end do
      do ky = 1, ctx%ny
        s = sin(V_PI * dble(ky - 1) / dble(ctx%ny))
        sin2_y(ky) = s * s
      end do

      do b = 1, ctx%fftw%nblocks
        off = int(b - 1, c_int64_t) * int(ncell, c_int64_t)
        diag0 = get_csc_entry(ctx, off, off)
        rx    = get_csc_entry(ctx, off + 1_c_int64_t, off)
        ry    = get_csc_entry(ctx, off + int(ctx%nx, c_int64_t), off)
        lr    = diag0 + 2.0d0 * rx + 2.0d0 * ry

        ctx%fftw%blocks(b)%nx = ctx%nx
        ctx%fftw%blocks(b)%ny = ctx%ny
        ctx%fftw%blocks(b)%np_freq = ctx%fftw%np_freq
        ctx%fftw%blocks(b)%rate_x = rx
        ctx%fftw%blocks(b)%rate_y = ry
        ctx%fftw%blocks(b)%linear_rate = lr
        allocate(ctx%fftw%blocks(b)%lambda(ctx%fftw%np_freq, ctx%ny))
        allocate(ctx%fftw%blocks(b)%scale(ctx%fftw%np_freq, ctx%ny))
        do ky = 1, ctx%ny
          do kx = 1, ctx%fftw%np_freq
            ctx%fftw%blocks(b)%lambda(kx, ky) = lr - 4.0d0 * rx * sin2_x(kx) - 4.0d0 * ry * sin2_y(ky)
            ctx%fftw%blocks(b)%scale(kx, ky)  = 1.0d0 / dble(ncell)
          end do
        end do
      end do
      deallocate(sin2_x, sin2_y)

    else if (ctx%lin_kind == LIN_SEP_SPHERE) then
      ctx%fftw%nt = ctx%nt
      ctx%fftw%np = ctx%np
      ctx%fftw%np_freq = ctx%np / 2 + 1

      allocate(ctx%fftw%azimuth(ctx%nt), ctx%fftw%north(ctx%nt), ctx%fftw%south(ctx%nt))
      allocate(ctx%fftw%diag_sum(ctx%nt), ctx%fftw%sin2_m(ctx%fftw%np_freq))
      allocate(ctx%fftw%l_mult(ctx%fftw%np_freq, ctx%nt))
      allocate(ctx%fftw%inv_u_diag(ctx%fftw%np_freq, ctx%nt))
      allocate(ctx%fftw%sup_gamma(ctx%nt))
      ctx%fftw%l_mult = 0.0d0
      ctx%fftw%inv_u_diag = 0.0d0
      ctx%fftw%sup_gamma = 0.0d0

      do r = 1, ctx%nt
        rc = int(r - 1, c_int64_t) * int(ctx%np, c_int64_t)
        diag_r = get_csc_entry(ctx, rc, rc)
        az     = get_csc_entry(ctx, rc, rc + 1_c_int64_t)
        if (r > 1) then
          no_v = get_csc_entry(ctx, rc, int(r - 2, c_int64_t) * int(ctx%np, c_int64_t))
        else
          no_v = 0.0d0
        end if
        if (r < ctx%nt) then
          so_v = get_csc_entry(ctx, rc, int(r, c_int64_t) * int(ctx%np, c_int64_t))
        else
          so_v = 0.0d0
        end if
        ctx%fftw%azimuth(r)  = az
        ctx%fftw%north(r)    = no_v
        ctx%fftw%south(r)    = so_v
        ctx%fftw%diag_sum(r) = diag_r + 2.0d0 * az
      end do

      do m = 1, ctx%fftw%np_freq
        s = sin(V_PI * dble(m - 1) / dble(ctx%np))
        ctx%fftw%sin2_m(m) = s * s
      end do

      ctx%fftw%real_cptr = fftw_alloc_real(int(ctx%nt * ctx%np, c_size_t))
      ctx%fftw%freq_cptr = fftw_alloc_complex(int(ctx%nt * ctx%fftw%np_freq, c_size_t))
      call c_f_pointer(ctx%fftw%real_cptr, ctx%fftw%real_1d, [ctx%nt * ctx%np])
      call c_f_pointer(ctx%fftw%real_cptr, ctx%fftw%real_2d, [ctx%np, ctx%nt])
      call c_f_pointer(ctx%fftw%freq_cptr, ctx%fftw%freq_2d, [ctx%fftw%np_freq, ctx%nt])

      n_arr(1)     = int(ctx%np, c_int)
      inemb_r2c(1) = int(ctx%np, c_int)
      onemb_r2c(1) = int(ctx%fftw%np_freq, c_int)
      ctx%fftw%plan_sph_r2c = fftw_plan_many_dft_r2c( &
        1_c_int, n_arr, int(ctx%nt, c_int), &
        ctx%fftw%real_1d, inemb_r2c, 1_c_int, int(ctx%np, c_int), &
        ctx%fftw%freq_2d, onemb_r2c, 1_c_int, int(ctx%fftw%np_freq, c_int), &
        FFTW_MEASURE)
      ctx%fftw%plan_sph_c2r = fftw_plan_many_dft_c2r( &
        1_c_int, n_arr, int(ctx%nt, c_int), &
        ctx%fftw%freq_2d, onemb_r2c, 1_c_int, int(ctx%fftw%np_freq, c_int), &
        ctx%fftw%real_1d, inemb_r2c, 1_c_int, int(ctx%np, c_int), &
        FFTW_MEASURE)
    end if

    ctx%fftw%setup_ms = (c_monotonic_sec() - t0) * 1000.0d0
  end subroutine build_fftw_plan_data

  subroutine fftw_prepare_gamma(pd, gamma)
    type(FftwPlanData), intent(inout) :: pd
    real(c_double), intent(in) :: gamma
    real(c_double) :: inv_ncell, d0_base, az0, diag, sub, sup_prev, dr_base, azr, lm, u_diag
    integer :: b, kx, ky, r, m

    if (pd%kind == LIN_SEP_2D .or. pd%kind == LIN_SEP_BLK2D) then
      inv_ncell = 1.0d0 / dble(pd%nx * pd%ny)
      do b = 1, pd%nblocks
        do ky = 1, pd%ny
          do kx = 1, pd%np_freq
            pd%blocks(b)%scale(kx, ky) = inv_ncell / (1.0d0 - gamma * pd%blocks(b)%lambda(kx, ky))
          end do
        end do
      end do
    else if (pd%kind == LIN_SEP_SPHERE) then
      do r = 1, pd%nt
        pd%sup_gamma(r) = -gamma * pd%south(r)
      end do
      d0_base = pd%diag_sum(1)
      az0     = pd%azimuth(1)
      do m = 1, pd%np_freq
        diag = 1.0d0 - gamma * (d0_base - 4.0d0 * az0 * pd%sin2_m(m))
        pd%inv_u_diag(m, 1) = 1.0d0 / diag
      end do
      do r = 2, pd%nt
        sub      = -gamma * pd%north(r)
        sup_prev = pd%sup_gamma(r - 1)
        dr_base  = pd%diag_sum(r)
        azr      = pd%azimuth(r)
        do m = 1, pd%np_freq
          lm     = sub * pd%inv_u_diag(m, r - 1)
          diag   = 1.0d0 - gamma * (dr_base - 4.0d0 * azr * pd%sin2_m(m))
          u_diag = diag - lm * sup_prev
          pd%l_mult(m, r)     = lm
          pd%inv_u_diag(m, r) = 1.0d0 / u_diag
        end do
      end do
    end if
  end subroutine fftw_prepare_gamma

  subroutine fftw_apply_solve(pd, b_vec, x_vec)
    type(FftwPlanData), intent(inout) :: pd
    real(c_double), intent(in)  :: b_vec(*)
    real(c_double), intent(out) :: x_vec(*)
    integer :: blk, ncell, off, kx, ky, r, m
    real(c_double) :: inv_np, sp

    if (pd%kind == LIN_SEP_2D .or. pd%kind == LIN_SEP_BLK2D) then
      ncell = pd%nx * pd%ny
      do blk = 1, pd%nblocks
        off = (blk - 1) * ncell
        pd%real_1d(1:ncell) = b_vec(off + 1 : off + ncell)
        call fftw_execute_dft_r2c(pd%plan_2d_r2c, pd%real_2d, pd%freq_2d)
        do ky = 1, pd%ny
          do kx = 1, pd%np_freq
            pd%freq_2d(kx, ky) = pd%freq_2d(kx, ky) * pd%blocks(blk)%scale(kx, ky)
          end do
        end do
        call fftw_execute_dft_c2r(pd%plan_2d_c2r, pd%freq_2d, pd%real_2d)
        x_vec(off + 1 : off + ncell) = pd%real_1d(1:ncell)
      end do
    else if (pd%kind == LIN_SEP_SPHERE) then
      ncell = pd%nt * pd%np
      inv_np = 1.0d0 / dble(pd%np)
      pd%real_1d(1:ncell) = b_vec(1:ncell)
      call fftw_execute_dft_r2c(pd%plan_sph_r2c, pd%real_1d, pd%freq_2d)

      ! Forward Thomas sweep (unit stride in m)
      do m = 1, pd%np_freq
        pd%freq_2d(m, 1) = pd%freq_2d(m, 1) * inv_np
      end do
      do r = 2, pd%nt
        do m = 1, pd%np_freq
          pd%freq_2d(m, r) = pd%freq_2d(m, r) * inv_np - pd%l_mult(m, r) * pd%freq_2d(m, r - 1)
        end do
      end do

      ! Backward Thomas sweep (unit stride in m)
      do m = 1, pd%np_freq
        pd%freq_2d(m, pd%nt) = pd%freq_2d(m, pd%nt) * pd%inv_u_diag(m, pd%nt)
      end do
      do r = pd%nt - 1, 1, -1
        sp = pd%sup_gamma(r)
        do m = 1, pd%np_freq
          pd%freq_2d(m, r) = (pd%freq_2d(m, r) - sp * pd%freq_2d(m, r + 1)) * pd%inv_u_diag(m, r)
        end do
      end do

      call fftw_execute_dft_c2r(pd%plan_sph_c2r, pd%freq_2d, pd%real_1d)
      x_vec(1:ncell) = pd%real_1d(1:ncell)
    end if
  end subroutine fftw_apply_solve

  subroutine free_fftw_plan_data(pd)
    type(FftwPlanData), intent(inout) :: pd
    if (c_associated(pd%plan_2d_r2c))  call fftw_destroy_plan(pd%plan_2d_r2c)
    if (c_associated(pd%plan_2d_c2r))  call fftw_destroy_plan(pd%plan_2d_c2r)
    if (c_associated(pd%plan_sph_r2c)) call fftw_destroy_plan(pd%plan_sph_r2c)
    if (c_associated(pd%plan_sph_c2r)) call fftw_destroy_plan(pd%plan_sph_c2r)
    if (c_associated(pd%real_cptr))    call fftw_free(pd%real_cptr)
    if (c_associated(pd%freq_cptr))    call fftw_free(pd%freq_cptr)
    pd%plan_2d_r2c  = c_null_ptr
    pd%plan_2d_c2r  = c_null_ptr
    pd%plan_sph_r2c = c_null_ptr
    pd%plan_sph_c2r = c_null_ptr
    pd%real_cptr    = c_null_ptr
    pd%freq_cptr    = c_null_ptr
  end subroutine free_fftw_plan_data

  subroutine load_all_cases(fixtures_dir, cases)
    character(len=*), intent(in) :: fixtures_dir
    type(CaseCtx), intent(out) :: cases(NUM_CASES)
    integer :: ci, k
    integer(c_int64_t) :: j, ks, ke
    character(len=512) :: path
    real(c_double), allocatable :: yref_flat(:)
    real(c_double) :: gsum, gmax, v_plus, v_minus, x_coord, dx_c

    ! Configure all 10 cases matching manifest.json
    cases(1)%id = 'IMEX-1'; cases(1)%case_kind = CASE_IMEX1; cases(1)%lin_kind = LIN_SEP_BLK2D
    cases(1)%n = 8192; cases(1)%tf = 0.5d0; cases(1)%nx = 64; cases(1)%ny = 64; cases(1)%npdes = 2
    cases(1)%autonomous = .true.; cases(1)%supports_krylov = .false.; cases(1)%irkc_eligible = .true.
    cases(1)%rodas_eligible = .false.; cases(1)%pirock_has_adv = .false.; cases(1)%ntargets = 3

    cases(2)%id = 'IMEX-2'; cases(2)%case_kind = CASE_IMEX2; cases(2)%lin_kind = LIN_SEP_BLK2D
    cases(2)%n = 8192; cases(2)%tf = 0.5d0; cases(2)%nx = 64; cases(2)%ny = 64; cases(2)%npdes = 2
    cases(2)%autonomous = .true.; cases(2)%supports_krylov = .false.; cases(2)%irkc_eligible = .true.
    cases(2)%rodas_eligible = .false.; cases(2)%pirock_has_adv = .false.; cases(2)%ntargets = 3

    cases(3)%id = 'IMEX-3'; cases(3)%case_kind = CASE_IMEX3; cases(3)%lin_kind = LIN_SEP_2D
    cases(3)%n = 4096; cases(3)%tf = 0.5d0; cases(3)%nx = 64; cases(3)%ny = 64; cases(3)%npdes = 1
    cases(3)%autonomous = .true.; cases(3)%supports_krylov = .true.; cases(3)%irkc_eligible = .true.
    cases(3)%rodas_eligible = .false.; cases(3)%pirock_has_adv = .false.; cases(3)%ntargets = 3

    cases(4)%id = 'IMEX-4'; cases(4)%case_kind = CASE_IMEX4; cases(4)%lin_kind = LIN_SEP_SPHERE
    cases(4)%n = 4608; cases(4)%tf = 0.2d0; cases(4)%nt = 48; cases(4)%np = 96; cases(4)%npdes = 1
    cases(4)%autonomous = .true.; cases(4)%supports_krylov = .false.; cases(4)%irkc_eligible = .false.
    cases(4)%rodas_eligible = .false.; cases(4)%pirock_has_adv = .true.; cases(4)%ntargets = 3

    cases(5)%id = 'IMEX-5'; cases(5)%case_kind = CASE_IMEX5; cases(5)%lin_kind = LIN_SPARSE
    cases(5)%n = 512; cases(5)%tf = 0.2d0; cases(5)%npdes = 1
    cases(5)%autonomous = .true.; cases(5)%supports_krylov = .true.; cases(5)%irkc_eligible = .false.
    cases(5)%rodas_eligible = .true.; cases(5)%pirock_has_adv = .true.; cases(5)%ntargets = 3

    cases(6)%id = 'IMEX-6'; cases(6)%case_kind = CASE_IMEX6; cases(6)%lin_kind = LIN_SPARSE
    cases(6)%n = 256; cases(6)%tf = 0.5d0; cases(6)%npdes = 1
    cases(6)%autonomous = .false.; cases(6)%supports_krylov = .true.; cases(6)%irkc_eligible = .true.
    cases(6)%rodas_eligible = .true.; cases(6)%pirock_has_adv = .false.; cases(6)%ntargets = 3

    cases(7)%id = 'ADV-1'; cases(7)%case_kind = CASE_ADV1; cases(7)%lin_kind = LIN_SPARSE
    cases(7)%n = 512; cases(7)%tf = 0.15d0; cases(7)%npdes = 2
    cases(7)%autonomous = .true.; cases(7)%supports_krylov = .true.; cases(7)%irkc_eligible = .true.
    cases(7)%rodas_eligible = .true.; cases(7)%pirock_has_adv = .false.; cases(7)%ntargets = 3

    cases(8)%id = 'ADV-2'; cases(8)%case_kind = CASE_ADV2; cases(8)%lin_kind = LIN_SEP_2D
    cases(8)%n = 2304; cases(8)%tf = 0.35d0; cases(8)%nx = 48; cases(8)%ny = 48; cases(8)%npdes = 1
    cases(8)%autonomous = .true.; cases(8)%supports_krylov = .false.; cases(8)%irkc_eligible = .false.
    cases(8)%rodas_eligible = .false.; cases(8)%pirock_has_adv = .true.; cases(8)%ntargets = 3

    cases(9)%id = 'ADV-3'; cases(9)%case_kind = CASE_ADV3; cases(9)%lin_kind = LIN_SEP_2D
    cases(9)%n = 2304; cases(9)%tf = 0.4d0; cases(9)%nx = 48; cases(9)%ny = 48; cases(9)%npdes = 1
    cases(9)%autonomous = .true.; cases(9)%supports_krylov = .false.; cases(9)%irkc_eligible = .true.
    cases(9)%rodas_eligible = .false.; cases(9)%pirock_has_adv = .false.; cases(9)%ntargets = 4

    cases(10)%id = 'ADV-4'; cases(10)%case_kind = CASE_ADV4; cases(10)%lin_kind = LIN_SPARSE
    cases(10)%n = 512; cases(10)%tf = 0.3d0; cases(10)%npdes = 1
    cases(10)%autonomous = .false.; cases(10)%supports_krylov = .true.; cases(10)%irkc_eligible = .false.
    cases(10)%rodas_eligible = .true.; cases(10)%pirock_has_adv = .true.; cases(10)%ntargets = 3

    do ci = 1, NUM_CASES
      cases(ci)%t_eval(1) = 0.0d0
      do k = 1, 10
        cases(ci)%t_eval(k + 1) = cases(ci)%tf * (dble(k - 1) + 0.371d0) / 10.0d0
      end do
      cases(ci)%t_eval(NUM_EVAL) = cases(ci)%tf

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_y0.f64'
      call read_f64_file(path, cases(ci)%y0, cases(ci)%n)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_l_y0.f64'
      call read_f64_file(path, cases(ci)%l_y0, cases(ci)%n)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_n_y0.f64'
      call read_f64_file(path, cases(ci)%n_y0, cases(ci)%n)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_y_ref.f64'
      call read_f64_file(path, yref_flat, cases(ci)%n * int(NUM_EVAL, c_int64_t))
      allocate(cases(ci)%y_ref(cases(ci)%n, NUM_EVAL))
      cases(ci)%y_ref = reshape(yref_flat, [int(cases(ci)%n), NUM_EVAL])
      deallocate(yref_flat)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_col_ptr.i64'
      call read_i64_file(path, cases(ci)%col_ptr, cases(ci)%n + 1_c_int64_t)
      cases(ci)%nnz = cases(ci)%col_ptr(cases(ci)%n + 1_c_int64_t)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_row_idx.i64'
      call read_i64_file(path, cases(ci)%row_idx, cases(ci)%nnz)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_values.f64'
      call read_f64_file(path, cases(ci)%values, cases(ci)%nnz)

      write(path, '(a,a,a,a)') trim(fixtures_dir), '/', trim(cases(ci)%id), '_extra.f64'
      call read_f64_file(path, cases(ci)%extra, -1_c_int64_t)
      inquire(file=trim(path), size=j)
      cases(ci)%extra_len = j / 8_c_int64_t

      call build_augmented_A_csc(cases(ci))
      call build_interleaved_csc(cases(ci))
      call build_fftw_plan_data(cases(ci))

      ! Compute rigorous Gershgorin upper bound on spectral radius of L_csc (with 2% margin)
      gmax = 0.0d0
      do j = 1_c_int64_t, cases(ci)%n
        ks = cases(ci)%col_ptr(j) + 1_c_int64_t
        ke = cases(ci)%col_ptr(j + 1_c_int64_t)
        gsum = sum(abs(cases(ci)%values(ks:ke)))
        if (gsum > gmax) gmax = gsum
      end do
      cases(ci)%rho_diff = 1.02d0 * gmax

      if (cases(ci)%case_kind == CASE_IMEX4) then
        cases(ci)%rho_adv = 1.02d0 * (0.5d0 / (2.0d0 * V_PI / dble(cases(ci)%np)))
      else if (cases(ci)%case_kind == CASE_IMEX5) then
        ! Burgers advection spectral radius bound max|y|/dx (y<=0.73 -> 1.1/dx safe bound)
        cases(ci)%rho_adv = 1.1d0 * dble(cases(ci)%n)
      else if (cases(ci)%case_kind == CASE_ADV2) then
        cases(ci)%rho_adv = 1.02d0 * (2.5d0 * dble(cases(ci)%nx) + 1.75d0 * dble(cases(ci)%ny))
      else if (cases(ci)%case_kind == CASE_ADV4) then
        cases(ci)%adv4_diag = get_csc_entry(cases(ci), 0_c_int64_t, 0_c_int64_t)
        v_plus  = get_csc_entry(cases(ci), 1_c_int64_t, 0_c_int64_t)
        v_minus = get_csc_entry(cases(ci), cases(ci)%n - 1_c_int64_t, 0_c_int64_t)
        cases(ci)%adv4_diff_off = 0.5d0 * (v_plus + v_minus)
        cases(ci)%adv4_adv_rate = 0.5d0 * (v_plus - v_minus)
        cases(ci)%rho_diff = 1.02d0 * (abs(cases(ci)%adv4_diag) + 2.0d0 * abs(cases(ci)%adv4_diff_off))
        cases(ci)%rho_adv  = 1.02d0 * (2.0d0 * abs(cases(ci)%adv4_adv_rate))
        allocate(cases(ci)%adv4_gauss(cases(ci)%n))
        do j = 1_c_int64_t, cases(ci)%n
          x_coord = dble(j - 1_c_int64_t) / dble(cases(ci)%n)
          dx_c    = x_coord - 0.5d0
          cases(ci)%adv4_gauss(j) = exp(-80.0d0 * dx_c * dx_c)
        end do
      end if
    end do
  end subroutine load_all_cases

  ! --------------------------------------------------------------------------
  ! CSC Matvec (species-major) & Interleaved Matvec
  ! --------------------------------------------------------------------------
  subroutine apply_L_csc_raw(ctx, x, out)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in)  :: x(*)
    real(c_double), intent(out) :: out(*)
    integer(c_int64_t) :: n, col, k, ks, ke
    real(c_double) :: xc

    n = ctx%n
    out(1:n) = 0.0d0
    do col = 1_c_int64_t, n
      xc = x(col)
      ks = ctx%col_ptr(col) + 1_c_int64_t
      ke = ctx%col_ptr(col + 1_c_int64_t)
      do k = ks, ke
        out(ctx%row_idx(k) + 1_c_int64_t) = out(ctx%row_idx(k) + 1_c_int64_t) + ctx%values(k) * xc
      end do
    end do
  end subroutine apply_L_csc_raw

  subroutine apply_L_interleaved(ctx, x_int, out_int)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in)  :: x_int(*)
    real(c_double), intent(out) :: out_int(*)
    integer(c_int64_t) :: n, col, k, ks, ke
    real(c_double) :: xc

    n = ctx%n
    out_int(1:n) = 0.0d0
    do col = 1_c_int64_t, n
      xc = x_int(col)
      ks = ctx%li_col_ptr(col)
      ke = ctx%li_col_ptr(col + 1_c_int64_t) - 1_c_int64_t
      do k = ks, ke
        out_int(ctx%li_row_idx(k)) = out_int(ctx%li_row_idx(k)) + ctx%li_vals(k) * xc
      end do
    end do
  end subroutine apply_L_interleaved

  ! Symmetric pure-diffusion operator for PIROCK (splits ADV-4 skew advection into FA)
  subroutine eval_pirock_diffusion(ctx, y_int, dy_int)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in)  :: y_int(*)
    real(c_double), intent(out) :: dy_int(*)
    integer(c_int64_t) :: n, i, prev, nxt
    real(c_double) :: d0, doff

    if (ctx%case_kind == CASE_ADV4) then
      n = ctx%n
      d0   = ctx%adv4_diag
      doff = ctx%adv4_diff_off
      do i = 1_c_int64_t, n
        prev = i - 1_c_int64_t
        if (prev < 1_c_int64_t) prev = n
        nxt = i + 1_c_int64_t
        if (nxt > n) nxt = 1_c_int64_t
        dy_int(i) = d0 * y_int(i) + doff * (y_int(prev) + y_int(nxt))
      end do
    else
      call apply_L_interleaved(ctx, y_int, dy_int)
    end if
  end subroutine eval_pirock_diffusion

  ! Explicit advection operator FA for PIROCK (IMEX-4, IMEX-5, ADV-2, ADV-4)
  subroutine eval_pirock_advection(ctx, t, y_int, dy_int)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in)  :: y_int(*)
    real(c_double), intent(out) :: dy_int(*)
    integer :: r, x, row, idx, prev, nxt, ix, iy, ym, yp, left, right, down, up, nx, ny, nt, np
    integer(c_int64_t) :: n, i, p64, n64
    real(c_double) :: adv_coeff, dx, dy, burg_scale, cx, cy, arate, yn, ypv

    n = ctx%n
    select case (ctx%case_kind)
      case (CASE_IMEX4)
        nt = ctx%nt; np = ctx%np
        adv_coeff = 0.5d0 / (2.0d0 * (2.0d0 * V_PI / dble(np)))
        do r = 0, nt - 1
          row = r * np
          do x = 0, np - 1
            idx  = row + x + 1
            prev = row + mod(x + np - 1, np) + 1
            nxt  = row + mod(x + 1, np) + 1
            dy_int(idx) = -adv_coeff * (y_int(nxt) - y_int(prev))
          end do
        end do
      case (CASE_IMEX5)
        dx = 1.0d0 / dble(n)
        burg_scale = 0.5d0 / (2.0d0 * dx)
        do i = 1_c_int64_t, n
          p64 = i - 1_c_int64_t; if (p64 < 1_c_int64_t) p64 = n
          n64 = i + 1_c_int64_t; if (n64 > n) n64 = 1_c_int64_t
          yn  = y_int(n64)
          ypv = y_int(p64)
          dy_int(i) = -burg_scale * (yn * yn - ypv * ypv)
        end do
      case (CASE_ADV2)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx); dy = 1.0d0 / dble(ny)
        cx = 2.5d0 / (2.0d0 * dx); cy = -1.75d0 / (2.0d0 * dy)
        do iy = 0, ny - 1
          ym  = mod(iy + ny - 1, ny) * nx
          yp  = mod(iy + 1, ny) * nx
          row = iy * nx
          do ix = 0, nx - 1
            idx   = row + ix + 1
            left  = row + mod(ix + nx - 1, nx) + 1
            right = row + mod(ix + 1, nx) + 1
            down  = ym + ix + 1
            up    = yp + ix + 1
            dy_int(idx) = -cx * (y_int(right) - y_int(left)) - cy * (y_int(up) - y_int(down))
          end do
        end do
      case (CASE_ADV4)
        arate = ctx%adv4_adv_rate
        do i = 1_c_int64_t, n
          p64 = i - 1_c_int64_t; if (p64 < 1_c_int64_t) p64 = n
          n64 = i + 1_c_int64_t; if (n64 > n) n64 = 1_c_int64_t
          dy_int(i) = arate * (y_int(p64) - y_int(n64))
        end do
      case default
        dy_int(1:n) = 0.0d0
    end select
  end subroutine eval_pirock_advection

  ! --------------------------------------------------------------------------
  ! Nonlinear N(t, y) (species-major) for FARKode & Parity Checks — All 10 Cases
  ! --------------------------------------------------------------------------
  subroutine eval_nonlinear_raw(ctx, t, y, out)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in)  :: y(*)
    real(c_double), intent(out) :: out(*)
    integer(c_int64_t) :: n, ncell, i, p64, n64
    integer :: r, x, row, idx, prev, nxt, ix, iy, ym, yp, left, right, down, up, nx, ny, nt, np
    real(c_double) :: u, v, uv2, u2v, adv_coeff, adv, dx, dy, burg_scale, yn, ypv
    real(c_double) :: ang, ys, dys, l_ys, ys_prev, ys_next, yi, cx, cy, dt_diff, pulse_t, src

    n = ctx%n
    select case (ctx%case_kind)
      case (CASE_IMEX1)
        ncell = n / 2_c_int64_t
        do i = 1_c_int64_t, ncell
          u = y(i)
          v = y(ncell + i)
          uv2 = u * v * v
          out(i)         = -uv2 + 0.04d0
          out(ncell + i) = uv2
        end do
      case (CASE_IMEX2)
        ncell = n / 2_c_int64_t
        do i = 1_c_int64_t, ncell
          u = y(i)
          v = y(ncell + i)
          u2v = u * u * v
          out(i)         = 1.0d0 + u2v
          out(ncell + i) = 2.5d0 * u - u2v
        end do
      case (CASE_IMEX3)
        do i = 1_c_int64_t, n
          u = y(i)
          out(i) = 5.0d0 * (u - u * u * u)
        end do
      case (CASE_IMEX4)
        nt = ctx%nt; np = ctx%np
        adv_coeff = 0.5d0 / (2.0d0 * (2.0d0 * V_PI / dble(np)))
        do r = 0, nt - 1
          row = r * np
          do x = 0, np - 1
            idx  = row + x + 1
            prev = row + mod(x + np - 1, np) + 1
            nxt  = row + mod(x + 1, np) + 1
            adv  = -adv_coeff * (y(nxt) - y(prev))
            out(idx) = adv + ctx%extra(idx) * y(idx) * (1.0d0 - y(idx))
          end do
        end do
      case (CASE_IMEX5)
        dx = 1.0d0 / dble(n)
        burg_scale = 0.5d0 / (2.0d0 * dx)
        do i = 1_c_int64_t, n
          p64 = i - 1_c_int64_t; if (p64 < 1_c_int64_t) p64 = n
          n64 = i + 1_c_int64_t; if (n64 > n) n64 = 1_c_int64_t
          yn  = y(n64)
          ypv = y(p64)
          adv = -burg_scale * (yn * yn - ypv * ypv)
          out(i) = adv + y(i) * (1.0d0 - y(i))
        end do
      case (CASE_IMEX6)
        do i = 1_c_int64_t, n
          ang = 2.0d0 * t + 0.1d0 * dble(i - 1_c_int64_t)
          ys  = 1.0d0 + 0.2d0 * sin(ang)
          dys = 0.4d0 * cos(ang)
          l_ys = ctx%extra(n + i) * ys
          if (i > 1_c_int64_t) then
            ys_prev = 1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(i - 2_c_int64_t))
            l_ys = l_ys + ctx%extra(2_c_int64_t * n + i - 1_c_int64_t) * ys_prev
          end if
          if (i < n) then
            ys_next = 1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(i))
            l_ys = l_ys + ctx%extra(2_c_int64_t * n + i) * ys_next
          end if
          yi = y(i)
          out(i) = dys - l_ys - ctx%extra(i) * (yi * yi * yi - ys * ys * ys)
        end do
      case (CASE_ADV1)
        ncell = n / 2_c_int64_t
        do i = 1_c_int64_t, ncell
          u = y(i)
          v = y(ncell + i)
          u2v = u * u * v
          out(i)         = 60.0d0 * (1.0d0 + u2v - 4.4d0 * u)
          out(ncell + i) = 60.0d0 * (3.4d0 * u - u2v)
        end do
      case (CASE_ADV2)
        nx = ctx%nx; ny = ctx%ny
        dx = 1.0d0 / dble(nx); dy = 1.0d0 / dble(ny)
        cx = 2.5d0 / (2.0d0 * dx); cy = -1.75d0 / (2.0d0 * dy)
        do iy = 0, ny - 1
          ym  = mod(iy + ny - 1, ny) * nx
          yp  = mod(iy + 1, ny) * nx
          row = iy * nx
          do ix = 0, nx - 1
            idx   = row + ix + 1
            left  = row + mod(ix + nx - 1, nx) + 1
            right = row + mod(ix + 1, nx) + 1
            down  = ym + ix + 1
            up    = yp + ix + 1
            out(idx) = -cx * (y(right) - y(left)) - cy * (y(up) - y(down)) + y(idx) * (1.0d0 - y(idx))
          end do
        end do
      case (CASE_ADV3)
        do i = 1_c_int64_t, n
          out(i) = 0.5d0 * sin(y(i))
        end do
      case (CASE_ADV4)
        dt_diff = t - 0.15d0
        pulse_t = 18.0d0 * exp(-400.0d0 * dt_diff * dt_diff)
        do i = 1_c_int64_t, n
          yi  = y(i)
          src = pulse_t * ctx%adv4_gauss(i) * (1.2d0 - yi)
          out(i) = yi * (1.0d0 - yi) * (yi - 0.25d0) + src
        end do
      case default
        out(1:n) = 0.0d0
    end select
  end subroutine eval_nonlinear_raw

  ! --------------------------------------------------------------------------
  ! Cell-Local Reaction & Analytical Cell Jacobian for IRKC & PIROCK
  ! ix is 1, 1+npdes, 1+2*npdes, ... (interleaved layout)
  ! --------------------------------------------------------------------------
  subroutine eval_reaction_cell(ctx, ix, npdes, t, yg, dyg, want_jac, jac)
    type(CaseCtx), intent(in) :: ctx
    integer, intent(in) :: ix, npdes
    real(c_double), intent(in) :: t
    real(c_double), intent(in) :: yg(npdes)
    real(c_double), intent(out) :: dyg(npdes)
    logical, intent(in) :: want_jac
    real(c_double), intent(out) :: jac(npdes, npdes)
    integer(c_int64_t) :: cell, n
    real(c_double) :: u, v, uv2, u2v, ang, ys, dys, l_ys, ys_prev, ys_next, qi
    real(c_double) :: dt_diff, pulse_t, pg

    cell = int((ix - 1) / npdes + 1, c_int64_t)
    n = ctx%n

    select case (ctx%case_kind)
      case (CASE_IMEX1)
        u = yg(1); v = yg(2)
        uv2 = u * v * v
        dyg(1) = -uv2 + 0.04d0
        dyg(2) = uv2
        if (want_jac) then
          jac(1, 1) = -v * v
          jac(1, 2) = -2.0d0 * u * v
          jac(2, 1) =  v * v
          jac(2, 2) =  2.0d0 * u * v
        end if
      case (CASE_IMEX2)
        u = yg(1); v = yg(2)
        u2v = u * u * v
        dyg(1) = 1.0d0 + u2v
        dyg(2) = 2.5d0 * u - u2v
        if (want_jac) then
          jac(1, 1) =  2.0d0 * u * v
          jac(1, 2) =  u * u
          jac(2, 1) =  2.5d0 - 2.0d0 * u * v
          jac(2, 2) = -u * u
        end if
      case (CASE_IMEX3)
        u = yg(1)
        dyg(1) = 5.0d0 * (u - u * u * u)
        if (want_jac) jac(1, 1) = 5.0d0 * (1.0d0 - 3.0d0 * u * u)
      case (CASE_IMEX4)
        u = yg(1)
        qi = ctx%extra(cell)
        dyg(1) = qi * u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = qi * (1.0d0 - 2.0d0 * u)
      case (CASE_IMEX5, CASE_ADV2)
        u = yg(1)
        dyg(1) = u * (1.0d0 - u)
        if (want_jac) jac(1, 1) = 1.0d0 - 2.0d0 * u
      case (CASE_IMEX6)
        u = yg(1)
        ang = 2.0d0 * t + 0.1d0 * dble(cell - 1_c_int64_t)
        ys  = 1.0d0 + 0.2d0 * sin(ang)
        dys = 0.4d0 * cos(ang)
        l_ys = ctx%extra(n + cell) * ys
        if (cell > 1_c_int64_t) then
          ys_prev = 1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(cell - 2_c_int64_t))
          l_ys = l_ys + ctx%extra(2_c_int64_t * n + cell - 1_c_int64_t) * ys_prev
        end if
        if (cell < n) then
          ys_next = 1.0d0 + 0.2d0 * sin(2.0d0 * t + 0.1d0 * dble(cell))
          l_ys = l_ys + ctx%extra(2_c_int64_t * n + cell) * ys_next
        end if
        qi = ctx%extra(cell)
        dyg(1) = dys - l_ys - qi * (u * u * u - ys * ys * ys)
        if (want_jac) jac(1, 1) = -3.0d0 * qi * u * u
      case (CASE_ADV1)
        u = yg(1); v = yg(2)
        u2v = u * u * v
        dyg(1) = 60.0d0 * (1.0d0 + u2v - 4.4d0 * u)
        dyg(2) = 60.0d0 * (3.4d0 * u - u2v)
        if (want_jac) then
          jac(1, 1) = 60.0d0 * (2.0d0 * u * v - 4.4d0)
          jac(1, 2) = 60.0d0 * (u * u)
          jac(2, 1) = 60.0d0 * (3.4d0 - 2.0d0 * u * v)
          jac(2, 2) = -60.0d0 * (u * u)
        end if
      case (CASE_ADV3)
        u = yg(1)
        dyg(1) = 0.5d0 * sin(u)
        if (want_jac) jac(1, 1) = 0.5d0 * cos(u)
      case (CASE_ADV4)
        u = yg(1)
        dt_diff = t - 0.15d0
        pulse_t = 18.0d0 * exp(-400.0d0 * dt_diff * dt_diff)
        pg = pulse_t * ctx%adv4_gauss(cell)
        dyg(1) = u * (1.0d0 - u) * (u - 0.25d0) + pg * (1.2d0 - u)
        if (want_jac) jac(1, 1) = (-3.0d0 * u * u + 2.5d0 * u - 0.25d0) - pg
      case default
        dyg = 0.0d0
        if (want_jac) jac = 0.0d0
    end select
  end subroutine eval_reaction_cell

  ! --------------------------------------------------------------------------
  ! Hairer RODAS Unsplit Analytical Jacobian & Time Derivative DFX
  ! (Eligible cases: IMEX-5, IMEX-6, ADV-1, ADV-4)
  ! --------------------------------------------------------------------------
  subroutine eval_full_rhs(ctx, t, y, dy, tmp)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in)  :: y(*)
    real(c_double), intent(out) :: dy(*)
    real(c_double), intent(inout) :: tmp(*)
    integer(c_int64_t) :: n
    n = ctx%n
    call apply_L_csc_raw(ctx, y, dy)
    call eval_nonlinear_raw(ctx, t, y, tmp)
    dy(1:n) = dy(1:n) + tmp(1:n)
  end subroutine eval_full_rhs

  subroutine eval_full_dfx(ctx, t, y, dfx)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in)  :: y(*)
    real(c_double), intent(out) :: dfx(*)
    integer(c_int64_t) :: n, i
    real(c_double) :: ang, ys, dys, d2ys, l_dys, dys_prev, dys_next, dt_diff, pulse_t, dpulse

    n = ctx%n
    dfx(1:n) = 0.0d0
    if (ctx%case_kind == CASE_IMEX6) then
      do i = 1_c_int64_t, n
        ang  = 2.0d0 * t + 0.1d0 * dble(i - 1_c_int64_t)
        ys   = 1.0d0 + 0.2d0 * sin(ang)
        dys  = 0.4d0 * cos(ang)
        d2ys = -0.8d0 * sin(ang)
        l_dys = ctx%extra(n + i) * dys
        if (i > 1_c_int64_t) then
          dys_prev = 0.4d0 * cos(2.0d0 * t + 0.1d0 * dble(i - 2_c_int64_t))
          l_dys = l_dys + ctx%extra(2_c_int64_t * n + i - 1_c_int64_t) * dys_prev
        end if
        if (i < n) then
          dys_next = 0.4d0 * cos(2.0d0 * t + 0.1d0 * dble(i))
          l_dys = l_dys + ctx%extra(2_c_int64_t * n + i) * dys_next
        end if
        dfx(i) = d2ys - l_dys + 3.0d0 * ctx%extra(i) * ys * ys * dys
      end do
    else if (ctx%case_kind == CASE_ADV4) then
      dt_diff = t - 0.15d0
      pulse_t = 18.0d0 * exp(-400.0d0 * dt_diff * dt_diff)
      dpulse  = pulse_t * (-800.0d0 * dt_diff)
      do i = 1_c_int64_t, n
        dfx(i) = dpulse * ctx%adv4_gauss(i) * (1.2d0 - y(i))
      end do
    end if
  end subroutine eval_full_dfx

  subroutine eval_full_jac_rodas(ctx, t, y, dfy, ldfy)
    type(CaseCtx), intent(in) :: ctx
    real(c_double), intent(in) :: t
    real(c_double), intent(in)  :: y(*)
    integer, intent(in) :: ldfy
    real(c_double), intent(out) :: dfy(ldfy, *)
    integer(c_int64_t) :: n, ncell, col, k, ks, ke, row, i, p64, n64
    real(c_double) :: dx, burg_scale, u, v, dt_diff, pulse_t

    n = ctx%n
    dfy(1:ldfy, 1:n) = 0.0d0

    if (ctx%case_kind == CASE_IMEX6) then
      ! Banded Jacobian MLJAC=1, MUJAC=1 => LDFY=3, DFY(row - col + 2, col)
      do col = 1_c_int64_t, n
        ks = ctx%col_ptr(col) + 1_c_int64_t
        ke = ctx%col_ptr(col + 1_c_int64_t)
        do k = ks, ke
          row = ctx%row_idx(k) + 1_c_int64_t
          dfy(int(row - col) + 2, col) = ctx%values(k)
        end do
        dfy(2, col) = dfy(2, col) - 3.0d0 * ctx%extra(col) * y(col) * y(col)
      end do
      return
    end if

    ! Dense Jacobian (IMEX-5, ADV-1, ADV-4): start from L_csc
    do col = 1_c_int64_t, n
      ks = ctx%col_ptr(col) + 1_c_int64_t
      ke = ctx%col_ptr(col + 1_c_int64_t)
      do k = ks, ke
        row = ctx%row_idx(k) + 1_c_int64_t
        dfy(row, col) = ctx%values(k)
      end do
    end do

    select case (ctx%case_kind)
      case (CASE_IMEX5)
        dx = 1.0d0 / dble(n)
        burg_scale = 0.5d0 / (2.0d0 * dx)
        do i = 1_c_int64_t, n
          p64 = i - 1_c_int64_t; if (p64 < 1_c_int64_t) p64 = n
          n64 = i + 1_c_int64_t; if (n64 > n) n64 = 1_c_int64_t
          dfy(i, n64) = dfy(i, n64) - 2.0d0 * burg_scale * y(n64)
          dfy(i, p64) = dfy(i, p64) + 2.0d0 * burg_scale * y(p64)
          dfy(i, i)   = dfy(i, i)   + (1.0d0 - 2.0d0 * y(i))
        end do
      case (CASE_ADV1)
        ncell = n / 2_c_int64_t
        do i = 1_c_int64_t, ncell
          u = y(i)
          v = y(ncell + i)
          dfy(i, i)                 = dfy(i, i)                 + 60.0d0 * (2.0d0 * u * v - 4.4d0)
          dfy(i, ncell + i)         = dfy(i, ncell + i)         + 60.0d0 * (u * u)
          dfy(ncell + i, i)         = dfy(ncell + i, i)         + 60.0d0 * (3.4d0 - 2.0d0 * u * v)
          dfy(ncell + i, ncell + i) = dfy(ncell + i, ncell + i) - 60.0d0 * (u * u)
        end do
      case (CASE_ADV4)
        dt_diff = t - 0.15d0
        pulse_t = 18.0d0 * exp(-400.0d0 * dt_diff * dt_diff)
        do i = 1_c_int64_t, n
          u = y(i)
          dfy(i, i) = dfy(i, i) + (-3.0d0 * u * u + 2.5d0 * u - 0.25d0) - pulse_t * ctx%adv4_gauss(i)
        end do
    end select
  end subroutine eval_full_jac_rodas

  ! --------------------------------------------------------------------------
  ! Species-Major <-> Cell-Interleaved Permutations (for npdes == 2)
  ! --------------------------------------------------------------------------
  subroutine to_interleaved(npdes, n, y_sm, y_int)
    integer, intent(in) :: npdes
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in)  :: y_sm(n)
    real(c_double), intent(out) :: y_int(n)
    integer(c_int64_t) :: i, ncell

    if (npdes == 1) then
      y_int = y_sm
    else
      ncell = n / 2_c_int64_t
      do i = 1_c_int64_t, ncell
        y_int(2_c_int64_t * i - 1_c_int64_t) = y_sm(i)
        y_int(2_c_int64_t * i)               = y_sm(ncell + i)
      end do
    end if
  end subroutine to_interleaved

  subroutine from_interleaved(npdes, n, y_int, y_sm)
    integer, intent(in) :: npdes
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in)  :: y_int(n)
    real(c_double), intent(out) :: y_sm(n)
    integer(c_int64_t) :: i, ncell

    if (npdes == 1) then
      y_sm = y_int
    else
      ncell = n / 2_c_int64_t
      do i = 1_c_int64_t, ncell
        y_sm(i)         = y_int(2_c_int64_t * i - 1_c_int64_t)
        y_sm(ncell + i) = y_int(2_c_int64_t * i)
      end do
    end if
  end subroutine from_interleaved

  ! --------------------------------------------------------------------------
  ! Error Norms & Finite Checks
  ! --------------------------------------------------------------------------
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

  real(c_double) function vec_inf_norm(a, n)
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in) :: a(n)
    integer(c_int64_t) :: i
    real(c_double) :: v
    vec_inf_norm = 0.0d0
    do i = 1_c_int64_t, n
      v = abs(a(i))
      if (.not. ieee_is_finite(v)) then
        vec_inf_norm = ieee_value(0.0d0, ieee_positive_inf)
        return
      end if
      if (v > vec_inf_norm) vec_inf_norm = v
    end do
  end function vec_inf_norm

  real(c_double) function vec_diff_inf_norm(a, b, n)
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in) :: a(n), b(n)
    integer(c_int64_t) :: i
    real(c_double) :: v
    vec_diff_inf_norm = 0.0d0
    do i = 1_c_int64_t, n
      v = abs(a(i) - b(i))
      if (.not. ieee_is_finite(v)) then
        vec_diff_inf_norm = ieee_value(0.0d0, ieee_positive_inf)
        return
      end if
      if (v > vec_diff_inf_norm) vec_diff_inf_norm = v
    end do
  end function vec_diff_inf_norm

  real(c_double) function rel_l2_err_vec(a, b, n)
    integer(c_int64_t), intent(in) :: n
    real(c_double), intent(in) :: a(n), b(n)
    integer(c_int64_t) :: i
    real(c_double) :: d, diff_sq, norm_sq, norm_b, denom
    diff_sq = 0.0d0
    norm_sq = 0.0d0
    do i = 1_c_int64_t, n
      d = a(i) - b(i)
      diff_sq = diff_sq + d * d
      norm_sq = norm_sq + b(i) * b(i)
    end do
    if (.not. ieee_is_finite(diff_sq) .or. .not. ieee_is_finite(norm_sq)) then
      rel_l2_err_vec = ieee_value(0.0d0, ieee_positive_inf)
      return
    end if
    norm_b = sqrt(norm_sq)
    denom  = max(1.0d0, norm_b)
    rel_l2_err_vec = sqrt(diff_sq) / denom
  end function rel_l2_err_vec

end module fortran_imex_cases
