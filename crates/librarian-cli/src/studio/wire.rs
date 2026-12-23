use std::io::{self, BufRead, Read, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

// Limits count JSON bytes, excluding the required LF.
const MAX_INPUT: usize = 16 * 1024 * 1024;
const MAX_REPLY: usize = 48 * 1024 * 1024;
const MAX_ID: u64 = (1 << 53) - 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    id: u64,
    request: T,
}

#[derive(Serialize)]
struct Reply {
    id: Option<u64>,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

impl Reply {
    fn failure(id: Option<u64>, error: Value) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(error),
        }
    }

    fn rejected(code: &str, message: &str) -> Self {
        Self::failure(
            None,
            json!({"code": code, "message": message, "outcome": "not_committed"}),
        )
    }
}

pub(super) fn run<T: DeserializeOwned>(
    mut dispatch: impl FnMut(T) -> Result<Value, Value>,
) -> anyhow::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut row = Vec::new();
    let mut encoded = ReplyBuffer(Vec::new());
    loop {
        row.clear();
        let count = input
            .by_ref()
            .take((MAX_INPUT + 1) as u64)
            .read_until(b'\n', &mut row)?;
        if count == 0 {
            return Ok(());
        }
        let reply = if row.last() == Some(&b'\n') {
            handle(&row, &mut dispatch)
        } else if count > MAX_INPUT {
            // Discard through this row's delimiter without storing the tail.
            input.skip_until(b'\n')?;
            Reply::rejected("request_too_large", "Request exceeds 16 MiB.")
        } else {
            Reply::rejected("truncated_request", "Request must end with a newline.")
        };

        // Never send a partial JSON prefix before checking the complete reply.
        encoded.0.clear();
        if serde_json::to_writer(&mut encoded, &reply).is_err() {
            let failure = Reply::failure(
                reply.id,
                json!({
                    "code": "response_too_large",
                    "message": "Response exceeds 48 MiB.",
                    "outcome": "unknown"
                }),
            );
            serde_json::to_writer(&mut output, &failure)?;
        } else {
            output.write_all(&encoded.0)?;
        }
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

fn handle<T: DeserializeOwned>(
    row: &[u8],
    dispatch: &mut impl FnMut(T) -> Result<Value, Value>,
) -> Reply {
    // Derived structs also accept positional arrays. Require an object on the wire.
    if !row.trim_ascii_start().starts_with(b"{") {
        return Reply::rejected("invalid_request", "Expected a session request object.");
    }
    let Ok(Envelope { id, request }) = serde_json::from_slice::<Envelope<T>>(row) else {
        return Reply::rejected("invalid_request", "Invalid session request.");
    };
    if !(1..=MAX_ID).contains(&id) {
        return Reply::rejected("invalid_request", "Expected a positive safe integer ID.");
    }
    match dispatch(request) {
        Ok(result) => Reply {
            id: Some(id),
            ok: true,
            result: Some(result),
            error: None,
        },
        Err(error) => Reply::failure(Some(id), error),
    }
}

struct ReplyBuffer(Vec<u8>);

impl Write for ReplyBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_REPLY - self.0.len() {
            return Err(io::Error::other("response too large"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
