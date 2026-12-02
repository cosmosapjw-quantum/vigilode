#!/usr/bin/env julia
#=
Adversarial External Comparison: Julia SciML (OrdinaryDiffEq / FFTW / SparseArrays)
against VigilODE IMEX-FRG across IMEX-1..6 and ADV-1..4.

CLI:
  julia --project=/tmp/imex_adversarial_ext/julia_proj julia_sciml_imex_bench.jl \
      --fixtures /tmp/imex_adversarial_ext/fixtures \
      --out /tmp/imex_adversarial_ext/julia_results.json \
      [--self-verify] [--cases IMEX-1,IMEX-2,...] [--warmups 2] [--blocks 7] [--wall-cap 10.0]
=#

using JSON3
using SciMLBase
using OrdinaryDiffEq
using OrdinaryDiffEqSDIRK
using OrdinaryDiffEqBDF
using FFTW
using Sundials
using SparseArrays
using LinearAlgebra
using Statistics
using SHA
using Logging

FFTW.set_num_threads(1)
LinearAlgebra.BLAS.set_num_threads(1)

const LS_MOD = [m for (k, m) in Base.loaded_modules if k.name == "LinearSolve"][1]
const NL_MOD = [m for (k, m) in Base.loaded_modules if k.name == "OrdinaryDiffEqNonlinearSolve"][1]

const TARGETS = [1e-4, 1e-6, 1e-8]
const ADAPTIVE_RTOLS = [1e-2, 3e-3, 1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
const FIXED_NSTEPS = [20, 40, 80, 160, 320, 640, 1280, 2560, 5120]
const MAX_ITERS = 50_000

const SEPARABLE_2D_META = Dict(
    "IMEX-1" => (nx=64, ny=64, nspec=2),
    "IMEX-2" => (nx=64, ny=64, nspec=2),
    "IMEX-3" => (nx=64, ny=64, nspec=1),
    "ADV-2"  => (nx=48, ny=48, nspec=1),
    "ADV-3"  => (nx=48, ny=48, nspec=1),
)

struct WallCapExceeded <: Exception
    elapsed_sec::Float64
end

struct CaseFixture
    case_id::String
    n::Int
    tf::Float64
    autonomous::Bool
    t_eval::Vector{Float64}
    y0::Vector{Float64}
    l_y0::Vector{Float64}
    n_y0::Vector{Float64}
    ref_y::Matrix{Float64} # (n, length(t_eval))
    L_csc::SparseMatrixCSC{Float64, Int}
    extra_f64::Vector{Float64}
end

# ---------------------------------------------------------------------------
# Binary & Manifest Fixture Loading
# ---------------------------------------------------------------------------

function read_bin_f64(path::AbstractString)::Vector{Float64}
    bytes = read(path)
    length(bytes) % 8 == 0 || error("Invalid .f64 byte length ($(length(bytes))) at $path")
    arr = Vector{Float64}(undef, div(length(bytes), 8))
    read!(IOBuffer(bytes), arr)
    return ltoh.(arr)
end

function read_bin_i64(path::AbstractString)::Vector{Int64}
    bytes = read(path)
    length(bytes) % 8 == 0 || error("Invalid .i64 byte length ($(length(bytes))) at $path")
    arr = Vector{Int64}(undef, div(length(bytes), 8))
    read!(IOBuffer(bytes), arr)
    return ltoh.(arr)
end

function resolve_path_candidates(entry, fixtures_dir::AbstractString, case_id::AbstractString, keys::Vector{Symbol}, suffixes::Vector{String})
    for k in keys
        if haskey(entry, k) && entry[k] !== nothing
            p = String(entry[k])
            return isabspath(p) ? p : joinpath(fixtures_dir, p)
        end
    end
    if haskey(entry, :files) && entry[:files] !== nothing
        fdict = entry[:files]
        for k in keys
            if haskey(fdict, k) && fdict[k] !== nothing
                p = String(fdict[k])
                return isabspath(p) ? p : joinpath(fixtures_dir, p)
            end
        end
    end
    for suf in suffixes
        c1 = joinpath(fixtures_dir, "$(case_id)_$(suf)")
        isfile(c1) && return c1
        c2 = joinpath(fixtures_dir, case_id, suf)
        isfile(c2) && return c2
    end
    return nothing
end

function load_fixtures(fixtures_dir::AbstractString)::Vector{CaseFixture}
    manifest_path = joinpath(fixtures_dir, "manifest.json")
    isfile(manifest_path) || error("Missing manifest.json at $manifest_path")
    raw = JSON3.read(read(manifest_path, String))

    entries = Tuple{String, Any}[]
    if raw isa JSON3.Object
        if haskey(raw, :cases)
            c = raw[:cases]
            if c isa JSON3.Array
                for item in c
                    cid = String(get(item, :case_id, get(item, :id, "")))
                    push!(entries, (cid, item))
                end
            elseif c isa JSON3.Object
                for (k, item) in pairs(c)
                    cid = String(get(item, :case_id, get(item, :id, String(k))))
                    push!(entries, (cid, item))
                end
            end
        elseif haskey(raw, :problems)
            for item in raw[:problems]
                cid = String(get(item, :case_id, get(item, :id, "")))
                push!(entries, (cid, item))
            end
        else
            for (k, item) in pairs(raw)
                cid = String(get(item, :case_id, get(item, :id, String(k))))
                push!(entries, (cid, item))
            end
        end
    elseif raw isa JSON3.Array
        for item in raw
            cid = String(get(item, :case_id, get(item, :id, "")))
            push!(entries, (cid, item))
        end
    end

    fixtures = CaseFixture[]
    for (cid, entry) in entries
        isempty(cid) && error("Fixture entry missing case_id/id")
        n = Int(entry[:n])
        tf = Float64(entry[:tf])
        autonomous = Bool(get(entry, :autonomous, cid != "IMEX-6" && cid != "ADV-4"))

        t_eval = if haskey(entry, :t_eval) && entry[:t_eval] isa JSON3.Array
            Float64.(collect(entry[:t_eval]))
        else
            tp = resolve_path_candidates(entry, fixtures_dir, cid, [:t_eval_file, :t_eval_path, :t_eval], ["t_eval.f64"])
            tp === nothing ? collect(range(0.0, tf; length=11)) : read_bin_f64(tp)
        end

        y0_p = resolve_path_candidates(entry, fixtures_dir, cid, [:y0_file, :y0_path, :y0], ["y0.f64"])
        ly0_p = resolve_path_candidates(entry, fixtures_dir, cid, [:l_y0_file, :l_y0_path, :l_y0], ["l_y0.f64"])
        ny0_p = resolve_path_candidates(entry, fixtures_dir, cid, [:n_y0_file, :n_y0_path, :n_y0], ["n_y0.f64"])
        ref_p = resolve_path_candidates(entry, fixtures_dir, cid, [:ref_y_file, :y_ref_file, :ref_y_path, :ref_y, :y_ref], ["ref_y.f64", "y_ref.f64"])
        cp_p = resolve_path_candidates(entry, fixtures_dir, cid, [:col_ptr_file, :l_col_ptr_file, :col_ptr], ["col_ptr.i64", "l_col_ptr.i64"])
        ri_p = resolve_path_candidates(entry, fixtures_dir, cid, [:row_idx_file, :l_row_idx_file, :row_idx], ["row_idx.i64", "l_row_idx.i64"])
        val_p = resolve_path_candidates(entry, fixtures_dir, cid, [:values_file, :l_values_file, :values], ["values.f64", "l_values.f64"])
        ext_p = resolve_path_candidates(entry, fixtures_dir, cid, [:extra_f64_file, :extra_file, :extra_f64, :extra], ["extra_f64.f64", "extra.f64"])

        for (lbl, p) in [("y0", y0_p), ("l_y0", ly0_p), ("n_y0", ny0_p), ("ref_y", ref_p), ("col_ptr", cp_p), ("row_idx", ri_p), ("values", val_p)]
            p === nothing && error("Case $cid missing fixture path for $lbl")
        end

        y0 = read_bin_f64(y0_p)
        l_y0 = read_bin_f64(ly0_p)
        n_y0 = read_bin_f64(ny0_p)
        ref_flat = read_bin_f64(ref_p)
        col_ptr = read_bin_i64(cp_p)
        row_idx = read_bin_i64(ri_p)
        values = read_bin_f64(val_p)
        extra_f64 = ext_p === nothing ? Float64[] : read_bin_f64(ext_p)

        length(y0) == n || error("$cid: y0 length $(length(y0)) != n=$n")
        length(l_y0) == n || error("$cid: l_y0 length $(length(l_y0)) != n=$n")
        length(n_y0) == n || error("$cid: n_y0 length $(length(n_y0)) != n=$n")
        length(ref_flat) == n * length(t_eval) || error("$cid: ref_y length $(length(ref_flat)) != n*nt=$(n * length(t_eval))")
        length(col_ptr) == n + 1 || error("$cid: col_ptr length $(length(col_ptr)) != n+1=$(n + 1)")
        length(row_idx) == length(values) || error("$cid: row_idx/values length mismatch")

        ref_y = reshape(ref_flat, n, length(t_eval))
        L_csc = SparseMatrixCSC(n, n, Int.(col_ptr) .+ 1, Int.(row_idx) .+ 1, values)
        push!(fixtures, CaseFixture(cid, n, tf, autonomous, t_eval, y0, l_y0, n_y0, ref_y, L_csc, extra_f64))
    end
    return fixtures
end

# ---------------------------------------------------------------------------
# Zero-Allocation Typed Nonlinear Callbacks f2!(du, u, p, t)
# ---------------------------------------------------------------------------

struct ImexNonlinearFn
    case_tag::Symbol
    n::Int
    extra::Vector{Float64}
    t_start_ns::Base.RefValue{UInt64}
    wall_cap_ns::UInt64
    cap_enabled::Base.RefValue{Bool}
    call_count::Base.RefValue{Int}
end

function make_nonlinear_fn(case_id::String, n::Int, extra::Vector{Float64}, wall_cap_sec::Float64)
    tag = Symbol(replace(case_id, "-" => "_"))
    return ImexNonlinearFn(
        tag,
        n,
        extra,
        Ref(UInt64(0)),
        UInt64(round(wall_cap_sec * 1e9)),
        Ref(false),
        Ref(0),
    )
end

@inline function check_wall_cap!(fn::ImexNonlinearFn)
    if fn.cap_enabled[]
        c = fn.call_count[] + 1
        fn.call_count[] = c
        if c == 1
            fn.t_start_ns[] = time_ns()
        elseif (c & 7) == 0
            elapsed = time_ns() - fn.t_start_ns[]
            if elapsed > fn.wall_cap_ns
                throw(WallCapExceeded(elapsed / 1e9))
            end
        end
    end
    return nothing
end

struct SparseLinearFn
    A::SparseMatrixCSC{Float64, Int}
    phys_fn::ImexNonlinearFn
end
function (lf::SparseLinearFn)(du, u, p, t)
    check_wall_cap!(lf.phys_fn)
    mul!(du, lf.A, u)
    return nothing
end

struct ConstSparseJacFn
    nzval::Vector{Float64}
    phys_fn::ImexNonlinearFn
end
function (jf::ConstSparseJacFn)(J, u, p, t)
    check_wall_cap!(jf.phys_fn)
    copyto!(J.nzval, jf.nzval)
    return nothing
end

struct DiagLinearFn
    lam::Vector{ComplexF64}
    phys_fn::ImexNonlinearFn
end
function (df::DiagLinearFn)(du, u, p, t)
    check_wall_cap!(df.phys_fn)
    @inbounds for i in eachindex(du, df.lam)
        du[i] = df.lam[i] * u[i]
    end
    return nothing
end

struct ConstDiagJacFn
    diag::Vector{ComplexF64}
    phys_fn::ImexNonlinearFn
end
function (jf::ConstDiagJacFn)(J, u, p, t)
    check_wall_cap!(jf.phys_fn)
    copyto!(J.diag, jf.diag)
    return nothing
end

function (fn::ImexNonlinearFn)(du::AbstractVector{Float64}, u::AbstractVector{Float64}, p, t::Float64)
    check_wall_cap!(fn)
    tag = fn.case_tag
    if tag === :IMEX_1
        ncell = 4096
        @inbounds for i in 1:ncell
            ui = u[i]
            vi = u[ncell + i]
            uv2 = ui * vi * vi
            du[i] = -uv2 + 0.04
            du[ncell + i] = uv2
        end
    elseif tag === :IMEX_2
        ncell = 4096
        @inbounds for i in 1:ncell
            ui = u[i]
            vi = u[ncell + i]
            u2v = ui * ui * vi
            du[i] = 1.0 + u2v
            du[ncell + i] = 2.5 * ui - u2v
        end
    elseif tag === :IMEX_3
        @inbounds for i in 1:4096
            ui = u[i]
            du[i] = 5.0 * (ui - ui * ui * ui)
        end
    elseif tag === :IMEX_4
        nt = 48
        np = 96
        adv_coeff = 0.5 / (2.0 * (2.0 * pi / 96.0))
        q = fn.extra
        @inbounds for r in 0:(nt - 1)
            row = r * np
            for x in 0:(np - 1)
                i = row + x + 1
                prev = row + (x == 0 ? np - 1 : x - 1) + 1
                next = row + (x == np - 1 ? 0 : x + 1) + 1
                du[i] = -adv_coeff * (u[next] - u[prev]) + q[i] * u[i] * (1.0 - u[i])
            end
        end
    elseif tag === :IMEX_5
        n = 512
        dx = 1.0 / 512.0
        burg_scale = 0.5 / (2.0 * dx)
        @inbounds for i in 1:n
            prev = i == 1 ? n : i - 1
            next = i == n ? 1 : i + 1
            ui = u[i]
            un = u[next]
            up = u[prev]
            du[i] = -burg_scale * (un * un - up * up) + ui * (1.0 - ui)
        end
    elseif tag === :IMEX_6
        n = 256
        ext = fn.extra
        @inbounds for k in 1:n
            q_k = ext[k]
            d_k = ext[256 + k]
            phase = 2.0 * t + 0.1 * (k - 1)
            ys = 1.0 + 0.2 * sin(phase)
            dys = 0.4 * cos(phase)
            l_ys = d_k * ys
            if k > 1
                ys_prev = 1.0 + 0.2 * sin(2.0 * t + 0.1 * (k - 2))
                l_ys += ext[512 + k - 1] * ys_prev
            end
            if k < n
                ys_next = 1.0 + 0.2 * sin(2.0 * t + 0.1 * k)
                l_ys += ext[512 + k] * ys_next
            end
            uk = u[k]
            du[k] = dys - l_ys - q_k * (uk * uk * uk - ys * ys * ys)
        end
    elseif tag === :ADV_1
        ncell = 256
        @inbounds for i in 1:ncell
            ui = u[i]
            vi = u[ncell + i]
            u2v = ui * ui * vi
            du[i] = 60.0 * (1.0 + u2v - 4.4 * ui)
            du[ncell + i] = 60.0 * (3.4 * ui - u2v)
        end
    elseif tag === :ADV_2
        nx = 48
        ny = 48
        dx = 1.0 / 48.0
        dy = 1.0 / 48.0
        cx = 2.5 / (2.0 * dx)
        cy = -1.75 / (2.0 * dy)
        @inbounds for iy in 0:(ny - 1)
            ym = iy == 0 ? ny - 1 : iy - 1
            yp = iy == ny - 1 ? 0 : iy + 1
            row = iy * nx
            row_m = ym * nx
            row_p = yp * nx
            for ix in 0:(nx - 1)
                xm = ix == 0 ? nx - 1 : ix - 1
                xp = ix == nx - 1 ? 0 : ix + 1
                idx = row + ix + 1
                left = row + xm + 1
                right = row + xp + 1
                down = row_m + ix + 1
                up = row_p + ix + 1
                ui = u[idx]
                du[idx] = -cx * (u[right] - u[left]) - cy * (u[up] - u[down]) + ui * (1.0 - ui)
            end
        end
    elseif tag === :ADV_3
        @inbounds for i in 1:2304
            du[i] = 0.5 * sin(u[i])
        end
    elseif tag === :ADV_4
        time_env = 18.0 * exp(-400.0 * (t - 0.15)^2)
        @inbounds for i in 1:512
            x = (i - 1) / 512.0
            ui = u[i]
            forcing = time_env * exp(-80.0 * (x - 0.5)^2)
            du[i] = ui * (1.0 - ui) * (ui - 0.25) + forcing * (1.2 - ui)
        end
    else
        error("Unknown case tag: $tag")
    end
    return nothing
end

# ---------------------------------------------------------------------------
# FFTW Spectral RFFT Adapter for 2D Separable Periodic Cases
# ---------------------------------------------------------------------------

struct SpectralF2Fn{PF, PI}
    nx::Int
    ny::Int
    nspec::Int
    ncell::Int
    n_modes::Int
    p_rfft::PF
    p_irfft::PI
    buf_hat::Matrix{ComplexF64}
    u_phys::Vector{Float64}
    du_phys::Vector{Float64}
    phys_fn::ImexNonlinearFn
end

function (sf::SpectralF2Fn)(du_hat::AbstractVector{ComplexF64}, u_hat::AbstractVector{ComplexF64}, p, t::Float64)
    nx_half = div(sf.nx, 2) + 1
    @inbounds for s in 1:sf.nspec
        m_off = (s - 1) * sf.n_modes
        p_off = (s - 1) * sf.ncell
        copyto!(vec(sf.buf_hat), view(u_hat, m_off + 1 : m_off + sf.n_modes))
        u_mat = reshape(view(sf.u_phys, p_off + 1 : p_off + sf.ncell), sf.nx, sf.ny)
        mul!(u_mat, sf.p_irfft, sf.buf_hat)
    end
    sf.phys_fn(sf.du_phys, sf.u_phys, p, t)
    @inbounds for s in 1:sf.nspec
        m_off = (s - 1) * sf.n_modes
        p_off = (s - 1) * sf.ncell
        du_mat = reshape(view(sf.du_phys, p_off + 1 : p_off + sf.ncell), sf.nx, sf.ny)
        du_hat_mat = reshape(view(du_hat, m_off + 1 : m_off + sf.n_modes), nx_half, sf.ny)
        mul!(du_hat_mat, sf.p_rfft, du_mat)
    end
    return nothing
end

function build_spectral_system(cf::CaseFixture, phys_fn::ImexNonlinearFn)
    meta = SEPARABLE_2D_META[cf.case_id]
    nx, ny, nspec = meta.nx, meta.ny, meta.nspec
    ncell = nx * ny
    cf.n == ncell * nspec || error("Dimension mismatch for $(cf.case_id): $(cf.n) != $(ncell * nspec)")

    sample_phys = zeros(Float64, nx, ny)
    p_rfft = plan_rfft(sample_phys)
    sample_hat = p_rfft * sample_phys
    p_irfft = plan_irfft(sample_hat, nx)
    n_modes = length(sample_hat)

    lam_all = Vector{ComplexF64}(undef, nspec * n_modes)
    u0_hat = Vector{ComplexF64}(undef, nspec * n_modes)

    for s in 1:nspec
        p_off = (s - 1) * ncell
        m_off = (s - 1) * n_modes
        col = Vector(cf.L_csc[p_off + 1 : p_off + ncell, p_off + 1])
        col_2d = reshape(col, nx, ny)
        lam_2d = p_rfft * col_2d
        # Keep strictly real if symmetric, otherwise preserve complex spectrum
        if maximum(abs.(imag.(lam_2d))) <= 1e-11 * (1.0 + maximum(abs.(real.(lam_2d))))
            lam_2d = ComplexF64.(real.(lam_2d))
        end
        copyto!(view(lam_all, m_off + 1 : m_off + n_modes), vec(lam_2d))

        y0_2d = reshape(cf.y0[p_off + 1 : p_off + ncell], nx, ny)
        copyto!(view(u0_hat, m_off + 1 : m_off + n_modes), vec(p_rfft * y0_2d))
    end

    sf = SpectralF2Fn(
        nx, ny, nspec, ncell, n_modes,
        p_rfft, p_irfft,
        similar(sample_hat),
        Vector{Float64}(undef, cf.n),
        Vector{Float64}(undef, cf.n),
        phys_fn,
    )

    # Verify FFT linear operator parity against l_y0
    ly0_fft = zeros(Float64, cf.n)
    buf = similar(sample_hat)
    for s in 1:nspec
        m_off = (s - 1) * n_modes
        p_off = (s - 1) * ncell
        copyto!(vec(buf), lam_all[m_off + 1 : m_off + n_modes] .* u0_hat[m_off + 1 : m_off + n_modes])
        mul!(reshape(view(ly0_fft, p_off + 1 : p_off + ncell), nx, ny), p_irfft, buf)
    end
    fft_par = maximum(abs.(ly0_fft .- cf.l_y0)) / (1.0 + maximum(abs.(cf.l_y0)))
    fft_par <= 1e-11 || error("$(cf.case_id) FFT L parity failed: $fft_par > 1e-11")

    D_mat = Diagonal(lam_all)
    f1_fft = SciMLBase.ODEFunction(
        DiagLinearFn(lam_all, phys_fn);
        jac=ConstDiagJacFn(lam_all, phys_fn),
        jac_prototype=copy(D_mat),
    )
    return f1_fft, sf, u0_hat, fft_par
end

function spectral_sol_to_physical(sol_u, sf::SpectralF2Fn)
    nt = length(sol_u)
    Y = Matrix{Float64}(undef, sf.ncell * sf.nspec, nt)
    nx_half = div(sf.nx, 2) + 1
    for k in 1:nt
        uk = sol_u[k]
        for s in 1:sf.nspec
            m_off = (s - 1) * sf.n_modes
            p_off = (s - 1) * sf.ncell
            copyto!(vec(sf.buf_hat), view(uk, m_off + 1 : m_off + sf.n_modes))
            ymat = reshape(view(Y, p_off + 1 : p_off + sf.ncell, k), sf.nx, sf.ny)
            mul!(ymat, sf.p_irfft, sf.buf_hat)
        end
    end
    return Y
end

# ---------------------------------------------------------------------------
# Error Metrics & Solver Runner
# ---------------------------------------------------------------------------

function rel_l2_err(a::AbstractVector{Float64}, b::AbstractVector{Float64})::Float64
    diff_sq = 0.0
    norm_b_sq = 0.0
    @inbounds for i in eachindex(a, b)
        ai = a[i]
        bi = b[i]
        if !isfinite(ai) || !isfinite(bi)
            return Inf
        end
        d = ai - bi
        diff_sq += d * d
        norm_b_sq += bi * bi
    end
    return sqrt(diff_sq) / max(sqrt(norm_b_sq), 1.0)
end

function traj_errors(Y::AbstractMatrix{Float64}, ref_y::Matrix{Float64})
    size(Y) == size(ref_y) || return (Inf, Inf)
    dense_err = 0.0
    nt = size(ref_y, 2)
    for k in 1:nt
        e = rel_l2_err(view(Y, :, k), view(ref_y, :, k))
        dense_err = max(dense_err, e)
    end
    ep_err = rel_l2_err(view(Y, :, nt), view(ref_y, :, nt))
    return (dense_err, ep_err)
end

function extract_stats(sol)
    s = sol.stats
    return Dict(
        "nf" => s.nf,
        "nf2" => s.nf2,
        "nw" => s.nw,
        "nsolve" => s.nsolve,
        "naccept" => s.naccept,
        "nreject" => s.nreject,
    )
end

function sanitize_float(x::Float64)
    return isfinite(x) ? x : nothing
end

function run_one_solve(prob, alg, phys_fn::ImexNonlinearFn, cf::CaseFixture, sf::Union{SpectralF2Fn, Nothing};
                       adaptive::Bool, rtol::Float64=1e-4, atol::Float64=1e-6, dt::Float64=0.01,
                       enable_cap::Bool=true)
    phys_fn.t_start_ns[] = time_ns()
    phys_fn.call_count[] = 0
    phys_fn.cap_enabled[] = enable_cap
    t0 = time_ns()
    local sol
    try
        sol = Logging.with_logger(Logging.NullLogger()) do
            if adaptive
                solve(prob, alg; reltol=rtol, abstol=atol, saveat=cf.t_eval, maxiters=MAX_ITERS)
            else
                solve(prob, alg; dt=dt, adaptive=false, saveat=cf.t_eval, maxiters=MAX_ITERS)
            end
        end
    catch e
        phys_fn.cap_enabled[] = false
        elapsed = (time_ns() - t0) / 1e9
        if e isa WallCapExceeded
            return (status="WALL_CAP", elapsed_sec=elapsed, dense_err=Inf, ep_err=Inf, stats=nothing, msg="Exceeded wall cap ($(round(e.elapsed_sec; digits=2))s)")
        end
        return (status="DIVERGED", elapsed_sec=elapsed, dense_err=Inf, ep_err=Inf, stats=nothing, msg=sprint(showerror, e))
    end
    phys_fn.cap_enabled[] = false
    elapsed = (time_ns() - t0) / 1e9

    if sol.retcode == SciMLBase.ReturnCode.MaxIters
        return (status="MAX_STEPS", elapsed_sec=elapsed, dense_err=Inf, ep_err=Inf, stats=extract_stats(sol), msg="MaxIters")
    elseif sol.retcode != SciMLBase.ReturnCode.Success
        return (status="DIVERGED", elapsed_sec=elapsed, dense_err=Inf, ep_err=Inf, stats=extract_stats(sol), msg=string(sol.retcode))
    end

    if length(sol.u) != length(cf.t_eval)
        return (status="DIVERGED", elapsed_sec=elapsed, dense_err=Inf, ep_err=Inf, stats=extract_stats(sol), msg="Incomplete saveat length $(length(sol.u))")
    end

    Y = if sf === nothing
        hcat(sol.u...)
    else
        spectral_sol_to_physical(sol.u, sf)
    end
    dense_err, ep_err = traj_errors(Y, cf.ref_y)
    if !isfinite(dense_err) || !isfinite(ep_err)
        return (status="DIVERGED", elapsed_sec=elapsed, dense_err=Inf, ep_err=Inf, stats=extract_stats(sol), msg="Non-finite trajectory")
    end
    return (status="SUCCESS", elapsed_sec=elapsed, dense_err=dense_err, ep_err=ep_err, stats=extract_stats(sol), msg=nothing)
end

function measure_alloc_barrier_adaptive(prob, alg, rtol::Float64, atol::Float64, saveat::Vector{Float64})
    return @allocated solve(prob, alg; reltol=rtol, abstol=atol, saveat=saveat, maxiters=MAX_ITERS)
end

function measure_alloc_barrier_fixed(prob, alg, dt::Float64, saveat::Vector{Float64})
    return @allocated solve(prob, alg; dt=dt, adaptive=false, saveat=saveat, maxiters=MAX_ITERS)
end

const POS_CTRL_SINK = Ref{Any}(nothing)

@noinline function measure_pos_ctrl_alloc()
    return @allocated begin
        v = Vector{Float64}(undef, 16)
        v[1] = 1.0
        POS_CTRL_SINK[] = v
    end
end

@noinline function _step_once_alloc(integ)
    return @allocated step!(integ)
end

function measure_hot_loop_step_alloc(prob, alg, adaptive::Bool, rtol::Float64, atol::Float64, dt::Float64)
    try
        integ = if adaptive
            init(prob, alg; reltol=rtol, abstol=atol, save_everystep=false, maxiters=MAX_ITERS)
        else
            init(prob, alg; dt=dt, adaptive=false, save_everystep=false, maxiters=MAX_ITERS)
        end
        step!(integ)
        if integ.t < prob.tspan[2]
            return _step_once_alloc(integ)
        else
            reinit!(integ)
            return _step_once_alloc(integ)
        end
    catch
        return nothing
    end
end

function time_frontier_winner(prob, alg, phys_fn::ImexNonlinearFn, cf::CaseFixture, sf::Union{SpectralF2Fn, Nothing};
                              adaptive::Bool, rtol::Float64=1e-4, atol::Float64=1e-6, dt::Float64=0.01,
                              warmups::Int=2, blocks::Int=7)
    phys_fn.cap_enabled[] = false
    return Logging.with_logger(Logging.NullLogger()) do
        # Warmups
        for _ in 1:warmups
            if adaptive
                solve(prob, alg; reltol=rtol, abstol=atol, saveat=cf.t_eval, maxiters=MAX_ITERS)
            else
                solve(prob, alg; dt=dt, adaptive=false, saveat=cf.t_eval, maxiters=MAX_ITERS)
            end
        end
        # Exact post-warmup whole-solve AND hot-loop per-step allocation measurements
        alloc_bytes = if adaptive
            measure_alloc_barrier_adaptive(prob, alg, rtol, atol, cf.t_eval)
        else
            measure_alloc_barrier_fixed(prob, alg, dt, cf.t_eval)
        end
        step_alloc_bytes = measure_hot_loop_step_alloc(prob, alg, adaptive, rtol, atol, dt)
        pos_ctrl = measure_pos_ctrl_alloc()

        times_sec = Vector{Float64}(undef, blocks)
        for b in 1:blocks
            t0 = time_ns()
            if adaptive
                solve(prob, alg; reltol=rtol, abstol=atol, saveat=cf.t_eval, maxiters=MAX_ITERS)
            else
                solve(prob, alg; dt=dt, adaptive=false, saveat=cf.t_eval, maxiters=MAX_ITERS)
            end
            times_sec[b] = (time_ns() - t0) / 1e9
        end
        return (
            median_warm_solve_sec = median(times_sec),
            warm_times_sec = times_sec,
            post_warmup_alloc_bytes = alloc_bytes,
            hot_loop_step_alloc_bytes = step_alloc_bytes,
            pos_ctrl_alloc_bytes = pos_ctrl,
        )
    end
end

# ---------------------------------------------------------------------------
# Main Benchmarking Pipeline
# ---------------------------------------------------------------------------

function make_arms_for_case(cf::CaseFixture, wall_cap_sec::Float64)
    arms = []
    # Sparse CSC path for all cases (analytical ConstSparseJacFn + KLUFactorization)
    phys_fn_sp = make_nonlinear_fn(cf.case_id, cf.n, cf.extra_f64, wall_cap_sec)
    A_csc = cf.L_csc
    f1_sp = SciMLBase.ODEFunction(
        SparseLinearFn(A_csc, phys_fn_sp);
        jac=ConstSparseJacFn(A_csc.nzval, phys_fn_sp),
        jac_prototype=copy(A_csc),
    )
    prob_sp = SplitODEProblem(f1_sp, phys_fn_sp, copy(cf.y0), (0.0, cf.tf))

    klu = LS_MOD.KLUFactorization()
    nl_exact = NL_MOD.NLNewton(always_new=true)
    adaptive_algs = [
        ("kencarp3", KenCarp3(linsolve=klu, nlsolve=nl_exact)),
        ("kencarp4", KenCarp4(linsolve=klu, nlsolve=nl_exact)),
        ("kencarp47", KenCarp47(linsolve=klu, nlsolve=nl_exact)),
        ("kencarp5", KenCarp5(linsolve=klu, nlsolve=nl_exact)),
    ]
    fixed_algs = [
        ("imexssp222", IMEXSSP222(linsolve=klu)),
        ("imexssp3433", IMEXSSP3433(linsolve=klu)),
        ("sbdf2", SBDF2(linsolve=klu)),
        ("sbdf3", SBDF3(linsolve=klu)),
        ("sbdf4", SBDF4(linsolve=klu)),
    ]

    for (aname, alg) in adaptive_algs
        push!(arms, (arm_id="julia-$aname-sparse", mode="sparse", adaptive=true, alg=alg, prob=prob_sp, phys_fn=phys_fn_sp, sf=nothing))
    end
    for (aname, alg) in fixed_algs
        push!(arms, (arm_id="julia-$aname-sparse", mode="sparse", adaptive=false, alg=alg, prob=prob_sp, phys_fn=phys_fn_sp, sf=nothing))
    end

    # Spectral FFTW path for 2D periodic separable cases (O(N) DiagonalFactorization!)
    if haskey(SEPARABLE_2D_META, cf.case_id)
        phys_fn_fft = make_nonlinear_fn(cf.case_id, cf.n, cf.extra_f64, wall_cap_sec)
        f1_fft, sf, u0_hat, _ = build_spectral_system(cf, phys_fn_fft)
        prob_fft = SplitODEProblem(f1_fft, sf, u0_hat, (0.0, cf.tf))
        df = LS_MOD.DiagonalFactorization()
        adaptive_fft_algs = [
            ("kencarp3", KenCarp3(linsolve=df, nlsolve=nl_exact)),
            ("kencarp4", KenCarp4(linsolve=df, nlsolve=nl_exact)),
            ("kencarp47", KenCarp47(linsolve=df, nlsolve=nl_exact)),
            ("kencarp5", KenCarp5(linsolve=df, nlsolve=nl_exact)),
        ]
        fixed_fft_algs = [
            ("imexssp222", IMEXSSP222(linsolve=df)),
            ("imexssp3433", IMEXSSP3433(linsolve=df)),
            ("sbdf2", SBDF2(linsolve=df)),
            ("sbdf3", SBDF3(linsolve=df)),
            ("sbdf4", SBDF4(linsolve=df)),
        ]
        for (aname, alg) in adaptive_fft_algs
            push!(arms, (arm_id="julia-$aname-fft", mode="fft", adaptive=true, alg=alg, prob=prob_fft, phys_fn=phys_fn_fft, sf=sf))
        end
        for (aname, alg) in fixed_fft_algs
            push!(arms, (arm_id="julia-$aname-fft", mode="fft", adaptive=false, alg=alg, prob=prob_fft, phys_fn=phys_fn_fft, sf=sf))
        end
    end
    return arms
end

function verify_case_parity(cf::CaseFixture, wall_cap_sec::Float64)
    ly_calc = cf.L_csc * cf.y0
    l_rel = maximum(abs.(ly_calc .- cf.l_y0)) / (1.0 + maximum(abs.(cf.l_y0)))
    l_rel <= 1e-11 || error("$(cf.case_id) L_csc*y0 parity FAILED: $l_rel > 1e-11")

    phys_fn = make_nonlinear_fn(cf.case_id, cf.n, cf.extra_f64, wall_cap_sec)
    ny_calc = zeros(Float64, cf.n)
    phys_fn(ny_calc, cf.y0, nothing, 0.0)
    n_rel = maximum(abs.(ny_calc .- cf.n_y0)) / (1.0 + maximum(abs.(cf.n_y0)))
    n_rel <= 1e-12 || error("$(cf.case_id) f2!(0,y0) parity FAILED: $n_rel > 1e-12")

    fft_rel = nothing
    if haskey(SEPARABLE_2D_META, cf.case_id)
        _, _, _, fft_rel = build_spectral_system(cf, phys_fn)
    end
    return Dict(
        "case_id" => cf.case_id,
        "n" => cf.n,
        "l_y0_rel_inf_err" => l_rel,
        "n_y0_rel_inf_err" => n_rel,
        "l_fft_y0_rel_inf_err" => fft_rel,
        "status" => "PASS",
    )
end

function parse_args(args)
    fixtures_dir = "/tmp/imex_adversarial_ext/fixtures"
    out_path = "/tmp/imex_adversarial_ext/julia_results.json"
    self_verify = false
    only_kencarp = false
    case_filter = nothing
    warmups = 2
    blocks = 7
    wall_cap = 3.0

    i = 1
    while i <= length(args)
        a = args[i]
        if a == "--fixtures" && i < length(args)
            fixtures_dir = args[i + 1]; i += 2
        elseif a == "--out" && i < length(args)
            out_path = args[i + 1]; i += 2
        elseif a == "--self-verify"
            self_verify = true; i += 1
        elseif a == "--only-kencarp"
            only_kencarp = true; i += 1
        elseif a == "--cases" && i < length(args)
            case_filter = Set(String.(split(args[i + 1], ","))); i += 2
        elseif a == "--warmups" && i < length(args)
            warmups = parse(Int, args[i + 1]); i += 2
        elseif a == "--blocks" && i < length(args)
            blocks = parse(Int, args[i + 1]); i += 2
        elseif a == "--wall-cap" && i < length(args)
            wall_cap = parse(Float64, args[i + 1]); i += 2
        else
            error("Unknown or incomplete argument: $a")
        end
    end
    return (fixtures_dir=fixtures_dir, out_path=out_path, self_verify=self_verify,
            only_kencarp=only_kencarp, case_filter=case_filter,
            warmups=warmups, blocks=blocks, wall_cap=wall_cap)
end

function main()
    cfg = parse_args(ARGS)
    fixtures = load_fixtures(cfg.fixtures_dir)
    if cfg.case_filter !== nothing
        fixtures = filter(cf -> cf.case_id in cfg.case_filter, fixtures)
    end

    println("[julia_sciml] Verifying parity on $(length(fixtures)) cases...")
    parity_rows = [verify_case_parity(cf, cfg.wall_cap) for cf in fixtures]
    for p in parity_rows
        println("  PASS $(p["case_id"]) (n=$(p["n"])): L_err=$(p["l_y0_rel_inf_err"]), N_err=$(p["n_y0_rel_inf_err"]), FFT_err=$(p["l_fft_y0_rel_inf_err"])")
    end

    if cfg.self_verify
        mkpath(dirname(abspath(cfg.out_path)))
        open(cfg.out_path, "w") do io
            JSON3.pretty(io, Dict(
                "schema" => "imex-adversarial-julia-self-verify-v1",
                "julia_version" => string(VERSION),
                "parity" => parity_rows,
            ))
        end
        return
    end

    arm_runs = Dict{String, Any}[]
    frontier_rows = Dict{String, Any}[]

    for cf in fixtures
        println("\n[julia_sciml] Benchmarking $(cf.case_id) (n=$(cf.n), tf=$(cf.tf))..."); flush(stdout)
        arms = make_arms_for_case(cf, cfg.wall_cap)
        if cfg.only_kencarp
            arms = filter(a -> a.adaptive, arms)
        end

        for arm in arms
            println("  -> $(arm.arm_id)..."); flush(stdout)
            calib = Dict{String, Any}[]
            cold_jit_sec = nothing
            stop_reason = nothing

            case_targets = cf.case_id == "ADV-3" ? [1e-4, 1e-6, 1e-8, 1e-9] : TARGETS
            min_target = minimum(case_targets)

            if arm.adaptive
                for rtol in ADAPTIVE_RTOLS
                    atol = 0.01 * rtol
                    res = run_one_solve(arm.prob, arm.alg, arm.phys_fn, cf, arm.sf;
                                        adaptive=true, rtol=rtol, atol=atol)
                    if cold_jit_sec === nothing
                        cold_jit_sec = res.elapsed_sec
                    end
                    push!(calib, Dict(
                        "rtol" => rtol,
                        "atol" => atol,
                        "status" => res.status,
                        "elapsed_sec" => res.elapsed_sec,
                        "err_dense_l2" => sanitize_float(res.dense_err),
                        "err_endpoint_l2" => sanitize_float(res.ep_err),
                        "stats" => res.stats,
                        "message" => res.msg,
                    ))
                    if res.status in ("WALL_CAP", "MAX_STEPS")
                        stop_reason = "$(res.status): $(something(res.msg, ""))"
                        break
                    elseif res.status != "SUCCESS"
                        stop_reason = "$(res.status): $(something(res.msg, ""))"
                        continue
                    else
                        stop_reason = nothing
                    end
                    if res.dense_err <= min_target && res.ep_err <= min_target
                        break
                    end
                end
            else
                for n_steps in FIXED_NSTEPS
                    dt = cf.tf / Float64(n_steps)
                    res = run_one_solve(arm.prob, arm.alg, arm.phys_fn, cf, arm.sf;
                                        adaptive=false, dt=dt)
                    if cold_jit_sec === nothing
                        cold_jit_sec = res.elapsed_sec
                    end
                    push!(calib, Dict(
                        "n_steps" => n_steps,
                        "dt" => dt,
                        "status" => res.status,
                        "elapsed_sec" => res.elapsed_sec,
                        "err_dense_l2" => sanitize_float(res.dense_err),
                        "err_endpoint_l2" => sanitize_float(res.ep_err),
                        "stats" => res.stats,
                        "message" => res.msg,
                    ))
                    if res.status == "WALL_CAP"
                        stop_reason = "$(res.status): $(something(res.msg, ""))"
                        break
                    elseif res.status != "SUCCESS"
                        stop_reason = "$(res.status): $(something(res.msg, ""))"
                        continue
                    else
                        stop_reason = nothing
                    end
                    if res.dense_err <= min_target && res.ep_err <= min_target
                        break
                    end
                end
            end

            push!(arm_runs, Dict(
                "case_id" => cf.case_id,
                "arm_id" => arm.arm_id,
                "mode" => arm.mode,
                "adaptive" => arm.adaptive,
                "cold_jit_plus_first_solve_sec" => cold_jit_sec,
                "stop_reason" => stop_reason,
                "calibration" => calib,
            ))

            # Select frontier winners for both dense_l2 and endpoint_l2 across case_targets
            # Cache timed measurements by calibration key so identical winners aren't re-timed redundantly
            timed_cache = Dict{Any, Any}()

            for metric_key in ["err_dense_l2", "err_endpoint_l2"]
                for target in case_targets
                    candidates = filter(c -> c["status"] == "SUCCESS" && c[metric_key] !== nothing && c[metric_key] <= target, calib)
                    if isempty(candidates)
                        fail_status = stop_reason === nothing ? "UNMATCHED" :
                                      startswith(stop_reason, "WALL_CAP") ? "WALL_CAP" :
                                      startswith(stop_reason, "MAX_STEPS") ? "MAX_STEPS" :
                                      startswith(stop_reason, "DIVERGED") ? "DIVERGED" : "UNMATCHED"
                        push!(frontier_rows, Dict(
                            "case_id" => cf.case_id,
                            "n" => cf.n,
                            "arm_id" => arm.arm_id,
                            "ecosystem" => "julia_sciml",
                            "mode" => arm.mode,
                            "metric" => metric_key,
                            "target" => target,
                            "status" => fail_status,
                            "stop_reason" => stop_reason,
                            "timing_authority" => "diagnostic_only",
                        ))
                        continue
                    end

                    winner = if arm.adaptive
                        # Coarsest rtol (largest rtol)
                        candidates[argmax([c["rtol"] for c in candidates])]
                    else
                        # Smallest n_steps
                        candidates[argmin([c["n_steps"] for c in candidates])]
                    end

                    cache_key = arm.adaptive ? ("adapt", winner["rtol"]) : ("fixed", winner["n_steps"])
                    eff_w = winner["elapsed_sec"] >= 0.3 ? 1 : cfg.warmups
                    eff_b = winner["elapsed_sec"] >= 0.3 ? 3 : cfg.blocks
                    timing = get!(timed_cache, cache_key) do
                        if arm.adaptive
                            time_frontier_winner(arm.prob, arm.alg, arm.phys_fn, cf, arm.sf;
                                                 adaptive=true, rtol=winner["rtol"], atol=winner["atol"],
                                                 warmups=eff_w, blocks=eff_b)
                        else
                            time_frontier_winner(arm.prob, arm.alg, arm.phys_fn, cf, arm.sf;
                                                 adaptive=false, dt=winner["dt"],
                                                 warmups=eff_w, blocks=eff_b)
                        end
                    end

                    push!(frontier_rows, Dict(
                        "case_id" => cf.case_id,
                        "n" => cf.n,
                        "arm_id" => arm.arm_id,
                        "ecosystem" => "julia_sciml",
                        "mode" => arm.mode,
                        "metric" => metric_key,
                        "target" => target,
                        "status" => "MATCHED",
                        "rtol" => get(winner, "rtol", nothing),
                        "atol" => get(winner, "atol", nothing),
                        "n_steps" => get(winner, "n_steps", nothing),
                        "dt" => get(winner, "dt", nothing),
                        "err_dense_l2" => winner["err_dense_l2"],
                        "err_endpoint_l2" => winner["err_endpoint_l2"],
                        "cold_jit_plus_first_solve_sec" => cold_jit_sec,
                        "median_warm_solve_sec" => timing.median_warm_solve_sec,
                        "warm_times_sec" => timing.warm_times_sec,
                        "post_warmup_alloc_bytes" => timing.post_warmup_alloc_bytes,
                        "hot_loop_step_alloc_bytes" => timing.hot_loop_step_alloc_bytes,
                        "pos_ctrl_alloc_bytes" => timing.pos_ctrl_alloc_bytes,
                        "stats" => winner["stats"],
                        "timing_authority" => "diagnostic_only",
                    ))
                end
            end
        end
    end

    out_obj = Dict(
        "schema" => "imex-adversarial-julia-v1",
        "timing_authority" => "diagnostic_only",
        "julia_version" => string(VERSION),
        "warmups" => cfg.warmups,
        "blocks" => cfg.blocks,
        "wall_cap_sec" => cfg.wall_cap,
        "maxiters" => MAX_ITERS,
        "parity" => parity_rows,
        "frontier_rows" => frontier_rows,
        "arm_runs" => arm_runs,
    )
    mkpath(dirname(abspath(cfg.out_path)))
    open(cfg.out_path, "w") do io
        JSON3.pretty(io, out_obj)
    end
    println("\n[julia_sciml] Wrote $(cfg.out_path) ($(length(frontier_rows)) frontier rows)")
end

main()
