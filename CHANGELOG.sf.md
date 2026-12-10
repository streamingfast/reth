# Changelog

All notable changes to the StreamingFast Firehose fork of reth are documented here.

This changelog covers Firehose-specific changes only. For upstream reth changes, see the
[official reth releases](https://github.com/paradigmxyz/reth/releases).

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

## op-reth-v2.12.0-fh3.1

### Changed

- Merged ethereum-optimism/reth `op-v2.8.1-1`, the reth pin of op-reth v2.12.0: a syncing node no
  longer penalizes peers for empty header or body responses and prefers peers whose last response
  was fine. Block execution and the Firehose output are unchanged.

## op-reth-v2.11.0-fh3.1-1

### Fixed

- `FirehoseWrappedExecutor` traces a transaction applied without the EVM (OP Stack post-exec `0x7D`
  transaction, flagged by the new `PreTxAdjust::is_non_evm_tx`) with a zero-gas root call, so the
  tracer keeps its receipt and status, and skips the post-tx balance changes and chain extras that
  read the previous transaction's EVM context.
- The sender's `GasRefund` balance change can include a chain-specific refund that is not priced per
  gas: the new `PostTxExtras::extra_sender_refund` hook (default zero) feeds the new
  `extra_sender_refund` argument of `process_post_tx_balance_changes`. OP Stack uses it for the
  operator fee of the unused gas.

## op-reth-v2.11.0-fh3.1

### Changed

- Merged ethereum-optimism/reth `op-v2.8.1-0` (reth v2.8.1 plus OP commits), the reth pin of
  op-reth v2.11.0. The previous pin was `op-v2.7.0-2` (reth v2.7.0). alloy-evm stays at 0.39 on
  `streamingfast/evm` `v0.39.0-sf` and `firehose-tracer` on 5.5.1.
- The Firehose engine path never commits prewarmed transaction results (`--engine.prewarm-reuse`,
  new in reth v2.8): every transaction of a traced block is executed through the tracer.
- The `reth` binary launches with upstream's selectable backfill (staged pipeline, or snap sync
  with `--snap.v2`). Snap sync downloads state without executing blocks, so it produces no
  Firehose blocks for the range it skips.
- Carries the staged-sync finality fix of `op-reth-v2.9.0-fh3.1-1`
  ([streamingfast/reth#112](https://github.com/streamingfast/reth/pull/112)): the Execution stage
  advertises the node's real finalized head instead of marking every replayed block as final.

## op-reth-v2.10.0-fh3.1

### Changed

- Merged ethereum-optimism/reth `op-v2.7.0-2`, the reth pin of op-reth v2.10.0. The previous pin
  was `op-v2.7.0-0`. It adds RPC work limits (`eth_getProof` and `eth_getMultiProof` key caps,
  bounded `eth_callMany`, `trace_callMany`, `debug_traceCallMany` and `eth_callBundle`), the
  `--txpool.enforce-tracked-nonce` flag, and execution cache and static file fixes. No Firehose
  code changed.

## op-reth-v2.9.0-fh3.1-1

### Fixed

- Stop the staged-sync (pipeline) path from advertising every replayed block as final. It stamped
  each block with its own number as the finalized block, but the pipeline also replays unsafe
  blocks (on OP Stack it backfills to the unsafe head, and on L1 it does so when the consensus
  client reports no finalized block), so Firehose LIB could run past real finality. The Execution
  stage now reads the node's finalized head and each block advertises it, or itself when the
  finalized head is at or above it, and nothing when the node has no finalized head. Ported from
  [streamingfast/reth#110](https://github.com/streamingfast/reth/pull/110).

## op-reth-v2.9.0-fh3.1

### Changed

- Merged ethereum-optimism/reth `op-v2.7.0-0` (reth v2.7.0 plus OP commits), the reth pin of
  op-reth v2.9.0. The previous pin was `op-v2.6.0-2` (reth v2.6.0). revm moves to 43.0.3;
  alloy-evm stays at 0.39 and the `alloy-evm` patch stays on `streamingfast/evm` `v0.39.0-sf`,
  now pinned by commit. The Firehose engine path follows upstream's new `EvmStateProvider`
  bound; the traced block is still printed only after post-execution validation passes.
- RPC replays (`debug_trace*`, `trace_*`) now run through the chain's block executor upstream.
  They build it with `executor_for_block`, which the Firehose tracer does not hook, so they never
  print Firehose blocks.

### Fixed

- Optimism post-exec transactions (type `0x7d`, activated by the OP Stack Lagoon upgrade) are
  traced as `TRX_TYPE_OPTIMISM_POST_EXEC` instead of stopping the node. `firehose-tracer` moves
  to 5.5.1.

## op-reth-v2.8.1-fh3.1

### Changed

- Merged ethereum-optimism/reth `op-v2.6.0-2` (reth v2.6.0 plus 17 OP commits), the reth pin of
  op-reth v2.8.1. The previous pin was ethereum-optimism/reth `0fbe4285`, based on reth v2.5.2.
  revm moves to 43 and alloy-evm to 0.39. No Firehose code changed.
- The `alloy-evm` patch moves to `streamingfast/evm` `v0.39.0-sf`, so block traces keep their
  `systemCalls`.

## op-reth-v2.6.1-fh3.1

### Changed

- `reth` no longer installs a Firehose execution extension (ExEx). It only emitted `FIRE INIT`
  and the genesis block; blocks are traced by the engine. Both are now emitted at startup before
  the consensus engine exists, so no block can be traced ahead of `FIRE INIT`, and the node
  stops writing the ExEx write-ahead log.
- Merged ethereum-optimism/reth `0fbe4285` (reth v2.5.2 plus two commits), the reth pin of op-reth
  v2.6.1. The previous pin was op-rs/reth `aef8d3ef`, based on reth v2.4.0.
- The `alloy-evm` patch moves to `streamingfast/evm` `v0.38.0-sf` (revm 42), so block traces keep
  their `systemCalls`.
- Firehose code changes take the previous code hash and code from the `CodeChange` journal entry,
  which revm 42 now records, instead of assuming empty code. A contract creation starts from empty
  code, so its code change is reported as before.

### Removed

- `reth_firehose::run_exex` and `reth_firehose::emit_genesis_block_if_empty`. Call
  `reth_firehose::init_blockchain(&provider)` from the node builder's `on_component_initialized`
  hook instead. `reth-firehose` no longer depends on `reth-exex`.

## op-reth-v2.4.2-fh3.1-3

### Changed

- Firehose `Call.keccak_preimages` now keeps only the preimages that explain a storage slot written by the transaction: the hash is the storage key, the storage key is the hash plus a small offset (a struct field or array position), or the hash appears inside another kept preimage (up to 16 levels). Preimages of hashes that never lead to a written storage slot, and preimages over 256 bytes, are no longer recorded (see streamingfast/reth#57).
- Firehose limits the call input and return data a transaction records: past 50 MiB of internal call input or 25 MiB of return data, later calls keep only the 4-byte selector of their input and no return data, and set `Call.input_truncated` / `Call.return_data_truncated`. The root call is never cut, and a block that would still encode to more than 1 GiB has both limits halved until it fits (see streamingfast/reth#57).

## op-reth-v2.4.2-fh3.1-2

### Fixed

- Stop advertising a finalized block that is not an ancestor of the block being emitted. Every
  `FIRE BLOCK` line carried the node's finalized head as of the moment the block executed, so a
  block from a side branch was published with a LIB number naming the canonical chain's block at
  that height; the consumer marked its own block at that height irreversible and then saw the
  reorg replace it. The advertised block is now the node's finalized head when that head is on
  the emitted block's own chain, the fork point where its branch left the canonical chain
  otherwise, and genesis when the branch cannot be tied to the canonical chain at all. Seen on
  BSC mainnet at block 120653740, where a four-block side branch was published with LIB
  120653741 — one of those blocks naming a height above its own number.

## v2.3.0-fh-7

### Fixed

- Include the SELFDESTRUCT refund when resolving an account's post-transaction balance. On the truly-destroyed path (EIP-6780: contract created in the same transaction, or pre-Cancun) revm credits the beneficiary in place and records the move only inside its `AccountDestroyed` journal entry — no `BalanceTransfer` is pushed — so the journal walk backing the `RewardTransactionFee` and `GasRefund` events missed it. A coinbase or sender that received a suicide refund then reported an `old_balance` contradicting the `SuicideRefund` event emitted moments earlier. First seen on Ethereum mainnet block 25690108.

## v2.3.0-fh-6

### Fixed

- Emit the value-transfer balance changes when a transaction sends value to a precompile and then fails (e.g. the precompile runs out of gas). The transfer creates a revm `BalanceTransfer` journal entry that is normally read in `call_end`, but a reverted no-step callee has that entry truncated by the checkpoint rollback before the journal walk runs, so both balance changes were dropped. They are now captured at call-enter and re-emitted synthetically on revert, matching geth (which records the transfer that happened before the revert). Aborts that occur *before* the transfer (`OutOfFunds` / `CallTooDeep`) correctly emit nothing.

## v2.3.0-fh-5

### Fixed

- Fix a call/receipt log-count mismatch panic (`assign_ordinal_and_index_to_receipt_logs`: "N call logs but N+1 receipt logs") when a native-precompile log (e.g. a B-20 token event) is emitted at a journal index just freed by a reverted opcode `LOG`. The opcode log advanced the `gather_precompile_logs` watermark via `log_full`; revm truncated it on revert but left the watermark stale-high, so the precompile log was skipped as already-emitted. `gather_precompile_logs` now re-clamps the watermark to the live journal log count, mirroring `gather_precompile_storage_changes`. First seen on Base mainnet block 48387796 (a Uniswap V4 revert-based quote hiding a B-20 log).

## v2.3.0-fh-4

### Added

- Add StreamingFast Docker image build, push and release CI (`Dockerfile.sf`, `.github/workflows/sf-release.yml`). Pushing the `firehose/*` branch or a `*-fh*` tag builds the Firehose-instrumented `reth` and publishes it to `ghcr.io/streamingfast/reth`; tag builds use the `maxperf` profile and attach a `reth_linux_amd64` release asset. The runtime image bundles `fireeth`, which drives `reth` as its reader node.

## v2.3.0-fh-3

### Fixed

- Add a gas-bound cap on `step_keccak256` to prevent an out-of-memory panic for operations that would out-of-gas anyway.

## v2.3.0-fh-2

### Added

- Expose the post-tx balance resolver so chains can supply post-tx balance extras.

## v2.3.0-fh-1

### Added

- Capture native-precompile state changes in the Firehose tracer.

### Changed

- Drive the precompile test through the real `call` / `call_end` hooks.

## v2.3.0-fh

Rebase the Firehose fork onto upstream reth v2.3.0, keeping Firehose tracing intact.

## v2.2.0-fh

First Firehose-instrumented release on top of upstream reth v2.2.0.

### Added

- Add flashblocks support to `reth-firehose`: `start_flashblock_local` and `mark_flashblock` methods on `FirehoseBlockTracer` allow partial block ("flashblock") boundaries to be emitted during block execution.
- Add `SynchronizedStdout` for coordinated stdout writes across multiple concurrent tracer instances; stdout lock initialization is now handled internally by `init_tracer`.
- Expose prestate types and helpers as `pub` in `reth-firehose-tests` crate to allow reuse in downstream integration test suites.

### Changed

- `init_tracer` now accepts `Config` directly and sets up the stdout lock internally, removing the need for callers to manage stdout coordination themselves.
- Update `firehose-tracer` dependency to version 5.1.1.

### Fixed

- Restore the Firehose live-path hooks in the engine-tree payload validator so blocks arriving through the engine API (`newPayload` / `forkchoiceUpdated`) are traced again. The hooks had been dropped during a merge, leaving only the historical/stage execution path instrumented.
