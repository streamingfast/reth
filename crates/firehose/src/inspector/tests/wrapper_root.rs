//! Transactions a chain wraps in a synthetic root call, like the token-fee layout: the root call
//! is opened at depth 0 by the chain's own inspector and the EVM's frames nest beneath it at
//! depth 1, through [`FirehoseInspector::set_call_depth_offset`] and
//! [`FirehoseInspector::mark_root_frame_entered`].

use super::support::*;
use crate::{inspector::*, PreTxAdjust};
use evm2::SpecId;
use firehose_tracer::pb;

const GAS_PRICE: u128 = 10;

const SENDER_BALANCE: u64 = 1_000_000_000;

/// Inspector opening the wrapper root call around the first frame the EVM runs, and closing it
/// when that frame ends. Everything else is [`FirehoseInspector`]'s.
struct WrapperRootInspector<G: DerefMut<Target = firehose_tracer::Tracer>>(FirehoseInspector<G>);

impl<T: EvmTypes, G: DerefMut<Target = firehose_tracer::Tracer>> Inspector<T>
    for WrapperRootInspector<G>
{
    fn initialize_interp(&mut self, interp: &mut Interpreter<'_, '_, T>) {
        Inspector::<T>::initialize_interp(&mut self.0, interp);
    }

    fn step(&mut self, interp: &mut Interpreter<'_, '_, T>) {
        Inspector::<T>::step(&mut self.0, interp);
    }

    fn step_end(&mut self, interp: &mut Interpreter<'_, '_, T>) {
        Inspector::<T>::step_end(&mut self.0, interp);
    }

    fn log(&mut self, log: &AlloyLog, host: &mut Evm<'_, T>) {
        Inspector::<T>::log(&mut self.0, log, host);
    }

    fn call(
        &mut self,
        interp: &mut Interpreter<'_, '_, T>,
        message: &mut Message<T>,
    ) -> Option<MessageResult<T>> {
        if frame_depth(interp.host(), message) == 0 {
            self.0.tracer_mut().on_call_enter(
                0,
                Opcode::Call as u8,
                message.caller,
                message.call_target,
                message.input.as_bytes(interp.memory()),
                message.gas_limit,
                message.value,
            );
        }
        Inspector::<T>::call(&mut self.0, interp, message)
    }

    fn call_end(
        &mut self,
        interp: &mut Interpreter<'_, '_, T>,
        message: &Message<T>,
        result: &mut MessageResult<T>,
    ) {
        Inspector::<T>::call_end(&mut self.0, interp, message, result);
        if frame_depth(interp.host(), message) == 0 {
            self.0.tracer_mut().on_call_exit(0, result.output.as_ref(), 0, None, false);
        }
    }

    fn create(
        &mut self,
        interp: &mut Interpreter<'_, '_, T>,
        message: &mut Message<T>,
    ) -> Option<MessageResult<T>> {
        Inspector::<T>::create(&mut self.0, interp, message)
    }

    fn create_end(
        &mut self,
        interp: &mut Interpreter<'_, '_, T>,
        message: &Message<T>,
        result: &mut MessageResult<T>,
    ) {
        Inspector::<T>::create_end(&mut self.0, interp, message, result);
    }

    fn selfdestruct(
        &mut self,
        contract: &Address,
        target: &Address,
        value: &U256,
        host: &mut Evm<'_, T>,
    ) {
        Inspector::<T>::selfdestruct(&mut self.0, contract, target, value, host);
    }
}

/// [`PreTxAdjust`] nesting every transaction under a wrapper root call.
struct WrapperRoot;

impl<E: reth_evm::Evm> PreTxAdjust<E> for WrapperRoot {
    fn adjust_tx_event<G: DerefMut<Target = firehose_tracer::Tracer>>(
        &self,
        _evm: &mut E,
        inspector: &FirehoseInspector<G>,
        _tx_event: &mut firehose_tracer::types::TxEvent,
        _sender: Address,
    ) {
        inspector.set_call_depth_offset(1);
        inspector.mark_root_frame_entered();
    }

    fn install_inspector<G: DerefMut<Target = firehose_tracer::Tracer> + 'static>(
        &self,
        evm: &mut E,
        inspector: FirehoseInspector<G>,
    ) {
        evm.set_inspector(WrapperRootInspector(inspector));
    }
}

fn run(wrapped: bool, txs: &[DriveTx]) -> pb::sf::ethereum::r#type::v2::Block {
    let accounts = [(SENDER, balance_account(SENDER_BALANCE))];
    let driver = BlockDriver::new(SpecId::PRAGUE, &accounts);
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
        .map(|change| (change.ordinal, (change.address.clone(), change.old_value, change.new_value)))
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
    let plain = run(false, &tx);
    let wrapped = run(true, &tx);
    let (plain, wrapped) = (&plain.transaction_traces[0], &wrapped.transaction_traces[0]);

    assert_eq!(plain.calls.len(), 1);
    let depths: Vec<_> = wrapped.calls.iter().map(|call| call.depth).collect();
    assert_eq!(depths, [0, 1], "the EVM's root frame sits under the wrapper root");
    assert_eq!(wrapped.calls[1].parent_index, wrapped.calls[0].index);
    assert_eq!(wrapped.calls[1].caller, plain.calls[0].caller);
    assert_eq!(wrapped.calls[1].address, plain.calls[0].address);

    assert_eq!(state_changes(wrapped), state_changes(plain));
}
