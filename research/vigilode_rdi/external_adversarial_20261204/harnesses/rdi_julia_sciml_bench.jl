#!/usr/bin/env julia
#=
20-case RDI External Adversarial Benchmark: Julia SciML (OrdinaryDiffEq.jl + LinearSolve + Krylov + FFTW + SparseArrays)
Arms:
  1. julia_kencarp47_sparse   (SplitODEProblem + KenCarp47 + KLU/UMFPACK, fixed-L)
  2. julia_kencarp4_gmres     (SplitODEProblem + KenCarp4 + KrylovJL_GMRES(40), matrix-free fixed-L peer to RDI-K1)
  3. julia_kencarp47_fft      (1D/2D RFFT Diagonal spectral KenCarp47 on H07, H08, IMEX-1..3, ADV-2..3)
  4. julia_rodas5p_sparse     (Unsplit ODEProblem + analytical sparse J + tgrad + Rodas5P, all 20 cases incl. H06 & H10)
  5. julia_fbdf_sparse        (Unsplit ODEProblem + analytical sparse J + FBDF, all 20 cases)
  6. julia_sbdf3_sparse       (Fixed-step SplitODEProblem + SBDF3, fixed-L cases)
  7. julia_tsit5              (Explicit Tsit5, all 20 cases)
=#

using JSON3
using SciMLBase
using OrdinaryDiffEq
using OrdinaryDiffEqSDIRK
using OrdinaryDiffEqBDF
using OrdinaryDiffEqRosenbrock
using OrdinaryDiffEqTsit5
using LinearSolve
using Krylov
using FFTW
using SparseArrays
using LinearAlgebra
using Statistics
using SHA
using Logging

FFTW.set_num_threads(1)
LinearAlgebra.BLAS.set_num_threads(1)

ROOT = normpath(joinpath(@__DIR__, "..", "..", "..", ".."))
V2_DIR = joinpath(ROOT, "research/vigilode_rdi/V2")
FIX_DIR = joinpath(V2_DIR, "fixtures")

const CASES_NEW = ["H01","H02","H03","H04","H05","H06","H07","H08","H09","H10"]
const CASES_HIST = ["IMEX-1","IMEX-2","IMEX-3","IMEX-4","IMEX-5","IMEX-6","ADV-1","ADV-2","ADV-3","ADV-4"]
const ALL_CASES = vcat(CASES_NEW, CASES_HIST)
const RTOLS = [1e-2, 3e-3, 1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
const FIXED_STEPS = [10, 20, 40, 80, 160, 320, 640, 1280, 2560, 5120, 10240]
const MAX_ITERS = 10_000
const DEFAULT_RTOLS = copy(RTOLS)
const DEFAULT_FIXED_STEPS = copy(FIXED_STEPS)
const SELECTED_ARMS = Set{String}()
const REPEATS = Ref(3)
const WARMUP_CAP = Ref(60.0)
const ALLOC_AUDIT = Ref(false)
const WATCHDOG_STATE = Ref("")
const MEASUREMENT_SCHEMA = "RDI-external-measurement-v2"
const TIMING_SCOPE = "solver_setup_integration_requested_output"
const ARM_NAMES = ["julia_rodas5p_sparse", "julia_fbdf_sparse", "julia_tsit5",
                   "julia_kencarp47_sparse", "julia_kencarp4_gmres", "julia_sbdf3_sparse",
                   "julia_kencarp47_fft"]
arm_selected(arm) = isempty(SELECTED_ARMS) || arm in SELECTED_ARMS
function phase_begin(phase, cap, c, arm, rtol)
    isempty(WATCHDOG_STATE[]) && return
    now = time()
    doc = Dict("phase"=>phase, "started_epoch"=>now, "deadline_epoch"=>now + cap,
               "case"=>c.cid, "arm"=>arm, "rtol"=>rtol, "pid"=>getpid())
    mkpath(dirname(abspath(WATCHDOG_STATE[])))
    tmp = WATCHDOG_STATE[] * ".tmp"
    write(tmp, JSON3.write(doc))
    mv(tmp, WATCHDOG_STATE[]; force=true)
end
function phase_end()
    isempty(WATCHDOG_STATE[]) && return
    tmp = WATCHDOG_STATE[] * ".tmp"
    write(tmp, JSON3.write(Dict("phase"=>"idle", "pid"=>getpid())))
    mv(tmp, WATCHDOG_STATE[]; force=true)
end
function level_id(val, is_fixed)
    idx = findfirst(==(val), is_fixed ? DEFAULT_FIXED_STEPS : DEFAULT_RTOLS)
    return isnothing(idx) ? -1 : idx - 1
end


# Column-major (fast_axis, slow_axis, nspec) matching row-major flat storage
const FFT_META = Dict(
    "H07"    => (nx=192, ny=1,  nspec=1),
    "H08"    => (nx=36,  ny=28, nspec=1), # row-major (28,36) => col-major (36,28)
    "IMEX-1" => (nx=64,  ny=64, nspec=2),
    "IMEX-2" => (nx=64,  ny=64, nspec=2),
    "IMEX-3" => (nx=64,  ny=64, nspec=1),
    "ADV-2"  => (nx=48,  ny=48, nspec=1),
    "ADV-3"  => (nx=48,  ny=48, nspec=1),
)

struct WallCapExceeded <: Exception
    elapsed::Float64
end

struct CaseData
    cid::String
    tag::Symbol
    cohort::String
    n::Int
    T::Float64
    times::Vector{Float64}
    y0::Vector{Float64}
    F0::Vector{Float64}
    G0::Vector{Float64}
    extra::Vector{Float64}
    L_csc::SparseMatrixCSC{Float64, Int}
    supported_fixed_l::Bool
    diag_t::Float64
    diag_y::Vector{Float64}
    diag_F::Vector{Float64}
    diag_G::Vector{Float64}
    ref_y::Matrix{Float64} # (n, 12)
    ref_proxy::Float64
end

function load_case(cid::String, refs)::CaseData
    d = JSON3.read(read(joinpath(FIX_DIR, cid * ".json"), String))
    r = refs[Symbol(cid)]
    n = Int(d[:n])
    T = Float64(d[:T])
    times = Float64.(collect(d[:times]))
    y0 = Float64.(collect(d[:y0]))
    F0 = Float64.(collect(d[:F0]))
    G0 = Float64.(collect(d[:G0]))
    extra = (haskey(d, :extra_f64) && d[:extra_f64] !== nothing) ? Float64.(collect(d[:extra_f64])) : Float64[]
    lc = d[:L_csc]
    col_ptr = Int.(collect(lc[:col_ptr])) .+ 1
    row_idx = Int.(collect(lc[:row_idx])) .+ 1
    vals = Float64.(collect(lc[:values]))
    L_csc = SparseMatrixCSC(n, n, col_ptr, row_idx, vals)
    diag = d[:diagnostic]
    ref_states = r[:states]
    ref_y = Matrix{Float64}(undef, n, 12)
    for k in 1:12
        ref_y[:, k] .= Float64.(collect(ref_states[k]))
    end
    tag = Symbol(replace(cid, "-" => "_"))
    return CaseData(
        cid, tag, startswith(cid, "H") ? "new" : "historical", n, T, times, y0, F0, G0, extra, L_csc,
        Bool(d[:supported]), Float64(diag[:t]), Float64.(collect(diag[:y])),
        Float64.(collect(diag[:F])), Float64.(collect(diag[:G])), ref_y, Float64(r[:reference_proxy])
    )
end

mutable struct CapGuard
    t0_ns::UInt64
    cap_ns::UInt64
    enabled::Bool
    calls::Int
end
@inline function check_cap!(g::CapGuard)
    if g.enabled
        c = g.calls + 1
        g.calls = c
        if c == 1 || (c & 15) == 0
            el = time_ns() - g.t0_ns
            el > g.cap_ns && throw(WallCapExceeded(el / 1e9))
        end
    end
    nothing
end
reset_cap!(g::CapGuard, en::Bool) = (g.enabled = en; g.calls = 0; g.t0_ns = time_ns(); nothing)

function eval_F!(du::AbstractVector{Float64}, u::AbstractVector{Float64}, c::CaseData, t::Float64)
    tag = c.tag
    n = c.n
    ext = c.extra
    if tag === :H01
        @inbounds for i in 1:n
            ui = u[i]
            du[i] = -0.4 * ui + 0.2 * sin(t + 0.1 * (i - 1)) - 0.05 * ui * ui * ui
        end
    elseif tag === :H02
        @inbounds for i in 1:n
            du[i] = -0.2 * u[i]
        end
    elseif tag === :H03
        @inbounds for i in 1:(n - 1)
            du[i] = 70.0 * u[i + 1]
        end
        @inbounds du[n] = 0.0
    elseif tag === :H04
        @inbounds for j in 0:(div(n, 2) - 1)
            w = 15.0 + 2.0 * j
            e = 2 * j + 1
            o = 2 * j + 2
            du[e] = -w * u[o]
            du[o] =  w * u[e]
        end
    elseif tag === :H05
        inv_nm1 = 1.0 / (n - 1)
        @inbounds for i in 1:n
            i0 = i - 1
            g = 1.0 + 0.2 * sin(3.0 * t + 0.11 * i0)
            gp = 0.6 * cos(3.0 * t + 0.11 * i0)
            ldiag = -(10.0 + 100000.0 * i0 * inv_nm1)
            lg = ldiag * g + (i < n ? 20.0 * (1.0 + 0.2 * sin(3.0 * t + 0.11 * i)) : 0.0)
            q = 1.0 + 0.3 * sin(0.19 * i0)
            ui = u[i]
            du[i] = gp - lg - q * (ui * ui * ui - g * g * g)
        end
    elseif tag === :H06
        inv_nm1 = 1.0 / (n - 1)
        s = sin(pi * t)
        fac = 1.0 + 99.0 * s * s
        @inbounds for i in 1:n
            i0 = i - 1
            g = 1.0 + 0.2 * sin(4.0 * t + 0.11 * i0)
            gp = 0.8 * cos(4.0 * t + 0.11 * i0)
            q = 1.0 + 0.3 * sin(0.19 * i0)
            ui = u[i]
            du[i] = gp + fac * (1.0 + 9.0 * i0 * inv_nm1) * g - q * (ui * ui * ui - g * g * g)
        end
    elseif tag === :H07
        @inbounds for i in 1:n
            ui = u[i]
            du[i] = 2.0 * ui * (1.0 - ui)
        end
    elseif tag === :H08
        nx, nz = 28, 36
        @inbounds for r in 0:(nx - 1)
            base = r * nz
            for col in 0:(nz - 1)
                idx = base + col + 1
                p = base + (col == nz - 1 ? 0 : col + 1) + 1
                m = base + (col == 0 ? nz - 1 : col - 1) + 1
                ui = u[idx]
                du[idx] = -5.4 * (u[p] - u[m]) + 1.2 * ui * (1.0 - ui)
            end
        end
    elseif tag === :H09
        @inbounds for i in 1:n
            ui = u[i]
            du[i] = 0.8 * ui * (1.0 - ui)
        end
    elseif tag === :H10
        @inbounds for i in 1:n
            du[i] = 0.1 * cos(t + 0.1 * (i - 1)) + (i < n ? 0.3 * u[i + 1] : 0.0)
        end
    elseif tag === :IMEX_1
        ncell = 4096
        @inbounds for i in 1:ncell
            ui = u[i]; vi = u[ncell + i]; uv2 = ui * vi * vi
            du[i] = -uv2 + 0.04; du[ncell + i] = uv2
        end
    elseif tag === :IMEX_2
        ncell = 4096
        @inbounds for i in 1:ncell
            ui = u[i]; vi = u[ncell + i]; u2v = ui * ui * vi
            du[i] = 1.0 + u2v; du[ncell + i] = 2.5 * ui - u2v
        end
    elseif tag === :IMEX_3
        @inbounds for i in 1:4096
            ui = u[i]; du[i] = 5.0 * (ui - ui * ui * ui)
        end
    elseif tag === :IMEX_4
        nt, np = 48, 96
        adv_coeff = 0.5 / (2.0 * (2.0 * pi / 96.0))
        @inbounds for r in 0:(nt - 1)
            row = r * np
            for x in 0:(np - 1)
                idx = row + x + 1
                prev = row + (x == 0 ? np - 1 : x - 1) + 1
                next = row + (x == np - 1 ? 0 : x + 1) + 1
                du[idx] = -adv_coeff * (u[next] - u[prev]) + ext[idx] * u[idx] * (1.0 - u[idx])
            end
        end
    elseif tag === :IMEX_5
        burg = 0.5 / (2.0 / 512.0)
        @inbounds for i in 1:512
            prev = i == 1 ? 512 : i - 1
            next = i == 512 ? 1 : i + 1
            ui = u[i]; un = u[next]; up = u[prev]
            du[i] = -burg * (un * un - up * up) + ui * (1.0 - ui)
        end
    elseif tag === :IMEX_6
        @inbounds for k in 1:256
            qk = ext[k]; dk = ext[256 + k]
            ph = 2.0 * t + 0.1 * (k - 1)
            ys = 1.0 + 0.2 * sin(ph); dys = 0.4 * cos(ph)
            lys = dk * ys
            if k > 1
                lys += ext[512 + k - 1] * (1.0 + 0.2 * sin(2.0 * t + 0.1 * (k - 2)))
            end
            if k < 256
                lys += ext[512 + k] * (1.0 + 0.2 * sin(2.0 * t + 0.1 * k))
            end
            uk = u[k]
            du[k] = dys - lys - qk * (uk * uk * uk - ys * ys * ys)
        end
    elseif tag === :ADV_1
        ncell = 256
        @inbounds for i in 1:ncell
            ui = u[i]; vi = u[ncell + i]; u2v = ui * ui * vi
            du[i] = 60.0 * (1.0 + u2v - 4.4 * ui)
            du[ncell + i] = 60.0 * (3.4 * ui - u2v)
        end
    elseif tag === :ADV_2
        nx, ny = 48, 48
        cx, cy = 2.5 * 24.0, -1.75 * 24.0
        @inbounds for iy in 0:(ny - 1)
            ym = iy == 0 ? ny - 1 : iy - 1; yp = iy == ny - 1 ? 0 : iy + 1
            row = iy * nx; row_m = ym * nx; row_p = yp * nx
            for ix in 0:(nx - 1)
                xm = ix == 0 ? nx - 1 : ix - 1; xp = ix == nx - 1 ? 0 : ix + 1
                idx = row + ix + 1
                ui = u[idx]
                du[idx] = -cx * (u[row + xp + 1] - u[row + xm + 1]) - cy * (u[row_p + ix + 1] - u[row_m + ix + 1]) + ui * (1.0 - ui)
            end
        end
    elseif tag === :ADV_3
        @inbounds for i in 1:2304
            du[i] = 0.5 * sin(u[i])
        end
    elseif tag === :ADV_4
        te = 18.0 * exp(-400.0 * (t - 0.15)^2)
        @inbounds for i in 1:512
            x = (i - 1) / 512.0; ui = u[i]
            du[i] = ui * (1.0 - ui) * (ui - 0.25) + te * exp(-80.0 * (x - 0.5)^2) * (1.2 - ui)
        end
    else
        error("Unknown tag $tag")
    end
    nothing
end

function eval_G!(du::AbstractVector{Float64}, u::AbstractVector{Float64}, c::CaseData, t::Float64)
    if c.tag === :H06
        mul!(du, c.L_csc, u)
        s = sin(pi * t)
        fac = 1.0 + 99.0 * s * s
        du .*= fac
    elseif c.tag === :H10
        inv_n = 1.0 / c.n
        @inbounds for i in 1:c.n
            ui = u[i]
            du[i] = -40.0 * (1.0 + (i - 1) * inv_n) * (ui - ui * ui * ui / 3.0)
        end
    else
        mul!(du, c.L_csc, u)
    end
    nothing
end

function eval_tgrad!(df::AbstractVector{Float64}, u::AbstractVector{Float64}, c::CaseData, t::Float64)
    fill!(df, 0.0)
    tag = c.tag; n = c.n; ext = c.extra
    if tag === :H01
        @inbounds for i in 1:n
            df[i] = 0.2 * cos(t + 0.1 * (i - 1))
        end
    elseif tag === :H05
        inv_nm1 = 1.0 / (n - 1)
        @inbounds for i in 1:n
            i0 = i - 1
            g = 1.0 + 0.2 * sin(3.0 * t + 0.11 * i0)
            gp = 0.6 * cos(3.0 * t + 0.11 * i0)
            gpp = -1.8 * sin(3.0 * t + 0.11 * i0)
            ldiag = -(10.0 + 100000.0 * i0 * inv_nm1)
            lgp = ldiag * gp + (i < n ? 20.0 * (0.6 * cos(3.0 * t + 0.11 * i)) : 0.0)
            q = 1.0 + 0.3 * sin(0.19 * i0)
            df[i] = gpp - lgp + 3.0 * q * g * g * gp
        end
    elseif tag === :H06
        inv_nm1 = 1.0 / (n - 1)
        s = sin(pi * t); co = cos(pi * t)
        fac = 1.0 + 99.0 * s * s
        fp = 198.0 * pi * s * co
        @inbounds for i in 1:n
            i0 = i - 1
            a = 1.0 + 9.0 * i0 * inv_nm1
            g = 1.0 + 0.2 * sin(4.0 * t + 0.11 * i0)
            gp = 0.8 * cos(4.0 * t + 0.11 * i0)
            gpp = -3.2 * sin(4.0 * t + 0.11 * i0)
            q = 1.0 + 0.3 * sin(0.19 * i0)
            df[i] = gpp - fp * a * (u[i] - g) + fac * a * gp + 3.0 * q * g * g * gp
        end
    elseif tag === :H10
        @inbounds for i in 1:n
            df[i] = -0.1 * sin(t + 0.1 * (i - 1))
        end
    elseif tag === :IMEX_6
        @inbounds for k in 1:256
            qk = ext[k]; dk = ext[256 + k]
            ph = 2.0 * t + 0.1 * (k - 1)
            ys = 1.0 + 0.2 * sin(ph); dys = 0.4 * cos(ph); ddys = -0.8 * sin(ph)
            l_dys = dk * dys
            if k > 1
                l_dys += ext[512 + k - 1] * (0.4 * cos(2.0 * t + 0.1 * (k - 2)))
            end
            if k < 256
                l_dys += ext[512 + k] * (0.4 * cos(2.0 * t + 0.1 * k))
            end
            df[k] = ddys - l_dys + 3.0 * qk * ys * ys * dys
        end
    elseif tag === :ADV_4
        dt = t - 0.15
        dte = 18.0 * exp(-400.0 * dt * dt) * (-800.0 * dt)
        @inbounds for i in 1:512
            x = (i - 1) / 512.0
            df[i] = dte * exp(-80.0 * (x - 0.5)^2) * (1.2 - u[i])
        end
    end
    nothing
end

function build_full_jac_builder(c::CaseData)
    n = c.n; tag = c.tag; ext = c.extra
    # Build prototype pattern = union of L_csc and dF/dy pattern
    I = Int[]; J = Int[]
    rows = rowvals(c.L_csc)
    for col in 1:n
        for k in nzrange(c.L_csc, col)
            push!(I, rows[k]); push!(J, col)
        end
    end
    # Add diagonal everywhere (safe & sparse)
    for i in 1:n; push!(I, i); push!(J, i); end
    if tag === :H03 || tag === :H10
        for i in 1:(n - 1); push!(I, i); push!(J, i + 1); end
    elseif tag === :H04
        for j in 0:(div(n, 2) - 1)
            e = 2 * j + 1; o = 2 * j + 2
            push!(I, e); push!(J, o); push!(I, o); push!(J, e)
        end
    elseif tag === :H08
        for r in 0:27, col in 0:35
            idx = r * 36 + col + 1
            p = r * 36 + (col == 35 ? 0 : col + 1) + 1
            m = r * 36 + (col == 0 ? 35 : col - 1) + 1
            push!(I, idx); push!(J, p); push!(I, idx); push!(J, m)
        end
    elseif tag === :IMEX_1 || tag === :IMEX_2 || tag === :ADV_1
        nc = div(n, 2)
        for i in 1:nc
            push!(I, i); push!(J, nc + i); push!(I, nc + i); push!(J, i)
        end
    elseif tag === :IMEX_4
        for r in 0:47, x in 0:95
            idx = r * 96 + x + 1
            push!(I, idx); push!(J, r * 96 + (x == 95 ? 0 : x + 1) + 1)
            push!(I, idx); push!(J, r * 96 + (x == 0 ? 95 : x - 1) + 1)
        end
    elseif tag === :IMEX_5
        for i in 1:512
            push!(I, i); push!(J, i == 512 ? 1 : i + 1)
            push!(I, i); push!(J, i == 1 ? 512 : i - 1)
        end
    elseif tag === :ADV_2
        for iy in 0:47, ix in 0:47
            idx = iy * 48 + ix + 1
            push!(I, idx); push!(J, iy * 48 + (ix == 47 ? 0 : ix + 1) + 1)
            push!(I, idx); push!(J, iy * 48 + (ix == 0 ? 47 : ix - 1) + 1)
            push!(I, idx); push!(J, (iy == 47 ? 0 : iy + 1) * 48 + ix + 1)
            push!(I, idx); push!(J, (iy == 0 ? 47 : iy - 1) * 48 + ix + 1)
        end
    end
    proto = sparse(I, J, ones(Float64, length(I)), n, n)
    fill!(proto.nzval, 0.0)

    # Pre-index mapping from (row, col) to index in proto.nzval for O(nnz) zero-alloc updates
    function find_idx(mat::SparseMatrixCSC{Float64,Int}, r::Int, col::Int)::Int
        rv = rowvals(mat)
        for k in nzrange(mat, col)
            rv[k] == r && return k
        end
        error("Entry ($r,$col) missing in prototype for $(c.cid)")
    end

    L_map = Int[]
    L_vals = nonzeros(c.L_csc)
    L_rows = rowvals(c.L_csc)
    for col in 1:n
        for k in nzrange(c.L_csc, col)
            push!(L_map, find_idx(proto, L_rows[k], col))
        end
    end
    diag_map = [find_idx(proto, i, i) for i in 1:n]

    # Auxiliary constant or index maps for off-diagonal terms
    sup_map = (tag === :H03 || tag === :H10) ? [find_idx(proto, i, i + 1) for i in 1:(n - 1)] : Int[]
    h04_eo = tag === :H04 ? [find_idx(proto, 2*j+1, 2*j+2) for j in 0:(div(n,2)-1)] : Int[]
    h04_oe = tag === :H04 ? [find_idx(proto, 2*j+2, 2*j+1) for j in 0:(div(n,2)-1)] : Int[]
    uv_map = (tag === :IMEX_1 || tag === :IMEX_2 || tag === :ADV_1) ? [find_idx(proto, i, div(n,2)+i) for i in 1:div(n,2)] : Int[]
    vu_map = (tag === :IMEX_1 || tag === :IMEX_2 || tag === :ADV_1) ? [find_idx(proto, div(n,2)+i, i) for i in 1:div(n,2)] : Int[]
    p_map = Int[]; m_map = Int[]; u_map = Int[]; d_map = Int[]
    if tag === :H08
        for r in 0:27, col in 0:35
            idx = r * 36 + col + 1
            push!(p_map, find_idx(proto, idx, r * 36 + (col == 35 ? 0 : col + 1) + 1))
            push!(m_map, find_idx(proto, idx, r * 36 + (col == 0 ? 35 : col - 1) + 1))
        end
    elseif tag === :IMEX_4
        for r in 0:47, x in 0:95
            idx = r * 96 + x + 1
            push!(p_map, find_idx(proto, idx, r * 96 + (x == 95 ? 0 : x + 1) + 1))
            push!(m_map, find_idx(proto, idx, r * 96 + (x == 0 ? 95 : x - 1) + 1))
        end
    elseif tag === :IMEX_5
        for i in 1:512
            push!(p_map, find_idx(proto, i, i == 512 ? 1 : i + 1))
            push!(m_map, find_idx(proto, i, i == 1 ? 512 : i - 1))
        end
    elseif tag === :ADV_2
        for iy in 0:47, ix in 0:47
            idx = iy * 48 + ix + 1
            push!(p_map, find_idx(proto, idx, iy * 48 + (ix == 47 ? 0 : ix + 1) + 1))
            push!(m_map, find_idx(proto, idx, iy * 48 + (ix == 0 ? 47 : ix - 1) + 1))
            push!(u_map, find_idx(proto, idx, (iy == 47 ? 0 : iy + 1) * 48 + ix + 1))
            push!(d_map, find_idx(proto, idx, (iy == 0 ? 47 : iy - 1) * 48 + ix + 1))
        end
    end

    function jac!(Jmat::SparseMatrixCSC{Float64,Int}, u::AbstractVector{Float64}, p, t::Float64)
        nz = Jmat.nzval
        fill!(nz, 0.0)
        if tag === :H06
            s = sin(pi * t); fac = 1.0 + 99.0 * s * s
            @inbounds for k in eachindex(L_map)
                nz[L_map[k]] += fac * L_vals[k]
            end
        elseif tag === :H10
            inv_n = 1.0 / n
            @inbounds for i in 1:n
                ui = u[i]
                nz[diag_map[i]] += -40.0 * (1.0 + (i - 1) * inv_n) * (1.0 - ui * ui)
            end
        else
            @inbounds for k in eachindex(L_map)
                nz[L_map[k]] += L_vals[k]
            end
        end

        if tag === :H01
            @inbounds for i in 1:n; nz[diag_map[i]] += -0.4 - 0.15 * u[i] * u[i]; end
        elseif tag === :H02
            @inbounds for i in 1:n; nz[diag_map[i]] += -0.2; end
        elseif tag === :H03
            @inbounds for k in eachindex(sup_map); nz[sup_map[k]] += 70.0; end
        elseif tag === :H04
            @inbounds for j in 0:(div(n, 2) - 1)
                w = 15.0 + 2.0 * j
                nz[h04_eo[j + 1]] += -w
                nz[h04_oe[j + 1]] +=  w
            end
        elseif tag === :H05 || tag === :H06
            @inbounds for i in 1:n
                q = 1.0 + 0.3 * sin(0.19 * (i - 1))
                nz[diag_map[i]] += -3.0 * q * u[i] * u[i]
            end
        elseif tag === :H07
            @inbounds for i in 1:n; nz[diag_map[i]] += 2.0 * (1.0 - 2.0 * u[i]); end
        elseif tag === :H08
            @inbounds for i in 1:n
                nz[diag_map[i]] += 1.2 * (1.0 - 2.0 * u[i])
                nz[p_map[i]] += -5.4
                nz[m_map[i]] +=  5.4
            end
        elseif tag === :H09
            @inbounds for i in 1:n; nz[diag_map[i]] += 0.8 * (1.0 - 2.0 * u[i]); end
        elseif tag === :H10
            @inbounds for k in eachindex(sup_map); nz[sup_map[k]] += 0.3; end
        elseif tag === :IMEX_1
            nc = 4096
            @inbounds for i in 1:nc
                ui = u[i]; vi = u[nc + i]; v2 = vi * vi; tuv = 2.0 * ui * vi
                nz[diag_map[i]] += -v2; nz[uv_map[i]] += -tuv
                nz[vu_map[i]] += v2; nz[diag_map[nc + i]] += tuv
            end
        elseif tag === :IMEX_2
            nc = 4096
            @inbounds for i in 1:nc
                ui = u[i]; vi = u[nc + i]; u2 = ui * ui; tuv = 2.0 * ui * vi
                nz[diag_map[i]] += tuv; nz[uv_map[i]] += u2
                nz[vu_map[i]] += 2.5 - tuv; nz[diag_map[nc + i]] += -u2
            end
        elseif tag === :IMEX_3
            @inbounds for i in 1:4096; nz[diag_map[i]] += 5.0 * (1.0 - 3.0 * u[i] * u[i]); end
        elseif tag === :IMEX_4
            adv_c = 0.5 / (2.0 * (2.0 * pi / 96.0))
            @inbounds for i in 1:4608
                nz[diag_map[i]] += ext[i] * (1.0 - 2.0 * u[i])
                nz[p_map[i]] += -adv_c; nz[m_map[i]] += adv_c
            end
        elseif tag === :IMEX_5
            burg = 0.5 / (2.0 / 512.0)
            @inbounds for i in 1:512
                next = i == 512 ? 1 : i + 1; prev = i == 1 ? 512 : i - 1
                nz[diag_map[i]] += 1.0 - 2.0 * u[i]
                nz[p_map[i]] += -2.0 * burg * u[next]
                nz[m_map[i]] +=  2.0 * burg * u[prev]
            end
        elseif tag === :IMEX_6
            @inbounds for i in 1:256; nz[diag_map[i]] += -3.0 * ext[i] * u[i] * u[i]; end
        elseif tag === :ADV_1
            nc = 256
            @inbounds for i in 1:nc
                ui = u[i]; vi = u[nc + i]; u2 = ui * ui; tuv = 2.0 * ui * vi
                nz[diag_map[i]] += 60.0 * (tuv - 4.4); nz[uv_map[i]] += 60.0 * u2
                nz[vu_map[i]] += 60.0 * (3.4 - tuv); nz[diag_map[nc + i]] += -60.0 * u2
            end
        elseif tag === :ADV_2
            cx, cy = 2.5 * 24.0, -1.75 * 24.0
            @inbounds for i in 1:2304
                nz[diag_map[i]] += 1.0 - 2.0 * u[i]
                nz[p_map[i]] += -cx; nz[m_map[i]] += cx
                nz[u_map[i]] += -cy; nz[d_map[i]] += cy
            end
        elseif tag === :ADV_3
            @inbounds for i in 1:2304; nz[diag_map[i]] += 0.5 * cos(u[i]); end
        elseif tag === :ADV_4
            te = 18.0 * exp(-400.0 * (t - 0.15)^2)
            @inbounds for i in 1:512
                x = (i - 1) / 512.0; ui = u[i]
                f = te * exp(-80.0 * (x - 0.5)^2)
                nz[diag_map[i]] += -3.0 * ui * ui + 2.5 * ui - 0.25 - f
            end
        end
        nothing
    end
    return proto, jac!
end

function compute_errors(Y::Matrix{Float64}, ref_y::Matrix{Float64})
    size(Y) == size(ref_y) || return (false, Inf, Inf, Inf, "")
    all(isfinite, Y) || return (false, Inf, Inf, Inf, "")
    nt = size(ref_y, 2)
    per_t = Vector{Float64}(undef, nt)
    for k in 1:nt
        diff = norm(view(Y, :, k) .- view(ref_y, :, k))
        denom = max(norm(view(ref_y, :, k)), 1e-30)
        per_t[k] = diff / denom
    end
    de = maximum(per_t)
    ie = nt > 2 ? maximum(view(per_t, 2:(nt - 1))) : de
    ee = per_t[nt]
    # SHA256 over C-order (12, n) == Fortran/Julia column-major (n, 12) bytes!
    h = bytes2hex(sha256(reinterpret(UInt8, vec(Y))))
    return (true, de, ie, ee, h)
end

function self_verify(cases::Vector{CaseData}, out_path::String)
    rows = Any[]
    worst = 0.0
    for c in cases
        f0 = zeros(c.n); g0 = zeros(c.n); fd = zeros(c.n); gd = zeros(c.n)
        eval_F!(f0, c.y0, c, 0.0); eval_G!(g0, c.y0, c, 0.0)
        eval_F!(fd, c.diag_y, c, c.diag_t); eval_G!(gd, c.diag_y, c, c.diag_t)
        ef0 = maximum(abs.(f0 .- c.F0) ./ (1.0 .+ abs.(c.F0)))
        eg0 = maximum(abs.(g0 .- c.G0) ./ (1.0 .+ abs.(c.G0)))
        efd = maximum(abs.(fd .- c.diag_F) ./ (1.0 .+ abs.(c.diag_F)))
        egd = maximum(abs.(gd .- c.diag_G) ./ (1.0 .+ abs.(c.diag_G)))
        # Also verify analytical sparse Jacobian J * v vs central FD at diag_y
        proto, jac! = build_full_jac_builder(c)
        J = copy(proto); jac!(J, c.diag_y, nothing, c.diag_t)
        v = [sin(0.37 * i) for i in 1:c.n]
        eps = 1e-7
        fp = zeros(c.n); gp = zeros(c.n); fm = zeros(c.n); gm = zeros(c.n)
        eval_F!(fp, c.diag_y .+ eps .* v, c, c.diag_t); eval_G!(gp, c.diag_y .+ eps .* v, c, c.diag_t)
        eval_F!(fm, c.diag_y .- eps .* v, c, c.diag_t); eval_G!(gm, c.diag_y .- eps .* v, c, c.diag_t)
        jvp_fd = ((fp .+ gp) .- (fm .+ gm)) ./ (2 * eps)
        jvp_ex = J * v
        jerr = maximum(abs.(jvp_ex .- jvp_fd) ./ (1.0 .+ abs.(jvp_fd)))

        fft_err = 0.0
        if haskey(FFT_META, c.cid)
            m = FFT_META[c.cid]
            ncell = m.nx * m.ny
            ly_fft = zeros(c.n)
            for s in 1:m.nspec
                off = (s - 1) * ncell
                col = Vector(c.L_csc[(off + 1):(off + ncell), off + 1])
                y0s = c.y0[(off + 1):(off + ncell)]
                if m.ny == 1
                    lam = rfft(col)
                    ly_fft[(off + 1):(off + ncell)] .= irfft(lam .* rfft(y0s), m.nx)
                else
                    lam = rfft(reshape(col, m.nx, m.ny))
                    ly_fft[(off + 1):(off + ncell)] .= vec(irfft(lam .* rfft(reshape(y0s, m.nx, m.ny)), m.nx))
                end
            end
            fft_err = maximum(abs.(ly_fft .- c.G0) ./ (1.0 .+ abs.(c.G0)))
        end
        merr = max(ef0, eg0, efd, egd, fft_err)
        worst = max(worst, merr)
        push!(rows, Dict("case"=>c.cid, "e_f0"=>ef0, "e_g0"=>eg0, "e_fd"=>efd, "e_gd"=>egd, "jac_fd_err"=>jerr, "fft_err"=>fft_err, "pass"=>(merr <= 1e-10 && jerr <= 1e-5)))
    end
    ok = all(r -> r["pass"], rows)
    open(out_path, "w") do io
        JSON3.pretty(io, Dict("ecosystem"=>"julia", "cases_checked"=>length(rows), "max_rel_error"=>worst, "all_pass"=>ok, "cases"=>rows))
    end
    println(JSON3.write(Dict("ecosystem"=>"julia", "all_pass"=>ok, "max_rel_error"=>worst)))
    return ok ? 0 : 2
end

function measurement_record(c, arm, family, perm, obs, val, is_fixed)
    Dict{String,Any}(
        "measurement_schema"=>MEASUREMENT_SCHEMA, "ecosystem"=>"julia",
        "arm"=>arm, "family"=>family, "permission"=>perm, "observer_policy"=>obs,
        "case"=>c.cid, "cohort"=>c.cohort, "n"=>c.n, "level"=>level_id(val, is_fixed),
        "rtol"=>is_fixed ? 1e-8 : Float64(val), "steps"=>is_fixed ? Int(val) : 0,
        "reference_proxy"=>c.ref_proxy, "timing_scope"=>TIMING_SCOPE,
        "timing_excludes"=>["process_startup", "imports", "case_and_callback_construction",
                           "compile_warmup", "validation", "allocation_audit", "serialization"],
        "cold_wall_seconds"=>nothing, "first_solve_wall_seconds"=>nothing,
        "warmup_wall_seconds"=>nothing, "warm_wall_seconds"=>nothing,
        "timed_samples"=>Float64[], "repeat_validation"=>Any[],
        "timed_repeats_validated"=>false, "alloc_calls"=>nothing,
        "alloc_bytes"=>nothing, "peak_traced_bytes"=>nothing, "allocation_scope"=>nothing,
        "trajectory_variants"=>Any[], "error_aggregation"=>"max_over_primary_and_validated_timed_repeats")
end

function validate_sample(c, ts, Y, successful, dt, phase, primary_hash=nothing)
    clock_ok = length(ts) == length(c.times) && all(ts .== c.times)
    ok, de, ie, ee, h = compute_errors(Y, c.ref_y)
    initial_error = ok ? maximum(abs.(view(Y, :, 1) .- c.y0) ./ (1.0 .+ abs.(c.y0))) : nothing
    initial_ok = !isnothing(initial_error) && initial_error <= 128 * eps(Float64)
    complete = successful && clock_ok && ok && initial_ok
    same = isnothing(primary_hash) || h == primary_hash
    return Dict{String,Any}(
        "phase"=>phase, "status"=>(complete ? "success" : "failed"),
        "complete"=>complete, "clock_matches_requested"=>clock_ok,
        "initial_state_valid"=>initial_ok, "initial_state_error"=>initial_error,
        "initial_state_tolerance"=>128 * eps(Float64),
        "dense_error"=>ok ? de : nothing, "interior_dense_error"=>ok ? ie : nothing,
        "endpoint_error"=>ok ? ee : nothing, "trajectory_sha256"=>ok ? h : nothing,
        "trajectory_matches_primary"=>isnothing(primary_hash) || !ok ? nothing : same,
        "wall_seconds"=>dt)
end

function linear_backend_diagnostic(integrator, alg)
    # Observe concrete cache/operator types without selecting a different backend.
    out = Dict{String,Any}("integrator_cache_type"=>string(typeof(integrator.cache)))
    if hasproperty(alg, :linsolve)
        out["configured_linsolve_type"] = string(typeof(getproperty(alg, :linsolve)))
    end
    function visit(obj, path, depth)
        depth < 0 && return
        for name in (:W, :J, :linsolve, :nlsolver, :cache, :alg)
            hasproperty(obj, name) || continue
            value = getproperty(obj, name)
            key = path * "." * string(name)
            out[key * "_type"] = string(typeof(value))
            if name == :alg && value isa Enum
                out[key * "_value"] = string(value)
            elseif name in (:linsolve, :nlsolver, :cache, :alg)
                visit(value, key, depth - 1)
            end
        end
    end
    visit(integrator.cache, "cache", 4)
    return out
end

function run_one_arm_levels(io, c::CaseData, arm::String, family::String, perm::String, obs::String, prob, alg, levels, is_fixed::Bool, wall_cap::Float64, guard::CapGuard, postproc)
    arm_selected(arm) || return
    attempt_phase = Ref("none")
    function execute(rtol, steps, phase, cap; warmup=false)
        attempt_phase[] = phase
        phase_begin(phase, cap, c, arm, rtol)
        guard.cap_ns = UInt64(round(cap * 1e9))
        reset_cap!(guard, true)
        t0 = time_ns()
        guard.t0_ns = t0
        try
            integ = with_logger(NullLogger()) do
                if is_fixed
                    init(prob, alg; dt=c.T / steps, adaptive=false, saveat=c.times,
                         maxiters=warmup ? 2 : MAX_ITERS + steps + 10)
                else
                    init(prob, alg; reltol=rtol, abstol=0.01 * rtol, saveat=c.times,
                         maxiters=warmup ? 2 : MAX_ITERS)
                end
            end
            sol = with_logger(NullLogger()) do
                solve!(integ)
            end
            Y = postproc(sol)  # Includes FFT->physical requested-output conversion.
            ts = Float64.(sol.t)
            dt = (time_ns() - t0) / 1e9
            dt > cap && throw(WallCapExceeded(dt))
            return sol, Y, ts, dt, integ
        finally
            phase_end()
        end
    end

    warmup_s = nothing
    try
        _, _, _, warmup_s, _ = execute(1e-2, 10, "compile_warmup", WARMUP_CAP[]; warmup=true)
    catch e
        for val in levels
            rec = measurement_record(c, arm, family, perm, obs, val, is_fixed)
            rec["status"] = e isa WallCapExceeded ? "timeout" : "failed"
            rec["message"] = "warmup_failed: " * first(string(e), 180)
            println(io, JSON3.write(rec)); flush(io)
        end
        return
    end

    for val in levels
        rtol = is_fixed ? 1e-8 : Float64(val)
        steps = is_fixed ? Int(val) : 0
        rec = measurement_record(c, arm, family, perm, obs, val, is_fixed)
        rec["warmup_wall_seconds"] = warmup_s
        rec["warmup_scope"] = "two_step_solve_including_possible_compilation"
        try
            sol, Y, ts, dt, integ = execute(rtol, steps, "first_solve", wall_cap)
            rec["first_solve_wall_seconds"] = dt
            primary = validate_sample(c, ts, Y, SciMLBase.successful_retcode(sol.retcode), dt, "first_solve")
            push!(rec["repeat_validation"], primary)
            if primary["status"] != "success"
                rec["status"] = "incomplete"
                rec["message"] = "primary_status_clock_or_trajectory_failed"
                println(io, JSON3.write(rec)); flush(io)
                continue
            end
            for key in ("dense_error", "interior_dense_error", "endpoint_error", "trajectory_sha256")
                rec[key] = primary[key]
            end
            rec["requested_times"] = ts
            rec["requested_states"] = [collect(view(Y, :, k)) for k in axes(Y, 2)]
            rec["canonical_run"] = "first_solve"
            for key in ("dense_error", "interior_dense_error", "endpoint_error")
                rec["primary_" * key] = primary[key]
            end
            rec["linear_backend_diagnostic"] = linear_backend_diagnostic(integ, alg)
            samples = Float64[]
            for k in 1:REPEATS[]
                sr, yr, tr, dr, _ = execute(rtol, steps, "timed_repeat_$(k)", wall_cap)
                vr = validate_sample(c, tr, yr, SciMLBase.successful_retcode(sr.retcode), dr,
                                     "timed_repeat_$(k)", primary["trajectory_sha256"])
                push!(rec["repeat_validation"], vr)
                vr["status"] == "success" || error("repeat_$(k)_status_clock_or_trajectory_failed")
                for key in ("dense_error", "interior_dense_error", "endpoint_error")
                    rec[key] = max(rec[key], vr[key])
                end
                h = vr["trajectory_sha256"]
                if h != rec["trajectory_sha256"] && !any(v -> v["trajectory_sha256"] == h, rec["trajectory_variants"])
                    push!(rec["trajectory_variants"], Dict(
                        "trajectory_sha256"=>h, "requested_times"=>tr,
                        "requested_states"=>[collect(view(yr, :, k)) for k in axes(yr, 2)]))
                end
                push!(samples, dr)
            end
            isempty(samples) && push!(samples, dt)
            rec["timed_samples"] = samples
            rec["warm_wall_seconds"] = median(samples)
            rec["timed_repeats_validated"] = true
            rec["status"] = "success"; rec["message"] = "ok"
            st = sol.stats
            rec["work"] = Dict(
                "accepted_steps"=>st.naccept, "rejected_steps"=>st.nreject,
                "rhs_evals"=>st.nf, "linear_rhs_evals"=>st.nf2,
                "jac_evals"=>st.njacs, "linear_setups"=>st.nw,
                "linear_solves"=>st.nsolve, "linear_iters"=>nothing)
            if ALLOC_AUDIT[]
                try
                    allocation_sample = nothing
                alloc_b = @allocated begin
                    allocation_sample = execute(rtol, steps, "allocation_audit", wall_cap)
                end
                sa, ya, ta, da, _ = allocation_sample
                va = validate_sample(c, ta, ya, SciMLBase.successful_retcode(sa.retcode), da,
                                     "allocation_audit", primary["trajectory_sha256"])
                rec["allocation_validation"] = va
                if va["status"] == "success"
                    rec["alloc_bytes"] = alloc_b
                    rec["allocation_scope"] = "measurement_wrapper_including_" * TIMING_SCOPE
                    rec["allocation_metric"] = "julia_at_allocated_cumulative_gc_heap_bytes"
                end
                rec["allocation_status"] = va["status"]
                catch e
                    rec["allocation_status"] = "failed"
                    rec["allocation_message"] = first(string(e), 200)
                end
            end
        catch e
            if isempty(rec["repeat_validation"]) || last(rec["repeat_validation"])["phase"] != attempt_phase[]
                push!(rec["repeat_validation"], Dict(
                    "phase"=>attempt_phase[], "status"=>(e isa WallCapExceeded ? "timeout" : "failed"),
                    "complete"=>false, "clock_matches_requested"=>nothing, "trajectory_sha256"=>nothing,
                    "dense_error"=>nothing, "wall_seconds"=>nothing, "message"=>first(string(e), 200)))
            end
            rec["status"] = e isa WallCapExceeded ? "timeout" : "failed"
            rec["message"] = first(string(e), 200)
            rec["timed_samples"] = Float64[]
            rec["warm_wall_seconds"] = nothing
            rec["timed_repeats_validated"] = false
        end
        println(io, JSON3.write(rec)); flush(io)
    end
end

function run_benchmark(cases::Vector{CaseData}, out_path::String, wall_cap::Float64)
    open(out_path, "w") do io
        for c in cases
            guard = CapGuard(UInt64(0), UInt64(round(wall_cap * 1e9)), false, 0)
            tmp_g = zeros(c.n)

            # Unsplit full-RHS problem + analytical sparse J + tgrad
            proto, jac_full! = build_full_jac_builder(c)
            function f_full!(du, u, p, t)
                check_cap!(guard)
                eval_F!(du, u, c, t)
                eval_G!(tmp_g, u, c, t)
                du .+= tmp_g
                nothing
            end
            function j_full!(J, u, p, t)
                check_cap!(guard)
                jac_full!(J, u, p, t)
                nothing
            end
            function tg_full!(df, u, p, t)
                eval_tgrad!(df, u, c, t)
                nothing
            end
            ode_full = ODEProblem(ODEFunction(f_full!; jac=j_full!, jac_prototype=copy(proto), tgrad=tg_full!), copy(c.y0), (0.0, c.T))
            ode_erk = ODEProblem(f_full!, copy(c.y0), (0.0, c.T))

            to_mat(sol) = reduce(hcat, sol.u)

            # 1. Rodas5P (sparse analytical J, all 20 cases)
            run_one_arm_levels(io, c, "julia_rodas5p_sparse", "rosenbrock", "full_rhs_sparse_jac", "dense_interpolant_no_step_clip",
                ode_full, Rodas5P(autodiff=AutoFiniteDiff()), RTOLS, false, wall_cap, guard, to_mat)
            # 2. FBDF (sparse analytical J, all 20 cases)
            run_one_arm_levels(io, c, "julia_fbdf_sparse", "bdf_sparse", "full_rhs_sparse_jac", "dense_interpolant_no_step_clip",
                ode_full, FBDF(autodiff=AutoFiniteDiff()), RTOLS, false, wall_cap, guard, to_mat)
            # 3. Tsit5 (explicit, all 20 cases)
            run_one_arm_levels(io, c, "julia_tsit5", "erk", "full_rhs_only", "dense_interpolant_no_step_clip",
                ode_erk, Tsit5(), RTOLS, false, wall_cap, guard, to_mat)

            # Split fixed-L arms
            if !c.supported_fixed_l
                for (arm, fam, perm, obs, lvls, isf) in (
                    ("julia_kencarp47_sparse", "ark_sparse", "fixed_linear_G_sparse", "dense_interpolant_no_step_clip", RTOLS, false),
                    ("julia_kencarp4_gmres",   "ark_krylov", "fixed_linear_G_krylov", "dense_interpolant_no_step_clip", RTOLS, false),
                    ("julia_sbdf3_sparse",     "sbdf",       "fixed_linear_G_sparse", "fixed_step_grid", FIXED_STEPS, true),
                )
                    arm_selected(arm) || continue
                    for (idx, val) in enumerate(lvls)
                        rec = measurement_record(c, arm, fam, perm, obs, val, isf)
                        rec["status"] = "unsupported"; rec["message"] = "non_fixed_linear_G"
                        println(io, JSON3.write(rec))

                    end
                end
            else
                L = c.L_csc; Lnz = copy(L.nzval)
                f1_sp = ODEFunction(
                    (du, u, p, t) -> (check_cap!(guard); mul!(du, L, u); nothing);
                    jac=(J, u, p, t) -> (check_cap!(guard); copyto!(J.nzval, Lnz); nothing),
                    jac_prototype=copy(L)
                )
                f2_sp = (du, u, p, t) -> (check_cap!(guard); eval_F!(du, u, c, t); nothing)
                split_prob = SplitODEProblem(f1_sp, f2_sp, copy(c.y0), (0.0, c.T))

                run_one_arm_levels(io, c, "julia_kencarp47_sparse", "ark_sparse", "fixed_linear_G_sparse", "dense_interpolant_no_step_clip",
                    split_prob, KenCarp47(linsolve=UMFPACKFactorization(), autodiff=AutoFiniteDiff()), RTOLS, false, wall_cap, guard, to_mat)
                run_one_arm_levels(io, c, "julia_kencarp4_gmres", "ark_krylov", "fixed_linear_G_krylov", "dense_interpolant_no_step_clip",
                    split_prob, KenCarp4(linsolve=KrylovJL_GMRES(), autodiff=AutoFiniteDiff()), RTOLS, false, wall_cap, guard, to_mat)
                run_one_arm_levels(io, c, "julia_sbdf3_sparse", "sbdf", "fixed_linear_G_sparse", "fixed_step_grid",
                    split_prob, SBDF3(linsolve=UMFPACKFactorization(), autodiff=AutoFiniteDiff()), FIXED_STEPS, true, wall_cap, guard, to_mat)
            end

            # 7. Spectral 1D/2D RFFT KenCarp47
            if !arm_selected("julia_kencarp47_fft")
                flush(io)
                continue
            end
            if !haskey(FFT_META, c.cid)
                for rtol in RTOLS
                    rec = measurement_record(c, "julia_kencarp47_fft", "ark_fft", "fixed_linear_G_fft",
                                             "dense_interpolant_no_step_clip", rtol, false)
                    rec["status"] = "unsupported"; rec["message"] = "non_periodic_separable"
                    println(io, JSON3.write(rec))
                end
            else
                m = FFT_META[c.cid]
                ncell = m.nx * m.ny
                sample_p = m.ny == 1 ? zeros(Float64, m.nx) : zeros(Float64, m.nx, m.ny)
                p_rfft = plan_rfft(sample_p)
                sample_h = p_rfft * sample_p
                p_irfft = plan_irfft(sample_h, m.nx)
                n_modes = length(sample_h)
                lam_all = Vector{ComplexF64}(undef, m.nspec * n_modes)
                u0_hat = Vector{ComplexF64}(undef, m.nspec * n_modes)
                for s in 1:m.nspec
                    po = (s - 1) * ncell; mo = (s - 1) * n_modes
                    col = Vector(c.L_csc[(po + 1):(po + ncell), po + 1])
                    y0s = c.y0[(po + 1):(po + ncell)]
                    lam_s = m.ny == 1 ? (p_rfft * col) : (p_rfft * reshape(col, m.nx, m.ny))
                    if maximum(abs.(imag.(lam_s))) <= 1e-11 * (1.0 + maximum(abs.(real.(lam_s))))
                        lam_s = ComplexF64.(real.(lam_s))
                    end
                    copyto!(view(lam_all, (mo + 1):(mo + n_modes)), vec(lam_s))
                    yh = m.ny == 1 ? (p_rfft * y0s) : (p_rfft * reshape(y0s, m.nx, m.ny))
                    copyto!(view(u0_hat, (mo + 1):(mo + n_modes)), vec(yh))
                end
                buf_h = similar(sample_h); u_ph = zeros(c.n); du_ph = zeros(c.n)
                function f1_fft_cb!(du, u, p, t)
                    check_cap!(guard)
                    @inbounds for i in eachindex(du)
                        du[i] = lam_all[i] * u[i]
                    end
                    nothing
                end
                f1_fft = ODEFunction(
                    f1_fft_cb!;
                    jac=(J, u, p, t) -> (check_cap!(guard); copyto!(J.diag, lam_all); nothing),
                    jac_prototype=Diagonal(copy(lam_all))
                )
                function f2_fft!(du_h, u_h, p, t)
                    check_cap!(guard)
                    for s in 1:m.nspec
                        mo = (s - 1) * n_modes; po = (s - 1) * ncell
                        copyto!(vec(buf_h), view(u_h, (mo + 1):(mo + n_modes)))
                        if m.ny == 1
                            mul!(view(u_ph, (po + 1):(po + ncell)), p_irfft, buf_h)
                        else
                            mul!(reshape(view(u_ph, (po + 1):(po + ncell)), m.nx, m.ny), p_irfft, buf_h)
                        end
                    end
                    eval_F!(du_ph, u_ph, c, t)
                    for s in 1:m.nspec
                        mo = (s - 1) * n_modes; po = (s - 1) * ncell
                        if m.ny == 1
                            mul!(view(du_h, (mo + 1):(mo + n_modes)), p_rfft, view(du_ph, (po + 1):(po + ncell)))
                        else
                            mul!(reshape(view(du_h, (mo + 1):(mo + n_modes)), div(m.nx,2)+1, m.ny), p_rfft, reshape(view(du_ph, (po + 1):(po + ncell)), m.nx, m.ny))
                        end
                    end
                    nothing
                end
                split_fft = SplitODEProblem(f1_fft, f2_fft!, copy(u0_hat), (0.0, c.T))
                function post_fft(sol)
                    Y = Matrix{Float64}(undef, c.n, length(sol.u))
                    for k in eachindex(sol.u)
                        uk = sol.u[k]
                        for s in 1:m.nspec
                            mo = (s - 1) * n_modes; po = (s - 1) * ncell
                            copyto!(vec(buf_h), view(uk, (mo + 1):(mo + n_modes)))
                            if m.ny == 1
                                mul!(view(Y, (po + 1):(po + ncell), k), p_irfft, buf_h)
                            else
                                mul!(reshape(view(Y, (po + 1):(po + ncell), k), m.nx, m.ny), p_irfft, buf_h)
                            end
                        end
                    end
                    return Y
                end
                run_one_arm_levels(io, c, "julia_kencarp47_fft", "ark_fft", "fixed_linear_G_fft", "dense_interpolant_no_step_clip",
                    split_fft, KenCarp47(autodiff=AutoFiniteDiff()), RTOLS, false, wall_cap, guard, post_fft)
            end
            flush(io)
            println(JSON3.write(Dict("ecosystem"=>"julia", "case"=>c.cid, "done"=>true)))
            flush(stdout)
        end
    end
end

function main()
    global ROOT, V2_DIR, FIX_DIR
    out_path = ""; do_verify = false; wall_cap = 8.0
    selected_cases = String[]; selected_rtols = Float64[]; selected_steps = Int[]
    reference_dir = nothing; fixtures_dir = nothing
    i = 1
    while i <= length(ARGS)
        a = ARGS[i]
        if a == "--out"; out_path = ARGS[i + 1]; i += 2
        elseif a == "--self-verify"; do_verify = true; i += 1
        elseif a == "--wall-cap"; wall_cap = parse(Float64, ARGS[i + 1]); i += 2
        elseif a == "--warmup-cap"; WARMUP_CAP[] = parse(Float64, ARGS[i + 1]); i += 2
        elseif a == "--repeats"; REPEATS[] = parse(Int, ARGS[i + 1]); i += 2
        elseif a == "--alloc-audit"; ALLOC_AUDIT[] = true; i += 1
        elseif a == "--repo-root"; ROOT = abspath(ARGS[i + 1]); i += 2
        elseif a == "--reference-dir"; reference_dir = ARGS[i + 1]; i += 2
        elseif a == "--fixtures"; fixtures_dir = ARGS[i + 1]; i += 2
        elseif a == "--watchdog-state"; WATCHDOG_STATE[] = ARGS[i + 1]; i += 2
        elseif a == "--case"; push!(selected_cases, ARGS[i + 1]); i += 2
        elseif a == "--arm"; push!(SELECTED_ARMS, ARGS[i + 1]); i += 2
        elseif a == "--rtol"; push!(selected_rtols, parse(Float64, ARGS[i + 1])); i += 2
        elseif a == "--steps"; push!(selected_steps, parse(Int, ARGS[i + 1])); i += 2
        else; error("Unknown arg $a")
        end
    end
    0 < wall_cap <= 8 || error("Require 0 < wall-cap <= 8")
    0 < WARMUP_CAP[] <= 60 || error("Require 0 < warmup-cap <= 60")
    0 <= REPEATS[] <= 10 || error("Require 0 <= repeats <= 10")
    all(x -> isfinite(x) && x > 0, selected_rtols) || error("rtol must be finite and positive")
    all(x -> x > 0, selected_steps) || error("steps must be positive")
    all(x -> x in ALL_CASES, selected_cases) || error("Unknown case")
    all(x -> x in ARM_NAMES, SELECTED_ARMS) || error("Unknown arm")
    isempty(out_path) && error("--out is required")
    original = normpath(joinpath(@__DIR__, "..", "results"))
    startswith(abspath(out_path), original * "/") && error("Historical results are immutable")
    ispath(out_path) && error("Refusing to overwrite existing output: $out_path")
    if !isempty(selected_rtols); empty!(RTOLS); append!(RTOLS, unique(selected_rtols)); end
    if !isempty(selected_steps); empty!(FIXED_STEPS); append!(FIXED_STEPS, unique(selected_steps)); end
    V2_DIR = isnothing(reference_dir) ? joinpath(ROOT, "research/vigilode_rdi/V2") : abspath(reference_dir)
    FIX_DIR = isnothing(fixtures_dir) ? joinpath(V2_DIR, "fixtures") : abspath(fixtures_dir)
    refs = JSON3.read(read(joinpath(V2_DIR, "REFERENCES.json"), String))[:cases]
    cases = [load_case(cid, refs) for cid in (isempty(selected_cases) ? ALL_CASES : unique(selected_cases))]
    mkpath(dirname(abspath(out_path)))
    if do_verify
        exit(self_verify(cases, out_path))
    else
        run_benchmark(cases, out_path, wall_cap)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    main()
end
