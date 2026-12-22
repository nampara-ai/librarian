use super::{REQUEST_LIMIT, Request, answer, decode, library::Desk};
use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request as HttpRequest, Response, StatusCode,
    body::{Bytes, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::json;
use std::{
    convert::Infallible,
    io::{self, BufRead, IsTerminal},
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    sync::{Semaphore, mpsc, oneshot},
    time::timeout,
};
use zeroize::Zeroizing;

struct Pass {
    code: Zeroizing<String>,
    key: Zeroizing<String>,
    issued: Instant,
    used: Instant,
    attempts: u8,
}

impl Pass {
    fn new(host: &str) -> Result<Self> {
        let mut bytes = Zeroizing::new([0u8; 36]);
        getrandom::fill(bytes.as_mut())
            .map_err(|_| anyhow::anyhow!("Cannot create a private pairing code"))?;
        let code = Zeroizing::new(format!(
            "{:08}",
            u32::from_le_bytes(bytes[0..4].try_into()?) % 100_000_000
        ));
        eprintln!(
            "\nLibrarian   http://{host}/\n\nEnter this code within five minutes: {}\n\nPair only in your own browser or private Cursive Portal. A paired page can open libraries, read files and start jobs on this computer.\nKeep this terminal private. Press Return here for a new code and revoke the last page. Ctrl+C ends sharing.\n",
            code.as_str()
        );
        Ok(Self {
            code,
            key: Zeroizing::new(URL_SAFE_NO_PAD.encode(&bytes[4..])),
            issued: Instant::now(),
            used: Instant::now(),
            attempts: 5,
        })
    }

    fn deadline(&self) -> Option<Instant> {
        if self.key.is_empty() {
            return None;
        }
        Some(if self.code.is_empty() {
            (self.used + Duration::from_secs(1800)).min(self.issued + Duration::from_secs(28800))
        } else {
            self.issued + Duration::from_secs(300)
        })
    }

    fn revoke(&mut self) {
        self.key = Zeroizing::default();
        self.code = Zeroizing::default();
        self.attempts = 0;
    }

    fn pair(&mut self, candidate: &[u8]) -> Option<String> {
        if self.attempts == 0
            || self.code.is_empty()
            || self.deadline().is_none_or(|at| at <= Instant::now())
        {
            return None;
        }
        self.attempts -= 1;
        if !bool::from(self.code.as_bytes().ct_eq(candidate)) {
            return None;
        }
        self.code = Zeroizing::default();
        self.used = Instant::now();
        Some(self.key.to_string())
    }

    fn verify(&mut self, key: &[u8], activity: bool) -> bool {
        if !self.code.is_empty()
            || self.deadline().is_none_or(|at| at <= Instant::now())
            || !bool::from(self.key.as_bytes().ct_eq(key))
        {
            return false;
        }
        if activity {
            self.used = Instant::now();
        }
        true
    }
}

type Reply = Response<Full<Bytes>>;
type Jobs = mpsc::Sender<(Input, oneshot::Sender<Reply>)>;
enum Input {
    Pair(Zeroizing<Vec<u8>>),
    Call(Zeroizing<Vec<u8>>, Request),
}

fn response(status: StatusCode, mime: &str, data: impl Into<Bytes>) -> Reply {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .header("referrer-policy", "no-referrer")
        .header("x-content-type-options", "nosniff")
        .header("cross-origin-resource-policy", "same-origin")
        .header("cross-origin-opener-policy","same-origin")
        .header("x-frame-options","DENY")
        .header("permissions-policy","camera=(), geolocation=(), microphone=()")
        .header("content-security-policy", "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'; object-src 'none'")
        .body(Full::new(data.into()))
        .expect("fixed response headers")
}

fn refused(status: StatusCode) -> Reply {
    response(status, "text/plain", "Request declined")
}

fn asset(path: &str) -> Reply {
    let (kind, data) = match path {
        "/" => ("text/html; charset=utf-8", include_str!("web/index.html")),
        "/app.css" => ("text/css; charset=utf-8", include_str!("web/app.css")),
        "/app.js" => ("text/javascript; charset=utf-8", include_str!("web/app.js")),
        "/library.js" => (
            "text/javascript; charset=utf-8",
            include_str!("web/library.js"),
        ),
        "/reader.js" => (
            "text/javascript; charset=utf-8",
            include_str!("web/reader.js"),
        ),
        "/edition.js" => (
            "text/javascript; charset=utf-8",
            include_str!("web/edition.js"),
        ),
        "/setup.js" => (
            "text/javascript; charset=utf-8",
            include_str!("web/setup.js"),
        ),
        "/jobs.js" => (
            "text/javascript; charset=utf-8",
            include_str!("web/jobs.js"),
        ),
        "/bridge.js" => (
            "text/javascript; charset=utf-8",
            include_str!("web/bridge.js"),
        ),
        _ => return refused(StatusCode::NOT_FOUND),
    };
    response(StatusCode::OK, kind, data)
}

async fn handle(req: HttpRequest<Incoming>, host: &str, send: Jobs) -> Reply {
    let h = req.headers();
    let uri = req.uri();
    if uri.authority().is_some()
        || uri.scheme().is_some()
        || uri.query().is_some()
        || h.get_all(header::HOST).iter().count() != 1
        || h.get(header::HOST)
            .is_none_or(|v| v.as_bytes() != host.as_bytes())
    {
        return refused(StatusCode::FORBIDDEN);
    }
    if req.method() == Method::GET {
        return asset(uri.path());
    }
    let pair = uri.path() == "/pair";
    if req.method() != Method::POST
        || !(pair || uri.path() == "/request")
        || h.get_all(header::ORIGIN).iter().count() != 1
        || h.get(header::ORIGIN)
            .is_none_or(|v| v.as_bytes() != format!("http://{host}").as_bytes())
        || h.get(header::CONTENT_TYPE)
            .is_none_or(|v| v.as_bytes() != b"application/json")
    {
        return refused(StatusCode::FORBIDDEN);
    }
    let auth = h
        .get(header::AUTHORIZATION)
        .and_then(|v| v.as_bytes().strip_prefix(b"Bearer "))
        .unwrap_or_default();
    if !pair && auth.len() != 43 {
        return refused(StatusCode::UNAUTHORIZED);
    }
    let key = Zeroizing::new(auth.to_vec());
    let max = if pair { 96 } else { REQUEST_LIMIT };
    let Ok(Ok(data)) = timeout(
        Duration::from_secs(7),
        Limited::new(req.into_body(), max).collect(),
    )
    .await
    else {
        return refused(StatusCode::PAYLOAD_TOO_LARGE);
    };
    let data = data.to_bytes();
    let op = if pair {
        let Ok(code) = serde_json::from_slice::<String>(&data) else {
            return refused(StatusCode::BAD_REQUEST);
        };
        Input::Pair(Zeroizing::new(code.into_bytes()))
    } else if let Some(r) = decode(&data) {
        Input::Call(key, r)
    } else {
        return refused(StatusCode::BAD_REQUEST);
    };
    let (tx, rx) = oneshot::channel();
    if send.try_send((op, tx)).is_err() {
        return refused(StatusCode::TOO_MANY_REQUESTS);
    }
    rx.await
        .unwrap_or_else(|_| refused(StatusCode::SERVICE_UNAVAILABLE))
}

async fn listen(listener: TcpListener, host: Arc<str>, send: Jobs) -> Result<()> {
    let capacity = Arc::new(Semaphore::new(8));
    loop {
        let (io, peer) = listener.accept().await?;
        let Ok(hold) = capacity.clone().try_acquire_owned() else {
            continue;
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        let host = Arc::clone(&host);
        let request = send.clone();
        tokio::spawn(async move {
            let _permit = hold;
            let service = service_fn(move |req| {
                let host = host.clone();
                let wire = request.clone();
                async move { Ok::<_, Infallible>(handle(req, &host, wire).await) }
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(6))
                .max_headers(48)
                .keep_alive(false)
                .serve_connection(TokioIo::new(io), service)
                .await;
        });
    }
}

pub(super) async fn run(desk: &mut Desk) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        bail!("Run librarian gui at an interactive terminal to keep the one-time code out of logs");
    }
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .context("Cannot open a local browser window")?;
    let host = listener.local_addr()?.to_string();
    let mut pass = Pass::new(&host)?;
    let (send, mut receive) = mpsc::channel(8);
    let mut server = tokio::spawn(listen(listener, Arc::from(host.clone()), send.clone()));
    let (renew, mut renewals) = mpsc::channel(1);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(1..) = input.skip_until(b'\n') {
            if renew.blocking_send(()).is_err() {
                break;
            }
        }
    });
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    loop {
        let expires = pass.deadline();
        let message = tokio::select! {
            biased;
            stopped = &mut stop => {stopped?; break;},
            result = &mut server => return result?,
            renewed = renewals.recv() => {
                if renewed.is_none() {break;}
                desk.end_page();
                pass = Pass::new(&host)?;
                continue;
            }
            _ = async {
                if let Some(at) = expires {
                    tokio::time::sleep_until(at.into()).await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                pass.revoke();
                desk.end_page();
                continue;
            }
            next = receive.recv() => next,
        };
        let Some((op, reply)) = message else { break };
        let result = match op {
            Input::Pair(code) => match pass.pair(&code) {
                Some(key) => response(
                    StatusCode::OK,
                    "application/json",
                    json!({"key":key}).to_string(),
                ),
                None => refused(StatusCode::UNAUTHORIZED),
            },
            Input::Call(key, r) if pass.verify(&key, r.action != "connection") => {
                if r.action == "disconnect" || r.action == "connection" {
                    if r.action == "disconnect" {
                        pass.revoke();
                        desk.end_page();
                    }
                    response(
                        StatusCode::OK,
                        "application/json",
                        json!({"id":r.id,"result":{}}).to_string(),
                    )
                } else {
                    response(StatusCode::OK, "application/json", answer(desk, r).await)
                }
            }
            _ => refused(StatusCode::UNAUTHORIZED),
        };
        let _ = reply.send(result);
    }
    server.abort();
    Ok(())
}
