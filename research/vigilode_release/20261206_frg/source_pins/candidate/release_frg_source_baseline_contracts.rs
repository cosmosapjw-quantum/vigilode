//! Optional source-identity guard for the selected release-preparation input.
//! This does not replace either legacy sentinel or establish semantic equivalence.
//! Source epoch: 472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a

use sha2::{Digest, Sha256};

#[test]
fn selected_release_source_baseline_is_byte_identical() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap().parent().unwrap();
    let pinned = [
        (
            "crates/rodas5p-integrators/src/sequential.rs",
            "3fb7a08a5cd02ce404aebbf8a598252c5f3e034e69a4f265e48a91e25c08ffcf",
        ),
        (
            "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs",
            "b101324fa97571a2fedcadb57368177dd5486bbfea1cb164c92e03c759ed91b7",
        ),
        (
            "crates/rodas5p-integrators/src/collective_rodas5p.rs",
            "9e84ec5cd53496c2951a91c418b76069384fbfb48d0e3bc5a94fcb5d0aadd7b3",
        ),
        (
            "crates/rodas5p-integrators/src/candidates.rs",
            "d54dea3159cdf8a34d61e920e838152d1ec2074b29fcb5835f829841fbb6562b",
        ),
        (
            "crates/rodas5p-integrators/src/problem.rs",
            "339fc0387ea9540d8e34598153c4cd5473e5bff74332d0cd28e60d93adec23a5",
        ),
        (
            "crates/rodas5p-integrators/src/parallel.rs",
            "b1216fcb5a5352a0f51422d089caa9343cda1d13fefbf94146b1b171b8431d92",
        ),
        (
            "crates/rodas5p-integrators/src/adaptive.rs",
            "ce14696acdc134a45a250b5e4c83806c20914502e71940d044513f4a430eb9e4",
        ),
        (
            "crates/rodas5p-integrators/src/integrate.rs",
            "522c1bebae62bf979ea39f478d6b8b72716672ecb8c583b0ef64fdd24f347a00",
        ),
        (
            "crates/rodas5p-integrators/tests/unified_candidate_contracts.rs",
            "4229c08c483ce777c61772e8af0319c2e56d7b1c7d48db91720ac3c001f0d277",
        ),
        (
            "crates/rodas5p-core/src/coefficients.rs",
            "fe6417d0e696a836e91d2058dc015d0bcb4e0b6af3f58f648694be1de0d90f73",
        ),
        (
            "crates/rodas5p-core/src/norms.rs",
            "0449f885b8f7d157b0cf7c062cf367cb8dbaa1d0a94d59663d513b2fef834209",
        ),
        (
            "crates/rodas5p-core/src/work.rs",
            "8e45d23ac8d07bf2d7fa857a94e57453807c6832711363b627c8376ea0f899f0",
        ),
        (
            "crates/rodas5p-integrators/src/ptsw2b.rs",
            "49fcccf7ac9670717640a7479aa96fa1a072b5c79cf92c981f852319c9578202",
        ),
        (
            "crates/rodas5p-integrators/tests/ptsw2b_contracts.rs",
            "a1d6dc6d8e604dfab0444c85bea557a74232548a51b46ac9dd0211a6a8f0188e",
        ),
        (
            "crates/rodas5p-integrators/src/lib.rs",
            "cf722a1d8b3b8c70e50e84063c4d8590d2e194c15d7580476fc54e8a68e2c34f",
        ),
        (
            "crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs",
            "d4205e029680c4cb8a9b68a2b3339f36299463e750363a0d7183b4af8a7f1c46",
        ),
    ];
    for (path, expected) in pinned {
        let bytes = std::fs::read(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let got: String = Sha256::digest(&bytes)
            .iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(got, expected, "selected release source changed: {path}");
    }
}
