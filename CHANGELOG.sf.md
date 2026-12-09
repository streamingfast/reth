# Changelog

All notable changes to the StreamingFast Firehose fork of reth are documented here.

This changelog covers Firehose-specific changes only. For upstream reth changes, see the
[official reth releases](https://github.com/paradigmxyz/reth/releases).

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

## base-v2.8.1-fh3.1

### Changed

- Rebase on Base's reth fork at `releases/v2.8.1` (`2b20e42de9`, reth `v2.8.1` with three Base
  backports), the reth version pinned by Base `v1.7.0`. `alloy-evm` moves to
  `streamingfast/evm` `v0.39.0-sf`; `firehose-tracer` stays on 5.7.0 and the Firehose block model is
  unchanged.
- `--engine.backfill-threshold` (env `RETH_ENGINE_BACKFILL_THRESHOLD`) now comes from upstream
  reth: the largest gap between the local head and the forkchoice head that is closed by
  downloading blocks instead of starting a pipeline (backfill) run. The default stays 32; values
  are clamped to 1024 and the block buffer grows to twice the threshold.
- The Firehose live path never reuses prewarmed transaction results, so every transaction of a
  traced block runs through the tracer.

### Fixed

- Stop the staged-sync (pipeline) path from advertising every replayed block as final. It stamped
  each block with its own number as the finalized block, but the pipeline also replays unsafe
  blocks (on OP Stack it backfills to the unsafe head, and on L1 it does so when the consensus
  client reports no finalized block), so Firehose LIB could run past real finality. The Execution
  stage now reads the node's finalized head and each block advertises it, or itself when the
  finalized head is at or above it, and nothing when the node has no finalized head.

## base-v2.5.2.11-fh3.1

### Changed

- Rebase on Base's reth fork at `base-v2.5.2.11`, the reth version pinned by Base `v1.5.4`. It
  backports the `eth_getLogs` range scan fixes (blocking IO permits, window by window scans), a
  trie iterator seek fix, and RocksDB indices for the full snapshot download preset. Firehose code
  and the block model are unchanged.

## base-v2.5.2.8-fh3.1-2

### Fixed

- Record the right balances when one account's balance changes several times between two points
  where the inspector reads the journal. Each change read from the journal took the account's
  final balance as its new value, so an account changed twice in the same read showed the final
  amount twice. On Base, a type `0x79` transaction whose payer is also the block beneficiary got
  its refund and its tip in the same read: the tip was counted twice, and both credits were
  labelled `GasRefund`. Each change now ends where the next change of that account starts, and an
  account listed several times in `RootJournalReasons` takes its reasons in list order, one per
  change.

## base-v2.5.2.8-fh3.1-1

### Added

- `RootJournalReasons`, set per transaction with `FirehoseInspectorApi::set_root_journal_reasons`,
  for transactions whose fees and protocol writes are journal writes made outside their calls
  (Base's account abstraction transactions, type `0x79`). For such a transaction the inspector
  records the state written before the root call (balances, nonces, code, storage and logs) inside
  the root call, gives the balance changes read outside the calls below the root call the
  configured reasons, and synthesizes no gas purchase, refund or fee reward of its own.
- The mapper accepts type `0x79` transactions (`firehose-tracer` 5.7.0
  `TxType::AccountAbstraction`). The chain's `PreTxAdjust` fills their
  `account_abstraction_trx_input`.

### Changed

- `PreTxAdjust::adjust_tx_event` receives the transaction environment about to execute. The EVM
  context does not hold it yet when the hook runs, so a chain could not read transaction fields the
  envelope-derived event does not carry.

## base-v2.5.2.8-fh3.1

### Added

- `PreExecutionWrites` lets a chain list the code and storage its pre-execution changes commit
  straight to the state DB, outside the EVM (OP Stack's Canyon `create2deployer`, Base's Denim
  BaseTime predeploy). `FirehoseWrappedExecutor::with_pre_execution_writes` installs it, and
  `FirehoseLiveHooks::PreExecutionWrites` selects it for the live engine path. The wrapper reads
  those locations before and after the pre-execution changes and emits what changed: code as
  block-level code changes, storage inside a system call from the system address to the written
  account.

### Changed

- Rebase on Base's reth fork at `base-v2.5.2.8`, the reth version pinned by Base `v1.5.0`. It adds
  snapshot download options (`--prune-unlisted`, retry delays) and faster history pruning.
- A transaction whose type the block model cannot represent still stops the node, now with a
  message naming the transaction hash and its type.

## base-v2.5.2.6-fh3.1-1

### Changed

- Firehose `Call.keccak_preimages` now keeps only the preimages that explain a storage slot written by the transaction: the hash is the storage key, the storage key is the hash plus a small offset (a struct field or array position), or the hash appears inside another kept preimage (up to 16 levels). Preimages of hashes that never lead to a written storage slot, and preimages over 256 bytes, are no longer recorded (see streamingfast/reth#57).
- Firehose limits the call input and return data a transaction records: past 50 MiB of internal call input or 25 MiB of return data, later calls keep only the 4-byte selector of their input and no return data, and set `Call.input_truncated` / `Call.return_data_truncated`. The root call is never cut, and a block that would still encode to more than 1 GiB has both limits halved until it fits (see streamingfast/reth#57).

## base-v2.5.2.6-fh3.1

### Changed

- Rebase on Base's reth fork at `base-v2.5.2.6`, the reth version pinned by Base `v1.4.0`. It adds
  an extensible transaction-pool replacement policy and a pluggable snapshot archive output; no
  Firehose code changed.

## base-v2.5.2.3-fh3.1

### Added

- `FirehoseLiveHooks`, implemented by the node's EVM configuration, selects the chain-specific
  hooks (`PreTxAdjust`, `PostTxExtras`) installed on live engine-API traced execution. OP Stack
  chains use it to emit fee-vault credits and deposit nonces for blocks received through
  `engine_newPayload`; every EVM configuration used with the engine validator must implement it.

### Changed

- Rebase on Base's reth fork at `base-v2.5.2.3` (reth v2.5.2 plus two backports), with
  alloy-evm from `streamingfast/evm` tag `v0.38.0-sf`.

### Fixed

- Reject blocks whose `block_access_list_hash` does not match execution when the Firehose tracer
  is active. The traced execution path did not build the block access list, so the check was
  skipped and a post-Amsterdam block that every other node rejects was accepted and streamed.
- Execute transactions in block order on the traced path. With a block access list present, the
  parallel execution mode delivers transactions out of order, which the sequential traced
  executor cannot handle; it is now disabled while the tracer is active.
- Report the previous code hash and bytecode in code-change events instead of assuming the
  account had no code.

## base-v2.3.0-fh3.2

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
