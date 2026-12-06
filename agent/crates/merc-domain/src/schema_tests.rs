//! JSON schema snapshots for the types models and clients see (docs/TESTING.md §2).
//!
//! A changed snapshot is a contract change: review it, update prompts and docs, then accept
//! it with `cargo insta accept`.

use schemars::schema_for;

use crate::{Card, HistoryQuery, Observation, Plan, Receipt, RfqReply};

#[test]
fn plan_schema() {
    insta::assert_json_snapshot!(schema_for!(Plan));
}

#[test]
fn card_schema() {
    insta::assert_json_snapshot!(schema_for!(Card));
}

#[test]
fn receipt_schema() {
    insta::assert_json_snapshot!(schema_for!(Receipt));
}

#[test]
fn rfq_reply_schema() {
    insta::assert_json_snapshot!(schema_for!(RfqReply));
}

#[test]
fn observation_schema() {
    insta::assert_json_snapshot!(schema_for!(Observation));
}

#[test]
fn history_query_schema() {
    insta::assert_json_snapshot!(schema_for!(HistoryQuery));
}
