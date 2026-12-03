#!/usr/bin/env julia
# Fault injection for the phase-clock guard and measured-trajectory acceptance.
include(joinpath(@__DIR__, "rdi_julia_sciml_bench.jl"))
checks = Any[]
g = CapGuard(time_ns() - UInt64(10_000_000), UInt64(1), true, 0)
guard_failed = false
try
    check_cap!(g)
catch e
    global guard_failed = e isa WallCapExceeded
end
@assert guard_failed
push!(checks, Dict("name"=>"first_callback_does_not_reset_deadline", "pass"=>true))
refs = JSON3.read(read(joinpath(V2_DIR, "REFERENCES.json"), String))[:cases]
c = load_case("H01", refs)
Y = copy(c.ref_y)
primary = validate_sample(c, c.times, Y, true, 0.001, "primary")
@assert primary["status"] == "success"
variant = copy(Y); variant[1, 2] += 1e-12
v = validate_sample(c, c.times, variant, true, 0.001, "repeat", primary["trajectory_sha256"])
@assert v["status"] == "success" && v["trajectory_matches_primary"] == false
push!(checks, Dict("name"=>"finite_roundoff_variant_retained", "pass"=>true))
bad = copy(Y); bad[1, 1] += 1e-3
@assert validate_sample(c, c.times, bad, true, 0.001, "repeat")["status"] == "failed"
push!(checks, Dict("name"=>"initial_state_gate", "pass"=>true))
bad = copy(Y); bad[1, 2] = NaN
@assert validate_sample(c, c.times, bad, true, 0.001, "repeat")["status"] == "failed"
push!(checks, Dict("name"=>"nonfinite_gate", "pass"=>true))
ts = copy(c.times); ts[end] += 1e-3
@assert validate_sample(c, ts, Y, true, 0.001, "repeat")["status"] == "failed"
push!(checks, Dict("name"=>"requested_clock_gate", "pass"=>true))
@assert validate_sample(c, c.times, Y, false, 0.001, "repeat")["status"] == "failed"
push!(checks, Dict("name"=>"solver_status_gate", "pass"=>true))
doc = Dict("schema"=>"RDI-julia-measurement-contract-test-v1", "all_pass"=>true, "checks"=>checks)
out = ARGS[1]
ispath(out) && error("Refusing to overwrite $out")
write(out, JSON3.write(doc) * "\n")
println(JSON3.write(doc))
