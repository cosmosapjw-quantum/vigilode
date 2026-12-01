// Compiles against the RC2 source and is expected to fail against R2 if the two public items changed shape.
use vigilode::{MethodOutputGrid, MethodParams};
fn grid_name(g: MethodOutputGrid) -> &'static str {
    match g {
        MethodOutputGrid::Endpoints => "endpoints",
        MethodOutputGrid::AcceptedSteps => "accepted",
        MethodOutputGrid::AcceptedStepsWithoutInitial => "accepted-without-initial",
    }
}
fn main() {
    let p = MethodParams { peer: None, lawson_flow: None };
    let _ = (p.peer.is_none(), p.lawson_flow.is_none(), grid_name(MethodOutputGrid::Endpoints));
}
