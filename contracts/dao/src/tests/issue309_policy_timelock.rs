use super::common::*;
use crate::types::LoanPolicy;
use crate::Error;
use soroban_sdk::testutils::Events as _;
use soroban_sdk::xdr::ContractEventBody;
use soroban_sdk::{Address, TryFromVal, Val};

// ==================== issue #309: tests for propose/execute/cancel_policy_update time-lock ====================
#[test]
fn policy_update_timelock_propose_and_execute() {
    let s = setup(2);
    let mut policy = s.client.get_loan_policy();
    policy.max_interest_rate = 1_200;

    // Propose a policy update
    s.client.propose_policy_update(&s.admin, &policy);

    // Immediate execution should fail (timelock not expired)
    let res = s.client.try_execute_policy_update(&s.admin);
    assert_eq!(res, Err(Ok(Error::TimelockNotExpired)));

    // Advance past timelock
    advance(&s.env, crate::admin::TIMELOCK_DURATION);
    s.client.execute_policy_update(&s.admin);

    let event = s
        .env
        .events()
        .all()
        .events()
        .iter()
        .rev()
        .find(|event| {
            let ContractEventBody::V0(body) = &event.body;
            matches!(body.topics.first(), Some(soroban_sdk::xdr::ScVal::Symbol(symbol)) if symbol.0.to_utf8_string_lossy() == "pol_apply")
        })
        .expect("policy application event not found")
        .clone();
    let ContractEventBody::V0(body) = &event.body;
    let data = Val::try_from_val(&s.env, &body.data).unwrap();
    let (actor, old_policy, applied_policy) =
        <(Address, LoanPolicy, LoanPolicy)>::try_from_val(&s.env, &data).unwrap();
    assert_eq!(actor, s.admin);
    assert_eq!(applied_policy, policy);
    assert_ne!(old_policy, applied_policy);

    let updated = s.client.get_loan_policy();
    assert_eq!(updated.max_interest_rate, 1_200);
}

#[test]
fn policy_update_timelock_cancel_before_execution() {
    let s = setup(2);
    let mut policy = s.client.get_loan_policy();
    policy.min_membership_duration = 36 * 60 * 60;

    // Propose a policy update
    s.client.propose_policy_update(&s.admin, &policy);

    // Cancel before timelock expires
    s.client.cancel_policy_update(&s.admin);
    advance(&s.env, 1);

    // Should not be able to execute cancelled update
    let res = s.client.try_execute_policy_update(&s.admin);
    assert_eq!(res, Err(Ok(Error::NoPendingPolicy)));
}

#[test]
fn policy_update_timelock_block_after_execution() {
    let s = setup(2);
    let mut policy = s.client.get_loan_policy();
    policy.max_loan_to_treasury_ratio = 6_000;

    // Propose and execute
    s.client.propose_policy_update(&s.admin, &policy);
    advance(&s.env, crate::admin::TIMELOCK_DURATION);
    s.client.execute_policy_update(&s.admin);

    // Another propose should work (new update can be proposed)
    let mut policy2 = s.client.get_loan_policy();
    policy2.min_membership_duration = 72 * 60 * 60;
    s.client.propose_policy_update(&s.admin, &policy2);

    // This should be approved and executed normally
    advance(&s.env, crate::admin::TIMELOCK_DURATION);
    s.client.execute_policy_update(&s.admin);

    let updated = s.client.get_loan_policy();
    assert_eq!(updated.min_membership_duration, 72 * 60 * 60);
}

#[test]
fn policy_update_reproposal_before_timelock_replaces_pending_and_resets_deadline() {
    let s = setup(2);
    let original_rate = s.client.get_loan_policy().max_interest_rate;

    // First proposal, then a second one before the first timelock elapses.
    let mut first = s.client.get_loan_policy();
    first.max_interest_rate = 1_200;
    s.client.propose_policy_update(&s.admin, &first);
    let first_deadline = s.client.get_pending_policy_update().unwrap().execution_time;

    advance(&s.env, crate::admin::TIMELOCK_DURATION / 2);

    let mut second = s.client.get_loan_policy();
    second.min_membership_duration = 72 * 60 * 60;
    s.client.propose_policy_update(&s.admin, &second);

    // The single pending slot now holds only the second policy, and its
    // timelock restarts from the second proposal's timestamp.
    let pending = s.client.get_pending_policy_update().unwrap();
    assert_eq!(pending.policy, second);
    assert_eq!(pending.proposed_at, s.env.ledger().timestamp());
    assert_eq!(
        pending.execution_time,
        s.env.ledger().timestamp() + crate::admin::TIMELOCK_DURATION
    );
    assert!(pending.execution_time > first_deadline);

    // The first proposal's original deadline has passed, but the pending
    // update is the second one, so execution is still refused.
    advance(&s.env, crate::admin::TIMELOCK_DURATION / 2 + 1);
    let res = s.client.try_execute_policy_update(&s.admin);
    assert_eq!(res, Err(Ok(Error::TimelockNotExpired)));

    // Once the second timelock elapses, only the second policy is applied.
    advance(&s.env, crate::admin::TIMELOCK_DURATION / 2);
    s.client.execute_policy_update(&s.admin);

    let updated = s.client.get_loan_policy();
    assert_eq!(updated.min_membership_duration, 72 * 60 * 60);
    assert_eq!(updated.max_interest_rate, original_rate);
    assert!(s.client.get_pending_policy_update().is_none());
}
