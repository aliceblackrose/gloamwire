# Engineering improvement ledger

## Baseline and acceptance gates

- Base: `main` at `86633878229c4cbfaedfe2c5c524186f7bd683f9`. Its complete validation status has not been established in this session; it is the comparison baseline, not a certified known-good baseline.
- Work is isolated in draft PR #49. No changes have been merged.
- Prioritize correctness, soundness, security and resource bounds over optimization. Preserve public API compatibility and specialized hot paths. Require technically justified changes, targeted regression tests, the existing feature matrix and release-mode measurement where relevant.
- Local environment: Cargo and rustc are unavailable, and GitHub DNS resolution fails. GitHub Actions provides remote validation. Do not mark unverified changes accepted.
- No runtime benchmarks or allocator measurements have been performed. Source-level reductions are not measured performance results.

## Iterations

| Commit | Problem and root cause | Solution and components | Verification and trade-offs |
| --- | --- | --- | --- |
| `b66a43e` | REST encoder allocated temporary strings; plain Gateway decoding copied input; complete zlib input was buffered; guild metadata updates cloned six retained collections. | Append escaped bytes into the destination; use borrowed Cow for plain input; bypass buffering for complete zlib input; transfer guild collection ownership. Files: http/encoding.rs, gateway/compression.rs, cache.rs. | Regression tests added. Original CI formatting and dependency audit passed; feature matrix was still running at last inspection. Compressed output and normalized cache duplicates remain allocated. Timing and peak-memory benefits unmeasured. |
| `b7075b2` | Normal Gateway retry duration used the oldest event even when more than one event had to expire. | Index the last required expiry in gateway/rate_limit.rs. O(1) lookup, unchanged admission rules. | Regression test added for a full 120-event window. CI pending/unverified. No measured reduction in retries or wakeups. |
| `e7d5e16` | Queue estimates ignored spare JSON array capacity and voice mode string capacity. | Charge retained capacity using saturating arithmetic in queue_budget.rs and voice/protocol.rs. | Two regression tests added. CI pending/unverified. Accounting remains approximate; conservative charges may reject events sooner under pressure. |

## Next actionable work

1. Inspect CI for the latest PR head, resolve diagnostics without suppressing tests, and establish a validated baseline.
2. Benchmark release-mode query encoding, uncompressed/zlib decoding, and large-guild metadata updates against the base. Measure allocations and peak memory in addition to elapsed time.
3. Inspect REST JSON retry body duplication. A reference-counted byte buffer may be appropriate, but dependency/API compatibility and retained allocations must be evaluated before implementation.
4. Inspect cache channel/thread removal and bulk message deletion for avoidable repeated scans; preserve ordering, normalized indexes and deletion semantics.
5. Reassess queue accounting for map backing storage, event metadata and in-flight ownership. Avoid claiming an exact byte limit from estimated charges.

No rejected optimization approaches have been recorded. The implementation queue is not exhausted; validation and representative measurement are outstanding.
