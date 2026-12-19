//! The declared plus-address rule (rules/plusaddress-autofolder.sieve), run in the server's Sieve interpreter. Each case is a recipient of the SMTP envelope
//! and the folder the rule asks the server to file into (the server splits it at "/" and creates the missing levels).
use engine::{Outcome, message, run};
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rule() -> String {
    std::fs::read_to_string(root().join("rules/plusaddress-autofolder.sieve"))
        .expect("the rule file")
}

fn filed(envelope_to: &str) -> Vec<String> {
    run(&rule(), &message(envelope_to), envelope_to)
        .expect("the rule runs")
        .fileinto
}

fn one(folder: &str) -> Vec<String> {
    vec![folder.to_string()]
}

const NONE: Vec<String> = Vec::new();

#[test]
fn no_detail_stays_in_the_inbox() {
    let out = run(&rule(), &message("user@d.example"), "user@d.example").unwrap();
    assert_eq!(
        out,
        Outcome {
            fileinto: NONE,
            keep: true,
            redirect: NONE
        }
    );
}

#[test]
fn empty_detail_stays_in_the_inbox() {
    assert_eq!(filed("user+@d.example"), NONE);
}

#[test]
fn one_level() {
    assert_eq!(filed("user+paypal@d.example"), one("paypal"));
}

#[test]
fn two_levels() {
    assert_eq!(filed("user+a+b@d.example"), one("a/b"));
}

#[test]
fn three_levels() {
    assert_eq!(filed("user+a+b+c@d.example"), one("a/b/c"));
}

#[test]
fn six_levels() {
    assert_eq!(filed("user+a+b+c+d+e+f@d.example"), one("a/b/c/d/e/f"));
}

#[test]
fn ten_levels_are_the_deepest_path() {
    assert_eq!(
        filed("user+a+b+c+d+e+f+g+h+i+j@d.example"),
        one("a/b/c/d/e/f/g/h/i/j")
    );
}

#[test]
fn beyond_the_depth_the_rest_joins_the_last_level() {
    assert_eq!(
        filed("user+a+b+c+d+e+f+g+h+i+j+k@d.example"),
        one("a/b/c/d/e/f/g/h/i/j+k")
    );
    assert_eq!(
        filed("user+a+b+c+d+e+f+g+h+i+j+k+l+m@d.example"),
        one("a/b/c/d/e/f/g/h/i/j+k+l+m")
    );
    // levels longer than one character, and a long tail
    assert_eq!(
        filed("user+aa+bb+cc+dd+ee+ff+gg+hh+ii+jj+kk+ll+mm+nn+oo+pp@d.example"),
        one("aa/bb/cc/dd/ee/ff/gg/hh/ii/jj+kk+ll+mm+nn+oo+pp")
    );
}

#[test]
fn empty_levels_in_the_tail_do_not_count_toward_the_depth() {
    assert_eq!(
        filed("user+a++b+++c+d+e+f+g+h+i+j++++k@d.example"),
        one("a/b/c/d/e/f/g/h/i/j+k")
    );
}

#[test]
fn the_same_name_asks_for_the_same_folder_and_case_is_kept_as_written() {
    // The server reuses an existing folder whatever its case (mailbox_by_folded_path); the rule asks with the name as written.
    assert_eq!(filed("user+PayPal@d.example"), one("PayPal"));
    assert_eq!(filed("user+paypal@d.example"), one("paypal"));
    assert_eq!(
        filed("user+PayPal+Receipts@d.example"),
        one("PayPal/Receipts")
    );
}

#[test]
fn the_local_part_before_the_first_plus_is_the_user() {
    assert_eq!(filed("USER+A@d.example"), one("A"));
    assert_eq!(filed("a.b+c@d.example"), one("c"));
}

#[test]
fn empty_levels_are_left_out() {
    assert_eq!(filed("user+a++b@d.example"), one("a/b"));
    assert_eq!(filed("user++a@d.example"), one("a"));
    assert_eq!(filed("user+a+@d.example"), one("a"));
    assert_eq!(filed("user++a+@d.example"), one("a"));
    assert_eq!(filed("user+a+++++b@d.example"), one("a/b"));
    assert_eq!(filed("user+++@d.example"), NONE);
    assert_eq!(filed("user+@d.example"), NONE);
}

#[test]
fn a_run_of_empty_levels_of_any_length_closes() {
    for n in [2usize, 3, 4, 5, 7, 8, 9, 16, 17, 33, 64, 100, 1000, 2000] {
        let rcpt = format!("user+a{}b@d.example", "+".repeat(n));
        assert_eq!(filed(&rcpt), one("a/b"), "a run of {n} plus signs");
    }
}

#[test]
fn the_longest_name_the_variable_holds() {
    // 4096 characters is the size of a script variable; a name of more than that is cut by the interpreter, which is no concern of the rule (an address is limited far below).
    let rcpt = format!("user+a{}b@d.example", "+".repeat(4000));
    assert_eq!(filed(&rcpt), one("a/b"));
}

#[test]
fn the_separator_of_the_server_inside_a_level_becomes_an_underscore() {
    assert_eq!(filed("user+a/b+c@d.example"), one("a_b/c"));
    assert_eq!(filed("user+/+c@d.example"), one("_/c"));
    assert_eq!(filed("user+//@d.example"), one("__"));
}

#[test]
fn an_envelope_recipient_the_interpreter_does_not_show_stays_in_the_inbox() {
    // A blank, a quote or a non-ASCII character in the address: the interpreter drops such an envelope recipient (parse_envelope_address), so no script sees it.
    for rcpt in [
        "\"user+my folder\"@d.example",
        "user+ünï+日本@d.example",
        "user+a b@d.example",
    ] {
        let out = run(&rule(), &message(rcpt), rcpt).unwrap();
        assert_eq!(out.fileinto, NONE, "{rcpt}");
        assert!(out.keep, "{rcpt}");
    }
}

#[test]
fn a_control_character_is_passed_on_and_the_server_keeps_the_mail_in_the_inbox() {
    // validate_mailbox_name refuses it and create_mailbox_path then answers None, which file_into turns into the Inbox (crates/email/src/sieve/ingest.rs).
    assert_eq!(filed("user+a\u{1}b@d.example"), one("a\u{1}b"));
}

#[test]
fn levels_of_dots_are_filed_as_written() {
    // The server accepts them as folder names (validate_mailbox_name only refuses control characters and names longer than maxMailboxNameLength).
    assert_eq!(filed("user+..+b@d.example"), one("../b"));
    assert_eq!(filed("user+.@d.example"), one("."));
}

#[test]
fn a_very_long_level_is_passed_on() {
    // The rule does not cut a name: the server refuses a level of more than maxMailboxNameLength (255) bytes and leaves the mail in the Inbox, it never drops it.
    let level = "x".repeat(300);
    assert_eq!(filed(&format!("user+{level}@d.example")), one(&level));
}

#[test]
fn the_envelope_recipient_counts_not_the_header() {
    // sent to a plain address, the To header names another address with a detail (a mail that came by Bcc or through a list): no filing
    let out = run(&rule(), &message("other+b@d.example"), "user@d.example").unwrap();
    assert_eq!(out.fileinto, NONE);
    assert!(out.keep);
    // the envelope names the detail, the header does not
    let out = run(&rule(), &message("list@d.example"), "user+a+b@d.example").unwrap();
    assert_eq!(out.fileinto, one("a/b"));
    // both name a detail: the envelope's
    let out = run(
        &rule(),
        &message("user+header@d.example"),
        "user+envelope@d.example",
    )
    .unwrap();
    assert_eq!(out.fileinto, one("envelope"));
}

#[test]
fn the_rule_stays_inside_the_limits_of_a_user_script() {
    // The compiler and runtime of the test carry the server's limits (cpu 5000, 15 nested blocks, 128 local variables, 30 match variables); the worst case must still finish.
    let rcpt = format!("user+{}@d.example", ["ab"; 40].join("+"));
    let out = run(&rule(), &message(&rcpt), &rcpt).unwrap();
    assert_eq!(out.fileinto.len(), 1);
}

// ---- the generated scripts: the rule as the tail of the two per-account scripts ----

fn generate(plus_rule: &str) -> (String, String) {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp = std::env::temp_dir().join(format!("cmlf-engine-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let p = |n: &str| tmp.join(n);
    std::fs::write(
        p("redirect.json"),
        r#"{"recipient":"me@d.example","target_local":"box","target_domain":"d.example","default":"misc","senders":[{"domain":"shop.example","bucket":"shop"}]}"#,
    )
    .unwrap();
    std::fs::write(
        p("folder.json"),
        r#"{"senders":[{"from_contains":["news@","digest@"],"folder":"News"}]}"#,
    )
    .unwrap();
    std::fs::write(p("plus.sieve"), plus_rule).unwrap();
    let status = Command::new("python3")
        .args(["-I", root().join("tools/cmlf-rule-gen").to_str().unwrap()])
        .env("CMLF_REDIRECT_TABLE", p("redirect.json"))
        .env("CMLF_FOLDER_TABLE", p("folder.json"))
        .env("CMLF_PLUS_RULE", p("plus.sieve"))
        .env("CMLF_REDIRECT_OUT", p("r.sieve"))
        .env("CMLF_FOLDER_OUT", p("f.sieve"))
        .env("CMLF_REDIRECT_NOTE", "test")
        .env("CMLF_FOLDER_NOTE", "test")
        .status()
        .expect("python3 runs");
    assert!(status.success(), "cmlf-rule-gen failed");
    let out = (
        std::fs::read_to_string(p("r.sieve")).unwrap(),
        std::fs::read_to_string(p("f.sieve")).unwrap(),
    );
    std::fs::remove_dir_all(&tmp).unwrap();
    out
}

fn message_from(from: &str, to: &str) -> Vec<u8> {
    format!("From: {from}\r\nTo: {to}\r\nSubject: test\r\nMessage-ID: <1@sender.example>\r\n\r\nbody\r\n").into_bytes()
}

#[test]
fn the_generated_redirect_script_files_by_the_rule_for_other_addresses() {
    let (redirect, _) = generate(&rule());
    // the plain address of the account: redirected by sender, never filed
    let out = run(
        &redirect,
        &message_from("a@shop.example", "me@d.example"),
        "me@d.example",
    )
    .unwrap();
    assert_eq!(out.redirect, one("box+shop@d.example"));
    assert_eq!(out.fileinto, NONE);
    let out = run(
        &redirect,
        &message_from("a@other.example", "me@d.example"),
        "me@d.example",
    )
    .unwrap();
    assert_eq!(out.redirect, one("box+misc@d.example"));
    // another address of the account with a detail: filed through the folders
    let out = run(
        &redirect,
        &message_from("a@shop.example", "x+a+b@d.example"),
        "x+a+b@d.example",
    )
    .unwrap();
    assert_eq!(out.redirect, NONE);
    assert_eq!(out.fileinto, one("a/b"));
}

#[test]
fn the_generated_folder_script_files_by_sender_first_then_by_the_rule() {
    let (_, folder) = generate(&rule());
    let out = run(
        &folder,
        &message_from("news@x.example", "box+a+b@d.example"),
        "box+a+b@d.example",
    )
    .unwrap();
    assert_eq!(out.fileinto, one("News"));
    let out = run(
        &folder,
        &message_from("a@x.example", "box+a+b@d.example"),
        "box+a+b@d.example",
    )
    .unwrap();
    assert_eq!(out.fileinto, one("a/b"));
    let out = run(
        &folder,
        &message_from("a@x.example", "box@d.example"),
        "box@d.example",
    )
    .unwrap();
    assert_eq!(out.fileinto, NONE);
    assert!(out.keep);
    let out = run(
        &folder,
        &message_from("a@x.example", "box+misc@d.example"),
        "box+misc@d.example",
    )
    .unwrap();
    assert_eq!(out.fileinto, one("misc"));
}

// ---- what the interpreter gives a user script (the reasons for the shape of the rule) ----

#[test]
fn the_detail_of_the_interpreter_is_the_part_after_the_last_plus() {
    // With `:detail` the old rule filed user+a+b+c into the folder "c".
    let old = "require [\"fileinto\", \"subaddress\", \"variables\", \"mailbox\"];\nif address :detail :matches \"to\" \"*\" { fileinto :create \"${1}\"; }\n";
    for (rcpt, folder) in [
        ("user+c@d.example", "c"),
        ("user+a+b@d.example", "b"),
        ("user+a+b+c@d.example", "c"),
    ] {
        let out = run(old, &message(rcpt), rcpt).unwrap();
        assert_eq!(out.fileinto, one(folder), "{rcpt}");
    }
}

#[test]
fn the_user_script_has_no_loop_so_the_rule_is_straight_line() {
    // `while` (vnd.stalwart.while) is given to the server's own scripts, not to the scripts of users.
    let script =
        "require [\"vnd.stalwart.while\", \"vnd.stalwart.expressions\"];\nwhile \"false\" { }\n";
    let err = run(script, &message("a@d.example"), "a@d.example").unwrap_err();
    assert!(err.contains("While"), "{err}");
}
