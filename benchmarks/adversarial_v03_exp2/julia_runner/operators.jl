# Exact analytical operators (f!, jac_dense!, jac_sparse!, jvp!, tgrad!, IMEX, RFFT, MOL)
# for VIGILODE-ADV-BENCH-20261206.
# Each case lives in its own small top-level function for fast Julia JIT compilation
# and zero local-variable shadowing.

const POLL_K = (
    0.350, 0.266e2, 0.123e5, 0.860e-3, 0.820e-3,
    0.150e5, 0.130e-3, 0.240e5, 0.165e5, 0.900e4,
    0.220e-1, 0.120e5, 0.188e1, 0.163e5, 0.480e7,
    0.350e-3, 0.175e-1, 0.100e9, 0.444e12, 0.124e4,
    0.210e1, 0.578e1, 0.474e-1, 0.178e4, 0.312e1,
)

struct CaseOperators
    f!::Function
    jac_dense!::Union{Nothing, Function}
    jac_sparse_proto::SparseMatrixCSC{Float64, Int}
    jac_sparse!::Function
    jvp!::Function
    tgrad!::Function
    mass_matrix::Any
    p_init::Any
    # Optional IMEX split (C1, C2, C3)
    has_imex::Bool
    imex_L_csc::Union{Nothing, SparseMatrixCSC{Float64, Int}}
    imex_f1!::Union{Nothing, Function}
    imex_f1_jac!::Union{Nothing, Function}
    imex_f1_jvp!::Union{Nothing, Function}
    imex_f2!::Union{Nothing, Function}
    # Optional RFFT spectral (C3)
    has_rfft::Bool
    rfft_plan::Any
    irfft_plan::Any
    rfft_lam::Vector{ComplexF64}
    rfft_f1!::Union{Nothing, Function}
    rfft_f1_jac!::Union{Nothing, Function}
    rfft_f2!::Union{Nothing, Function}
    rfft_u_phys_buf::Vector{Float64}
    rfft_du_phys_buf::Vector{Float64}
    rfft_hat_buf::Vector{ComplexF64}
end

function make_std_ops(f!, jac_dense!, proto, jac_sparse!, jvp!, tgrad!, mass_matrix=LinearAlgebra.I, p_init=nothing)
    return CaseOperators(
        f!, jac_dense!, proto, jac_sparse!, jvp!, tgrad!, mass_matrix, p_init,
        false, nothing, nothing, nothing, nothing, nothing,
        false, nothing, nothing, ComplexF64[], nothing, nothing, nothing, Float64[], Float64[], ComplexF64[],
    )
end

function find_csc_slot(mat::SparseMatrixCSC{Float64, Int}, r::Int, col::Int)::Int
    rv = rowvals(mat)
    @inbounds for k in nzrange(mat, col)
        rv[k] == r && return k
    end
    error("Entry ($r, $col) missing in sparse Jacobian prototype")
end

@inline function spmv_csr!(y::AbstractVector{Float64}, Lt::SparseMatrixCSC{Float64, Int}, x::AbstractVector{Float64})
    n = size(Lt, 2)
    cp = Lt.colptr
    rv = Lt.rowval
    nz = Lt.nzval
    if Threads.nthreads() > 1 && n >= 256
        Threads.@threads :static for i in 1:n
            s = 0.0
            @inbounds for k in cp[i]:(cp[i + 1] - 1)
                s += nz[k] * x[rv[k]]
            end
            @inbounds y[i] = s
        end
    else
        @inbounds for i in 1:n
            s = 0.0
            for k in cp[i]:(cp[i + 1] - 1)
                s += nz[k] * x[rv[k]]
            end
            y[i] = s
        end
    end
    nothing
end

function zero_tgrad!(df::AbstractVector{Float64}, u, p, t)
    fill!(df, 0.0)
    nothing
end

function build_dense_as_sparse_proto(n::Int, jac_dense!, probe_y::Vector{Float64}, probe_t::Float64, p_init)
    J1 = zeros(n, n)
    J2 = zeros(n, n)
    jac_dense!(J1, probe_y, p_init, probe_t)
    y_alt = probe_y .+ 0.137 .* [cos(0.91 * i) for i in 1:n] .+ 0.05
    jac_dense!(J2, y_alt, p_init, probe_t + 0.17)
    rows = Int[]; cols = Int[]
    for col in 1:n, row in 1:n
        if row == col || J1[row, col] != 0.0 || J2[row, col] != 0.0
            push!(rows, row); push!(cols, col)
        end
    end
    proto = sparse(rows, cols, ones(Float64, length(rows)), n, n)
    fill!(proto.nzval, 0.0)
    Jtmp = zeros(n, n)
    rv = rowvals(proto)
    function jac_sp!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
        jac_dense!(Jtmp, u, p, t)
        nz = Jmat.nzval
        @inbounds for col in 1:n
            for k in nzrange(Jmat, col)
                nz[k] = Jtmp[rv[k], col]
            end
        end
        nothing
    end
    return proto, jac_sp!
end

function build_dense_from_sparse(proto::SparseMatrixCSC{Float64, Int}, jac_sparse!)
    Jsp = copy(proto)
    rv = rowvals(Jsp)
    n = size(proto, 1)
    return function (J::AbstractMatrix{Float64}, u, p, t)
        jac_sparse!(Jsp, u, p, t)
        fill!(J, 0.0)
        nz = Jsp.nzval
        @inbounds for col in 1:n
            for k in nzrange(Jsp, col)
                J[rv[k], col] = nz[k]
            end
        end
        nothing
    end
end

function build_jvp_from_dense(n::Int, jac_dense!)
    Jtmp = zeros(n, n)
    return function (Jv::AbstractVector{Float64}, v::AbstractVector{Float64}, u::AbstractVector{Float64}, p, t::Float64)
        jac_dense!(Jtmp, u, p, t)
        mul!(Jv, Jtmp, v)
        nothing
    end
end

# ------------------------------------------------------------------------------
# Suite D Exported MOL Operators
# ------------------------------------------------------------------------------
function ops_mol(c::CaseSpec)::CaseOperators
    n = c.n
    L = c.mol_L_csc::SparseMatrixCSC{Float64, Int}
    Lt = c.mol_L_csr::SparseMatrixCSC{Float64, Int}
    rk = c.mol_reaction_kind
    forcing = c.mol_forcing
    has_forcing = c.mol_has_forcing
    feed = Float64(get(c.params, "feed", 0.04))
    kill = Float64(get(c.params, "kill", 0.06))
    fk = feed + kill

    rows = Int[]; cols = Int[]
    L_rows = rowvals(L)
    for col in 1:n
        for k in nzrange(L, col)
            push!(rows, L_rows[k]); push!(cols, col)
        end
    end
    if rk == "allen_cahn"
        for i in 1:n; push!(rows, i); push!(cols, i); end
    elseif rk == "gray_scott_interleaved"
        ncell = div(n, 2)
        for p_idx in 0:(ncell - 1)
            iu = 2 * p_idx + 1; iv = iu + 1
            push!(rows, iu); push!(cols, iu)
            push!(rows, iu); push!(cols, iv)
            push!(rows, iv); push!(cols, iu)
            push!(rows, iv); push!(cols, iv)
        end
    end
    proto = (rk == "linear_forced" || rk == "sphere_linear") ? copy(L) : sparse(rows, cols, ones(Float64, length(rows)), n, n)
    fill!(proto.nzval, 0.0)

    L_vals = copy(nonzeros(L))
    L_map = Int[]
    sizehint!(L_map, length(L_vals))
    for col in 1:n
        for k in nzrange(L, col)
            push!(L_map, find_csc_slot(proto, L_rows[k], col))
        end
    end
    diag_map = (rk == "allen_cahn" || rk == "gray_scott_interleaved") ? [find_csc_slot(proto, i, i) for i in 1:n] : Int[]
    uv_map = rk == "gray_scott_interleaved" ? [find_csc_slot(proto, 2*p+1, 2*p+2) for p in 0:(div(n,2)-1)] : Int[]
    vu_map = rk == "gray_scott_interleaved" ? [find_csc_slot(proto, 2*p+2, 2*p+1) for p in 0:(div(n,2)-1)] : Int[]

    if rk == "linear_forced"
        function f_lin_forced!(du, u, p, t)
            spmv_csr!(du, Lt, u)
            if has_forcing
                if Threads.nthreads() > 1 && n >= 256
                    Threads.@threads :static for i in 1:n
                        @inbounds du[i] += forcing[i]
                    end
                else
                    @inbounds for i in 1:n
                        du[i] += forcing[i]
                    end
                end
            end
            nothing
        end
        jac_lin!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t) = (copyto!(Jmat.nzval, L_vals); nothing)
        jvp_lin!(Jv, v, u, p, t) = (spmv_csr!(Jv, Lt, v); nothing)
        jd = n <= 2048 ? build_dense_from_sparse(proto, jac_lin!) : nothing
        return make_std_ops(f_lin_forced!, jd, proto, jac_lin!, jvp_lin!, zero_tgrad!)
    elseif rk == "sphere_linear"
        f_sph!(du, u, p, t) = (spmv_csr!(du, Lt, u); nothing)
        jac_sph!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t) = (copyto!(Jmat.nzval, L_vals); nothing)
        jvp_sph!(Jv, v, u, p, t) = (spmv_csr!(Jv, Lt, v); nothing)
        jd = n <= 2048 ? build_dense_from_sparse(proto, jac_sph!) : nothing
        return make_std_ops(f_sph!, jd, proto, jac_sph!, jvp_sph!, zero_tgrad!)
    elseif rk == "allen_cahn"
        cp = Lt.colptr; rv = Lt.rowval; lnz = Lt.nzval
        function f_ac!(du, u, p, t)
            if Threads.nthreads() > 1 && n >= 256
                Threads.@threads :static for i in 1:n
                    s = 0.0
                    @inbounds for k in cp[i]:(cp[i + 1] - 1)
                        s += lnz[k] * u[rv[k]]
                    end
                    @inbounds begin
                        ui = u[i]
                        du[i] = s + ui - ui * ui * ui
                    end
                end
            else
                @inbounds for i in 1:n
                    s = 0.0
                    for k in cp[i]:(cp[i + 1] - 1)
                        s += lnz[k] * u[rv[k]]
                    end
                    ui = u[i]
                    du[i] = s + ui - ui * ui * ui
                end
            end
            nothing
        end
        function jac_ac!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
            nz = Jmat.nzval
            fill!(nz, 0.0)
            @inbounds for k in eachindex(L_map)
                nz[L_map[k]] = L_vals[k]
            end
            @inbounds for i in 1:n
                ui = u[i]
                nz[diag_map[i]] += 1.0 - 3.0 * ui * ui
            end
            nothing
        end
        function jvp_ac!(Jv, v, u, p, t)
            if Threads.nthreads() > 1 && n >= 256
                Threads.@threads :static for i in 1:n
                    s = 0.0
                    @inbounds for k in cp[i]:(cp[i + 1] - 1)
                        s += lnz[k] * v[rv[k]]
                    end
                    @inbounds begin
                        ui = u[i]
                        Jv[i] = s + (1.0 - 3.0 * ui * ui) * v[i]
                    end
                end
            else
                @inbounds for i in 1:n
                    s = 0.0
                    for k in cp[i]:(cp[i + 1] - 1)
                        s += lnz[k] * v[rv[k]]
                    end
                    ui = u[i]
                    Jv[i] = s + (1.0 - 3.0 * ui * ui) * v[i]
                end
            end
            nothing
        end
        jd = n <= 2048 ? build_dense_from_sparse(proto, jac_ac!) : nothing
        return make_std_ops(f_ac!, jd, proto, jac_ac!, jvp_ac!, zero_tgrad!)
    elseif rk == "gray_scott_interleaved"
        cp = Lt.colptr; rv = Lt.rowval; lnz = Lt.nzval
        ncell = div(n, 2)
        function f_gs!(du, u, p, t)
            if Threads.nthreads() > 1 && ncell >= 128
                Threads.@threads :static for cell in 1:ncell
                    iu = 2 * cell - 1; iv = iu + 1
                    su = 0.0
                    @inbounds for k in cp[iu]:(cp[iu + 1] - 1)
                        su += lnz[k] * u[rv[k]]
                    end
                    sv = 0.0
                    @inbounds for k in cp[iv]:(cp[iv + 1] - 1)
                        sv += lnz[k] * u[rv[k]]
                    end
                    @inbounds begin
                        uc = u[iu]; vc = u[iv]; uv2 = uc * vc * vc
                        du[iu] = su - uv2 + feed * (1.0 - uc)
                        du[iv] = sv + uv2 - fk * vc
                    end
                end
            else
                @inbounds for cell in 1:ncell
                    iu = 2 * cell - 1; iv = iu + 1
                    su = 0.0
                    for k in cp[iu]:(cp[iu + 1] - 1)
                        su += lnz[k] * u[rv[k]]
                    end
                    sv = 0.0
                    for k in cp[iv]:(cp[iv + 1] - 1)
                        sv += lnz[k] * u[rv[k]]
                    end
                    uc = u[iu]; vc = u[iv]; uv2 = uc * vc * vc
                    du[iu] = su - uv2 + feed * (1.0 - uc)
                    du[iv] = sv + uv2 - fk * vc
                end
            end
            nothing
        end
        function jac_gs!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
            nz = Jmat.nzval
            fill!(nz, 0.0)
            @inbounds for k in eachindex(L_map)
                nz[L_map[k]] = L_vals[k]
            end
            @inbounds for cell in 1:ncell
                iu = 2 * cell - 1; iv = iu + 1
                uc = u[iu]; vc = u[iv]
                v2 = vc * vc; tuv = 2.0 * uc * vc
                nz[diag_map[iu]] += -v2 - feed
                nz[uv_map[cell]] += -tuv
                nz[vu_map[cell]] +=  v2
                nz[diag_map[iv]] +=  tuv - fk
            end
            nothing
        end
        function jvp_gs!(Jv, vec_v, u, p, t)
            if Threads.nthreads() > 1 && ncell >= 128
                Threads.@threads :static for cell in 1:ncell
                    iu = 2 * cell - 1; iv = iu + 1
                    su = 0.0
                    @inbounds for k in cp[iu]:(cp[iu + 1] - 1)
                        su += lnz[k] * vec_v[rv[k]]
                    end
                    sv = 0.0
                    @inbounds for k in cp[iv]:(cp[iv + 1] - 1)
                        sv += lnz[k] * vec_v[rv[k]]
                    end
                    @inbounds begin
                        uc = u[iu]; vc = u[iv]; vu = vec_v[iu]; vv = vec_v[iv]
                        v2 = vc * vc; tuv = 2.0 * uc * vc
                        Jv[iu] = su + (-v2 - feed) * vu + (-tuv) * vv
                        Jv[iv] = sv + (v2) * vu + (tuv - fk) * vv
                    end
                end
            else
                @inbounds for cell in 1:ncell
                    iu = 2 * cell - 1; iv = iu + 1
                    su = 0.0
                    for k in cp[iu]:(cp[iu + 1] - 1)
                        su += lnz[k] * vec_v[rv[k]]
                    end
                    sv = 0.0
                    for k in cp[iv]:(cp[iv + 1] - 1)
                        sv += lnz[k] * vec_v[rv[k]]
                    end
                    uc = u[iu]; vc = u[iv]; vu = vec_v[iu]; vv = vec_v[iv]
                    v2 = vc * vc; tuv = 2.0 * uc * vc
                    Jv[iu] = su + (-v2 - feed) * vu + (-tuv) * vv
                    Jv[iv] = sv + (v2) * vu + (tuv - fk) * vv
                end
            end
            nothing
        end
        jd = n <= 2048 ? build_dense_from_sparse(proto, jac_gs!) : nothing
        return make_std_ops(f_gs!, jd, proto, jac_gs!, jvp_gs!, zero_tgrad!)
    else
        error("Unknown MOL reaction_kind: '$rk'")
    end
end

# ------------------------------------------------------------------------------
# Suite A Operators
# ------------------------------------------------------------------------------
function ops_a1(c::CaseSpec)::CaseOperators
    function f!(du, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]
            r2 = 1.0e4 * u2 * u3
            r3 = 3.0e7 * u2 * u2
            du[1] = -0.04 * u1 + r2
            du[2] =  0.04 * u1 - r2 - r3
            du[3] =  r3
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            u2 = u[2]; u3 = u[3]
            J[1, 1] = -0.04; J[1, 2] =  1.0e4 * u3;              J[1, 3] =  1.0e4 * u2
            J[2, 1] =  0.04; J[2, 2] = -1.0e4 * u3 - 6.0e7 * u2; J[2, 3] = -1.0e4 * u2
            J[3, 1] =  0.0;  J[3, 2] =  6.0e7 * u2;              J[3, 3] =  0.0
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_a2(c::CaseSpec)::CaseOperators
    function f!(du, u, p, t)
        @inbounds begin
            nl = 280.0 * u[6] * u[8]
            du[1] = -1.71 * u[1] + 0.43 * u[2] + 8.32 * u[3] + 0.0007
            du[2] =  1.71 * u[1] - 8.75 * u[2]
            du[3] = -10.03 * u[3] + 0.43 * u[4] + 0.035 * u[5]
            du[4] =  8.32 * u[2] + 1.71 * u[3] - 1.12 * u[4]
            du[5] = -1.745 * u[5] + 0.43 * u[6] + 0.43 * u[7]
            du[6] = -nl + 0.69 * u[4] + 1.71 * u[5] - 0.43 * u[6] + 0.69 * u[7]
            du[7] =  nl - 1.81 * u[7]
            du[8] = -nl + 1.81 * u[7]
        end
        nothing
    end
    function j!(J, u, p, t)
        fill!(J, 0.0)
        @inbounds begin
            u6 = u[6]; u8 = u[8]
            J[1, 1] = -1.71; J[1, 2] =  0.43; J[1, 3] = 8.32
            J[2, 1] =  1.71; J[2, 2] = -8.75
            J[3, 3] = -10.03; J[3, 4] = 0.43; J[3, 5] = 0.035
            J[4, 2] =  8.32; J[4, 3] = 1.71; J[4, 4] = -1.12
            J[5, 5] = -1.745; J[5, 6] = 0.43; J[5, 7] = 0.43
            J[6, 4] =  0.69; J[6, 5] = 1.71; J[6, 6] = -280.0 * u8 - 0.43; J[6, 7] = 0.69; J[6, 8] = -280.0 * u6
            J[7, 6] =  280.0 * u8; J[7, 7] = -1.81; J[7, 8] =  280.0 * u6
            J[8, 6] = -280.0 * u8; J[8, 7] =  1.81; J[8, 8] = -280.0 * u6
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_a3(c::CaseSpec)::CaseOperators
    s = 77.27; w = 0.161; q = 8.375e-6; inv_s = 1.0 / s
    function f!(du, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]
            du[1] = s * (u2 - u1 * u2 + u1 - q * u1 * u1)
            du[2] = (-u2 - u1 * u2 + u3) * inv_s
            du[3] = w * (u1 - u3)
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]
            J[1, 1] = s * (1.0 - u2 - 2.0 * q * u1); J[1, 2] = s * (1.0 - u1);    J[1, 3] = 0.0
            J[2, 1] = -u2 * inv_s;                   J[2, 2] = (-1.0 - u1) * inv_s; J[2, 3] = inv_s
            J[3, 1] = w;                             J[3, 2] = 0.0;               J[3, 3] = -w
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_vdp(c::CaseSpec)::CaseOperators
    mu_v = Float64(c.params["mu"])
    function f!(du, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]
            du[1] = u2
            du[2] = mu_v * (1.0 - u1 * u1) * u2 - u1
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]
            J[1, 1] = 0.0;                         J[1, 2] = 1.0
            J[2, 1] = -2.0 * mu_v * u1 * u2 - 1.0; J[2, 2] = mu_v * (1.0 - u1 * u1)
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_a7(c::CaseSpec)::CaseOperators
    function f!(du, u, p, t)
        k = POLL_K
        @inbounds begin
            r1  = k[1]  * u[1];        r2  = k[2]  * u[2]  * u[4]; r3  = k[3]  * u[5]  * u[2]
            r4  = k[4]  * u[7];        r5  = k[5]  * u[7];         r6  = k[6]  * u[7]  * u[6]
            r7  = k[7]  * u[9];        r8  = k[8]  * u[9]  * u[6]; r9  = k[9]  * u[11] * u[2]
            r10 = k[10] * u[11] * u[1]; r11 = k[11] * u[13];       r12 = k[12] * u[10] * u[2]
            r13 = k[13] * u[14];       r14 = k[14] * u[1]  * u[6]; r15 = k[15] * u[3]
            r16 = k[16] * u[4];        r17 = k[17] * u[4];         r18 = k[18] * u[16]
            r19 = k[19] * u[16];       r20 = k[20] * u[17] * u[6]; r21 = k[21] * u[19]
            r22 = k[22] * u[19];       r23 = k[23] * u[1]  * u[4]; r24 = k[24] * u[19] * u[1]
            r25 = k[25] * u[20]

            du[1]  = -(r1 + r10 + r14 + r23 + r24) + (r2 + r3 + r9 + r11 + r12 + r22 + r25)
            du[2]  = -(r2 + r3 + r9 + r12) + (r1 + r21)
            du[3]  = -r15 + (r1 + r17 + r19 + r22)
            du[4]  = -(r2 + r16 + r17 + r23) + r15
            du[5]  = -r3 + 2.0 * r4 + r6 + r7 + r13 + r20
            du[6]  = -(r6 + r8 + r14 + r20) + (r3 + 2.0 * r18)
            du[7]  = -(r4 + r5 + r6) + r13
            du[8]  = r4 + r5 + r6 + r7
            du[9]  = -(r7 + r8)
            du[10] = -r12 + r7 + r9
            du[11] = -(r9 + r10) + r8 + r11
            du[12] = r9
            du[13] = -r11 + r10
            du[14] = -r13 + r12
            du[15] = r14
            du[16] = -(r18 + r19) + r16
            du[17] = -r20
            du[18] = r20
            du[19] = -(r21 + r22 + r24) + r23 + r25
            du[20] = -r25 + r24
        end
        nothing
    end
    function j!(J, u, p, t)
        fill!(J, 0.0)
        k = POLL_K
        @inbounds begin
            J[1, 1] -= k[1]; J[2, 1] += k[1]; J[3, 1] += k[1]
            dr2_2 = k[2] * u[4]; dr2_4 = k[2] * u[2]
            J[1, 2] += dr2_2; J[1, 4] += dr2_4; J[2, 2] -= dr2_2; J[2, 4] -= dr2_4; J[4, 2] -= dr2_2; J[4, 4] -= dr2_4
            dr3_2 = k[3] * u[5]; dr3_5 = k[3] * u[2]
            J[1, 2] += dr3_2; J[1, 5] += dr3_5; J[2, 2] -= dr3_2; J[2, 5] -= dr3_5
            J[5, 2] -= dr3_2; J[5, 5] -= dr3_5; J[6, 2] += dr3_2; J[6, 5] += dr3_5
            J[5, 7] += 2.0 * k[4]; J[7, 7] -= k[4]; J[8, 7] += k[4]
            J[7, 7] -= k[5]; J[8, 7] += k[5]
            dr6_6 = k[6] * u[7]; dr6_7 = k[6] * u[6]
            J[5, 6] += dr6_6; J[5, 7] += dr6_7; J[6, 6] -= dr6_6; J[6, 7] -= dr6_7
            J[7, 6] -= dr6_6; J[7, 7] -= dr6_7; J[8, 6] += dr6_6; J[8, 7] += dr6_7
            J[5, 9] += k[7]; J[8, 9] += k[7]; J[9, 9] -= k[7]; J[10, 9] += k[7]
            dr8_6 = k[8] * u[9]; dr8_9 = k[8] * u[6]
            J[6, 6] -= dr8_6; J[6, 9] -= dr8_9; J[9, 6] -= dr8_6; J[9, 9] -= dr8_9; J[11, 6] += dr8_6; J[11, 9] += dr8_9
            dr9_2 = k[9] * u[11]; dr9_11 = k[9] * u[2]
            J[1, 2] += dr9_2; J[1, 11] += dr9_11; J[2, 2] -= dr9_2; J[2, 11] -= dr9_11
            J[10, 2] += dr9_2; J[10, 11] += dr9_11; J[11, 2] -= dr9_2; J[11, 11] -= dr9_11; J[12, 2] += dr9_2; J[12, 11] += dr9_11
            dr10_1 = k[10] * u[11]; dr10_11 = k[10] * u[1]
            J[1, 1] -= dr10_1; J[1, 11] -= dr10_11; J[11, 1] -= dr10_1; J[11, 11] -= dr10_11; J[13, 1] += dr10_1; J[13, 11] += dr10_11
            J[1, 13] += k[11]; J[11, 13] += k[11]; J[13, 13] -= k[11]
            dr12_2 = k[12] * u[10]; dr12_10 = k[12] * u[2]
            J[1, 2] += dr12_2; J[1, 10] += dr12_10; J[2, 2] -= dr12_2; J[2, 10] -= dr12_10
            J[10, 2] -= dr12_2; J[10, 10] -= dr12_10; J[14, 2] += dr12_2; J[14, 10] += dr12_10
            J[5, 14] += k[13]; J[7, 14] += k[13]; J[14, 14] -= k[13]
            dr14_1 = k[14] * u[6]; dr14_6 = k[14] * u[1]
            J[1, 1] -= dr14_1; J[1, 6] -= dr14_6; J[6, 1] -= dr14_1; J[6, 6] -= dr14_6; J[15, 1] += dr14_1; J[15, 6] += dr14_6
            J[3, 3] -= k[15]; J[4, 3] += k[15]
            J[4, 4] -= k[16]; J[16, 4] += k[16]
            J[3, 4] += k[17]; J[4, 4] -= k[17]
            J[6, 16] += 2.0 * k[18]; J[16, 16] -= k[18]
            J[3, 16] += k[19]; J[16, 16] -= k[19]
            dr20_6 = k[20] * u[17]; dr20_17 = k[20] * u[6]
            J[5, 6] += dr20_6; J[5, 17] += dr20_17; J[6, 6] -= dr20_6; J[6, 17] -= dr20_17
            J[17, 6] -= dr20_6; J[17, 17] -= dr20_17; J[18, 6] += dr20_6; J[18, 17] += dr20_17
            J[2, 19] += k[21]; J[19, 19] -= k[21]
            J[1, 19] += k[22]; J[3, 19] += k[22]; J[19, 19] -= k[22]
            dr23_1 = k[23] * u[4]; dr23_4 = k[23] * u[1]
            J[1, 1] -= dr23_1; J[1, 4] -= dr23_4; J[4, 1] -= dr23_1; J[4, 4] -= dr23_4; J[19, 1] += dr23_1; J[19, 4] += dr23_4
            dr24_1 = k[24] * u[19]; dr24_19 = k[24] * u[1]
            J[1, 1] -= dr24_1; J[1, 19] -= dr24_19; J[19, 1] -= dr24_1; J[19, 19] -= dr24_19; J[20, 1] += dr24_1; J[20, 19] += dr24_19
            J[1, 20] += k[25]; J[19, 20] += k[25]; J[20, 20] -= k[25]
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_a8(c::CaseSpec)::CaseOperators
    A_e5 = 7.89e-10; B_e5 = 1.1e7; C_e5 = 1.13e3; MC_e5 = 1.0e6 * C_e5
    function f!(du, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]; u4 = u[4]
            t1 = A_e5 * u1; t2 = B_e5 * u1 * u3; t3 = MC_e5 * u2 * u3; t4 = C_e5 * u4
            du[1] = -t1 - t2
            du[2] =  t1 - t3
            du[3] =  t1 - t2 - t3 + t4
            du[4] =  t2 - t4
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]
            J[1, 1] = -A_e5 - B_e5 * u3; J[1, 2] = 0.0;         J[1, 3] = -B_e5 * u1;              J[1, 4] = 0.0
            J[2, 1] =  A_e5;             J[2, 2] = -MC_e5 * u3; J[2, 3] = -MC_e5 * u2;             J[2, 4] = 0.0
            J[3, 1] =  A_e5 - B_e5 * u3; J[3, 2] = -MC_e5 * u3; J[3, 3] = -B_e5 * u1 - MC_e5 * u2; J[3, 4] =  C_e5
            J[4, 1] =  B_e5 * u3;        J[4, 2] = 0.0;         J[4, 3] =  B_e5 * u1;              J[4, 4] = -C_e5
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_a9(c::CaseSpec)::CaseOperators
    w = 0.45; inv_w = 1.0 / w; inv_w2 = 1.0 / (w * w)
    function f!(du, u, p, t)
        @inbounds begin
            z = u[3]
            d1 = z - 5.0; d2 = z - 15.0; d3 = z - 25.0
            g1 = exp(-(d1 * inv_w)^2); g2 = exp(-(d2 * inv_w)^2); g3 = exp(-(d3 * inv_w)^2)
            sig = 1.0 + 4000.0 * (g1 + g2 + g3)
            du[1] = u[2]
            du[2] = -u[1] - sig * (u[2] - cos(z)) - sin(z) + 0.35 * sin(2.3 * z)
            du[3] = 1.0
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            z = u[3]
            d1 = z - 5.0; d2 = z - 15.0; d3 = z - 25.0
            g1 = exp(-(d1 * inv_w)^2); g2 = exp(-(d2 * inv_w)^2); g3 = exp(-(d3 * inv_w)^2)
            sig = 1.0 + 4000.0 * (g1 + g2 + g3)
            dsig = 4000.0 * (-2.0 * inv_w2) * (d1 * g1 + d2 * g2 + d3 * g3)
            J[1, 1] = 0.0;  J[1, 2] = 1.0;  J[1, 3] = 0.0
            J[2, 1] = -1.0; J[2, 2] = -sig; J[2, 3] = -dsig * (u[2] - cos(z)) - sig * sin(z) - cos(z) + 0.35 * 2.3 * cos(2.3 * z)
            J[3, 1] = 0.0;  J[3, 2] = 0.0;  J[3, 3] = 0.0
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_a10(c::CaseSpec)::CaseOperators
    d_vec = [-0.5 - 3.0 * ((i - 1) / 15.0)^2 for i in 1:16]
    function f!(du, u, p, t)
        @inbounds for i in 1:16
            ui = u[i]
            val = d_vec[i] * ui - 0.05 * ui * ui * ui
            if i < 16; val += 18.0 * u[i + 1]; end
            if isodd(i); val += 6.0 * u[i + 1]; else; val -= 6.0 * u[i - 1]; end
            du[i] = val
        end
        nothing
    end
    function j!(J, u, p, t)
        fill!(J, 0.0)
        @inbounds for i in 1:16
            ui = u[i]
            J[i, i] = d_vec[i] - 0.15 * ui * ui
            if i < 16; J[i, i + 1] += 18.0; end
            if isodd(i); J[i, i + 1] += 6.0; else; J[i, i - 1] -= 6.0; end
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

# ------------------------------------------------------------------------------
# Suite B & D6 Operators
# ------------------------------------------------------------------------------
function ops_b1(c::CaseSpec)::CaseOperators
    lam = Float64(get(c.params, "lambda", -1.0e4))
    function f!(du, u, p, t)
        @inbounds begin
            du[1] = lam * (u[1] - cos(u[2])) - sin(u[2])
            du[2] = 1.0
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            J[1, 1] = lam; J[1, 2] = lam * sin(u[2]) - cos(u[2])
            J[2, 1] = 0.0; J[2, 2] = 0.0
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_trid(c::CaseSpec)::CaseOperators
    n = c.n
    is_d6 = startswith(c.id, "D6_c5_fisher_kpp_")
    D_val = is_d6 ? 1.0 : Float64(get(c.params, "diff", 0.05))
    r_val = is_d6 ? 1.0 : Float64(get(c.params, "react", 2.0))
    dx = 1.0 / (n + 1)
    coeff = D_val / (dx * dx)
    diag_c = -2.0 * coeff

    proto = spdiagm(-1 => fill(coeff, n - 1), 0 => fill(diag_c, n), 1 => fill(coeff, n - 1))
    base_nz = copy(proto.nzval)
    diag_map = [find_csc_slot(proto, i, i) for i in 1:n]

    function f!(du, u, p, t)
        @inbounds for i in 1:n
            ui = u[i]
            ul = i > 1 ? u[i - 1] : 0.0
            ur = i < n ? u[i + 1] : 0.0
            du[i] = coeff * (ul - 2.0 * ui + ur) + r_val * ui * (1.0 - ui)
        end
        nothing
    end
    function jsp!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
        nz = Jmat.nzval
        copyto!(nz, base_nz)
        @inbounds for i in 1:n
            nz[diag_map[i]] += r_val * (1.0 - 2.0 * u[i])
        end
        nothing
    end
    function jvp!(Jv, v, u, p, t)
        @inbounds for i in 1:n
            vi = v[i]
            vl = i > 1 ? v[i - 1] : 0.0
            vr = i < n ? v[i + 1] : 0.0
            Jv[i] = coeff * (vl - 2.0 * vi + vr) + r_val * (1.0 - 2.0 * u[i]) * vi
        end
        nothing
    end
    jd = n <= 2048 ? build_dense_from_sparse(proto, jsp!) : nothing
    return make_std_ops(f!, jd, proto, jsp!, jvp!, zero_tgrad!)
end

# ------------------------------------------------------------------------------
# Suite C Operators (C1, C2 IMEX, C3 Periodic IMEX/RFFT, C4/C5/C6 Brusselator)
# ------------------------------------------------------------------------------
function ops_c12(c::CaseSpec)::CaseOperators
    n = c.n
    dx = 1.0 / (n + 1)
    inv_dx2 = 1.0 / (dx * dx)
    inv_2dx = 1.0 / (2.0 * dx)
    Dp = Vector{Float64}(undef, n)
    Dm = Vector{Float64}(undef, n)
    aa = Vector{Float64}(undef, n)
    for i in 1:n
        xi = i * dx
        sp = sin(pi * (xi + 0.5 * dx)); sm = sin(pi * (xi - 0.5 * dx))
        Dp[i] = 0.02 + 0.08 * sp * sp
        Dm[i] = 0.02 + 0.08 * sm * sm
        aa[i] = 0.5 * cos(2.0 * pi * xi)
    end

    rows = Int[]; cols = Int[]; vals = Float64[]
    for i in 1:n
        if i > 1; push!(rows, i); push!(cols, i - 1); push!(vals, Dm[i] * inv_dx2); end
        push!(rows, i); push!(cols, i); push!(vals, -(Dp[i] + Dm[i]) * inv_dx2)
        if i < n; push!(rows, i); push!(cols, i + 1); push!(vals, Dp[i] * inv_dx2); end
    end
    L_csc = sparse(rows, cols, vals, n, n)
    L_nz = copy(L_csc.nzval)
    proto = copy(L_csc); fill!(proto.nzval, 0.0)
    base_mat = copy(L_csc)
    for i in 1:n
        if i > 1; base_mat[i, i - 1] += aa[i] * inv_2dx; end
        if i < n; base_mat[i, i + 1] -= aa[i] * inv_2dx; end
    end
    base_nz = copy(base_mat.nzval)
    diag_map = [find_csc_slot(proto, i, i) for i in 1:n]

    function f1!(du, u, p, t)
        @inbounds for i in 1:n
            ui = u[i]
            ul = i > 1 ? u[i - 1] : 0.0
            ur = i < n ? u[i + 1] : 0.0
            du[i] = (Dp[i] * (ur - ui) - Dm[i] * (ui - ul)) * inv_dx2
        end
        nothing
    end
    f1_jac!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t) = (copyto!(Jmat.nzval, L_nz); nothing)
    function f1_jvp!(Jv, v, u, p, t)
        @inbounds for i in 1:n
            vi = v[i]
            vl = i > 1 ? v[i - 1] : 0.0
            vr = i < n ? v[i + 1] : 0.0
            Jv[i] = (Dp[i] * (vr - vi) - Dm[i] * (vi - vl)) * inv_dx2
        end
        nothing
    end
    function f2!(du, u, p, t)
        @inbounds for i in 1:n
            ui = u[i]
            ul = i > 1 ? u[i - 1] : 0.0
            ur = i < n ? u[i + 1] : 0.0
            du[i] = -aa[i] * (ur - ul) * inv_2dx + 25.0 * ui * (1.0 - ui) * (ui - 0.25)
        end
        nothing
    end
    function f!(du, u, p, t)
        @inbounds for i in 1:n
            ui = u[i]
            ul = i > 1 ? u[i - 1] : 0.0
            ur = i < n ? u[i + 1] : 0.0
            lu = (Dp[i] * (ur - ui) - Dm[i] * (ui - ul)) * inv_dx2
            nu = -aa[i] * (ur - ul) * inv_2dx + 25.0 * ui * (1.0 - ui) * (ui - 0.25)
            du[i] = lu + nu
        end
        nothing
    end
    function jsp!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
        nz = Jmat.nzval
        copyto!(nz, base_nz)
        @inbounds for i in 1:n
            ui = u[i]
            nz[diag_map[i]] += 25.0 * (-3.0 * ui * ui + 2.5 * ui - 0.25)
        end
        nothing
    end
    function jvp!(Jv, v, u, p, t)
        @inbounds for i in 1:n
            ui = u[i]; vi = v[i]
            vl = i > 1 ? v[i - 1] : 0.0
            vr = i < n ? v[i + 1] : 0.0
            lv = (Dp[i] * (vr - vi) - Dm[i] * (vi - vl)) * inv_dx2
            nv = -aa[i] * (vr - vl) * inv_2dx + 25.0 * (-3.0 * ui * ui + 2.5 * ui - 0.25) * vi
            Jv[i] = lv + nv
        end
        nothing
    end
    jd = n <= 2048 ? build_dense_from_sparse(proto, jsp!) : nothing
    return CaseOperators(
        f!, jd, proto, jsp!, jvp!, zero_tgrad!, LinearAlgebra.I, nothing,
        true, L_csc, f1!, f1_jac!, f1_jvp!, f2!,
        false, nothing, nothing, ComplexF64[], nothing, nothing, nothing, Float64[], Float64[], ComplexF64[],
    )
end

function ops_c3(c::CaseSpec)::CaseOperators
    n = c.n
    dx = 2.0 * pi / n
    nu = Float64(get(c.params, "nu", 0.05))
    r_val = Float64(get(c.params, "react", 4.0))
    diff_c = nu / (dx * dx)
    inv_2dx = 1.0 / (2.0 * dx)

    rows = Int[]; cols = Int[]; vals = Float64[]
    for i in 1:n
        im = i == 1 ? n : i - 1
        ip = i == n ? 1 : i + 1
        push!(rows, i); push!(cols, im); push!(vals, diff_c)
        push!(rows, i); push!(cols, i);  push!(vals, -2.0 * diff_c)
        push!(rows, i); push!(cols, ip); push!(vals, diff_c)
    end
    L_csc = sparse(rows, cols, vals, n, n)
    L_nz = copy(L_csc.nzval)
    proto = copy(L_csc); fill!(proto.nzval, 0.0)
    diag_map = [find_csc_slot(proto, i, i) for i in 1:n]
    prev_map = [find_csc_slot(proto, i, i == 1 ? n : i - 1) for i in 1:n]
    next_map = [find_csc_slot(proto, i, i == n ? 1 : i + 1) for i in 1:n]

    function f1!(du, u, p, t)
        @inbounds for i in 1:n
            im = i == 1 ? n : i - 1; ip = i == n ? 1 : i + 1
            du[i] = diff_c * (u[im] - 2.0 * u[i] + u[ip])
        end
        nothing
    end
    f1_jac!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t) = (copyto!(Jmat.nzval, L_nz); nothing)
    function f1_jvp!(Jv, v, u, p, t)
        @inbounds for i in 1:n
            im = i == 1 ? n : i - 1; ip = i == n ? 1 : i + 1
            Jv[i] = diff_c * (v[im] - 2.0 * v[i] + v[ip])
        end
        nothing
    end
    function f2!(du, u, p, t)
        @inbounds for i in 1:n
            im = i == 1 ? n : i - 1; ip = i == n ? 1 : i + 1
            ui = u[i]
            du[i] = -ui * (u[ip] - u[im]) * inv_2dx + r_val * ui * (1.0 - ui)
        end
        nothing
    end
    function f!(du, u, p, t)
        @inbounds for i in 1:n
            im = i == 1 ? n : i - 1; ip = i == n ? 1 : i + 1
            ui = u[i]; ul = u[im]; ur = u[ip]
            du[i] = diff_c * (ul - 2.0 * ui + ur) - ui * (ur - ul) * inv_2dx + r_val * ui * (1.0 - ui)
        end
        nothing
    end
    function jsp!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
        nz = Jmat.nzval
        copyto!(nz, L_nz)
        @inbounds for i in 1:n
            im = i == 1 ? n : i - 1; ip = i == n ? 1 : i + 1
            ui = u[i]
            nz[prev_map[i]] += ui * inv_2dx
            nz[diag_map[i]] += -(u[ip] - u[im]) * inv_2dx + r_val * (1.0 - 2.0 * ui)
            nz[next_map[i]] += -ui * inv_2dx
        end
        nothing
    end
    function jvp!(Jv, v, u, p, t)
        @inbounds for i in 1:n
            im = i == 1 ? n : i - 1; ip = i == n ? 1 : i + 1
            ui = u[i]; vi = v[i]; vl = v[im]; vr = v[ip]
            Jv[i] = diff_c * (vl - 2.0 * vi + vr) -
                    (vi * (u[ip] - u[im]) + ui * (vr - vl)) * inv_2dx +
                    r_val * (1.0 - 2.0 * ui) * vi
        end
        nothing
    end

    sample_p = zeros(Float64, n)
    p_rfft = plan_rfft(sample_p)
    sample_h = p_rfft * sample_p
    p_irfft = plan_irfft(sample_h, n)
    n_modes = div(n, 2) + 1
    lam_rfft = ComplexF64[ComplexF64(2.0 * diff_c * (cos(2.0 * pi * k / n) - 1.0), 0.0) for k in 0:(n_modes - 1)]
    u_ph = zeros(Float64, n); du_ph = zeros(Float64, n); hat_buf = Vector{ComplexF64}(undef, n_modes)

    function rfft_f1!(du_h, u_h, p, t)
        @inbounds for k in 1:n_modes
            du_h[k] = lam_rfft[k] * u_h[k]
        end
        nothing
    end
    rfft_f1_jac!(J::Diagonal{ComplexF64, Vector{ComplexF64}}, u_h, p, t) = (copyto!(J.diag, lam_rfft); nothing)
    function rfft_f2!(du_h, u_h, p, t)
        copyto!(hat_buf, u_h)
        mul!(u_ph, p_irfft, hat_buf)
        f2!(du_ph, u_ph, p, t)
        mul!(du_h, p_rfft, du_ph)
        nothing
    end

    jd = build_dense_from_sparse(proto, jsp!)
    return CaseOperators(
        f!, jd, proto, jsp!, jvp!, zero_tgrad!, LinearAlgebra.I, nothing,
        true, L_csc, f1!, f1_jac!, f1_jvp!, f2!,
        true, p_rfft, p_irfft, lam_rfft, rfft_f1!, rfft_f1_jac!, rfft_f2!,
        u_ph, du_ph, hat_buf,
    )
end

function ops_bruss(c::CaseSpec)::CaseOperators
    n = c.n; nx = c.nx; ny = c.ny
    inv_dx2 = Float64(nx * nx); inv_dy2 = Float64(ny * ny)
    A_val = Float64(get(c.params, "a", 1.0))
    B_nom = Float64(get(c.params, "b", 3.0))
    alpha = Float64(get(c.params, "alpha", 0.02))
    ax = alpha * inv_dx2; ay = alpha * inv_dy2
    p_init = Ref{Float64}(B_nom)

    rows_d = Int[]; cols_d = Int[]; vals_d = Float64[]
    for iy in 0:(ny - 1)
        ym = max(iy - 1, 0); yp = min(iy + 1, ny - 1)
        for ix in 0:(nx - 1)
            xm = max(ix - 1, 0); xp = min(ix + 1, nx - 1)
            cell = iy * nx + ix
            for sp in 0:1
                row = 2 * cell + sp + 1
                push!(rows_d, row); push!(cols_d, 2 * (iy * nx + xm) + sp + 1); push!(vals_d, ax)
                push!(rows_d, row); push!(cols_d, 2 * (iy * nx + xp) + sp + 1); push!(vals_d, ax)
                push!(rows_d, row); push!(cols_d, 2 * (ym * nx + ix) + sp + 1); push!(vals_d, ay)
                push!(rows_d, row); push!(cols_d, 2 * (yp * nx + ix) + sp + 1); push!(vals_d, ay)
                push!(rows_d, row); push!(cols_d, row);                          push!(vals_d, -2.0 * (ax + ay))
            end
        end
    end
    D_lap = sparse(rows_d, cols_d, vals_d, n, n)

    rows_p = Int[]; cols_p = Int[]
    D_rows = rowvals(D_lap)
    for col in 1:n
        for k in nzrange(D_lap, col)
            push!(rows_p, D_rows[k]); push!(cols_p, col)
        end
    end
    ncell = nx * ny
    for cell in 0:(ncell - 1)
        iu = 2 * cell + 1; iv = iu + 1
        push!(rows_p, iu); push!(cols_p, iu)
        push!(rows_p, iu); push!(cols_p, iv)
        push!(rows_p, iv); push!(cols_p, iu)
        push!(rows_p, iv); push!(cols_p, iv)
    end
    proto = sparse(rows_p, cols_p, ones(Float64, length(rows_p)), n, n)
    fill!(proto.nzval, 0.0)

    D_vals = copy(nonzeros(D_lap))
    D_map = Int[]; sizehint!(D_map, length(D_vals))
    for col in 1:n
        for k in nzrange(D_lap, col)
            push!(D_map, find_csc_slot(proto, D_rows[k], col))
        end
    end
    diag_map = [find_csc_slot(proto, i, i) for i in 1:n]
    uv_map = [find_csc_slot(proto, 2 * cell + 1, 2 * cell + 2) for cell in 0:(ncell - 1)]
    vu_map = [find_csc_slot(proto, 2 * cell + 2, 2 * cell + 1) for cell in 0:(ncell - 1)]

    function f!(du, u, p, t)
        B_val = p isa Base.RefValue{Float64} ? p[] : B_nom
        Bp1 = B_val + 1.0
        @inbounds for iy in 0:(ny - 1)
            ym = iy == 0 ? 0 : iy - 1; yp = iy == ny - 1 ? ny - 1 : iy + 1
            row_c = iy * nx; row_m = ym * nx; row_p = yp * nx
            for ix in 0:(nx - 1)
                xm = ix == 0 ? 0 : ix - 1; xp = ix == nx - 1 ? nx - 1 : ix + 1
                iu = 2 * (row_c + ix) + 1; iv = iu + 1
                uc = u[iu]; vc = u[iv]
                lap_u = ax * (u[2 * (row_c + xm) + 1] - 2.0 * uc + u[2 * (row_c + xp) + 1]) +
                        ay * (u[2 * (row_m + ix) + 1] - 2.0 * uc + u[2 * (row_p + ix) + 1])
                lap_v = ax * (u[2 * (row_c + xm) + 2] - 2.0 * vc + u[2 * (row_c + xp) + 2]) +
                        ay * (u[2 * (row_m + ix) + 2] - 2.0 * vc + u[2 * (row_p + ix) + 2])
                u2v = uc * uc * vc
                du[iu] = lap_u + A_val + u2v - Bp1 * uc
                du[iv] = lap_v + B_val * uc - u2v
            end
        end
        nothing
    end
    function jsp!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
        B_val = p isa Base.RefValue{Float64} ? p[] : B_nom
        Bp1 = B_val + 1.0
        nz = Jmat.nzval
        fill!(nz, 0.0)
        @inbounds for k in eachindex(D_map)
            nz[D_map[k]] = D_vals[k]
        end
        @inbounds for cell in 1:ncell
            iu = 2 * cell - 1; iv = iu + 1
            uc = u[iu]; vc = u[iv]
            u2 = uc * uc; tuv = 2.0 * uc * vc
            nz[diag_map[iu]] += tuv - Bp1
            nz[uv_map[cell]] += u2
            nz[vu_map[cell]] += B_val - tuv
            nz[diag_map[iv]] += -u2
        end
        nothing
    end
    function jvp!(Jv, vec_v, u, p, t)
        B_val = p isa Base.RefValue{Float64} ? p[] : B_nom
        Bp1 = B_val + 1.0
        @inbounds for iy in 0:(ny - 1)
            ym = iy == 0 ? 0 : iy - 1; yp = iy == ny - 1 ? ny - 1 : iy + 1
            row_c = iy * nx; row_m = ym * nx; row_p = yp * nx
            for ix in 0:(nx - 1)
                xm = ix == 0 ? 0 : ix - 1; xp = ix == nx - 1 ? nx - 1 : ix + 1
                iu = 2 * (row_c + ix) + 1; iv = iu + 1
                uc = u[iu]; vc = u[iv]; vu = vec_v[iu]; vv = vec_v[iv]
                lap_vu = ax * (vec_v[2 * (row_c + xm) + 1] - 2.0 * vu + vec_v[2 * (row_c + xp) + 1]) +
                         ay * (vec_v[2 * (row_m + ix) + 1] - 2.0 * vu + vec_v[2 * (row_p + ix) + 1])
                lap_vv = ax * (vec_v[2 * (row_c + xm) + 2] - 2.0 * vv + vec_v[2 * (row_c + xp) + 2]) +
                         ay * (vec_v[2 * (row_m + ix) + 2] - 2.0 * vv + vec_v[2 * (row_p + ix) + 2])
                u2 = uc * uc; tuv = 2.0 * uc * vc
                Jv[iu] = lap_vu + (tuv - Bp1) * vu + u2 * vv
                Jv[iv] = lap_vv + (B_val - tuv) * vu - u2 * vv
            end
        end
        nothing
    end
    jd = n <= 1024 ? build_dense_from_sparse(proto, jsp!) : nothing
    return make_std_ops(f!, jd, proto, jsp!, jvp!, zero_tgrad!, LinearAlgebra.I, p_init)
end

# ------------------------------------------------------------------------------
# Suite D7 ADR 2D Matrix-Free (64x64, 1T / 6T deterministic)
# ------------------------------------------------------------------------------
function ops_d7(c::CaseSpec)::CaseOperators
    n = c.n; nx = c.nx; ny = c.ny
    dx = 1.0 / (nx + 1); dy = 1.0 / (ny + 1)
    Dx = Float64(get(c.params, "dx_diff", 0.02)); Dy = Float64(get(c.params, "dy_diff", 0.02))
    ax_v = Float64(get(c.params, "ax", 0.4)); ay_v = Float64(get(c.params, "ay", -0.3))
    r_val = Float64(get(c.params, "react", 4.0))
    cxd = Dx / (dx * dx); cyd = Dy / (dy * dy)
    cxa = ax_v / (2.0 * dx); cya = ay_v / (2.0 * dy)
    c_L = cxd + cxa; c_R = cxd - cxa; c_D = cyd + cya; c_U = cyd - cya; c_C = -2.0 * (cxd + cyd)

    rows = Int[]; cols = Int[]; vals = Float64[]
    for iy in 0:(ny - 1), ix in 0:(nx - 1)
        idx = iy * nx + ix + 1
        push!(rows, idx); push!(cols, idx); push!(vals, c_C)
        if ix > 0;      push!(rows, idx); push!(cols, idx - 1);  push!(vals, c_L); end
        if ix < nx - 1; push!(rows, idx); push!(cols, idx + 1);  push!(vals, c_R); end
        if iy > 0;      push!(rows, idx); push!(cols, idx - nx); push!(vals, c_D); end
        if iy < ny - 1; push!(rows, idx); push!(cols, idx + nx); push!(vals, c_U); end
    end
    proto = sparse(rows, cols, vals, n, n)
    base_nz = copy(proto.nzval)
    diag_map = [find_csc_slot(proto, i, i) for i in 1:n]

    function f!(du, u, p, t)
        if Threads.nthreads() > 1
            Threads.@threads :static for iy in 0:(ny - 1)
                base = iy * nx
                @inbounds for ix in 0:(nx - 1)
                    idx = base + ix + 1; ui = u[idx]
                    uL = ix > 0 ? u[idx - 1] : 0.0; uR = ix < nx - 1 ? u[idx + 1] : 0.0
                    uD = iy > 0 ? u[idx - nx] : 0.0; uU = iy < ny - 1 ? u[idx + nx] : 0.0
                    du[idx] = c_C * ui + c_L * uL + c_R * uR + c_D * uD + c_U * uU + r_val * ui * (1.0 - ui)
                end
            end
        else
            @inbounds for iy in 0:(ny - 1)
                base = iy * nx
                for ix in 0:(nx - 1)
                    idx = base + ix + 1; ui = u[idx]
                    uL = ix > 0 ? u[idx - 1] : 0.0; uR = ix < nx - 1 ? u[idx + 1] : 0.0
                    uD = iy > 0 ? u[idx - nx] : 0.0; uU = iy < ny - 1 ? u[idx + nx] : 0.0
                    du[idx] = c_C * ui + c_L * uL + c_R * uR + c_D * uD + c_U * uU + r_val * ui * (1.0 - ui)
                end
            end
        end
        nothing
    end
    function jsp!(Jmat::SparseMatrixCSC{Float64, Int}, u, p, t)
        nz = Jmat.nzval
        copyto!(nz, base_nz)
        @inbounds for i in 1:n
            nz[diag_map[i]] += r_val * (1.0 - 2.0 * u[i])
        end
        nothing
    end
    function jvp!(Jv, v, u, p, t)
        if Threads.nthreads() > 1
            Threads.@threads :static for iy in 0:(ny - 1)
                base = iy * nx
                @inbounds for ix in 0:(nx - 1)
                    idx = base + ix + 1; vi = v[idx]
                    vL = ix > 0 ? v[idx - 1] : 0.0; vR = ix < nx - 1 ? v[idx + 1] : 0.0
                    vD = iy > 0 ? v[idx - nx] : 0.0; vU = iy < ny - 1 ? v[idx + nx] : 0.0
                    Jv[idx] = (c_C + r_val * (1.0 - 2.0 * u[idx])) * vi + c_L * vL + c_R * vR + c_D * vD + c_U * vU
                end
            end
        else
            @inbounds for iy in 0:(ny - 1)
                base = iy * nx
                for ix in 0:(nx - 1)
                    idx = base + ix + 1; vi = v[idx]
                    vL = ix > 0 ? v[idx - 1] : 0.0; vR = ix < nx - 1 ? v[idx + 1] : 0.0
                    vD = iy > 0 ? v[idx - nx] : 0.0; vU = iy < ny - 1 ? v[idx + nx] : 0.0
                    Jv[idx] = (c_C + r_val * (1.0 - 2.0 * u[idx])) * vi + c_L * vL + c_R * vR + c_D * vD + c_U * vU
                end
            end
        end
        nothing
    end
    return make_std_ops(f!, nothing, proto, jsp!, jvp!, zero_tgrad!)
end

# ------------------------------------------------------------------------------
# Suite E Operators (DAEs & Events)
# ------------------------------------------------------------------------------
function ops_e1(c::CaseSpec)::CaseOperators
    M1 = Diagonal([1.0, 1.0, 0.0])
    function f!(du, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]
            r2 = 1.0e4 * u2 * u3
            du[1] = -0.04 * u1 + r2
            du[2] =  0.04 * u1 - r2 - 3.0e7 * u2 * u2
            du[3] =  u1 + u2 + u3 - 1.0
        end
        nothing
    end
    function j!(J, u, p, t)
        @inbounds begin
            u2 = u[2]; u3 = u[3]
            J[1, 1] = -0.04; J[1, 2] =  1.0e4 * u3;              J[1, 3] =  1.0e4 * u2
            J[2, 1] =  0.04; J[2, 2] = -1.0e4 * u3 - 6.0e7 * u2; J[2, 3] = -1.0e4 * u2
            J[3, 1] =  1.0;  J[3, 2] =  1.0;                     J[3, 3] =  1.0
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!, M1)
end

function ops_e2(c::CaseSpec)::CaseOperators
    M2 = Diagonal([1.0, 1.0, 1.0, 1.0, 1.0, 0.0])
    k1 = 18.7; k2 = 0.58; k3 = 0.09; k4 = 0.42; K_eq = 34.4; klA = 3.3; Ks = 115.83; pCO2 = 0.9; H_eq = 737.0
    k2_K = k2 / K_eq; pCO2_H = pCO2 / H_eq
    function f!(du, u, p, t)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]; u4 = u[4]; u5 = u[5]; u6 = u[6]
            sq = sqrt(max(u2, 0.0))
            u1_2 = u1 * u1
            r1 = k1 * (u1_2 * u1_2) * sq
            r2 = k2 * u3 * u4
            r3 = k2_K * u1 * u5
            r4 = k3 * u1 * u4 * u4
            r5 = k4 * u6 * u6 * sq
            Fin = klA * (pCO2_H - u2)
            du[1] = -2.0 * r1 + r2 - r3 - r4
            du[2] = -0.5 * r1 - r4 - 0.5 * r5 + Fin
            du[3] =  r1 - r2 + r3
            du[4] = -r2 + r3 - 2.0 * r4
            du[5] =  r2 - r3 + r5
            du[6] =  Ks * u1 * u4 - u6
        end
        nothing
    end
    function j!(J, u, p, t)
        fill!(J, 0.0)
        @inbounds begin
            u1 = u[1]; u2 = u[2]; u3 = u[3]; u4 = u[4]; u5 = u[5]; u6 = u[6]
            u2g = max(u2, 1.0e-30); sq = sqrt(u2g); dsq = u2 > 1.0e-30 ? (0.5 / sq) : 0.0
            u1_3 = u1 * u1 * u1; u1_4 = u1_3 * u1
            dr1_1 = 4.0 * k1 * u1_3 * sq; dr1_2 = k1 * u1_4 * dsq
            dr2_3 = k2 * u4;              dr2_4 = k2 * u3
            dr3_1 = k2_K * u5;            dr3_5 = k2_K * u1
            dr4_1 = k3 * u4 * u4;         dr4_4 = 2.0 * k3 * u1 * u4
            dr5_2 = k4 * u6 * u6 * dsq;   dr5_6 = 2.0 * k4 * u6 * sq

            J[1, 1] = -2.0 * dr1_1 - dr3_1 - dr4_1; J[1, 2] = -2.0 * dr1_2; J[1, 3] = dr2_3; J[1, 4] = dr2_4 - dr4_4; J[1, 5] = -dr3_5
            J[2, 1] = -0.5 * dr1_1 - dr4_1; J[2, 2] = -0.5 * dr1_2 - 0.5 * dr5_2 - klA; J[2, 4] = -dr4_4; J[2, 6] = -0.5 * dr5_6
            J[3, 1] =  dr1_1 + dr3_1; J[3, 2] = dr1_2; J[3, 3] = -dr2_3; J[3, 4] = -dr2_4; J[3, 5] = dr3_5
            J[4, 1] =  dr3_1 - 2.0 * dr4_1; J[4, 3] = -dr2_3; J[4, 4] = -dr2_4 - 2.0 * dr4_4; J[4, 5] = dr3_5
            J[5, 1] = -dr3_1; J[5, 2] = dr5_2; J[5, 3] = dr2_3; J[5, 4] = dr2_4; J[5, 5] = -dr3_5; J[5, 6] = dr5_6
            J[6, 1] =  Ks * u4; J[6, 4] = Ks * u1; J[6, 6] = -1.0
        end
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!, M2)
end

function ops_e3(c::CaseSpec)::CaseOperators
    C1 = 1.0e-6; C2 = 2.0e-6; C3 = 3.0e-6; C4 = 4.0e-6; C5 = 5.0e-6
    M3 = zeros(8, 8)
    M3[1, 1] = -C1; M3[1, 2] =  C1; M3[2, 1] =  C1; M3[2, 2] = -C1
    M3[3, 3] = -C2
    M3[4, 4] = -C3; M3[4, 5] =  C3; M3[5, 4] =  C3; M3[5, 5] = -C3
    M3[6, 6] = -C4
    M3[7, 7] = -C5; M3[7, 8] =  C5; M3[8, 7] =  C5; M3[8, 8] = -C5

    Ub = 6.0; Uf = 0.026; al = 0.99; be = 1.0e-6; R0 = 1000.0; R = 9000.0
    inv_R0 = 1.0 / R0; inv_R = 1.0 / R; inv_Uf = 1.0 / Uf
    function f!(du, u, p, t)
        @inbounds begin
            Ue = 0.1 * sin(200.0 * pi * t)
            g1 = be * (exp((u[2] - u[3]) * inv_Uf) - 1.0)
            g2 = be * (exp((u[5] - u[6]) * inv_Uf) - 1.0)
            du[1] = (u[1] - Ue) * inv_R0
            du[2] = u[2] * inv_R + (u[2] - Ub) * inv_R + (1.0 - al) * g1
            du[3] = u[3] * inv_R - g1
            du[4] = (u[4] - Ub) * inv_R + al * g1
            du[5] = u[5] * inv_R + (u[5] - Ub) * inv_R + (1.0 - al) * g2
            du[6] = u[6] * inv_R - g2
            du[7] = (u[7] - Ub) * inv_R + al * g2
            du[8] = u[8] * inv_R
        end
        nothing
    end
    function j!(J, u, p, t)
        fill!(J, 0.0)
        @inbounds begin
            dg1 = (be * inv_Uf) * exp((u[2] - u[3]) * inv_Uf)
            dg2 = (be * inv_Uf) * exp((u[5] - u[6]) * inv_Uf)
            J[1, 1] = inv_R0
            J[2, 2] = 2.0 * inv_R + (1.0 - al) * dg1; J[2, 3] = -(1.0 - al) * dg1
            J[3, 2] = -dg1;                           J[3, 3] = inv_R + dg1
            J[4, 2] =  al * dg1;                      J[4, 3] = -al * dg1; J[4, 4] = inv_R
            J[5, 5] = 2.0 * inv_R + (1.0 - al) * dg2; J[5, 6] = -(1.0 - al) * dg2
            J[6, 5] = -dg2;                           J[6, 6] = inv_R + dg2
            J[7, 5] =  al * dg2;                      J[7, 6] = -al * dg2; J[7, 7] = inv_R
            J[8, 8] = inv_R
        end
        nothing
    end
    function tgrad!(df, u, p, t)
        fill!(df, 0.0)
        @inbounds df[1] = -(20.0 * pi * cos(200.0 * pi * t)) * inv_R0
        nothing
    end
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), tgrad!, M3)
end

function ops_e4(c::CaseSpec)::CaseOperators
    omega = Float64(get(c.params, "omega", 3.0))
    zeta = Float64(get(c.params, "zeta", 0.05))
    om2 = omega * omega; damp = 2.0 * zeta * omega
    f!(du, u, p, t) = (@inbounds begin; du[1] = u[2]; du[2] = -om2 * u[1] - damp * u[2]; end; nothing)
    j!(J, u, p, t) = (@inbounds begin; J[1, 1] = 0.0; J[1, 2] = 1.0; J[2, 1] = -om2; J[2, 2] = -damp; end; nothing)
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function ops_e5(c::CaseSpec)::CaseOperators
    f!(du, u, p, t) = (@inbounds begin; du[1] = u[2]; du[2] = -u[1]; end; nothing)
    j!(J, u, p, t) = (@inbounds begin; J[1, 1] = 0.0; J[1, 2] = 1.0; J[2, 1] = -1.0; J[2, 2] = 0.0; end; nothing)
    proto, jsp! = build_dense_as_sparse_proto(c.n, j!, c.probe_y, c.probe_t, nothing)
    return make_std_ops(f!, j!, proto, jsp!, build_jvp_from_dense(c.n, j!), zero_tgrad!)
end

function build_operators(c::CaseSpec)::CaseOperators
    c.kind == "mol_exported" && return ops_mol(c)
    cid = c.id
    cid == "A1_robertson_1e11" && return ops_a1(c)
    cid == "A2_hires" && return ops_a2(c)
    cid == "A3_oregonator" && return ops_a3(c)
    cid in ("A4_vdp_mu10", "A5_vdp_mu1000", "A6_vdp_mu1e6", "B2_midpoint_bubble_vdp50") && return ops_vdp(c)
    cid == "A7_pollution20" && return ops_a7(c)
    cid == "A8_e5_ultrascale" && return ops_a8(c)
    cid == "A9_regime_burst_oscillator" && return ops_a9(c)
    cid == "A10_kreiss_nonnormal_zerocross" && return ops_a10(c)
    cid == "B1_midpoint_bubble_prothero" && return ops_b1(c)
    (startswith(cid, "B3_query_density_") || startswith(cid, "B4_query_density_") || startswith(cid, "D6_c5_fisher_kpp_")) && return ops_trid(c)
    (cid == "C1_imex6_noncommuting_band_n256" || cid == "C2_imex6_noncommuting_band_n1024") && return ops_c12(c)
    cid == "C3_periodic_burgers_react_n256" && return ops_c3(c)
    c.kind == "pde_sparse_2d" && return ops_bruss(c)
    cid == "D7_adr_2d_mf_n4096" && return ops_d7(c)
    cid == "E1_robertson_dae" && return ops_e1(c)
    cid == "E2_akzo_nobel_dae" && return ops_e2(c)
    cid == "E3_transistor_amplifier_dae" && return ops_e3(c)
    cid == "E4_high_freq_oscillator_events" && return ops_e4(c)
    cid == "E5_grazing_double_root_events" && return ops_e5(c)
    error("Unsupported case_id: '$cid'")
end
