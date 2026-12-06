//! Reachability binder for shared `vigilode-bench` modules included via `#[path]`
//! into release-gate examples. Never executed at runtime; referenced only by
//! function-pointer value from `main()` so `crates/vigilode-bench/src/**` remains
//! byte-identical without dead-code diagnostics.

use super::counters;
use super::metrics;
use super::model::{Kind, Model};
use super::pde_models::{AllenCahn2D, Burgers2D, GrayScott2D, SineGordon2D, SphericalDiffusion2D};
use super::spatial_grid::{
    BoundaryCondition, GridTopology, MovingMesh1D, SpatialGridSpec, SpatialStepViews,
    SpatialWorkspace,
};

pub(crate) fn _bind_shared_bench_surface() {
    let _ = counters::measured();

    let _ = metrics::max_wrms_prefix(&[], &[], &[], 1.0);
    let _ = metrics::median(&[0.0]);
    let _ = metrics::interpolate_log(&[(1.0, 1.0)], 1.0);

    if let Ok(m) = Model::new(Kind::LinearExact, 2) {
        let y = [1.0, 0.0];
        let mut out = [0.0; 16];
        let (ml, mu) = m.band();
        let _ = m.exact(0.0);
        m.jac_dense_row_major(0.0, &y, &mut out);
        m.jac_dense_col_major(0.0, &y, 2, &mut out);
        m.jac_band_col_major(0.0, &y, ml, mu, ml + mu + 1, &mut out);
        m.jac_band_row_major(0.0, &y, ml, mu, &mut out);
        m.jvp(0.0, &y, &y, &mut out);
    }

    let ac = AllenCahn2D::with_boundary(2, 2, BoundaryCondition::Periodic);
    let _ = ac.grid_spec();

    let burgers = Burgers2D::standard(2, 2, 0.01);
    let _ = (burgers.boundary, burgers.grid_spec());

    let gs = GrayScott2D::standard(2, 2);
    let _ = gs.grid_spec();

    let sg = SineGordon2D::with_boundary(2, 2, 1.0, BoundaryCondition::NeumannZero);
    let sg_y = [0.0; 8];
    let _ = (sg.grid_spec(), sg.total_energy(&sg_y));

    let sph = SphericalDiffusion2D::standard(2, 2);
    let sph_y = [0.0; 4];
    let _ = (sph.grid_spec(), sph.total_mass(&sph_y));

    let spec_1d = SpatialGridSpec::line_1d(4, (0.0, 1.0), 1, BoundaryCondition::DirichletZero);
    let spec_2d = SpatialGridSpec::rect_2d(
        2,
        2,
        (0.0, 1.0),
        (0.0, 1.0),
        1,
        BoundaryCondition::NeumannZero,
    );
    let spec_3d = SpatialGridSpec::box_3d(
        2,
        2,
        2,
        (0.0, 1.0),
        (0.0, 1.0),
        (0.0, 1.0),
        1,
        BoundaryCondition::Periodic,
    );
    let spec_s2 = SpatialGridSpec {
        topology: GridTopology::Sphere2D { nq: 2, nmu: 2 },
        fields_per_node: 1,
        boundary: BoundaryCondition::Periodic,
    };
    let spec_s3 = SpatialGridSpec {
        topology: GridTopology::Sphere3D {
            nq: 2,
            nmu: 2,
            nphi: 2,
        },
        fields_per_node: 1,
        boundary: BoundaryCondition::Periodic,
    };
    for spec in [&spec_1d, &spec_2d, &spec_3d, &spec_s2, &spec_s3] {
        let _ = (
            spec.topology,
            spec.fields_per_node,
            spec.boundary,
            spec.total_nodes(),
            spec.total_dofs(),
            spec.step_sizes(),
            spec.bandwidth(),
            spec.lu_pitch(),
            spec.jac_band_width(),
        );
    }

    let mut ws = SpatialWorkspace::new(&spec_1d, 2, 2);
    let _ = (
        ws.n,
        ws.stages,
        ws.jac_width,
        ws.lu_pitch,
        ws.krylov_m,
        ws.memory_bytes(),
        ws.y().len(),
    );
    let _ = ws.y_mut().len();
    let _ = ws.dy_mut().len();
    let _ = ws.stage_mut(0).len();
    let _ = ws.jac_band_mut().len();
    let _ = ws.lu_band_mut().len();
    let _ = ws.krylov_basis_mut(0).len();
    let _ = ws.scratch_mut(0).len();
    let (wy, wdy, ws0) = ws.split_step_views(0);
    let _ = (wy.len(), wdy.len(), ws0.len());
    let views: SpatialStepViews<'_> = ws.split_all_views(0, 0);
    let _ = (
        views.y.len(),
        views.dy.len(),
        views.stage.len(),
        views.jac_band.len(),
        views.lu_band.len(),
        views.krylov.len(),
    );

    let mesh = MovingMesh1D::new(4, 1.0, 1.0);
    let u = [0.0; 4];
    let x = [0.0, 0.25, 0.75, 1.0];
    let mut m_buf = [0.0; 4];
    let mut xdot = [0.0; 4];
    mesh.compute_monitors(&u, &x, &mut m_buf);
    mesh.mesh_velocities(&x, &m_buf, &mut xdot);
}
