//! Compiles a Sieve script and runs it against a message the way the mail server runs the Sieve scripts of its users: the same interpreter (the crate `sieve-rs` at the
//! server's release tag), the capabilities and limits the server gives a user script by default (Stalwart's `SieveUserInterpreter` defaults, crates/registry
//! `structs_impl.rs`; this deployment does not declare that object, so the defaults apply). What the server does with the resulting actions (it files into the
//! mailbox path, creating the missing levels) is the server's own code and is not part of this crate; `Outcome` reports the actions.
use sieve::{
    Compiler, Context, Envelope, Handler, MessageSource, Recipient, Reply, Runtime, SieveAction,
    Status, compiler::grammar::Capability, runtime::Arena,
};

/// What a run did with the message.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The folder names of every `fileinto`, in order, as the script gave them (the server splits them at "/").
    pub fileinto: Vec<String>,
    /// True when the script created the implicit keep or an explicit `keep` (the mail stays in the Inbox).
    pub keep: bool,
    /// The addresses of every `redirect`, in order.
    pub redirect: Vec<String>,
}

#[derive(Default)]
struct Collect {
    out: Outcome,
}

impl<'x> Handler<'x> for Collect {
    fn action(&mut self, _ctx: &Context<'x>, action: SieveAction<'x>) -> Reply<()> {
        match action {
            SieveAction::FileInto { folder, create, .. } => {
                assert!(create, "the rule files with :create");
                self.out.fileinto.push(folder.to_string());
            }
            SieveAction::Keep { .. } => self.out.keep = true,
            SieveAction::SendMessage {
                source: MessageSource::Redirect,
                recipient: Recipient::Address(address),
                ..
            } => self.out.redirect.push(address.to_string()),
            _ => {}
        }
        Reply::Ready(())
    }
}

/// The compiler of the server for a user script (`Scripting::parse` in crates/common/src/config/mailstore/scripts.rs).
pub fn compiler() -> Compiler {
    Compiler::new()
        .with_max_script_size(524288)
        .with_max_string_size(8192)
        .with_max_variable_name_size(32)
        .with_max_nested_blocks(15)
        .with_max_nested_tests(15)
        .with_max_nested_foreverypart(3)
        .with_max_match_variables(30)
        .with_max_local_variables(128)
        .with_max_header_size(1024)
        .with_max_includes(3)
        .without_capability(Capability::ImapSieve)
        .without_unknown_capabilities()
}

/// The runtime of the server for a user script.
pub fn runtime() -> Runtime {
    Runtime::new()
        .with_max_nested_includes(3)
        .with_cpu_limit(5000)
        .with_max_variable_size(4096)
        .with_max_redirects(1)
        .with_max_received_headers(50)
        .with_max_header_size(1024)
        .with_max_out_messages(3)
        .with_capability(Capability::Expressions)
        .without_capability(Capability::ImapSieve)
        .with_valid_notification_uri("mailto")
}

/// A plain message with a To header (the header the script must not trust) and a body.
pub fn message(to_header: &str) -> Vec<u8> {
    format!(
        "From: Someone <someone@sender.example>\r\nTo: {to_header}\r\nSubject: test\r\nMessage-ID: <1@sender.example>\r\n\r\nbody\r\n"
    )
    .into_bytes()
}

/// Compiles `script` and runs it for a message to `envelope_to` (the recipient of the SMTP envelope). Err carries the compile or run error text.
pub fn run(script: &str, raw_message: &[u8], envelope_to: &str) -> Result<Outcome, String> {
    let compiled = compiler()
        .compile(script.as_bytes())
        .map_err(|e| format!("compile: {e}"))?;
    let runtime = runtime();
    let mut arena = Arena::new();
    let mut ctx = runtime.filter(raw_message, &compiled, &mut arena);
    ctx.set_envelope(Envelope::From, "someone@sender.example");
    ctx.set_envelope(Envelope::To, envelope_to);
    let mut handler = Collect::default();
    match ctx.run(&mut handler).map_err(|e| format!("run: {e:?}"))? {
        Status::Finished => Ok(handler.out),
        Status::Pending => Err("run: the script waits for input".to_string()),
    }
}
