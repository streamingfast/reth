//! Writes a stateful precompile records live (see [`crate::precompile_effects`]) reach the trace
//! in the order the precompile made them.

use super::support::*;
use crate::inspector::*;

/// A precompile that records its writes live gets them in the order it made them,
/// interleaved with its logs, with the intermediate value of a slot it wrote twice, and
/// its code install emitted once.
#[test]
fn recorded_precompile_effects_keep_write_order() {
    let block = decode_fire_block(&drive_recorded_precompile_call(false));
    let call = &block.transaction_traces[0].calls[0];

    assert!(!call.state_reverted);
    assert_eq!(call.code_changes.len(), 1, "code install must be emitted exactly once");
    assert_eq!(call.code_changes[0].address, RECORDED_TOKEN.to_vec());

    let values: Vec<_> = call
        .storage_changes
        .iter()
        .map(|c| (c.old_value.clone(), c.new_value.clone()))
        .collect();
    let word = |v: u64| B256::from(U256::from(v)).to_vec();
    assert_eq!(values, vec![(word(0), word(5)), (word(5), word(9))]);

    assert_eq!(call.logs.len(), 1);
    assert_eq!(call.logs[0].block_index, 0);

    let code = call.code_changes[0].ordinal;
    let first_write = call.storage_changes[0].ordinal;
    let log = call.logs[0].ordinal;
    let second_write = call.storage_changes[1].ordinal;
    assert!(
        code < first_write && first_write < log && log < second_write,
        "ordinals must follow write order: code {code}, write {first_write}, log {log}, \
         write {second_write}"
    );
}

/// revm truncates a reverted precompile's journal writes before `call_end`; the effects
/// it recorded live still reach the reverted call, as in geth.
#[test]
fn recorded_precompile_effects_survive_revert() {
    let block = decode_fire_block(&drive_recorded_precompile_call(true));
    let call = &block.transaction_traces[0].calls[0];

    assert!(call.state_reverted);
    assert_eq!(call.code_changes.len(), 1);
    assert_eq!(call.storage_changes.len(), 2);
    assert_eq!(call.logs.len(), 1);
    assert_eq!(call.logs[0].block_index, 0);
}

const RECORDED_TOKEN: Address = Address::repeat_byte(0xbb);

/// Drives one transaction whose only call is a precompile that installs code on
/// `RECORDED_TOKEN`, writes slot 7 (0 -> 5), emits a log, then writes slot 7 again
/// (5 -> 9), recording each write live the way a stateful precompile does. With `revert`,
/// the precompile's checkpoint is reverted before `call_end`, as revm does for a failed
/// precompile. Returns the raw FIRE output buffer.
fn drive_recorded_precompile_call(revert: bool) -> Vec<u8> {
    use crate::precompile_effects::{record_code_change, record_log, record_storage_change};
    use reth_revm::{
        bytecode::Bytecode,
        revm::{
            context::Context,
            database::{CacheDB, EmptyDB},
            interpreter::{
                interpreter_action::CallScheme, CallInput, CallValue, Gas, InstructionResult,
                InterpreterResult,
            },
            state::AccountInfo,
            MainContext,
        },
    };

    let key = U256::from(7u64);
    let topic = B256::repeat_byte(0xcc);
    let code = Bytecode::new_raw(Bytes::from_static(&[0xef]));

    let mut db = CacheDB::new(EmptyDB::default());
    db.insert_account_info(PRECOMPILE, AccountInfo::default());
    db.insert_account_info(RECORDED_TOKEN, AccountInfo::default());
    let mut ctx = Context::mainnet().with_db(db);

    let (mut tracer, buffer) = firehose_tracer::Tracer::with_buffer(
        firehose_tracer::config::Config::default(),
        firehose_tracer::config::ChainConfig {
            chain_id: 56,
            shanghai_time: Some(0),
            cancun_time: Some(0),
            prague_time: None,
            verkle_time: None,
        },
        "reth-firehose-test",
        "0",
    );

    {
        let mut insp = FirehoseInspector::new(&mut tracer);
        insp.tracer_mut().on_block_start(firehose_tracer::types::BlockEvent {
            block: firehose_tracer::types::BlockData { number: 2, ..Default::default() },
            finalized: None,
            flash_block: None,
        });
        insp.tracer_mut().on_tx_start(legacy_tx_event(), None);

        let mut inputs = CallInputs {
            input: CallInput::Bytes(Bytes::new()),
            return_memory_offset: 0..0,
            gas_limit: 100_000,
            reservoir: 0,
            bytecode_address: PRECOMPILE,
            known_bytecode: (KECCAK_EMPTY, Bytecode::default()),
            target_address: PRECOMPILE,
            caller: SENDER,
            value: CallValue::Transfer(U256::ZERO),
            scheme: CallScheme::Call,
            is_static: false,
            charged_new_account_state_gas: false,
        };
        let _ = insp.call(&mut ctx, &mut inputs);

        let journal = ctx.journal_mut();
        let checkpoint = journal.checkpoint();
        journal.load_account(RECORDED_TOKEN).expect("load token");
        journal.set_code(RECORDED_TOKEN, code.clone());
        record_code_change(
            RECORDED_TOKEN,
            KECCAK_EMPTY,
            Bytes::new(),
            code.hash_slow(),
            code.original_bytes(),
        );
        journal.sload(RECORDED_TOKEN, key).expect("sload");
        for (old, new) in [(0u64, 5u64), (5, 9)] {
            journal.sstore(RECORDED_TOKEN, key, U256::from(new)).expect("sstore");
            record_storage_change(RECORDED_TOKEN, key, U256::from(old), U256::from(new));
            if old == 0 {
                let log = AlloyLog {
                    address: RECORDED_TOKEN,
                    data: alloy_primitives::LogData::new_unchecked(vec![topic], Bytes::new()),
                };
                record_log(&log);
                journal.log(log);
            }
        }
        if revert {
            journal.checkpoint_revert(checkpoint);
        } else {
            journal.checkpoint_commit();
        }

        let mut outcome = CallOutcome {
            result: InterpreterResult {
                result: if revert {
                    InstructionResult::Revert
                } else {
                    InstructionResult::Return
                },
                output: Bytes::new(),
                gas: Gas::new(100_000),
            },
            memory_offset: 0..0,
            was_precompile_called: true,
            precompile_call_logs: Vec::new(),
            charged_new_account_state_gas: false,
        };
        insp.call_end(&mut ctx, &inputs, &mut outcome);

        let mut receipt = firehose_tracer::types::ReceiptData::new(
            0,
            21_000,
            if revert { 0 } else { 1 },
            21_000,
        );
        if !revert {
            receipt.add_log(firehose_tracer::types::LogData::new(
                RECORDED_TOKEN,
                vec![topic],
                Bytes::new(),
                0,
            ));
        }
        insp.tracer_mut().on_tx_end(Some(&receipt), None);
    }

    tracer.on_block_end(None);
    drop(tracer);

    buffer.get_bytes()
}
