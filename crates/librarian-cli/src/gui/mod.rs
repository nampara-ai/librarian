pub(super) mod library;
mod portal;

use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
    path::PathBuf,
};

const REQUEST_LIMIT: usize = 256 * 1024;
const REPLY_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: Value,
    action: String,
    params: Value,
}

fn decode(bytes: &[u8]) -> Option<Request> {
    if bytes.len() > REQUEST_LIMIT {
        return None;
    }
    let r: Request = serde_json::from_slice(bytes).ok()?;
    let valid = r.id.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991)
        || r.id
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 96);
    (valid && !r.action.is_empty() && r.action.len() <= 64 && r.params.is_object()).then_some(r)
}

async fn answer(desk: &mut library::Desk, r: Request) -> Vec<u8> {
    let mut body = match desk.request(&r.action, r.params).await {
        Ok(result) => json!({"id":r.id,"result":result}),
        Err(error) => json!({"id":r.id,"error":error.to_string()}),
    };
    if desk.report_setup(&r.action) {
        body["pending_setup"] = json!(desk.pending_setup());
    }
    match serde_json::to_vec(&body) {
        Ok(bytes) if bytes.len() <= REPLY_LIMIT => bytes,
        _ => json!({
            "id":r.id,
            "error":"That reply is too large. Refresh before repeating a change, then request a smaller selection."
        }).to_string().into_bytes(),
    }
}

pub(super) async fn run(
    library: Option<PathBuf>,
    config: Option<PathBuf>,
    pipe: bool,
) -> Result<()> {
    let mut desk = library::Desk::new(library, config, pipe);
    if !pipe {
        return portal::run(&mut desk).await;
    }
    if io::stdin().is_terminal() || io::stdout().is_terminal() {
        bail!(
            "The desktop connection requires private pipes. Run librarian gui for a browser window."
        );
    }
    let mut input = io::stdin().lock();
    let mut line = zeroize::Zeroizing::new(Vec::with_capacity(REQUEST_LIMIT + 2));
    loop {
        zeroize::Zeroize::zeroize(&mut *line);
        if input
            .by_ref()
            .take((REQUEST_LIMIT + 1) as u64)
            .read_until(b'\n', &mut line)?
            == 0
        {
            break;
        }
        if line.pop() != Some(b'\n') {
            bail!("The desktop connection sent an incomplete or oversized message");
        }
        let Some(r) = decode(&line) else {
            bail!("Invalid desktop message");
        };
        let reply = answer(&mut desk, r).await;
        let mut out = io::stdout().lock();
        out.write_all(&reply)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}
