# Reproduce N11
From this payload's exact source tree with the same Rust 1.94.1 toolchain and offline vendor documented in execution records:
- python3 research/vigilode_v03/N11/run_core_gain.py core_reproduction
- python3 research/vigilode_v03/N11/run_budget_final.py attempt_reproduction
- python3 research/vigilode_v03/N11/audit_pilot.py (audits archived attempt02 stdout, writes derived evidence; preserve original before rerun)
The recorded runs used --frozen measurement profile, single test thread, 512 MiB runtime cap. To audit a new run change a copy of the audit script's path and retain its identity. No N13 timing campaign. Initial attempt01 sources/logs are preserved; do not treat them as final source identity.
