# `VIGILODE-AUTOSIM-EVOLUTION-v1.0` 개발 연구 DAG (`AS00–AS44`)

본 DAG는 공식 `20261213/20261214` 프로덕션 원장(`P21 HALT/MAJOR`)을 전혀 변경하지 않는 **독립 개발 연구 전용(side research) 유한 DAG**입니다.

```mermaid
flowchart TD
    AS00["AS00 정본/거버넌스/OQ-6 고정"] --> AS01["AS01 환경·AutoSim 0.1.2 상태 기록"]
    AS01 --> AS02["AS02 398+ Rust 소스·M01..M26 감사"]
    AS01 --> AS03["AS03 24축 DSL·정규화·15 변이 연산자"]
    AS02 --> AS04["AS04 SQLite WAL 원장·재개·음성 대조 10종"]
    AS03 --> AS04
    AS04 --> AS05["AS05 11개 CLI·단위 테스트 9/9"]
    AS05 --> AS06["AS06 Double-bwrap Native AutoSim 0.1.2"]
    AS05 --> AS10["AS10 F01..F07 Opt-in Rust 구현 및 계약 테스트 5/5"]
    AS10 --> AS11["AS11 비계측 measurement 빌드 및 CountingAlloc"]
    AS06 --> AS20["AS20 Native AutoSim Numerical/Closure/Discovery 실행"]
    AS11 --> AS20
    AS11 --> AS21["AS21 Level 0-6 샤딩 공간 계수 (2.961B 합집합)"]
    AS11 --> AS22["AS22 4,096건 정확 유리수 대수·A/L 안정성 스크리닝"]
    AS21 --> AS23["AS23 G0..G8 다세대 진화 (1,040 고유 후보·5스위트 계층 Pareto)"]
    AS22 --> AS23
    AS23 --> AS30["AS30 요인 제거 I_AB 및 2x2 평가기 공진화"]
    AS23 --> AS31["AS31 Williams 12-블록 쌍대 벤치마크 (CPU 8 + CPU 9)"]
    AS31 --> AS40["AS40 독립 클린 리빌드 비트 동등성 검증"]
    AS40 --> AS41["AS41 전체 회귀·120/120 Epoch v3 pin·solve.rs 0 diff"]
    AS41 --> AS42["AS42 32종 정본 산출물·check.sh·replay·verify"]
    AS42 --> AS43["AS43 독립 읽기 전용 감사 (research subagent)"]
    AS43 --> AS44["AS44 latest.zip 클린룸 복원·Push·Remote Readback·정리"]
```

## R1–R10 / C1–C10 대응표
- **R1–R3**: `AS00–AS02` + `THEORY_KO.md` (50자리 Decimal 독립 오라클, `E_H0`/`L_H0` 비가환 반례, `F01` 잔차 바닥 원인 분석)
- **R4–R6**: `AS03` + `AS22` (`Kutta38-RosW43L` 정확 이진유리수 유도, `J_aa` index-1 DAE 사영 차수 정리, `E_EQ_01/02` 동치 규칙)
- **R7–R10**: `AS04`, `AS22`, `AS30` (`4,096`건 정확 스크리닝, `10/10` 음성 대조, `I_AB` 상호작용, `2×2` 공진화)
- **C1–C5**: `AS05–AS11`, `AS20` (`autosim_evolution.rs` opt-in 구현, `CountingAlloc` `0 req / 0 B`, double-`bwrap` native AutoSim)
- **C6–C8**: `AS23`, `AS30`, `AS31`, `AS40`, `AS41` (`1,040` 고유 후보, Williams 12-블록 CPU 8/9, `AS40` 클린 리빌드, 전체 회귀)
- **C9–C10**: `AS42`, `AS43`, `AS44` (32종 패킷, 독립 감사, `latest.zip` 클린룸 복원, 원격 readback, 정리)
