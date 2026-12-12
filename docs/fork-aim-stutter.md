# Fork aiming-stutter integration

Based on upstream `f6e2b6cf5bf205d4faff399dcabe99beae51ea46` and fork V1 `a25f70de7d4d85749f12c6a44ce18d30143e8d4c`.

The default `LARP_FORK_REFILL=1` preserves V1 bounded upload heap/arena refill; upstream heap OOM retry and unrelated upstream fixes remain in place. The original refill module is unchanged. Heap retention and mip read pooling default off in fork mode; explicit environment settings can enable either for testing. Mip allocation remains outside the registry lock. Upstream asynchronous residency remains enabled by default and can be tested independently with `LARP_ASYNC_RESIDENT=0`.

Set `LARP_FORK_REFILL=0` before launching to select the upstream refill behavior and original upstream defaults. Restart between profiles because flags are cached. Do not set other performance overrides when comparing default profiles.

Validation pending: Windows release build, unit tests, and matched cold/warm aiming and gunfight frametime captures. This integration is not a validated release.
