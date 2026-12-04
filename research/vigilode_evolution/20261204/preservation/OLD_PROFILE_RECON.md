# Old profile worktree preservation reconnaissance

Observed 2026-12-04T05:26:30.874326+00:00. This is a read-only inventory, not cleanup authorization or a completed backup.

- Worktree: `/home/cosmosapjw/worktrees/vigilode-profile-policy-20261204`.
- Branch: `research/vigilode-profile-policy-20261204`. HEAD `a890b8c9f7f68765897f9856f6bcdceb74cb943e`; tree `11c753d47dc49f113c38008b9d0fab6223e57617`.
- Tracked/untracked status was clean before and after inspection. Fresh origin exact-branch lookup and local upstream tracking ref match HEAD.
- Git-ignored files: 1370. The complete inventory records 1647 entries, including 1370 regular files and 277 directories.
- Target: 1368 regular files, 712348393 logical bytes; content classes {'other': 1168, 'ELF': 64, 'ar_archive': 136}. Outside target: two ignored Python cache files.
- All hashed entries were stable during individual reads: True. No archive or deletion was performed.
- Prior implementation/evidence manifest matches 2 current regular files; 1368 regular files (696668278 bytes) are not covered by that manifest. Prior `OLD_DENSE_TARGET` is for the removed dense-repair worktree, not this profile worktree.
- Own-UID process snapshot observed 405 processes; old-path matches 0; access/race errors {'PermissionError': 170}. No command line or environment was read. This is a permission- and race-limited observation.

## Backup requirement before later authorized cleanup

Preserve and verify all current ignored artifacts: the complete target directory plus both Python cache files listed in `OLD_PROFILE_RECON.json`. Keep the branch and existing published history. The parent should recheck HEAD, status, ignored-member hashes, and active usage immediately before cleanup, then verify archive bytes and every member against this inventory (or a refreshed inventory if anything changes). The old worktree must not be removed on the strength of clean Git status alone. The existing incremental bundle also requires prerequisite commit `7479a6bad6d955fb45771c63af064d355b43da1d`; it is not a standalone full-history bundle.

Machine-readable summary: `OLD_PROFILE_RECON.json`. Complete per-file SHA256, sizes, mode, inode/hardlink identity, symlink destinations if any, and read stability: `OLD_PROFILE_IGNORED_INVENTORY.json`.
