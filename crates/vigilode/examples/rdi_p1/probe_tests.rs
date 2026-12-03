mod probe;
use probe::*;
fn act(q: Action, v: &[f64], out: &mut [f64]) -> Result<()> {
    // A=[[-2,1],[0,-3]], B=[[0,-1],[2,0]], [A,B]=[[2,-1],[-2,-2]]
    let m = if matches!(q, Action::F | Action::Jf) {
        [[-2., 1.], [0., -3.]]
    } else {
        [[0., -1.], [2., 0.]]
    };
    for i in 0..2 {
        out[i] = m[i][0] * v[0] + m[i][1] * v[1];
    }
    Ok(())
}
fn d() -> Decl {
    Decl {
        owner: 7,
        epoch: 3,
        n: 2,
        fixed_linear: true,
        jvp: true,
    }
}
#[test]
fn signed_commutator_and_charge() {
    let s = Snapshot {
        owner: 7,
        epoch: 3,
        t: 0.,
        y: &[1., 2.],
        h: 0.25,
    };
    let mut calls = [0; 4];
    let r = probe(d(), &s, &[vec![1., 0.]], |q, v, o| {
        calls[q as usize] += 1;
        act(q, v, o)
    })
    .unwrap();
    // AB-BA = [[2,1],[-2,-2]]? compute AB=[2,2;-6,0], BA=[0,3;-4,2].
    assert_eq!(r.directions[0].comm, vec![2., -2.]);
    assert!((r.directions[0].c - 2f64.sqrt() / 8.).abs() < 1e-14);
    assert_eq!(calls, [1, 1, 2, 2]);
}
#[test]
fn scale_invariance() {
    let s = Snapshot {
        owner: 7,
        epoch: 3,
        t: 0.,
        y: &[1., 2.],
        h: 0.25,
    };
    let r = probe(d(), &s, &[vec![1e-300, 0.], vec![1e300, 0.]], act).unwrap();
    assert_eq!(r.directions[0].comm, r.directions[1].comm);
    assert_eq!(r.directions[0].c, r.directions[1].c);
}
#[test]
fn rejects_unsupported_or_stale_without_callbacks() {
    let s = Snapshot {
        owner: 7,
        epoch: 3,
        t: 0.,
        y: &[1., 2.],
        h: 0.25,
    };
    for bad in [
        Decl { epoch: 2, ..d() },
        Decl { owner: 8, ..d() },
        Decl { n: 1, ..d() },
        Decl { jvp: false, ..d() },
        Decl {
            fixed_linear: false,
            ..d()
        },
    ] {
        assert!(
            probe(bad, &s, &[vec![1., 0.]], |_, _, _| panic!(
                "must refuse before calls"
            ))
            .is_err()
        );
    }
    assert!(probe(d(), &s, &[vec![0., 0.]], |_, _, _| panic!("zero direction")).is_err());
    assert!(probe(d(), &s, &[vec![1.]], |_, _, _| panic!("bad dimension")).is_err());
    assert!(
        probe(d(), &s, &[vec![1., 0.]], |_, _, o| {
            o.fill(f64::NAN);
            Ok(())
        })
        .is_err()
    );
}
#[test]
fn commuting_cancellation() {
    let s = Snapshot {
        owner: 7,
        epoch: 3,
        t: 0.,
        y: &[1., 2.],
        h: 0.25,
    };
    let r = probe(d(), &s, &[vec![1., 1.]], |q, v, o| {
        for (dst, x) in o.iter_mut().zip(v) {
            *dst = match q {
                Action::F => 100. * x,
                Action::G => -100. * x,
                Action::Jf => 100. * x,
                Action::Jg => -100. * x,
            };
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(r.balance, Some(0.));
    assert_eq!(r.directions[0].c, 0.);
    assert!((r.forcing - 50.).abs() < 1e-13);
}
