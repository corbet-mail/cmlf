// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! The applier against a stub server that keeps scripts and blobs (invented accounts).

use cmlf::apply::{NAME, Own, Server, run};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const RULE: &str =
    "require [\"fileinto\"];\n# plusaddress-autofolder: declared\n:detail fileinto \"x\"\n";
const OWN: &str = "require [\"redirect\"];\nredirect \"a@example.invalid\";\nfileinto \"x\"\n";

struct Script {
    id: String,
    name: String,
    blob: String,
    active: bool,
}

#[derive(Default)]
struct Stub {
    accounts: Vec<String>,
    scripts: BTreeMap<String, Vec<Script>>,
    blobs: Vec<String>,
    uploaded: String,
    writes: u32,
}

impl Stub {
    fn blob(&mut self, text: &str) -> String {
        self.blobs.push(text.to_owned());
        format!("b{}", self.blobs.len() - 1)
    }

    fn add(&mut self, account: &str, name: &str, text: &str, active: bool) {
        let blob = self.blob(text);
        let list = self.scripts.entry(format!("i{account}")).or_default();
        list.push(Script {
            id: format!("s{blob}"),
            name: name.to_owned(),
            blob,
            active,
        });
    }

    fn active(&self, account: &str) -> Vec<(&str, String)> {
        self.scripts[&format!("i{account}")]
            .iter()
            .filter(|s| s.active)
            .map(|s| {
                let text = &self.blobs[s.blob[1..].parse::<usize>().unwrap()];
                (s.name.as_str(), text.replace("\r\n", "\n"))
            })
            .collect()
    }

    fn one(&mut self, method: &str, args: &Value) -> Value {
        let account = args["accountId"].as_str().unwrap_or_default().to_owned();
        match method {
            "x:Account/get" => {
                let list: Vec<Value> = self
                    .accounts
                    .iter()
                    .map(|n| json!({ "id": format!("i{n}"), "@type": "User", "name": n }))
                    .collect();
                json!({ "list": list })
            }
            "SieveScript/get" => {
                let list: Vec<Value> = self
                    .scripts
                    .entry(account)
                    .or_default()
                    .iter()
                    .filter(|s| args["ids"].as_array().is_none_or(|ids| ids.iter().any(|i| *i == s.id)))
                    .map(|s| json!({ "id": s.id, "name": s.name, "blobId": s.blob, "isActive": s.active }))
                    .collect();
                json!({ "list": list })
            }
            "Blob/get" => {
                let at: usize = args["ids"][0].as_str().unwrap()[1..].parse().unwrap();
                json!({ "list": [{ "data:asText": self.blobs[at] }] })
            }
            "Blob/upload" => {
                self.uploaded = args["create"]["b"]["data"][0]["data:asText"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                json!({})
            }
            "SieveScript/set" => {
                self.writes += 1;
                if let Some(update) = args["update"].as_object() {
                    let blob = self.blob(&self.uploaded.clone());
                    let id = update.keys().next().unwrap().clone();
                    let list = self.scripts.get_mut(&account).unwrap();
                    list.iter_mut().find(|s| s.id == id).unwrap().blob = blob;
                    if let Some(on) = args["onSuccessActivateScript"].as_str() {
                        list.iter_mut().for_each(|s| s.active = s.id == on);
                    }
                    return json!({ "updated": { id: null } });
                }
                let name = args["create"]["s"]["name"].as_str().unwrap();
                let list = self.scripts.entry(account.clone()).or_default();
                if list.iter().any(|s| s.name == name) {
                    return json!({ "notCreated": { "s": { "type": "alreadyExists" } } });
                }
                list.iter_mut().for_each(|s| s.active = false);
                let text = self.uploaded.clone();
                self.add(&account[1..], name, &text, true);
                json!({ "created": { "s": { "id": "new" } } })
            }
            other => panic!("unexpected {other}"),
        }
    }
}

impl Server for Stub {
    fn call(&mut self, calls: Vec<(&str, Value, &str)>) -> Result<Vec<Value>, String> {
        Ok(calls.iter().map(|(m, a, _)| self.one(m, a)).collect())
    }
}

fn apply(stub: &mut Stub, dry: bool) -> (Result<(), String>, String) {
    let own = || {
        Ok([
            ("boss", "own-rule"),
            ("boss2", "plusaddress-other"),
            ("adm", "plusaddress-admin"),
            ("gen", "plusaddress-gen"),
            ("handmade", "plusaddress-hand"),
        ]
        .map(|(account, name)| Own {
            account: account.into(),
            name: name.into(),
            text: OWN.into(),
        })
        .into())
    };
    let mut out = Vec::new();
    let result = run(stub, RULE.into(), own, dry, &mut out);
    (result, String::from_utf8(out).unwrap())
}

fn server() -> Stub {
    let mut s = Stub {
        accounts: [
            "fresh", "plain", "mine", "boss", "boss2", "adm", "legacy", "marked", "hand", "gen",
        ]
        .map(String::from)
        .into(),
        ..Stub::default()
    };
    let legacy = "require [\"fileinto\", \"subaddress\", \"variables\", \"mailbox\"];\n\nif address :detail :matches \"to\" \"*\" {\n    fileinto :create \"${1}\";\n}\n";
    s.add("plain", NAME, RULE, true);
    s.add("mine", "my-own", "keep;", true);
    s.add(
        "boss",
        "plusaddress-autofolder-v2",
        "# old custom\nkeep;",
        true,
    );
    s.add("boss2", "plusaddress-other", OWN, true);
    s.add("adm", NAME, "# hand written\nkeep;", true);
    s.add("legacy", NAME, legacy, true);
    s.add(
        "marked",
        NAME,
        "# plusaddress-autofolder: declared v1\n",
        true,
    );
    s.add("hand", NAME, "# hand written\nkeep;", true);
    s.add(
        "gen",
        "plusaddress-gen",
        "# GENERATED by some.py from some.json: do not edit.\nkeep;",
        true,
    );
    s
}

#[test]
fn every_kind_of_account_then_nothing_more() {
    let mut s = server();
    let (result, out) = apply(&mut s, false);
    assert_eq!(result, Ok(()));
    assert_eq!(s.active("fresh"), [(NAME, RULE.to_owned())]);
    assert_eq!(s.active("boss"), [("own-rule", OWN.to_owned())]);
    assert!(
        s.scripts["iboss"]
            .iter()
            .any(|x| x.name == "plusaddress-autofolder-v2" && !x.active)
    );
    assert_eq!(s.active("adm"), [("plusaddress-admin", OWN.to_owned())]);
    assert_eq!(s.active("legacy"), [(NAME, RULE.to_owned())]);
    assert_eq!(s.active("marked"), [(NAME, RULE.to_owned())]);
    assert_eq!(s.active("gen"), [("plusaddress-gen", OWN.to_owned())]);
    assert_eq!(s.active("mine")[0].0, "my-own");
    assert_eq!(s.active("hand")[0].1, "# hand written\nkeep;");
    assert!(out.contains("differs: User hand"), "{out}");
    assert!(out.contains("3 updated"), "{out}");
    let writes = s.writes;
    let (_, again) = apply(&mut s, false);
    assert_eq!(s.writes, writes);
    assert!(!again.contains("taking over"), "{again}");
}

#[test]
fn a_dry_run_writes_nothing() {
    let mut s = server();
    let (result, out) = apply(&mut s, true);
    assert_eq!(result, Ok(()));
    assert_eq!(s.writes, 0);
    assert!(
        out.contains("would create and activate the rule on User fresh"),
        "{out}"
    );
}

/// A declared script as the web mail leaves it after a filter was added: its header and its rule around our lines.
fn with_a_web_mail_filter(text: &str) -> String {
    format!(
        "/* @metadata:begin\n{{\"version\":1,\"rules\":[]}}\n@metadata:end */\n\nrequire [\"fileinto\"];\n\n# Rule: Invoices\nif header :contains \"Subject\" \"invoice\" {{\n    fileinto \"Taxes\";\n    stop;\n}}\n\n# --- External rules (managed outside Bulwark) ---\n{text}"
    )
}

#[test]
fn other_text_under_the_declared_name_stays_and_the_other_accounts_are_served() {
    for text in ["# my own\nkeep;".to_owned(), with_a_web_mail_filter(OWN)] {
        let mut s = Stub {
            accounts: vec!["handmade".into(), "fresh".into()],
            ..Stub::default()
        };
        s.add("handmade", "plusaddress-hand", &text, true);
        let (result, out) = apply(&mut s, false);
        assert!(
            result
                .unwrap_err()
                .contains("1 of them without the declared script")
        );
        assert!(out.contains("differs: User handmade"), "{out}");
        assert_eq!(s.active("handmade"), [("plusaddress-hand", text)]);
        assert_eq!(s.active("fresh"), [(NAME, RULE.to_owned())]);
    }
}

#[test]
fn an_inactive_script_of_ours_under_the_name_is_replaced() {
    let mut s = Stub {
        accounts: vec!["parked".into()],
        ..Stub::default()
    };
    s.add(
        "parked",
        NAME,
        "# plusaddress-autofolder: declared v0\n",
        false,
    );
    let (result, _) = apply(&mut s, false);
    assert_eq!(result, Ok(()));
    assert_eq!(s.active("parked"), [(NAME, RULE.to_owned())]);
    assert_eq!(s.scripts["iparked"].len(), 1);
}

#[test]
fn an_inactive_script_somebody_wrote_is_kept() {
    let mut s = Stub {
        accounts: vec!["boss".into(), "parked".into()],
        ..Stub::default()
    };
    s.add("parked", NAME, "keep;", false);
    s.add("boss", "my-old", "keep;", true);
    s.add("boss", "own-rule", "keep;", false);
    s.accounts.push("later".into());
    let (result, out) = apply(&mut s, false);
    assert!(
        result
            .unwrap_err()
            .contains("2 of them without the declared script")
    );
    assert_eq!(s.writes, 1, "the later account is still served");
    assert_eq!(s.active("later"), [(NAME, RULE.to_owned())]);
    assert!(!out.contains("taking over"), "{out}");
    assert!(out.contains("2 with a script of their own"), "{out}");
}

#[test]
fn an_inactive_script_of_ours_is_taken_over_from_the_active_one() {
    let mut s = Stub {
        accounts: vec!["boss".into()],
        ..Stub::default()
    };
    s.add("boss", "my-old", "keep;", true);
    s.add("boss", "own-rule", OWN, false);
    let (result, out) = apply(&mut s, false);
    assert_eq!(result, Ok(()));
    assert_eq!(s.active("boss"), [("own-rule", OWN.to_owned())]);
    assert_eq!(s.scripts["iboss"].len(), 2);
    assert!(out.contains("taking over"), "{out}");
}

#[test]
fn the_holiday_reply_stays_on() {
    let mut s = Stub {
        accounts: vec!["boss".into(), "plain".into()],
        ..Stub::default()
    };
    for (account, name) in [("boss", "own-rule"), ("plain", NAME)] {
        s.add(account, "managed", "vacation \"away\";", true);
        s.add(account, name, OWN, false);
    }
    let (result, _) = apply(&mut s, false);
    assert_eq!(result, Ok(()));
    assert_eq!(s.writes, 0);
    assert_eq!(s.active("boss")[0].0, "managed");
}

#[test]
fn a_filter_added_in_the_web_mail_stays() {
    let mut s = Stub {
        accounts: vec!["plain".into()],
        ..Stub::default()
    };
    let text = format!("/* @metadata:begin\n{{}}\n@metadata:end */\nkeep;\n{RULE}");
    s.add("plain", NAME, &text, true);
    let (result, out) = apply(&mut s, false);
    assert_eq!(result, Ok(()));
    assert_eq!(s.writes, 0);
    assert!(out.contains("differs: User plain"), "{out}");
}
