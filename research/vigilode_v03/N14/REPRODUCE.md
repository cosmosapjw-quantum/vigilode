# N14 연구 후보 재현

이 후보의 배포 식별자는 vigilode-frg-research-20261130-n14이고 envelope version은 0.3.0-frg-research.20261130.n14다. Cargo workspace version은 0.2.0 그대로다. 이 식별자는 새 solver release 또는 crates.io version이 아니다. Scientific release는 HOLD이며 기존 RC2를 유지한다.

## 요구 환경과 근거

Rust 1.94.1, Linux x86-64, Bash, Python 3.12+, C compiler/linker가 이미 설치되어 있어야 한다. Rust toolchain 및 native linker는 archive에 포함되지 않는다. 다른 platform/toolchain의 성공은 주장하지 않는다. source/에는 명시된 Git source subset과 N01–N13 evidence가 들어가며, vendor/에는 Cargo.lock으로 결합한 crate dependencies가 들어간다.

패키지 root의 SOURCE_IDENTITY.json과 SUPPORT_MATRIX.json을 읽는다. 내부 source/SSOT는 고정된 N13 종료 시점의 자료다. N14의 실제 package 검증과 전체 DAG 종료는 외부 연구 기록의 OFFLINE_AND_REPRODUCTION_RESULTS.json 및 DAG_CLOSEOUT.json에서 읽는다. 내부 문서가 선언한 테스트 inventory는 실행 결과를 대신하지 않는다. 동봉된 과거 RC2 문서의 owner-pending 문구도 해당 과거 시점의 기록이다.

## 신뢰한 manifest에서 시작

별도로 전달된 N14 RELEASE_MANIFEST.json의 archive SHA256과 실제 다운로드/복사한 archive를 비교한다. 패키지 내부 파일에 적힌 자체 digest만으로 authenticity를 판단하지 않는다. SHA256 identity는 수학적 정확성 증거와 별개다.

새 추출 디렉터리에서만 outer archive를 푼다. 절대경로, 상위 경로 이동, duplicate member, symbolic/hard links 및 nonregular member는 거절한다. 연구 저장소의 qualify_package.py가 이 검사를 수행한다. 추출 후에는 별도로 전달된 envelope_manifest_sha256을 다음 verifier에 넘긴다.

    python3 verify_candidate.py /absolute/path/to/extracted-envelope       --expected-manifest-sha256 TRUSTED_MANIFEST_SHA256

상수 TRUSTED_MANIFEST_SHA256은 외부 RELEASE_MANIFEST.json의 실제 64자리 값으로 대체한다. verifier는 mandatory review/support 파일, 전체 파일 coverage/bytes, source subset identity, Cargo.lock과 vendor checksum의 대응을 확인한다.

## 한 번의 fresh-target 검증

검증 결과 디렉터리와 target 디렉터리는 기존에 존재하지 않는 별도 경로를 사용한다. 패키지 안에 target이나 로그를 만들지 않는다.

    python3 run_offline.py /absolute/path/to/extracted-envelope       --expected-manifest-sha256 TRUSTED_MANIFEST_SHA256       --output /absolute/path/to/new-evidence-directory       --target /absolute/path/to/new-unique-target

실행기는 단일 fresh-target episode에서 quickstart 하나와 TEST_INVENTORY.json의 18개 integration test binaries를 명시적으로 컴파일·실행한다. 기존 scoped tests 19개와 신규 FRG tests 89개, 합계 108개가 선언된 inventory다. 이 수는 libtest tests의 수이며, frg_inner_budget 한 test가 실행하는 별도의 108개 adaptive pilot configuration 수와 다른 계수다. Pilot JSON에 대해 등록 조합의 정확한 coverage, final time=1, completed outcome, failure 부재 및 attempts accounting을 추가로 검사한다.

Cargo는 source/tools/cargo-offline.sh를 통해 --frozen, --profile measurement, -j 2로 실행한다. wrapper는 호출마다 mktemp로 Cargo home을 새로 만들고 vendor source replacement와 net.offline=true를 설정한다. stderr shell trace에 실제 임시 Cargo home 생성·삭제 경로가 기록된다. 첫 native library 4개와 신규 선언 target의 compiler artifacts는 fresh=false여야 하며, artifact source 경로는 동일한 추출 source 아래여야 한다. 이후 호출은 이 동일 source의 target만 재사용한다. 다른 worktree와 target을 공유하지 않는다.

quickstart의 실제 marker는 SCOPED_ENDPOINT_QUICKSTART_OK다. 실행 결과는 EXECUTION.json, COMPILER_ARTIFACTS.json, INPUT_HASHES_BEFORE.json/AFTER.json 및 raw 로그에 저장된다. Source/vendor/envelope bytes는 실행 전후 같아야 한다. 전체 workspace suite, 모든 feature, 이전 노드의 모든 Python oracle, platform matrix를 실행하는 명령은 아니다.

수동으로 같은 범위의 기본 명령을 확인할 때는 다음 형식을 사용한다.

    cd source
    bash tools/cargo-offline.sh --vendor-dir /absolute/path/to/vendor       test --frozen --profile measurement -j 2 -p vigilode       --test scoped_release_qualification --test release_endpoint_contracts       --test release_mol_contracts --test low_rank_endpoint_contracts       --test release_sparse_jvp_failure --test release_time_aware       --test frg_representation_bridge -- --test-threads=1 --nocapture

나머지 정확한 core/integrators 목록은 TEST_INVENTORY.json에 있다. 자동 실행기는 해당 목록 전체를 실행하고 counts를 검사한다.

## Archive 재생성 및 negative fixtures

현재 연구 저장소에서 package_candidate.py에 --repo, --source-commit, --vendor, --overlay, --output을 지정한다. Source commit은 SOURCE_IDENTITY.json의 고정 commit이다. Overlay는 이 문서와 동일한 frozen root 문서 및 실행기 bytes를 사용한다. Builder는 source local bytes와 Git object를 대조하고, 정렬된 경로·uid/gid/mtime=0·mode=0644·gzip filename 빈 값/mtime=0으로 archive를 만든다. 서로 다른 두 새 output 경로에서 생성한 결과의 SHA256이 같아야 한다.

qualify_package.py는 archive 2회 생성, bytes 비교, 안전한 추출, 정상 검증, missing review/manifest mutation/vendor payload mutation의 negative fixtures 3개를 수행한다. 변조는 실험용 새 추출본에만 적용하고 각 경우 원 bytes를 복구한다. 각 거부의 실제 exit code와 diagnostic을 기록하며 마지막 원상 복구 검증도 기록한다.

## 실패 보고와 rollback

실패하면 raw stdout/stderr, exit code, archive/manifest/source/lock identity, toolchain, target freshness 및 actual command를 보존한다. 같은 실패를 결과 없이 반복하거나 threshold를 바꾸지 않는다. Source integrity, runtime/environment, implementation/test, scientific scope 문제를 구분한다. 수정한 candidate는 별도 identity를 갖게 하며 기존 RC2의 archive/tag를 덮어쓰지 않는다.

N14는 새 solver release 게시, main merge, crates.io publish, RC2 retag를 실행하지 않는다. 이후 배포를 검토할 때도 먼저 scientific HOLD 이유를 해결하거나 명시적으로 연구 snapshot의 배포 범위를 결정해야 한다. 이 DAG의 next_node는 최종 closeout에서 null이며 자동 후속 연구는 없다.
