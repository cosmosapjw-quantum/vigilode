#!/usr/bin/env julia
# Capture process entry timestamp BEFORE package imports for accurate --mode cold timing.
const PROCESS_ENTRY_NS = time_ns()

const SUPPORTED_ARMS = String[
    # 1. Nonstiff & Auto-Switching
    "julia_tsit5",
    "julia_vern7",
    "julia_auto_tsit5_rodas5p",
    # 2. Stiff Dense / Sparse KLU / Krylov GMRES
    "julia_rodas5p_dense",
    "julia_rodas5p_klu",
    "julia_rodas5p_gmres",
    "julia_fbdf_dense",
    "julia_fbdf_klu",
    "julia_fbdf_gmres",
    "julia_qndf_dense",
    "julia_radauiia5_dense",
    # 3. IMEX / Spectral FFT
    "julia_kencarp4_klu",
    "julia_kencarp4_gmres",
    "julia_kencarp4_rfft",
    # 4. Workspace / Symbolic Reuse
    "julia_rodas5p_klu_reuse",
    "julia_fbdf_klu_reuse",
    # 5. Suite E DAEs & Events
    "julia_rodas5p_mass",
    "julia_radauiia5_mass",
    "julia_fbdf_mass",
    "julia_callback",
]

# Fast-path --list-arms without loading OrdinaryDiffEq
if (abspath(PROGRAM_FILE) == @__FILE__) && ("--list-arms" in ARGS)
    arms_json = join(["\"" * a * "\"" for a in SUPPORTED_ARMS], ",")
    println("{\"language\":\"julia\",\"arms\":[$(arms_json)]}")
    exit(0)
end

using JSON3
using SciMLBase
using OrdinaryDiffEq
using OrdinaryDiffEqBDF
using OrdinaryDiffEqRosenbrock
using OrdinaryDiffEqSDIRK
using OrdinaryDiffEqTsit5
using OrdinaryDiffEqFIRK
using OrdinaryDiffEqVerner
using LinearSolve
using Krylov
using FFTW
using SparseArrays
using LinearAlgebra
using Statistics
using Logging
using Base.Threads

FFTW.set_num_threads(1)
LinearAlgebra.BLAS.set_num_threads(1)

const MAX_ITERS = 100_000
const SUPPORTED_ARM_SET = Set(SUPPORTED_ARMS)

struct WallCapExceeded <: Exception
    elapsed::Float64
end

mutable struct CapGuard
    t0_ns::UInt64
    cap_ns::UInt64
    enabled::Bool
    calls::Int
end

CapGuard() = CapGuard(UInt64(0), UInt64(0), false, 0)

@inline function arm_cap!(g::CapGuard, t0_ns::UInt64, cap_s::Float64)
    g.t0_ns = t0_ns
    g.cap_ns = UInt64(round(max(cap_s, 1e-6) * 1.0e9))
    g.calls = 0
    g.enabled = true
    nothing
end

@inline function disarm_cap!(g::CapGuard)
    g.enabled = false
    nothing
end

@inline function check_cap!(g::CapGuard)
    if g.enabled
        c = g.calls + 1
        g.calls = c
        if c == 1 || (c & 15) == 0
            el = time_ns() - g.t0_ns
            if el > g.cap_ns
                throw(WallCapExceeded(el / 1.0e9))
            end
        end
    end
    nothing
end

mutable struct WorkCounters
    rhs_evals::Int
    jac_evals::Int
    jvp_evals::Int
end

WorkCounters() = WorkCounters(0, 0, 0)
@inline function reset_counters!(w::WorkCounters)
    w.rhs_evals = 0
    w.jac_evals = 0
    w.jvp_evals = 0
    nothing
end

struct CaseSpec
    id::String
    suite::String
    kind::String
    n::Int
    nx::Int
    ny::Int
    ml::Int
    mu::Int
    t0::Float64
    t1::Float64
    t_eval::Vector{Float64}
    y0::Vector{Float64}
    atol_factor::Float64
    atol_floor::Float64
    wall_cap_s::Float64
    probe_t::Float64
    probe_y::Vector{Float64}
    probe_v::Vector{Float64}
    params::Dict{String, Any}
    leagues::Vector{String}
    mol_base_case::String
    mol_radius::Int
    mol_reaction_kind::String
    mol_L_csc::Union{Nothing, SparseMatrixCSC{Float64, Int}}
    mol_L_csr::Union{Nothing, SparseMatrixCSC{Float64, Int}}
    mol_forcing::Vector{Float64}
    mol_has_forcing::Bool
    mol_weights::Vector{Float64}
    mol_exact::Vector{Float64}
    mol_has_exact::Bool
end

include(joinpath(@__DIR__, "operators.jl"))

function read_le_i64(path::String, expected_len::Int)::Vector{Int64}
    raw = Vector{Int64}(undef, expected_len)
    open(path, "r") do io
        read!(io, raw)
    end
    @inbounds for i in eachindex(raw)
        raw[i] = ltoh(raw[i])
    end
    return raw
end

function read_le_f64(path::String, expected_len::Int)::Vector{Float64}
    raw = Vector{Float64}(undef, expected_len)
    open(path, "r") do io
        read!(io, raw)
    end
    @inbounds for i in eachindex(raw)
        raw[i] = ltoh(raw[i])
    end
    return raw
end

function load_fixtures_dict(fixtures_path::String)::Dict{String, Any}
    raw = JSON3.read(read(fixtures_path, String))
    out = Dict{String, Any}()
    for entry in raw[:cases]
        d = Dict{String, Any}()
        for (k, v) in pairs(entry)
            d[String(k)] = v
        end
        out[String(entry[:id])] = d
    end
    return out
end

function to_param_dict(obj)::Dict{String, Any}
    d = Dict{String, Any}()
    if obj !== nothing
        for (k, v) in pairs(obj)
            d[String(k)] = v isa AbstractVector ? collect(v) : v
        end
    end
    return d
end

function load_case_spec(case_id::String, fixtures_map::Dict{String, Any}, mol_dir::String)::CaseSpec
    if !isempty(mol_dir)
        meta_path = joinpath(mol_dir, case_id * ".json")
        if isfile(meta_path)
            meta = JSON3.read(read(meta_path, String))
            base_case = String(meta[:base_case])
            base = get(fixtures_map, base_case, nothing)
            n = Int(meta[:n])
            nnz = Int(meta[:nnz])
            t0 = Float64(meta[:t0])
            t1 = Float64(meta[:t1])
            t_eval = Float64.(collect(meta[:t_eval]))
            rk = String(meta[:reaction_kind])
            radius = Int(meta[:radius])
            has_exact = Bool(meta[:has_exact])
            has_forcing = Bool(meta[:has_forcing])
            params = haskey(meta, :params) ? to_param_dict(meta[:params]) : Dict{String, Any}()

            col_ptrs = Int.(read_le_i64(joinpath(mol_dir, case_id * ".col_ptrs.i64"), n + 1)) .+ 1
            row_idx = Int.(read_le_i64(joinpath(mol_dir, case_id * ".row_idx.i64"), nnz)) .+ 1
            values = read_le_f64(joinpath(mol_dir, case_id * ".values.f64"), nnz)
            L_csc = SparseMatrixCSC(n, n, col_ptrs, row_idx, values)
            L_csr = sparse(transpose(L_csc))

            y0 = read_le_f64(joinpath(mol_dir, case_id * ".y0.f64"), n)
            weights = read_le_f64(joinpath(mol_dir, case_id * ".weights.f64"), n)
            forcing = has_forcing ? read_le_f64(joinpath(mol_dir, case_id * ".forcing.f64"), n) : Float64[]
            exact = has_exact ? read_le_f64(joinpath(mol_dir, case_id * ".exact.f64"), n) : Float64[]

            probe_y_path = joinpath(mol_dir, case_id * ".probe_y.f64")
            probe_v_path = joinpath(mol_dir, case_id * ".probe_v.f64")
            probe_y = isfile(probe_y_path) ? read_le_f64(probe_y_path, n) : copy(y0)
            probe_v = isfile(probe_v_path) ? read_le_f64(probe_v_path, n) : begin
                vv = [sin(1.234567 * i) for i in 1:n]
                nv = norm(vv)
                nv > 0 ? vv ./ nv : ones(n)
            end

            atol_factor = base !== nothing ? Float64(base["atol_factor"]) : 1.0e-2
            atol_floor = base !== nothing ? Float64(base["atol_floor"]) : 1.0e-12
            wall_cap_s = base !== nothing ? Float64(base["wall_cap_s"]) : 60.0
            leagues = base !== nothing ? String.(collect(base["leagues"])) : String["L2_structured"]

            return CaseSpec(
                case_id, "D", "mol_exported", n, 0, 0, 0, 0,
                t0, t1, t_eval, y0, atol_factor, atol_floor, wall_cap_s,
                0.5 * (t0 + t1), probe_y, probe_v, params, leagues,
                base_case, radius, rk, L_csc, L_csr, forcing, has_forcing,
                weights, exact, has_exact,
            )
        end
    end

    haskey(fixtures_map, case_id) || error("Unknown case_id '$case_id' (not in fixtures and not in mol-dir='$mol_dir')")
    c = fixtures_map[case_id]
    kind = String(c["kind"])
    kind == "mol_v2_r2_factorial" && error("Case '$case_id' is a Suite D template; pass exported <mol_id> with --mol-dir <dir>.")
    n = Int(c["n"])
    nx = haskey(c, "nx") ? Int(c["nx"]) : 0
    ny = haskey(c, "ny") ? Int(c["ny"]) : 0
    ml = haskey(c, "ml") ? Int(c["ml"]) : 0
    mu = haskey(c, "mu") ? Int(c["mu"]) : 0
    t0 = Float64(c["t0"])
    t1 = Float64(c["t1"])
    t_eval = Float64.(collect(c["t_eval"]))
    y0 = Float64.(collect(c["y0"]))
    atol_factor = Float64(c["atol_factor"])
    atol_floor = Float64(c["atol_floor"])
    wall_cap_s = Float64(c["wall_cap_s"])
    probe_t = haskey(c, "probe_t") ? Float64(c["probe_t"]) : 0.5 * (t0 + t1)
    probe_y = haskey(c, "probe_y") ? Float64.(collect(c["probe_y"])) : copy(y0)
    probe_v = haskey(c, "probe_v") ? Float64.(collect(c["probe_v"])) : ones(n) ./ sqrt(Float64(n))
    params = haskey(c, "params") ? to_param_dict(c["params"]) : Dict{String, Any}()
    leagues = haskey(c, "leagues") ? String.(collect(c["leagues"])) : String["L1_blackbox"]

    return CaseSpec(
        case_id, String(c["suite"]), kind, n, nx, ny, ml, mu,
        t0, t1, t_eval, y0, atol_factor, atol_floor, wall_cap_s,
        probe_t, probe_y, probe_v, params, leagues,
        "", 0, "", nothing, nothing, Float64[], false,
        Float64[], Float64[], false,
    )
end

# ------------------------------------------------------------------------------
# League & Fail-Closed Terminal State Classification
# ------------------------------------------------------------------------------
function arm_league(arm::String, c::CaseSpec)::String
    if arm in ("julia_kencarp4_klu", "julia_kencarp4_gmres", "julia_kencarp4_rfft",
               "julia_rodas5p_klu_reuse", "julia_fbdf_klu_reuse",
               "julia_rodas5p_klu", "julia_fbdf_klu", "julia_rodas5p_gmres", "julia_fbdf_gmres")
        return "L2_structured"
    end
    if c.kind == "mol_exported" || (length(c.leagues) == 1 && c.leagues[1] == "L2_structured")
        return "L2_structured"
    end
    return "L1_blackbox"
end

is_krylov_arm(arm::String)::Bool = arm in ("julia_rodas5p_gmres", "julia_fbdf_gmres", "julia_kencarp4_gmres")

function classify_terminal_state(retcode, arm::String, reached_t_end::Bool, clock_ok::Bool,
                                 all_finite::Bool, init_ok::Bool, timed_out::Bool, err_msg::String)::String
    timed_out && return "TIMEOUT_INCOMPLETE"
    if retcode == SciMLBase.ReturnCode.MaxTime
        return "TIMEOUT_INCOMPLETE"
    elseif retcode == SciMLBase.ReturnCode.MaxIters
        return "STEP_LIMIT_EXCEEDED"
    elseif retcode == SciMLBase.ReturnCode.InternalLinearSolveFailed
        return is_krylov_arm(arm) ? "KRYLOV_EXHAUSTED" : "STAGNATION"
    elseif !isempty(err_msg)
        low = lowercase(err_msg)
        if occursin("krylov", low) || occursin("gmres", low) || (is_krylov_arm(arm) && occursin("linear", low))
            return "KRYLOV_EXHAUSTED"
        elseif occursin("timeout", low) || occursin("wallcap", low)
            return "TIMEOUT_INCOMPLETE"
        elseif occursin("maxiter", low)
            return "STEP_LIMIT_EXCEEDED"
        end
        return "STAGNATION"
    elseif !SciMLBase.successful_retcode(retcode)
        return "STAGNATION"
    elseif !all_finite || !clock_ok || !reached_t_end || !init_ok
        return "ACCURACY_REJECTED"
    else
        return "COMPLETE_OK"
    end
end

function extract_linear_backend_diag(integ, alg)::Dict{String, Any}
    out = Dict{String, Any}("integrator_cache_type" => first(string(typeof(integ.cache)), 180))
    if hasproperty(alg, :linsolve)
        out["configured_linsolve_type"] = first(string(typeof(getproperty(alg, :linsolve))), 180)
    end
    function visit(obj, path::String, depth::Int)
        depth < 0 && return
        for name in (:W, :J, :linsolve, :nlsolver, :cache, :alg)
            hasproperty(obj, name) || continue
            val = getproperty(obj, name)
            key = path * "." * string(name)
            out[key * "_type"] = first(string(typeof(val)), 180)
            if name in (:linsolve, :nlsolver, :cache)
                visit(val, key, depth - 1)
            end
        end
    end
    try
        visit(integ.cache, "cache", 3)
    catch
    end
    return out
end

@noinline function _time_rhs_barrier(f!::F, dy::Vector{Float64}, yp::Vector{Float64}, p::P, tp::Float64) where {F, P}
    f!(dy, yp, p, tp)
    t0 = time_ns()
    f!(dy, yp, p, tp)
    one_s = max(1.0e-8, (time_ns() - t0) * 1.0e-9)
    iters = clamp(round(Int, 0.005 / one_s), 20, 200_000)
    sink = 0.0
    for _ in 1:2
        for _ in 1:iters
            f!(dy, yp, p, tp)
            sink += dy[1]
        end
    end
    ns = Vector{Float64}(undef, 7)
    for r in 1:7
        ts = time_ns()
        for _ in 1:iters
            f!(dy, yp, p, tp)
            sink += dy[1]
        end
        ns[r] = (time_ns() - ts) / Float64(iters)
    end
    sort!(ns)
    return (iters, ns[4], ns[1], sink)
end

@noinline function _time_jac_dense_barrier(jd!::F, Jd::Matrix{Float64}, yp::Vector{Float64}, p::P, tp::Float64) where {F, P}
    jd!(Jd, yp, p, tp)
    t0 = time_ns()
    jd!(Jd, yp, p, tp)
    one_s = max(1.0e-8, (time_ns() - t0) * 1.0e-9)
    iters = clamp(round(Int, 0.005 / one_s), 10, 100_000)
    sink = 0.0
    for _ in 1:2
        for _ in 1:iters
            jd!(Jd, yp, p, tp)
            sink += Jd[1, 1]
        end
    end
    ns = Vector{Float64}(undef, 7)
    for r in 1:7
        ts = time_ns()
        for _ in 1:iters
            jd!(Jd, yp, p, tp)
            sink += Jd[1, 1]
        end
        ns[r] = (time_ns() - ts) / Float64(iters)
    end
    sort!(ns)
    return (iters, ns[4], ns[1], sink)
end

@noinline function _time_jac_sparse_barrier(js!::F, Jsp::M, yp::Vector{Float64}, p::P, tp::Float64) where {F, M, P}
    js!(Jsp, yp, p, tp)
    t0 = time_ns()
    js!(Jsp, yp, p, tp)
    one_s = max(1.0e-8, (time_ns() - t0) * 1.0e-9)
    iters = clamp(round(Int, 0.005 / one_s), 10, 100_000)
    sink = 0.0
    for _ in 1:2
        for _ in 1:iters
            js!(Jsp, yp, p, tp)
            sink += Jsp.nzval[1]
        end
    end
    ns = Vector{Float64}(undef, 7)
    for r in 1:7
        ts = time_ns()
        for _ in 1:iters
            js!(Jsp, yp, p, tp)
            sink += Jsp.nzval[1]
        end
        ns[r] = (time_ns() - ts) / Float64(iters)
    end
    sort!(ns)
    return (iters, ns[4], ns[1], sink)
end

@noinline function _time_jvp_barrier(jvp!::F, jv::Vector{Float64}, vp::Vector{Float64}, yp::Vector{Float64}, p::P, tp::Float64) where {F, P}
    jvp!(jv, vp, yp, p, tp)
    t0 = time_ns()
    jvp!(jv, vp, yp, p, tp)
    one_s = max(1.0e-8, (time_ns() - t0) * 1.0e-9)
    iters = clamp(round(Int, 0.005 / one_s), 10, 100_000)
    sink = 0.0
    for _ in 1:2
        for _ in 1:iters
            jvp!(jv, vp, yp, p, tp)
            sink += jv[1]
        end
    end
    ns = Vector{Float64}(undef, 7)
    for r in 1:7
        ts = time_ns()
        for _ in 1:iters
            jvp!(jv, vp, yp, p, tp)
            sink += jv[1]
        end
        ns[r] = (time_ns() - ts) / Float64(iters)
    end
    sort!(ns)
    return (iters, ns[4], ns[1], sink)
end

function run_model_cost_case(c::CaseSpec, ops::CaseOperators)
    n = c.n
    yp = c.probe_y; vp = c.probe_v; tp = c.probe_t; p = ops.p_init
    dy = zeros(Float64, n)
    jv = zeros(Float64, n)
    iters_rhs, rhs_med, rhs_min, s1 = _time_rhs_barrier(ops.f!, dy, yp, p, tp)

    is_banded = (c.ml > 0 || c.mu > 0) && (c.ml + c.mu + 1 < n)
    if is_banded
        jac_kind = "sparse_band"
        Jsp = copy(ops.jac_sparse_proto)
        iters_jac, jac_med, jac_min, s2 = _time_jac_sparse_barrier(ops.jac_sparse!, Jsp, yp, p, tp)
    elseif ops.jac_dense! !== nothing && n <= 64
        jac_kind = "dense"
        Jd = zeros(Float64, n, n)
        iters_jac, jac_med, jac_min, s2 = _time_jac_dense_barrier(ops.jac_dense!, Jd, yp, p, tp)
    else
        jac_kind = "jvp"
        iters_jac, jac_med, jac_min, s2 = _time_jvp_barrier(ops.jvp!, jv, vp, yp, p, tp)
    end
    if s1 + s2 == 1.23456789e300; println(stderr, s1 + s2); end
    return Dict{String, Any}(
        "case_id" => c.id,
        "n" => n,
        "iters_rhs" => iters_rhs,
        "rhs_ns_median" => rhs_med,
        "rhs_ns_min" => rhs_min,
        "jac_kind" => jac_kind,
        "iters_jac" => iters_jac,
        "jac_ns_median" => jac_med,
        "jac_ns_min" => jac_min,
    )
end

# ------------------------------------------------------------------------------
# Parity Mode (--mode parity)
# ------------------------------------------------------------------------------
function run_parity(c::CaseSpec, ops::CaseOperators, arm::String)
    n = c.n
    y0 = c.y0; yp = c.probe_y; vp = c.probe_v; tp = c.probe_t; p = ops.p_init

    f_y0 = zeros(Float64, n)
    f_probe = zeros(Float64, n)
    jvp_probe = zeros(Float64, n)
    tgrad_probe = zeros(Float64, n)

    ops.f!(f_y0, y0, p, c.t0)
    ops.f!(f_probe, yp, p, tp)
    ops.jvp!(jvp_probe, vp, yp, p, tp)
    ops.tgrad!(tgrad_probe, yp, p, tp)

    Jsp = copy(ops.jac_sparse_proto)
    ops.jac_sparse!(Jsp, yp, p, tp)
    jvp_sp = Jsp * vp
    jvp_vs_sp_err = maximum(abs.(jvp_probe .- jvp_sp) ./ (1.0 .+ abs.(jvp_sp)))

    jvp_vs_dense_err = 0.0
    if ops.jac_dense! !== nothing
        Jd = zeros(Float64, n, n)
        ops.jac_dense!(Jd, yp, p, tp)
        jvp_d = Jd * vp
        jvp_vs_dense_err = maximum(abs.(jvp_probe .- jvp_d) ./ (1.0 .+ abs.(jvp_d)))
    end

    eps_fd = 1.0e-7
    fp = zeros(Float64, n); fm = zeros(Float64, n)
    ops.f!(fp, yp .+ eps_fd .* vp, p, tp)
    ops.f!(fm, yp .- eps_fd .* vp, p, tp)
    jvp_fd = (fp .- fm) ./ (2.0 * eps_fd)
    jac_vs_fd_err = maximum(abs.(jvp_probe .- jvp_fd) ./ (1.0 .+ abs.(jvp_fd)))

    eps_t = 1.0e-7
    ops.f!(fp, yp, p, tp + eps_t)
    ops.f!(fm, yp, p, tp - eps_t)
    tgrad_fd = (fp .- fm) ./ (2.0 * eps_t)
    tgrad_vs_fd_err = maximum(abs.(tgrad_probe .- tgrad_fd) ./ (1.0 .+ abs.(tgrad_fd)))

    L_probe = nothing; N_probe = nothing
    imex_sum_err = 0.0; rfft_vs_L_err = 0.0
    if ops.has_imex
        L_probe = zeros(Float64, n); N_probe = zeros(Float64, n)
        ops.imex_f1!(L_probe, yp, p, tp)
        ops.imex_f2!(N_probe, yp, p, tp)
        imex_sum_err = maximum(abs.((L_probe .+ N_probe) .- f_probe) ./ (1.0 .+ abs.(f_probe)))
    end
    if ops.has_rfft
        yh = ops.rfft_plan * yp
        ly_fft = ops.irfft_plan * (ops.rfft_lam .* yh)
        rfft_vs_L_err = maximum(abs.(ly_fft .- L_probe) ./ (1.0 .+ abs.(L_probe)))
    end

    csr_vs_csc_err = 0.0
    if c.kind == "mol_exported" && c.mol_L_csc !== nothing && c.mol_L_csr !== nothing
        y_csc = c.mol_L_csc * vp
        y_csr = zeros(Float64, n)
        spmv_csr!(y_csr, c.mol_L_csr, vp)
        csr_vs_csc_err = maximum(abs.(y_csr .- y_csc) ./ (1.0 .+ abs.(y_csc)))
    end

    mass_mv_probe = c.kind == "dae_mass_matrix" ? Vector{Float64}(ops.mass_matrix * vp) : nothing

    pass = all(isfinite, f_y0) && all(isfinite, f_probe) && all(isfinite, jvp_probe) &&
           all(isfinite, tgrad_probe) &&
           jvp_vs_sp_err <= 1.0e-12 && jvp_vs_dense_err <= 1.0e-12 &&
           imex_sum_err <= 1.0e-12 && rfft_vs_L_err <= 1.0e-12 &&
           csr_vs_csc_err <= 1.0e-12 &&
           jac_vs_fd_err <= 1.0e-4 && tgrad_vs_fd_err <= 1.0e-4

    diag = Dict{String, Any}(
        "mode" => "parity",
        "julia_version" => string(VERSION),
        "num_threads" => Threads.nthreads(),
        "parity_self_check" => Dict{String, Any}(
            "jvp_vs_sparse_jac_rel_err" => jvp_vs_sp_err,
            "jvp_vs_dense_jac_rel_err" => jvp_vs_dense_err,
            "jac_vs_fd_rel_err" => jac_vs_fd_err,
            "tgrad_vs_fd_rel_err" => tgrad_vs_fd_err,
            "imex_sum_rel_err" => imex_sum_err,
            "rfft_vs_L_rel_err" => rfft_vs_L_err,
            "csr_vs_csc_rel_err" => csr_vs_csc_err,
            "pass" => pass,
        ),
    )

    rec = Dict{String, Any}(
        "arm" => arm, "language" => "julia", "league" => arm_league(arm, c),
        "case_id" => c.id, "rtol" => 0.0, "atol" => 0.0,
        "terminal_state" => pass ? "COMPLETE_OK" : "ACCURACY_REJECTED",
        "reached_t_end" => pass, "t_reached" => tp,
        "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
        "warmup_wall_seconds" => nothing, "cold_process_seconds" => nothing,
        "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
        "work" => Dict{String, Any}(
            "accepted_steps" => 0, "rejected_steps" => 0, "rhs_evals" => 2,
            "jac_evals" => 1, "jvp_evals" => 1, "factorizations" => 0,
            "linear_solves" => 0, "linear_iters" => 0, "output_clipped_steps" => 0,
        ),
        "alloc_calls" => nothing, "alloc_bytes" => nothing, "events" => nothing,
        "diagnostics" => diag,
        "probe_t" => tp, "f_y0" => f_y0, "f_probe" => f_probe,
        "jvp_probe" => jvp_probe, "tgrad_probe" => tgrad_probe,
    )
    if L_probe !== nothing
        rec["L_probe"] = L_probe
        rec["N_probe"] = N_probe
    end
    if mass_mv_probe !== nothing
        rec["mass_mv_probe"] = mass_mv_probe
    end
    return rec
end

# ------------------------------------------------------------------------------
# Solver Arm Factory (Split into small helpers for fast JIT)
# ------------------------------------------------------------------------------
function wrap_basic_cbs(ops::CaseOperators, guard::CapGuard, counters::WorkCounters)
    f_w!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.f!(du, u, pp, t); nothing)
    jd_w!(J, u, pp, t) = (check_cap!(guard); counters.jac_evals += 1; ops.jac_dense!(J, u, pp, t); nothing)
    jsp_w!(J, u, pp, t) = (check_cap!(guard); counters.jac_evals += 1; ops.jac_sparse!(J, u, pp, t); nothing)
    jvp_w!(Jv, v, u, pp, t) = (check_cap!(guard); counters.jvp_evals += 1; ops.jvp!(Jv, v, u, pp, t); nothing)
    tg_w!(df, u, pp, t) = (ops.tgrad!(df, u, pp, t); nothing)
    return (f_w!, jd_w!, jsp_w!, jvp_w!, tg_w!)
end

function build_problem_and_alg(c::CaseSpec, ops::CaseOperators, arm::String, guard::CapGuard, counters::WorkCounters)
    tspan = (c.t0, c.t1)
    p = ops.p_init isa Base.RefValue{Float64} ? Ref{Float64}(ops.p_init[]) : ops.p_init
    f_w!, jd_w!, jsp_w!, jvp_w!, tg_w! = wrap_basic_cbs(ops, guard, counters)
    events_store = Dict{String, Vector{Float64}}()

    if arm == "julia_tsit5"
        c.kind == "dae_mass_matrix" && error("Arm '$arm' does not support singular-mass DAEs")
        return (prob=ODEProblem(ODEFunction(f_w!), copy(c.y0), tspan, p), alg=Tsit5(), mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm == "julia_vern7"
        c.kind == "dae_mass_matrix" && error("Arm '$arm' does not support singular-mass DAEs")
        return (prob=ODEProblem(ODEFunction(f_w!), copy(c.y0), tspan, p), alg=Vern7(), mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm == "julia_auto_tsit5_rodas5p"
        c.kind == "dae_mass_matrix" && error("Arm '$arm' does not support singular-mass DAEs")
        if ops.jac_dense! !== nothing && c.n <= 64
            fn = ODEFunction(f_w!; jac=jd_w!, tgrad=tg_w!)
            alg = AutoTsit5(Rodas5P(autodiff=AutoFiniteDiff()))
        else
            fn = ODEFunction(f_w!; jac=jsp_w!, jac_prototype=copy(ops.jac_sparse_proto), tgrad=tg_w!)
            alg = AutoTsit5(Rodas5P(linsolve=KLUFactorization(), autodiff=AutoFiniteDiff()))
        end
        return (prob=ODEProblem(fn, copy(c.y0), tspan, p), alg=alg, mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm in ("julia_rodas5p_dense", "julia_fbdf_dense", "julia_qndf_dense", "julia_radauiia5_dense")
        c.kind == "dae_mass_matrix" && error("Use *_mass arms for singular-mass DAE case '$(c.id)'")
        ops.jac_dense! === nothing && error("Arm '$arm' (dense) is unsupported for large n=$(c.n); use *_klu or *_gmres")
        fn = ODEFunction(f_w!; jac=jd_w!, tgrad=tg_w!)
        alg = arm == "julia_rodas5p_dense" ? Rodas5P(autodiff=AutoFiniteDiff()) :
              arm == "julia_fbdf_dense"    ? FBDF(autodiff=AutoFiniteDiff()) :
              arm == "julia_qndf_dense"    ? QNDF(autodiff=AutoFiniteDiff()) :
                                             RadauIIA5(autodiff=AutoFiniteDiff())
        return (prob=ODEProblem(fn, copy(c.y0), tspan, p), alg=alg, mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm in ("julia_rodas5p_klu", "julia_fbdf_klu", "julia_rodas5p_klu_reuse", "julia_fbdf_klu_reuse")
        c.kind == "dae_mass_matrix" && error("Use *_mass arms for singular-mass DAE case '$(c.id)'")
        fn = ODEFunction(f_w!; jac=jsp_w!, jac_prototype=copy(ops.jac_sparse_proto), tgrad=tg_w!)
        alg = startswith(arm, "julia_rodas5p") ?
            Rodas5P(linsolve=KLUFactorization(), autodiff=AutoFiniteDiff()) :
            FBDF(linsolve=KLUFactorization(), autodiff=AutoFiniteDiff())
        return (prob=ODEProblem(fn, copy(c.y0), tspan, p), alg=alg, mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm in ("julia_rodas5p_gmres", "julia_fbdf_gmres")
        c.kind == "dae_mass_matrix" && error("Use *_mass arms for singular-mass DAE case '$(c.id)'")
        fn = ODEFunction(f_w!; jvp=jvp_w!, tgrad=tg_w!)
        alg = arm == "julia_rodas5p_gmres" ?
            Rodas5P(linsolve=KrylovJL_GMRES(), autodiff=AutoFiniteDiff()) :
            FBDF(linsolve=KrylovJL_GMRES(), autodiff=AutoFiniteDiff())
        return (prob=ODEProblem(fn, copy(c.y0), tspan, p), alg=alg, mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm == "julia_kencarp4_klu"
        ops.has_imex || error("Arm '$arm' requires an IMEX split case (C1, C2, C3), got '$(c.id)'")
        f1_klu!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.imex_f1!(du, u, pp, t); nothing)
        f1_klu_j!(J, u, pp, t) = (check_cap!(guard); counters.jac_evals += 1; ops.imex_f1_jac!(J, u, pp, t); nothing)
        f2_klu!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.imex_f2!(du, u, pp, t); nothing)
        f1 = ODEFunction(f1_klu!; jac=f1_klu_j!, jac_prototype=copy(ops.imex_L_csc))
        return (prob=SplitODEProblem(f1, f2_klu!, copy(c.y0), tspan, p), alg=KenCarp4(linsolve=KLUFactorization(), autodiff=AutoFiniteDiff()), mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm == "julia_kencarp4_gmres"
        ops.has_imex || error("Arm '$arm' requires an IMEX split case (C1, C2, C3), got '$(c.id)'")
        f1_gm!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.imex_f1!(du, u, pp, t); nothing)
        f1_gm_jvp!(Jv, v, u, pp, t) = (check_cap!(guard); counters.jvp_evals += 1; ops.imex_f1_jvp!(Jv, v, u, pp, t); nothing)
        f2_gm!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.imex_f2!(du, u, pp, t); nothing)
        f1 = ODEFunction(f1_gm!; jvp=f1_gm_jvp!)
        return (prob=SplitODEProblem(f1, f2_gm!, copy(c.y0), tspan, p), alg=KenCarp4(linsolve=KrylovJL_GMRES(), autodiff=AutoFiniteDiff()), mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm == "julia_kencarp4_rfft"
        ops.has_rfft || error("Arm '$arm' requires a periodic RFFT case (C3), got '$(c.id)'")
        f1_r!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.rfft_f1!(du, u, pp, t); nothing)
        f1_rj!(J, u, pp, t) = (check_cap!(guard); counters.jac_evals += 1; ops.rfft_f1_jac!(J, u, pp, t); nothing)
        f2_r!(du, u, pp, t) = (check_cap!(guard); counters.rhs_evals += 1; ops.rfft_f2!(du, u, pp, t); nothing)
        u0_hat_init = Vector{ComplexF64}(undef, length(ops.rfft_lam))
        mul!(u0_hat_init, ops.rfft_plan, c.y0)
        f1 = ODEFunction(f1_r!; jac=f1_rj!, jac_prototype=Diagonal(copy(ops.rfft_lam)))
        return (prob=SplitODEProblem(f1, f2_r!, u0_hat_init, tspan, p), alg=KenCarp4(autodiff=AutoFiniteDiff()), mode_kind=:rfft, callback=nothing, events=events_store)
    elseif arm in ("julia_rodas5p_mass", "julia_radauiia5_mass", "julia_fbdf_mass")
        c.kind == "dae_mass_matrix" || error("Arm '$arm' is for Suite E mass-matrix DAEs, got '$(c.id)'")
        fn = ODEFunction(f_w!; jac=jd_w!, tgrad=tg_w!, mass_matrix=ops.mass_matrix)
        alg = arm == "julia_rodas5p_mass" ? Rodas5P(autodiff=AutoFiniteDiff()) :
              arm == "julia_radauiia5_mass" ? RadauIIA5(autodiff=AutoFiniteDiff()) :
                                              FBDF(autodiff=AutoFiniteDiff())
        return (prob=ODEProblem(fn, copy(c.y0), tspan, p), alg=alg, mode_kind=:standard, callback=nothing, events=events_store)
    elseif arm == "julia_callback"
        (c.id == "E4_high_freq_oscillator_events" || c.id == "E5_grazing_double_root_events") ||
            error("Arm '$arm' is for Suite E event cases (E4, E5), got '$(c.id)'")
        prob = ODEProblem(ODEFunction(f_w!), copy(c.y0), tspan, p)
        if c.id == "E4_high_freq_oscillator_events"
            thresh = Float64(get(c.params, "threshold", 0.25))
            ev_t = Float64[]
            events_store["threshold"] = ev_t
            cb = ContinuousCallback(
                (u, t, integrator) -> u[1] - thresh,
                integrator -> (push!(ev_t, Float64(integrator.t)); nothing);
                save_positions=(false, false),
            )
        else
            lvl = Float64(get(c.params, "tangent_level", 1.0))
            deps = Float64(get(c.params, "double_eps", 1.0e-4))
            ev_a = Float64[]; ev_b = Float64[]
            events_store["event_a_tangent"] = ev_a
            events_store["event_b_double"] = ev_b
            cb_a = ContinuousCallback(
                (u, t, integrator) -> (u[1] - lvl)^2,
                integrator -> (push!(ev_a, Float64(integrator.t)); nothing);
                save_positions=(false, false),
            )
            cb_b = ContinuousCallback(
                (u, t, integrator) -> u[1] - (lvl - deps),
                integrator -> (push!(ev_b, Float64(integrator.t)); nothing);
                save_positions=(false, false),
            )
            cb = CallbackSet(cb_a, cb_b)
        end
        return (prob=prob, alg=Tsit5(), mode_kind=:callback, callback=cb, events=events_store)
    else
        error("Unsupported arm '$arm'")
    end
end

# ------------------------------------------------------------------------------
# Core Execution Kernels
# ------------------------------------------------------------------------------
function postprocess_solution!(Y::Matrix{Float64}, sol, mode_kind::Symbol, ops::CaseOperators)
    nt = length(sol.u)
    if mode_kind === :rfft
        hat_buf = ops.rfft_hat_buf
        p_irfft = ops.irfft_plan
        @inbounds for k in 1:nt
            copyto!(hat_buf, sol.u[k])
            mul!(view(Y, :, k), p_irfft, hat_buf)
        end
    else
        @inbounds for k in 1:nt
            copyto!(view(Y, :, k), sol.u[k])
        end
    end
    nothing
end

function execute_single_solve(c::CaseSpec, ops::CaseOperators, bundle, rtol::Float64, atol::Float64,
                              wall_cap::Float64, guard::CapGuard, counters::WorkCounters)
    for v in values(bundle.events)
        empty!(v)
    end
    reset_counters!(counters)

    prob0 = bundle.prob
    alg = bundle.alg
    mode_kind = bundle.mode_kind
    cb = bundle.callback
    t_eval = c.t_eval
    n = c.n
    y0_orig = c.y0
    empty_tstops = Float64[]

    t0_ns = time_ns()
    arm_cap!(guard, t0_ns, wall_cap)
    try
        if mode_kind === :rfft
            u0_hat = Vector{ComplexF64}(undef, length(ops.rfft_lam))
            mul!(u0_hat, ops.rfft_plan, y0_orig)
            prob = remake(prob0; u0=u0_hat)
        else
            prob = remake(prob0; u0=copy(y0_orig))
        end

        eff_atol = mode_kind === :rfft ? atol * sqrt(Float64(n)) : atol
        integ = with_logger(NullLogger()) do
            if cb === nothing
                init(prob, alg; reltol=rtol, abstol=eff_atol, saveat=t_eval, tstops=empty_tstops, maxiters=MAX_ITERS)
            else
                init(prob, alg; reltol=rtol, abstol=eff_atol, saveat=t_eval, tstops=empty_tstops, maxiters=MAX_ITERS, callback=cb)
            end
        end
        sol = with_logger(NullLogger()) do
            solve!(integ)
        end
        nt = length(sol.u)
        Y = Matrix{Float64}(undef, n, nt)
        postprocess_solution!(Y, sol, mode_kind, ops)
        ts = Float64.(sol.t)
        dt = (time_ns() - t0_ns) / 1.0e9
        disarm_cap!(guard)
        dt > wall_cap && throw(WallCapExceeded(dt))
        ev_copy = Dict{String, Vector{Float64}}(k => copy(v) for (k, v) in bundle.events)
        return (sol=sol, integ=integ, Y=Y, ts=ts, dt=dt, events=ev_copy)
    catch e
        disarm_cap!(guard)
        rethrow(e)
    end
end

function build_events_json(c::CaseSpec, ev_map::Dict{String, Vector{Float64}})
    isempty(ev_map) && return nothing
    if c.id == "E4_high_freq_oscillator_events"
        ts = get(ev_map, "threshold", Float64[])
        return Dict{String, Any}(
            "event_times" => ts,
            "count" => length(ts),
            "events" => [Dict{String, Any}("name" => "threshold_0.25", "times" => ts, "count" => length(ts))],
        )
    elseif c.id == "E5_grazing_double_root_events"
        ta = get(ev_map, "event_a_tangent", Float64[])
        tb = get(ev_map, "event_b_double", Float64[])
        all_t = sort(vcat(ta, tb))
        return Dict{String, Any}(
            "event_a_tangent_times" => ta,
            "event_a_tangent_count" => length(ta),
            "event_b_double_times" => tb,
            "event_b_double_count" => length(tb),
            "event_times" => all_t,
            "count" => length(all_t),
        )
    end
    return nothing
end

function empty_work()::Dict{String, Any}
    return Dict{String, Any}(
        "accepted_steps" => 0, "rejected_steps" => 0, "rhs_evals" => 0,
        "jac_evals" => 0, "jvp_evals" => 0, "factorizations" => 0,
        "linear_solves" => 0, "linear_iters" => 0, "output_clipped_steps" => 0,
    )
end

function build_work_dict(sol, counters::WorkCounters, arm::String)::Dict{String, Any}
    st = sol.stats
    rhs_total = (st.nf + st.nf2) > 0 ? Int(st.nf + st.nf2) : counters.rhs_evals
    jac_total = max(Int(st.njacs), counters.jac_evals)
    jvp_total = counters.jvp_evals
    lin_iters = is_krylov_arm(arm) ? jvp_total : 0
    return Dict{String, Any}(
        "accepted_steps" => Int(st.naccept),
        "rejected_steps" => Int(st.nreject),
        "rhs_evals" => rhs_total,
        "jac_evals" => jac_total,
        "jvp_evals" => jvp_total,
        "factorizations" => Int(st.nw),
        "linear_solves" => Int(st.nsolve),
        "linear_iters" => lin_iters,
        "output_clipped_steps" => 0,
    )
end

function validate_run(c::CaseSpec, arm::String, sol, Y::Matrix{Float64}, ts::Vector{Float64}, timed_out::Bool, err_msg::String)
    n_eval = length(c.t_eval)
    t_reached = isempty(ts) ? c.t0 : ts[end]
    tol_t = 1.0e-11 * max(1.0, abs(c.t1))
    reached_t_end = !isempty(ts) && abs(t_reached - c.t1) <= tol_t
    clock_ok = length(ts) == n_eval && all(k -> abs(ts[k] - c.t_eval[k]) <= tol_t, 1:n_eval)
    all_finite = size(Y) == (c.n, n_eval) && all(isfinite, Y)
    init_err = all_finite ? maximum(abs.(view(Y, :, 1) .- c.y0) ./ (1.0 .+ abs.(c.y0))) : nothing
    init_ok = all_finite && init_err !== nothing && init_err <= 1.0e-11
    tstate = classify_terminal_state(sol.retcode, arm, reached_t_end, clock_ok, all_finite, init_ok, timed_out, err_msg)
    return (terminal_state=tstate, reached_t_end=reached_t_end, t_reached=t_reached,
            clock_ok=clock_ok, all_finite=all_finite, init_err=init_err, init_ok=init_ok)
end

function extra_case_diagnostics(c::CaseSpec, Y::Matrix{Float64})::Dict{String, Any}
    d = Dict{String, Any}()
    if size(Y, 2) == length(c.t_eval) && all(isfinite, Y)
        if c.id == "A1_robertson_1e11"
            d["min_component"] = minimum(Y)
            d["max_mass_drift"] = maximum(abs.(sum(Y; dims=1) .- 1.0))
        elseif c.id == "B1_midpoint_bubble_prothero"
            exact = Matrix{Float64}(undef, 2, length(c.t_eval))
            for (k, tk) in enumerate(c.t_eval)
                exact[1, k] = cos(tk); exact[2, k] = tk
            end
            d["max_rel_err_vs_exact"] = maximum(norm(view(Y, :, k) .- view(exact, :, k)) / max(norm(view(exact, :, k)), 1e-30) for k in axes(Y, 2))
        elseif c.id == "E5_grazing_double_root_events"
            exact = Matrix{Float64}(undef, 2, length(c.t_eval))
            for (k, tk) in enumerate(c.t_eval)
                exact[1, k] = sin(tk); exact[2, k] = cos(tk)
            end
            d["max_rel_err_vs_exact"] = maximum(norm(view(Y, :, k) .- view(exact, :, k)) / max(norm(view(exact, :, k)), 1e-30) for k in axes(Y, 2))
        elseif c.kind == "mol_exported" && c.mol_has_exact && length(c.mol_exact) == c.n
            y_end = view(Y, :, size(Y, 2))
            w = c.mol_weights; ex = c.mol_exact
            num = 0.0; den = 0.0
            @inbounds for i in 1:c.n
                e = y_end[i] - ex[i]
                num += w[i] * e * e
                den += w[i] * ex[i] * ex[i]
            end
            d["weighted_l2_err_vs_exact"] = sqrt(num / max(den, 1.0e-30))
        end
    end
    return d
end

function run_solve_or_cold_or_alloc(c::CaseSpec, ops::CaseOperators, arm::String, mode::String,
                                    rtol::Float64, warmups::Int, repeats::Int, wall_cap::Float64;
                                    process_start_ns::UInt64=PROCESS_ENTRY_NS)
    atol = max(c.atol_floor, rtol * c.atol_factor)
    guard = CapGuard()
    counters = WorkCounters()
    bundle = build_problem_and_alg(c, ops, arm, guard, counters)

    warmup_wall_s = nothing
    if mode != "cold" && warmups > 0
        w_t0 = time_ns()
        for w_i in 1:warmups
            wcap = w_i == 1 ? max(wall_cap, 60.0) : wall_cap
            try
                execute_single_solve(c, ops, bundle, rtol, atol, wcap, guard, counters)
            catch e
                if e isa WallCapExceeded
                    warmup_wall_s = (time_ns() - w_t0) / 1.0e9
                    return Dict{String, Any}(
                        "arm" => arm, "language" => "julia", "league" => arm_league(arm, c),
                        "case_id" => c.id, "rtol" => rtol, "atol" => atol,
                        "terminal_state" => "TIMEOUT_INCOMPLETE", "reached_t_end" => false, "t_reached" => c.t0,
                        "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
                        "warmup_wall_seconds" => warmup_wall_s, "cold_process_seconds" => nothing,
                        "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
                        "work" => empty_work(), "alloc_calls" => nothing, "alloc_bytes" => nothing,
                        "events" => nothing,
                        "diagnostics" => Dict{String, Any}(
                            "mode" => mode, "phase" => "warmup_$(w_i)", "wall_cap_s" => wall_cap,
                            "elapsed_s" => e.elapsed, "julia_version" => string(VERSION),
                            "num_threads" => Threads.nthreads(),
                        ),
                    )
                end
            end
        end
        warmup_wall_s = (time_ns() - w_t0) / 1.0e9
    end

    n_reps = mode == "cold" ? 1 : max(repeats, mode == "alloc" ? 0 : 1)
    timed_samples = Float64[]
    last_res = nothing; last_val = nothing; last_work = empty_work()
    backend_diag = Dict{String, Any}()
    err_msg = ""; timed_out = false
    alloc_calls = nothing; alloc_bytes = nothing

    if mode == "alloc"
        try
            gc0 = Base.gc_num()
            res_a = execute_single_solve(c, ops, bundle, rtol, atol, wall_cap, guard, counters)
            gc1 = Base.gc_num()
            gd = Base.GC_Diff(gc1, gc0)
            alloc_calls = Int(Base.gc_alloc_count(gd))
            alloc_bytes = Int(gd.allocd)
            last_res = res_a
            last_work = build_work_dict(res_a.sol, counters, arm)
            last_val = validate_run(c, arm, res_a.sol, res_a.Y, res_a.ts, false, "")
            backend_diag = extract_linear_backend_diag(res_a.integ, bundle.alg)
            if n_reps == 0
                push!(timed_samples, res_a.dt)
            end
        catch e
            if e isa WallCapExceeded
                timed_out = true; err_msg = "WallCapExceeded($(e.elapsed)s)"
            else
                err_msg = first(sprint(showerror, e), 300)
            end
        end
    end

    if !timed_out && isempty(err_msg)
        for rep in 1:n_reps
            try
                res = execute_single_solve(c, ops, bundle, rtol, atol, wall_cap, guard, counters)
                val = validate_run(c, arm, res.sol, res.Y, res.ts, false, "")
                last_res = res; last_val = val
                last_work = build_work_dict(res.sol, counters, arm)
                if isempty(backend_diag)
                    backend_diag = extract_linear_backend_diag(res.integ, bundle.alg)
                end
                val.terminal_state != "COMPLETE_OK" && break
                push!(timed_samples, res.dt)
            catch e
                if e isa WallCapExceeded
                    timed_out = true; err_msg = "WallCapExceeded($(e.elapsed)s)"
                else
                    err_msg = first(sprint(showerror, e), 300)
                end
                break
            end
        end
    end

    cold_s = mode == "cold" ? ((time_ns() - process_start_ns) / 1.0e9) : nothing

    if last_res === nothing
        tstate = classify_terminal_state(SciMLBase.ReturnCode.Failure, arm, false, false, false, false, timed_out, err_msg)
        return Dict{String, Any}(
            "arm" => arm, "language" => "julia", "league" => arm_league(arm, c),
            "case_id" => c.id, "rtol" => rtol, "atol" => atol,
            "terminal_state" => tstate, "reached_t_end" => false, "t_reached" => c.t0,
            "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
            "warmup_wall_seconds" => warmup_wall_s, "cold_process_seconds" => cold_s,
            "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
            "work" => last_work, "alloc_calls" => alloc_calls, "alloc_bytes" => alloc_bytes,
            "events" => nothing,
            "diagnostics" => Dict{String, Any}(
                "mode" => mode, "error" => err_msg, "wall_cap_s" => wall_cap,
                "julia_version" => string(VERSION), "num_threads" => Threads.nthreads(),
                "timing_scope" => "solver_setup_integration_requested_output",
            ),
        )
    end

    tstate = timed_out ? "TIMEOUT_INCOMPLETE" :
             (!isempty(err_msg) ? classify_terminal_state(SciMLBase.ReturnCode.Failure, arm, false, false, false, false, false, err_msg) :
              last_val.terminal_state)
    complete = (tstate == "COMPLETE_OK")
    warm_s = (mode != "cold" && complete && !isempty(timed_samples)) ? median(timed_samples) : nothing
    states_out = complete ? [collect(view(last_res.Y, :, k)) for k in axes(last_res.Y, 2)] : Vector{Vector{Float64}}()

    diag = Dict{String, Any}(
        "mode" => mode, "retcode" => string(last_res.sol.retcode),
        "wall_cap_s" => wall_cap, "julia_version" => string(VERSION),
        "num_threads" => Threads.nthreads(), "clock_ok" => last_val.clock_ok,
        "init_state_rel_err" => last_val.init_err,
        "timing_scope" => mode == "cold" ? "cold_process_entry_to_output" : "solver_setup_integration_requested_output",
        "linear_backend" => backend_diag,
        "sciml_stats" => Dict{String, Any}(
            "nf" => last_res.sol.stats.nf, "nf2" => last_res.sol.stats.nf2,
            "njacs" => last_res.sol.stats.njacs, "nw" => last_res.sol.stats.nw,
            "nsolve" => last_res.sol.stats.nsolve,
            "nnonliniter" => last_res.sol.stats.nnonliniter,
            "nnonlinconvfail" => last_res.sol.stats.nnonlinconvfail,
        ),
    )
    !isempty(err_msg) && (diag["error"] = err_msg)
    mode == "cold" && (diag["julia_internal_cold_seconds"] = cold_s)
    merge!(diag, extra_case_diagnostics(c, last_res.Y))

    return Dict{String, Any}(
        "arm" => arm, "language" => "julia", "league" => arm_league(arm, c),
        "case_id" => c.id, "rtol" => rtol, "atol" => atol,
        "terminal_state" => tstate, "reached_t_end" => last_val.reached_t_end,
        "t_reached" => last_val.t_reached,
        "warm_single_solve_seconds" => warm_s,
        "timed_samples_seconds" => complete ? timed_samples : Float64[],
        "warmup_wall_seconds" => warmup_wall_s,
        "cold_process_seconds" => cold_s,
        "workspace_reuse_solve_seconds" => nothing,
        "states" => states_out, "work" => last_work,
        "alloc_calls" => alloc_calls, "alloc_bytes" => alloc_bytes,
        "events" => build_events_json(c, last_res.events),
        "diagnostics" => diag,
    )
end

function build_work_delta_dict(st_before, st_after, counters::WorkCounters, arm::String)::Dict{String, Any}
    # If reinit! resets integrator stats in this OrdinaryDiffEq version, fall back to post-reinit absolute stats
    raw_acc = Int(st_after.naccept - st_before.naccept)
    reset_detected = raw_acc < 0
    dnaccept = reset_detected ? Int(st_after.naccept) : raw_acc
    dnreject = reset_detected ? Int(st_after.nreject) : max(0, Int(st_after.nreject - st_before.nreject))
    dnf = reset_detected ? Int(st_after.nf + st_after.nf2) : max(0, Int((st_after.nf + st_after.nf2) - (st_before.nf + st_before.nf2)))
    dnjacs = reset_detected ? Int(st_after.njacs) : max(0, Int(st_after.njacs - st_before.njacs))
    dnw = reset_detected ? Int(st_after.nw) : max(0, Int(st_after.nw - st_before.nw))
    dnsolve = reset_detected ? Int(st_after.nsolve) : max(0, Int(st_after.nsolve - st_before.nsolve))
    rhs_total = dnf > 0 ? dnf : counters.rhs_evals
    jac_total = max(dnjacs, counters.jac_evals)
    jvp_total = counters.jvp_evals
    lin_iters = is_krylov_arm(arm) ? jvp_total : 0
    return Dict{String, Any}(
        "accepted_steps" => dnaccept,
        "rejected_steps" => dnreject,
        "rhs_evals" => rhs_total,
        "jac_evals" => jac_total,
        "jvp_evals" => jvp_total,
        "factorizations" => dnw,
        "linear_solves" => dnsolve,
        "linear_iters" => lin_iters,
        "output_clipped_steps" => 0,
    )
end

function snapshot_stats(st)
    return (naccept=st.naccept, nreject=st.nreject, nf=st.nf, nf2=st.nf2,
            njacs=st.njacs, nw=st.nw, nsolve=st.nsolve)
end

function run_reuse_sweep!(integ, c::CaseSpec, ops::CaseOperators, arm::String, b_seq::Vector{Float64},
                          b_nominal::Float64, wall_cap::Float64, guard::CapGuard, counters::WorkCounters)
    n = c.n
    per_b_times = Float64[]
    nom_Y = Matrix{Float64}(undef, n, 0)
    nom_ts = Float64[]
    nom_retcode = SciMLBase.ReturnCode.Default
    nom_work = empty_work()
    nom_dt = NaN
    all_ok = true
    fail_retcode = SciMLBase.ReturnCode.Default
    has_nom = any(x -> abs(x - b_nominal) <= 1.0e-12, b_seq)

    sweep_t0 = time_ns()
    for (idx, bk) in enumerate(b_seq)
        reset_counters!(counters)
        st_before = snapshot_stats(integ.sol.stats)
        t0_k = time_ns()
        arm_cap!(guard, t0_k, wall_cap)
        if integ.p isa Base.RefValue{Float64}
            integ.p[] = bk
        end
        with_logger(NullLogger()) do
            reinit!(integ, copy(c.y0); t0=c.t0, tf=c.t1, erase_sol=true, reset_dt=true, reinit_cache=true)
        end
        solk = with_logger(NullLogger()) do
            solve!(integ)
        end
        Yk = Matrix{Float64}(undef, n, length(solk.u))
        postprocess_solution!(Yk, solk, :standard, ops)
        tsk = Float64.(solk.t)
        dt_k = (time_ns() - t0_k) / 1.0e9
        disarm_cap!(guard)
        dt_k > wall_cap && throw(WallCapExceeded(dt_k))

        push!(per_b_times, dt_k)
        if !SciMLBase.successful_retcode(solk.retcode)
            all_ok = false; fail_retcode = solk.retcode
            nom_Y = Yk; nom_ts = tsk; nom_retcode = solk.retcode
            nom_work = build_work_delta_dict(st_before, solk.stats, counters, arm)
            break
        end
        if abs(bk - b_nominal) <= 1.0e-12 || (!has_nom && idx == length(b_seq))
            nom_Y = Yk; nom_ts = tsk; nom_retcode = solk.retcode
            nom_work = build_work_delta_dict(st_before, solk.stats, counters, arm)
            nom_dt = dt_k
        end
    end
    sweep_mean = (time_ns() - sweep_t0) / (1.0e9 * max(1, length(per_b_times)))
    return (
        all_ok=all_ok, retcode=(all_ok ? nom_retcode : fail_retcode),
        Y=nom_Y, ts=nom_ts, work=nom_work, dt_nominal=nom_dt,
        per_b_times=per_b_times, sweep_mean=sweep_mean,
    )
end

function run_reuse(c::CaseSpec, ops::CaseOperators, arm::String, rtol::Float64,
                   warmups::Int, repeats::Int, wall_cap::Float64)
    if !(arm in ("julia_rodas5p_klu_reuse", "julia_fbdf_klu_reuse", "julia_rodas5p_klu", "julia_fbdf_klu"))
        error("--mode reuse requires a KLU arm (julia_rodas5p_klu_reuse, julia_fbdf_klu_reuse, julia_rodas5p_klu, julia_fbdf_klu), got '$arm'")
    end
    atol = max(c.atol_floor, rtol * c.atol_factor)
    b_seq = haskey(c.params, "b_reuse_seq") ? Float64.(c.params["b_reuse_seq"]) : Float64[2.8, 2.9, 3.0, 3.1, 3.2]
    b_nom = Float64(get(c.params, "b", 3.0))

    guard = CapGuard(); counters = WorkCounters()
    bundle = build_problem_and_alg(c, ops, arm, guard, counters)

    # Mandatory 1 untimed priming solve outside timed sweeps (matches C CVODE & Rust VigilODE/Diffsol)
    w_t0 = time_ns()
    p_ref = Ref{Float64}(b_seq[1])
    prob1 = remake(bundle.prob; u0=copy(c.y0), p=p_ref)
    integ = with_logger(NullLogger()) do
        init(prob1, bundle.alg; reltol=rtol, abstol=atol, saveat=c.t_eval, tstops=Float64[], maxiters=MAX_ITERS)
    end
    try
        arm_cap!(guard, time_ns(), max(wall_cap, 60.0))
        with_logger(NullLogger()) do
            solve!(integ)
        end
        disarm_cap!(guard)
    catch e
        disarm_cap!(guard)
        return Dict{String, Any}(
            "arm" => arm, "language" => "julia", "league" => "L2_structured",
            "case_id" => c.id, "rtol" => rtol, "atol" => atol,
            "terminal_state" => (e isa WallCapExceeded ? "TIMEOUT_INCOMPLETE" : "STAGNATION"),
            "reached_t_end" => false, "t_reached" => c.t0,
            "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
            "warmup_wall_seconds" => (time_ns() - w_t0) / 1.0e9, "cold_process_seconds" => nothing,
            "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
            "work" => empty_work(), "alloc_calls" => nothing, "alloc_bytes" => nothing,
            "events" => nothing,
            "diagnostics" => Dict{String, Any}("mode" => "reuse", "phase" => "priming", "error" => first(sprint(showerror, e), 300)),
        )
    end
    backend_diag = extract_linear_backend_diag(integ, bundle.alg)

    for w_i in 1:max(warmups, 0)
        wcap = w_i == 1 ? max(wall_cap, 60.0) : wall_cap
        try
            run_reuse_sweep!(integ, c, ops, arm, b_seq, b_nom, wcap, guard, counters)
        catch e
            if e isa WallCapExceeded
                return Dict{String, Any}(
                    "arm" => arm, "language" => "julia", "league" => "L2_structured",
                    "case_id" => c.id, "rtol" => rtol, "atol" => atol,
                    "terminal_state" => "TIMEOUT_INCOMPLETE", "reached_t_end" => false, "t_reached" => c.t0,
                    "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
                    "warmup_wall_seconds" => (time_ns() - w_t0) / 1.0e9, "cold_process_seconds" => nothing,
                    "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
                    "work" => empty_work(), "alloc_calls" => nothing, "alloc_bytes" => nothing,
                    "events" => nothing,
                    "diagnostics" => Dict{String, Any}("mode" => "reuse", "phase" => "warmup_$(w_i)", "elapsed_s" => e.elapsed),
                )
            end
        end
    end
    warmup_wall_s = (time_ns() - w_t0) / 1.0e9

    n_reps = max(repeats, 1)
    timed_samples = Float64[]; nom_samples = Float64[]
    per_b_last = Float64[]; last_res = nothing
    timed_out = false; err_msg = ""

    for rep in 1:n_reps
        try
            res = run_reuse_sweep!(integ, c, ops, arm, b_seq, b_nom, wall_cap, guard, counters)
            last_res = res
            !res.all_ok && break
            push!(timed_samples, res.sweep_mean)
            push!(nom_samples, res.dt_nominal)
            per_b_last = res.per_b_times
        catch e
            if e isa WallCapExceeded
                timed_out = true; err_msg = "WallCapExceeded($(e.elapsed)s)"
            else
                err_msg = first(sprint(showerror, e), 300)
            end
            break
        end
    end

    if last_res === nothing
        tstate = classify_terminal_state(SciMLBase.ReturnCode.Failure, arm, false, false, false, false, timed_out, err_msg)
        return Dict{String, Any}(
            "arm" => arm, "language" => "julia", "league" => "L2_structured",
            "case_id" => c.id, "rtol" => rtol, "atol" => atol,
            "terminal_state" => tstate, "reached_t_end" => false, "t_reached" => c.t0,
            "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
            "warmup_wall_seconds" => warmup_wall_s, "cold_process_seconds" => nothing,
            "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
            "work" => empty_work(), "alloc_calls" => nothing, "alloc_bytes" => nothing,
            "events" => nothing,
            "diagnostics" => Dict{String, Any}("mode" => "reuse", "error" => err_msg, "b_reuse_seq" => b_seq),
        )
    end

    n_eval = length(c.t_eval)
    t_reached = isempty(last_res.ts) ? c.t0 : last_res.ts[end]
    tol_t = 1.0e-11 * max(1.0, abs(c.t1))
    reached_t_end = !isempty(last_res.ts) && abs(t_reached - c.t1) <= tol_t
    clock_ok = length(last_res.ts) == n_eval && all(k -> abs(last_res.ts[k] - c.t_eval[k]) <= tol_t, 1:n_eval)
    all_finite = size(last_res.Y) == (c.n, n_eval) && all(isfinite, last_res.Y)
    init_err = all_finite ? maximum(abs.(view(last_res.Y, :, 1) .- c.y0) ./ (1.0 .+ abs.(c.y0))) : nothing
    init_ok = all_finite && init_err !== nothing && init_err <= 1.0e-11
    tstate = classify_terminal_state(last_res.retcode, arm, reached_t_end, clock_ok, all_finite, init_ok, timed_out, err_msg)
    complete = (tstate == "COMPLETE_OK")

    reuse_s = (complete && !isempty(timed_samples)) ? median(timed_samples) : nothing
    states_out = complete ? [collect(view(last_res.Y, :, k)) for k in axes(last_res.Y, 2)] : Vector{Vector{Float64}}()

    return Dict{String, Any}(
        "arm" => arm, "language" => "julia", "league" => "L2_structured",
        "case_id" => c.id, "rtol" => rtol, "atol" => atol,
        "terminal_state" => tstate, "reached_t_end" => reached_t_end, "t_reached" => t_reached,
        "warm_single_solve_seconds" => (complete && !isempty(nom_samples)) ? median(nom_samples) : nothing,
        "timed_samples_seconds" => complete ? timed_samples : Float64[],
        "warmup_wall_seconds" => warmup_wall_s, "cold_process_seconds" => nothing,
        "workspace_reuse_solve_seconds" => reuse_s,
        "states" => states_out, "work" => last_res.work,
        "alloc_calls" => nothing, "alloc_bytes" => nothing, "events" => nothing,
        "diagnostics" => Dict{String, Any}(
            "mode" => "reuse", "retcode" => string(last_res.retcode),
            "isa_target" => "native_x86_64_julia_jit",
            "reuse_semantics" => "symbolic_factor_reuse",
            "b_reuse_seq" => b_seq, "b_nominal" => b_nom,
            "reuse_last_per_b_seconds" => per_b_last,
            "julia_version" => string(VERSION), "num_threads" => Threads.nthreads(),
            "clock_ok" => clock_ok, "init_state_rel_err" => init_err,
            "timing_scope" => "workspace_reuse_reinit_solve_requested_output",
            "linear_backend" => backend_diag,
        ),
    )
end

function sanitize_json(x)
    if x isa AbstractFloat
        return isfinite(x) ? x : nothing
    elseif x isa Dict
        out = Dict{String, Any}()
        for (k, v) in pairs(x)
            out[String(k)] = sanitize_json(v)
        end
        return out
    elseif x isa AbstractVector
        if eltype(x) <: Float64
            all(isfinite, x) && return x
            return Any[isfinite(v) ? v : nothing for v in x]
        end
        return Any[sanitize_json(v) for v in x]
    else
        return x
    end
end

function write_json_atomic(path::String, obj)
    abs_p = abspath(path)
    mkpath(dirname(abs_p))
    tmp = abs_p * ".tmp." * string(getpid())
    clean = sanitize_json(obj)
    open(tmp, "w") do io
        JSON3.write(io, clean)
        write(io, "\n")
    end
    mv(tmp, abs_p; force=true)
    nothing
end

function run_job(fixtures_map::Dict{String, Any}, mol_dir::String, case_id::String, arm::String,
                 mode::String, rtol::Float64, warmups::Int, repeats::Int, wall_cap_opt::Union{Nothing, Float64};
                 process_start_ns::UInt64=PROCESS_ENTRY_NS)
    arm in SUPPORTED_ARM_SET || error("Unknown arm '$arm'. Supported arms: $(join(SUPPORTED_ARMS, ", "))")
    c = load_case_spec(case_id, fixtures_map, mol_dir)
    ops = build_operators(c)
    wall_cap = wall_cap_opt === nothing ? (mode == "cold" ? max(c.wall_cap_s, 60.0) : c.wall_cap_s) : wall_cap_opt

    if mode == "parity"
        return run_parity(c, ops, arm)
    elseif mode == "reuse"
        return run_reuse(c, ops, arm, rtol, warmups, repeats, wall_cap)
    elseif mode in ("solve", "cold", "alloc")
        return run_solve_or_cold_or_alloc(c, ops, arm, mode, rtol, warmups, repeats, wall_cap;
                                          process_start_ns=process_start_ns)
    else
        error("Unknown --mode '$mode' (expected parity|solve|reuse|cold|alloc)")
    end
end

function main()
    fixtures_path = ""; mode = "solve"; case_id = ""; arm = ""
    rtol = 1.0e-6; repeats = 7; warmups = 2; wall_cap_opt = nothing
    out_path = ""; mol_dir = ""; batch_path = ""
    worker_mode = false
    process_start_ns = PROCESS_ENTRY_NS

    i = 1
    while i <= length(ARGS)
        a = ARGS[i]
        if a == "--fixtures"; fixtures_path = ARGS[i + 1]; i += 2
        elseif a == "--mode"; mode = ARGS[i + 1]; i += 2
        elseif a == "--case"; case_id = ARGS[i + 1]; i += 2
        elseif a == "--arm"; arm = ARGS[i + 1]; i += 2
        elseif a == "--rtol"; rtol = parse(Float64, ARGS[i + 1]); i += 2
        elseif a == "--repeats"; repeats = parse(Int, ARGS[i + 1]); i += 2
        elseif a == "--warmups"; warmups = parse(Int, ARGS[i + 1]); i += 2
        elseif a == "--wall-cap"; wall_cap_opt = parse(Float64, ARGS[i + 1]); i += 2
        elseif a == "--out"; out_path = ARGS[i + 1]; i += 2
        elseif a == "--mol-dir"; mol_dir = ARGS[i + 1]; i += 2
        elseif a == "--batch"; batch_path = ARGS[i + 1]; i += 2
        elseif a == "--worker"; worker_mode = true; i += 1
        elseif a == "--threads"; i += 2
        elseif a == "--process-start-ns"; process_start_ns = parse(UInt64, ARGS[i + 1]); i += 2
        else
            error("Unknown CLI argument: $a")
        end
    end

    if worker_mode
        w_fixtures_cache = Dict{String, Dict{String, Any}}()
        get_worker_fix(p::String) = isempty(p) ? Dict{String, Any}() : get!(w_fixtures_cache, p) do; load_fixtures_dict(p); end
        case_ops_cache = Dict{Tuple{String, String, String}, Tuple{CaseSpec, CaseOperators}}()
        for raw_line in eachline(stdin)
            line = strip(raw_line)
            isempty(line) && continue
            req = JSON3.read(line)
            if haskey(req, :cmd) && String(req[:cmd]) == "quit"
                break
            end
            j_fix = String(get(req, :fixtures, fixtures_path))
            j_mol = String(get(req, :mol_dir, mol_dir))
            j_case = String(haskey(req, :case_id) ? req[:case_id] : req[:case])
            j_arm = String(get(req, :arm, arm))
            j_mode = String(get(req, :mode, "solve"))
            j_rtol = Float64(get(req, :rtol, 1.0e-6))
            j_reps = Int(get(req, :repeats, 1))
            j_warms = Int(get(req, :warmups, 0))
            j_wcap_raw = get(req, :wall_cap, wall_cap_opt)
            j_wcap = j_wcap_raw === nothing ? nothing : Float64(j_wcap_raw)
            res = try
                ckey = (j_fix, j_mol, j_case)
                c, ops = get!(case_ops_cache, ckey) do
                    cc = load_case_spec(j_case, get_worker_fix(j_fix), j_mol)
                    (cc, build_operators(cc))
                end
                wcap = j_wcap === nothing ? c.wall_cap_s : j_wcap
                r = if j_mode == "reuse"
                    run_reuse(c, ops, j_arm, j_rtol, j_warms, j_reps, wcap)
                else
                    run_solve_or_cold_or_alloc(c, ops, j_arm, j_mode, j_rtol, j_warms, j_reps, wcap;
                                               process_start_ns=process_start_ns)
                end
                r["diagnostics"]["isa_target"] = "native_x86_64_julia_jit"
                r["diagnostics"]["worker_mode"] = true
                r
            catch e
                Dict{String, Any}(
                    "arm" => j_arm, "language" => "julia", "league" => "L1_blackbox",
                    "case_id" => j_case, "rtol" => j_rtol, "atol" => 0.0,
                    "terminal_state" => "STAGNATION", "reached_t_end" => false, "t_reached" => 0.0,
                    "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
                    "warmup_wall_seconds" => nothing, "cold_process_seconds" => nothing,
                    "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
                    "work" => empty_work(), "alloc_calls" => nothing, "alloc_bytes" => nothing,
                    "events" => nothing,
                    "diagnostics" => Dict{String, Any}("mode" => j_mode, "error" => first(sprint(showerror, e), 300)),
                )
            end
            JSON3.write(stdout, sanitize_json(res))
            write(stdout, "\n")
            flush(stdout)
        end
        return
    end

    if !isempty(batch_path)
        spec = JSON3.read(read(batch_path, String))
        jobs = spec isa AbstractVector ? spec : spec[:jobs]
        defaults = (!(spec isa AbstractVector) && haskey(spec, :defaults)) ? spec[:defaults] : Dict()
        default_fix = !isempty(fixtures_path) ? fixtures_path : String(get(defaults, :fixtures, ""))
        fixtures_cache = Dict{String, Dict{String, Any}}()
        get_fix(p::String) = isempty(p) ? Dict{String, Any}() : get!(fixtures_cache, p) do; load_fixtures_dict(p); end

        results = Vector{Dict{String, Any}}()
        for (idx, j) in enumerate(jobs)
            j_fix = String(get(j, :fixtures, default_fix))
            j_mol = String(get(j, :mol_dir, !isempty(mol_dir) ? mol_dir : String(get(defaults, :mol_dir, ""))))
            j_case = String(haskey(j, :case_id) ? j[:case_id] : j[:case])
            j_arm = String(get(j, :arm, arm))
            j_mode = String(get(j, :mode, String(get(defaults, :mode, mode))))
            j_rtol = Float64(get(j, :rtol, Float64(get(defaults, :rtol, rtol))))
            j_reps = Int(get(j, :repeats, Int(get(defaults, :repeats, repeats))))
            j_warms = Int(get(j, :warmups, Int(get(defaults, :warmups, warmups))))
            j_wcap_raw = get(j, :wall_cap, get(defaults, :wall_cap, wall_cap_opt))
            j_wcap = j_wcap_raw === nothing ? nothing : Float64(j_wcap_raw)
            j_out = String(get(j, :out, ""))

            res = try
                r = run_job(get_fix(j_fix), j_mol, j_case, j_arm, j_mode, j_rtol, j_warms, j_reps, j_wcap;
                            process_start_ns=process_start_ns)
                j_mode == "cold" && (r["diagnostics"]["batch_warm_process_warning"] = true)
                r
            catch e
                Dict{String, Any}(
                    "arm" => j_arm, "language" => "julia", "league" => "L1_blackbox",
                    "case_id" => j_case, "rtol" => j_rtol, "atol" => 0.0,
                    "terminal_state" => "STAGNATION", "reached_t_end" => false, "t_reached" => 0.0,
                    "warm_single_solve_seconds" => nothing, "timed_samples_seconds" => Float64[],
                    "warmup_wall_seconds" => nothing, "cold_process_seconds" => nothing,
                    "workspace_reuse_solve_seconds" => nothing, "states" => Vector{Vector{Float64}}(),
                    "work" => empty_work(), "alloc_calls" => nothing, "alloc_bytes" => nothing,
                    "events" => nothing,
                    "diagnostics" => Dict{String, Any}("mode" => j_mode, "batch_index" => idx, "error" => first(sprint(showerror, e), 300)),
                )
            end
            !isempty(j_out) && write_json_atomic(j_out, res)
            push!(results, res)
        end

        !isempty(out_path) && write_json_atomic(out_path, Dict("language" => "julia", "batch_count" => length(results), "results" => results))
        return
    end

    if mode == "model_cost"
        fixtures_map = isempty(fixtures_path) ? Dict{String, Any}() : load_fixtures_dict(fixtures_path)
        rows = Vector{Dict{String, Any}}()
        if isempty(case_id) || case_id == "all"
            for cid in sort(collect(keys(fixtures_map)))
                raw = fixtures_map[cid]
                get(raw, "kind", "") == "mol_v2_r2_factorial" && continue
                c = load_case_spec(cid, fixtures_map, mol_dir)
                ops = build_operators(c)
                push!(rows, run_model_cost_case(c, ops))
            end
        else
            c = load_case_spec(case_id, fixtures_map, mol_dir)
            ops = build_operators(c)
            push!(rows, run_model_cost_case(c, ops))
        end
        payload = Dict("language" => "julia", "mode" => "model_cost", "cases" => rows)
        if !isempty(out_path)
            write_json_atomic(out_path, payload)
        else
            JSON3.write(stdout, sanitize_json(payload)); write(stdout, "\n")
        end
        return
    end

    if mode == "parity" && (isempty(case_id) || case_id == "all")
        fixtures_map = isempty(fixtures_path) ? Dict{String, Any}() : load_fixtures_dict(fixtures_path)
        rows = Dict{String, Any}()
        for cid in sort(collect(keys(fixtures_map)))
            raw = fixtures_map[cid]
            get(raw, "kind", "") == "mol_v2_r2_factorial" && continue
            c = load_case_spec(cid, fixtures_map, mol_dir)
            ops = build_operators(c)
            rows[cid] = run_parity(c, ops, isempty(arm) ? "julia_rodas5p" : arm)
        end
        payload = Dict("language" => "julia", "mode" => "parity", "cases" => rows)
        if !isempty(out_path)
            write_json_atomic(out_path, payload)
        else
            JSON3.write(stdout, sanitize_json(payload)); write(stdout, "\n")
        end
        return
    end

    isempty(case_id) && error("--case is required (unless --batch or --list-arms is given)")
    isempty(arm) && error("--arm is required")
    isempty(out_path) && error("--out is required")
    fixtures_map = isempty(fixtures_path) ? Dict{String, Any}() : load_fixtures_dict(fixtures_path)

    res = run_job(fixtures_map, mol_dir, case_id, arm, mode, rtol, warmups, repeats, wall_cap_opt;
                  process_start_ns=process_start_ns)
    write_json_atomic(out_path, res)
end

if abspath(PROGRAM_FILE) == @__FILE__
    main()
end
