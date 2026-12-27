// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! `cmlf-sieve-apply`: declares the Sieve filing rule on every mailbox.
//!
//! Environment: `STALWART_URL`, `STALWART_RECOVERY_ADMIN` (`user:password`), `STALWART_CA` (default
//! `/ca/ca.crt`), `SIEVE_FILE`, `SIEVE_TEXT`, `SIEVE_OWN_FILE`, `SIEVE_OWN_DIR`, `SIEVE_APPLY_DRY_RUN=1`.
//! Exit code 1 on any error.

#![forbid(unsafe_code)]

use cmlf::apply::{Own, Server, looks_like_rule, run};
use cmlf::py::read_text;
use cmll::{Call, Client, Login, Secret, capability};
use serde_json::Value;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

struct Live(Client);

impl Server for Live {
    fn call(&mut self, calls: Vec<(&str, Value, &str)>) -> Result<Vec<Value>, String> {
        const USING: [&str; 4] = [
            capability::CORE,
            capability::STALWART,
            capability::SIEVE,
            capability::BLOB,
        ];
        let asked = calls.iter().map(|c| c.0).collect::<Vec<_>>().join(" + ");
        let failed = |e: cmll::Error| match e {
            // the call that was refused, not the first of the request
            cmll::Error::Method(m) => format!(
                "sieve: {}: {} {}",
                m.method,
                m.kind,
                m.description().unwrap_or_default()
            ),
            other => format!("sieve: {asked}: {other}"),
        };
        let calls: Vec<Call> = calls
            .into_iter()
            .map(|(method, args, id)| Call::new(method, args, id))
            .collect();
        self.0
            .call(&USING, &calls)
            .map_err(failed)?
            .into_iter()
            .map(|r| r.into_result().map_err(failed))
            .collect()
    }
}

fn var(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("sieve: {name} is not set"))
}

fn or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.into())
}

fn read(path: &Path) -> Result<String, String> {
    read_text(path).map_err(|e| format!("sieve: cannot read {}: {}", path.display(), e.kind()))
}

fn own_scripts(file: &str, dir: &str) -> Result<Vec<Own>, String> {
    if !Path::new(file).exists() {
        return Ok(Vec::new());
    }
    let declaration: serde_json::Map<String, Value> = serde_json::from_str(&read(Path::new(file))?)
        .map_err(|_| format!("sieve: {file} is not a JSON object"))?;
    let mut out = Vec::new();
    for (account, d) in declaration {
        if account.starts_with('_') {
            continue;
        }
        let (Some(script), Some(name)) = (d["file"].as_str(), d["name"].as_str()) else {
            return Err(format!("sieve: {file}: an entry lacks `file` or `name`"));
        };
        out.push(Own {
            account,
            name: name.to_owned(),
            text: read(&Path::new(dir).join(script))?,
        });
    }
    Ok(out)
}

fn apply() -> Result<(), String> {
    let base = var("STALWART_URL")?;
    let admin = var("STALWART_RECOVERY_ADMIN")?;
    if admin.is_empty() {
        return Err("sieve: the admin credential is empty".into());
    }
    let dry = std::env::var("SIEVE_APPLY_DRY_RUN").is_ok_and(|v| v == "1");
    let file = or("SIEVE_FILE", "/code/plusaddress-autofolder.sieve");
    // A run by hand passes the text; the job reads the mounted file.
    let rule = match std::env::var("SIEVE_TEXT") {
        Ok(text) if !text.is_empty() => text,
        _ => read(Path::new(&file))?,
    };
    if !looks_like_rule(&rule) {
        return Err(format!(
            "sieve: {file} does not look like the plus-address rule"
        ));
    }

    let (user, password) = admin.split_once(':').unwrap_or((&admin, ""));
    // The server names its public address in the session; the requests stay on the one given here.
    let session = format!("{}/.well-known/jmap", base.trim_end_matches('/'));
    let mut login = Login::basic(&session, user, Secret::new(password))
        .keep_origin()
        .timeout(Duration::from_secs(60))
        .retry(0, Duration::ZERO);
    let ca = or("STALWART_CA", "/ca/ca.crt");
    if base.starts_with("https") && !ca.is_empty() {
        let pem = std::fs::read(&ca)
            .map_err(|e| format!("sieve: cannot read the CA file {ca}: {}", e.kind()))?;
        login = login.ca_pem(pem);
    }
    let client = Client::connect(&login).map_err(|e| format!("sieve: cannot sign in: {e}"))?;
    let client = if dry { client.read_only() } else { client };

    let own_file = or("SIEVE_OWN_FILE", "/code/sieve-own.json");
    let own_dir = or("SIEVE_OWN_DIR", "/code");
    run(
        &mut Live(client),
        rule,
        || own_scripts(&own_file, &own_dir),
        dry,
        &mut std::io::stdout(),
    )
}

fn main() -> ExitCode {
    match apply() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
