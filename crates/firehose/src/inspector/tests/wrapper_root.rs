//! Transactions a chain wraps in a synthetic root call, like the token-fee layout: the wrapper is
//! opened at depth 0 and the EVM's frames nest beneath it at depth 1, through
//! [`FirehoseInspector::wrap_in_root_call`].

use super::support::*;
use crate::{inspector::*, PostTxExtras, PreTxAdjust, ReceiptAdjust};
use evm2::SpecId;
use firehose_tracer::{pb, types::TxType};

const GAS_PRICE: u128 = 10;

const SENDER_BALANCE: u64 = 1_000_000_000;

/// Contract reverting with 32 bytes of return data, the last byte being `0x2a`.
const REVERTER: Address = Address::repeat_byte(0xdd);

/// `PUSH1 0x2a PUSH1 0 MSTORE PUSH1 0x20 PUSH1 0 REVERT`.
const REVERT_WITH_DATA: [u8; 10] = [0x60, 0x2a, 0x60, 0x00, 0x52, 0x60, 0x20, 0x60, 0x00, 0xfd];

/// [`PreTxAdjust`] nesting every transaction under a wrapper root call.
struct WrapperRoot;

impl<E: reth_evm::Evm> PreTxAdjust<E> for WrapperRoot {
    fn adjust_tx_event<G: DerefMut<Target = firehose_tracer::Tracer>>(
        &self,
        _evm: &mut E,
        inspector: &FirehoseInspector<G>,
        tx_event: &mut firehose_tracer::types::TxEvent,
        _sender: Address,
    ) {
        inspector.wrap_in_root_call(WrapperRootCall::from_tx_event(tx_event));
    }
}

/// [`PostTxExtras`] telling the tracer which call executed the transaction, as a chain does when
/// its transactions wrap more than one EVM frame, through
/// `ReceiptData::wrapped_main_call_index`.
struct WrappedMainCall(Option<u32>);

impl<E: reth_evm::Evm> PostTxExtras<E> for WrappedMainCall {
    fn emit_post_tx_extras<G: DerefMut<Target = firehose_tracer::Tracer>>(
        &self,
        _evm: &mut E,
        _inspector: &FirehoseInspector<G>,
        _gas_used: u64,
        _base_fee: u64,
    ) {
    }

    fn capture_receipt_extras(
        &self,
        _evm: &mut E,
        _tx_type: TxType,
        _tx_result: &evm2::TxResult<E::EvmTypes>,
    ) -> Option<ReceiptAdjust> {
        let index = self.0?;
        Some(Box::new(move |receipt| receipt.wrapped_main_call_index = Some(index)))
    }
}

fn run(spec: SpecId, wrapped: bool, txs: &[DriveTx]) -> pb::sf::ethereum::r#type::v2::Block {
    run_with_main_call(spec, wrapped, None, txs)
}

fn run_with_main_call(
    spec: SpecId,
    wrapped: bool,
    main_call_index: Option<u32>,
    txs: &[DriveTx],
) -> pb::sf::ethereum::r#type::v2::Block {
    let accounts =
        [(SENDER, balance_account(SENDER_BALANCE)), (REVERTER, code_account(&REVERT_WITH_DATA, 0))];
    let driver =
        BlockDriver::new(spec, &accounts).with_post_tx_extras(WrappedMainCall(main_call_index));
    if wrapped {
        driver.with_pre_tx_adjust(WrapperRoot).run(txs)
    } else {
        driver.run(txs)
    }
}

type BalanceChange = (Vec<u8>, Vec<u8>, Vec<u8>, i32);

type NonceChange = (Vec<u8>, u64, u64);

/// The balance and nonce changes of `trx`, all calls together, in ordinal order, as
/// `(address, old, new, reason)` and `(address, old, new)`.
fn state_changes(
    trx: &pb::sf::ethereum::r#type::v2::TransactionTrace,
) -> (Vec<BalanceChange>, Vec<NonceChange>) {
    let mut balances: Vec<_> = trx
        .calls
        .iter()
        .flat_map(|call| &call.balance_changes)
        .map(|change| {
            (
                change.ordinal,
                (
                    change.address.clone(),
                    change.old_value.clone().unwrap_or_default().bytes,
                    change.new_value.clone().unwrap_or_default().bytes,
                    change.reason,
                ),
            )
        })
        .collect();
    balances.sort_by_key(|(ordinal, _)| *ordinal);

    let mut nonces: Vec<_> = trx
        .calls
        .iter()
        .flat_map(|call| &call.nonce_changes)
        .map(|change| {
            (change.ordinal, (change.address.clone(), change.old_value, change.new_value))
        })
        .collect();
    nonces.sort_by_key(|(ordinal, _)| *ordinal);

    (
        balances.into_iter().map(|(_, change)| change).collect(),
        nonces.into_iter().map(|(_, change)| change).collect(),
    )
}

/// The EVM's root frame nests beneath the wrapper root at depth 1, and the transaction's gas buy,
/// nonce bump, refund and reward are emitted once each, exactly as without the wrapper.
#[test]
fn evm_frames_nest_under_the_wrapper_root() {
    let tx = [DriveTx::call(RECIPIENT, 3).with_gas_price(GAS_PRICE)];
    let plain = run(SpecId::PRAGUE, false, &tx);
    let wrapped = run(SpecId::PRAGUE, true, &tx);
    let (plain, wrapped) = (&plain.transaction_traces[0], &wrapped.transaction_traces[0]);

    assert_eq!(plain.calls.len(), 1);
    let depths: Vec<_> = wrapped.calls.iter().map(|call| call.depth).collect();
    assert_eq!(depths, [0, 1], "the EVM's root frame sits under the wrapper root");
    assert_eq!(wrapped.calls[1].parent_index, wrapped.calls[0].index);
    assert_eq!(wrapped.calls[1].caller, plain.calls[0].caller);
    assert_eq!(wrapped.calls[1].address, plain.calls[0].address);

    assert_eq!(state_changes(wrapped), state_changes(plain));
}

/// A transaction the EVM never runs a frame for (an Amsterdam transaction whose runtime gas phase
/// runs out of gas) still gets its wrapper, around the frameless root call at depth 1, with the
/// gas buy and nonce bump emitted once.
#[test]
fn frameless_root_call_nests_under_the_wrapper_root() {
    let tx = [DriveTx::call(RECIPIENT, 3).with_gas(24_000).with_gas_price(GAS_PRICE)];
    let plain = run(SpecId::AMSTERDAM, false, &tx);
    let wrapped = run(SpecId::AMSTERDAM, true, &tx);
    let (plain, wrapped) = (&plain.transaction_traces[0], &wrapped.transaction_traces[0]);

    assert!(plain.calls[0].status_failed, "the root call runs out of gas");
    let depths: Vec<_> = wrapped.calls.iter().map(|call| call.depth).collect();
    assert_eq!(depths, [0, 1]);
    assert!(!wrapped.calls[0].status_failed, "the synthetic wrapper root is never failed");
    assert!(!wrapped.calls[0].executed_code, "the synthetic wrapper root runs no code");
    assert!(wrapped.calls[1].status_failed, "the frameless inner call runs out of gas");
    assert_eq!(wrapped.gas_used, plain.gas_used);
    assert_eq!(state_changes(wrapped), state_changes(plain));
}

/// The transaction's status and return data come from the call that executed it. The wrapper root
/// never reverts, so a chain whose transactions are wrapped reports the main call through
/// `ReceiptData::wrapped_main_call_index`. Without it the tracer reads the wrapper, and a
/// reverted transaction loses its revert status and data.
#[test]
fn status_and_return_data_come_from_the_wrapped_main_call() {
    let tx = [DriveTx::call(REVERTER, 0).with_gas_price(GAS_PRICE)];
    let plain = run(SpecId::PRAGUE, false, &tx);
    let unreported = run(SpecId::PRAGUE, true, &tx);
    // The wrapper is call #1 and the EVM's root frame, which the transaction runs, call #2.
    let reported = run_with_main_call(SpecId::PRAGUE, true, Some(2), &tx);
    let (plain, unreported, reported) = (
        &plain.transaction_traces[0],
        &unreported.transaction_traces[0],
        &reported.transaction_traces[0],
    );

    let reverted = pb::sf::ethereum::r#type::v2::TransactionTraceStatus::Reverted as i32;
    assert_eq!(plain.status, reverted);
    assert_eq!(plain.return_data.len(), 32);

    assert_eq!(reported.status, plain.status);
    assert_eq!(reported.return_data, plain.return_data);
    assert!(!reported.calls[0].status_reverted, "the synthetic wrapper root is never reverted");
    assert!(reported.calls[1].status_reverted);

    assert_ne!(unreported.status, reverted, "the wrapper's status is read without the index");
    assert!(unreported.return_data.is_empty());
}
