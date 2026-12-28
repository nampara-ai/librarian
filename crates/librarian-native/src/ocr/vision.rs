use crate::studio::{diagnostics, runtime::Standalone};
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use flate2::{Compression, write::ZlibEncoder};
use image::{RgbImage, codecs::png};
use reqwest::{Response, StatusCode};
use std::{
    io::Write,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(240);
const FIRST_WORD: Duration = Duration::from_secs(3600);
const NEXT_WORD: Duration = Duration::from_secs(120);
const BEAT: Duration = Duration::from_secs(15);
const REVIVAL: Duration = Duration::from_secs(90);
const RETRY: Duration = Duration::from_secs(1);
const LONGEST_REPLY: usize = 4 << 20;

const CLOSED: &str = "</table>";
const LOOP: usize = 4000;
const LONGEST_ROUND: usize = LOOP / 20;
const FOLDER: &str = "vision";
pub const ROOM: u64 = 3 << 30;

pub struct Service {
    server: Option<Standalone>,
    endpoint: String,
}

impl Service {
    pub fn start(engines: &Path, program: Option<&Path>, threads: usize) -> Result<Self> {
        let model = crate::assets::locate(engines, FOLDER, "model.gguf")?;
        let projector = crate::assets::locate(engines, FOLDER, "projector.gguf")?;
        let program = program
            .map(Path::to_owned)
            .or_else(diagnostics::standalone_binary)
            .context("Careful reading needs the llama-server program of llama.cpp. Install it, or name it with --llama-server")?;
        let threads = u8::try_from(threads.max(1)).unwrap_or(u8::MAX);
        let server =
            apart(async move { Standalone::seeing(&program, &model, &projector, threads).await })?;
        Ok(Self {
            endpoint: server.endpoint(),
            server: Some(server),
        })
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        drop(self.server.take());
    }
}

fn apart<T: Send + 'static>(work: impl Future<Output = Result<T>> + Send + 'static) -> Result<T> {
    let done = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(work)
    });
    done.join()
        .map_err(|_| anyhow::anyhow!("The careful reader could not be started"))?
}

type Beat = Arc<dyn Fn() + Send + Sync>;

pub struct Vision {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    address: String,
    endpoint: String,
    beat: Beat,
}

pub struct Transcript {
    pub text: String,
    pub finished: bool,
}

impl Transcript {
    pub fn tables(&self) -> &str {
        let end = match self.text.rfind(CLOSED) {
            _ if self.finished => self.text.len(),
            Some(at) => at + CLOSED.len(),
            None => 0,
        };
        &self.text[..end]
    }

    pub fn blocks(&self) -> &str {
        let end = match self.text.rfind("\n![") {
            _ if self.finished => self.text.len(),
            Some(at) => at,
            None => 0,
        };
        &self.text[..end]
    }
}

fn circles(text: &[u8]) -> bool {
    let Some(from) = text.len().checked_sub(LOOP) else {
        return false;
    };
    let tail = &text[from..];
    let round = (1..=LONGEST_ROUND).any(|round| tail[round..] == tail[..LOOP - round]);
    let table = tail.windows(2).any(|pair| pair == b"<t");
    round || !table && packed(tail) < LOOP * 18 / 100
}

fn packed(text: &[u8]) -> usize {
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::default());
    let written = packer.write_all(text).and_then(|()| packer.finish());
    written.map_or(text.len(), |packed| packed.len())
}

impl Vision {
    pub fn again(&self) -> Result<Self> {
        Self::at(&self.endpoint, Arc::clone(&self.beat))
    }

    pub fn at(endpoint: &str, beat: Beat) -> Result<Self> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .timeout(PATIENCE);
        let (client, base) = match endpoint.strip_prefix("unix://") {
            #[cfg(unix)]
            Some(socket) => (
                client.unix_socket(std::path::PathBuf::from(socket)),
                "http://localhost",
            ),
            #[cfg(not(unix))]
            Some(_) => anyhow::bail!("A Unix socket cannot be used on this platform"),
            None => (client, endpoint.trim_end_matches('/')),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(Self {
            address: format!("{base}/v1/chat/completions"),
            client: client.build()?,
            runtime,
            endpoint: endpoint.to_owned(),
            beat,
        })
    }

    async fn attended<T>(&self, limit: Duration, work: impl Future<Output = T>) -> Result<T> {
        let mut work = std::pin::pin!(work);
        let begun = Instant::now();
        loop {
            match tokio::time::timeout(BEAT, work.as_mut()).await {
                Ok(done) => return Ok(done),
                Err(_) => {
                    ensure!(begun.elapsed() < limit, Unanswered);
                    (self.beat)();
                }
            }
        }
    }

    async fn ask(&self, request: &serde_json::Value, limit: Duration) -> Result<Response> {
        let mut absent: Option<Instant> = None;
        loop {
            let sent = self.client.post(&self.address).json(request);
            let fault = match sent.timeout(limit).send().await {
                Ok(reply) if reply.status() == StatusCode::SERVICE_UNAVAILABLE => {
                    anyhow::anyhow!("The careful reader is not ready")
                }
                Ok(reply) => return Ok(reply.error_for_status()?),
                Err(error) if error.is_connect() => error.into(),
                Err(error) => return Err(error.into()),
            };
            if absent.get_or_insert_with(Instant::now).elapsed() > REVIVAL {
                return Err(fault);
            }
            tokio::time::sleep(RETRY).await;
        }
    }

    fn persist<T>(&self, work: impl AsyncFn() -> Result<T>) -> Result<T> {
        let read = self.runtime.block_on(async {
            match work().await {
                Err(error) if !late(&error) => work().await,
                first => first,
            }
        });
        read.context("The careful reader did not answer")
    }

    pub fn transcribe(&self, image: &RgbImage, longest: usize) -> Result<Option<Transcript>> {
        crate::used::mark(FOLDER);
        let request = question(image, "grounding", longest, true)?;
        self.persist(async || {
            let asked = self.ask(&request, FIRST_WORD * 2);
            let mut reply = self.attended(FIRST_WORD, asked).await??;
            let (mut waiting, mut text, mut size) = (Vec::new(), String::new(), 0);
            let mut checked = 0;
            while let Some(part) = self.attended(NEXT_WORD, reply.chunk()).await?? {
                size += part.len();
                ensure!(size <= 16 * LONGEST_REPLY, "The reply is too long");
                waiting.extend_from_slice(&part);
                while let Some(end) = waiting.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = waiting.drain(..=end).collect();
                    let Some(data) = line.strip_prefix(b"data:") else {
                        continue;
                    };
                    let Ok(event) = serde_json::from_slice::<serde_json::Value>(data) else {
                        continue;
                    };
                    let choice = &event["choices"][0];
                    text.push_str(choice["delta"]["content"].as_str().unwrap_or(""));
                    let reason = choice["finish_reason"].as_str();
                    let mut circling = false;
                    if text.len() > checked + LOOP / 4 {
                        checked = text.len();
                        circling = circles(text.as_bytes());
                    }
                    if circling {
                        text.truncate(text.floor_char_boundary(text.len() - LOOP));
                    }
                    if reason.is_some() || circling {
                        let finished = reason == Some("stop") && !circling;
                        return Ok((!text.is_empty()).then_some(Transcript { text, finished }));
                    }
                }
                (self.beat)();
            }
            anyhow::bail!("The reply ended early")
        })
    }
}

fn late(error: &anyhow::Error) -> bool {
    let timed = error.downcast_ref::<reqwest::Error>();
    timed.is_some_and(reqwest::Error::is_timeout) || error.is::<Unanswered>()
}

#[derive(Debug)]
struct Unanswered;

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The careful reader does not answer")
    }
}

impl std::error::Error for Unanswered {}

fn question(
    image: &RgbImage,
    prompt: &str,
    longest: usize,
    stream: bool,
) -> Result<serde_json::Value> {
    let mut drawn = Vec::new();
    image.write_with_encoder(png::PngEncoder::new_with_quality(
        &mut drawn,
        png::CompressionType::Fast,
        png::FilterType::Sub,
    ))?;
    Ok(serde_json::json!({
        "temperature": 0,
        "seed": 0,
        "stream": stream,
        "cache_prompt": false,
        "max_tokens": longest,
        "messages": [{"role": "user", "content": [
            {"type": "image_url", "image_url": {
                "url": format!("data:image/png;base64,{}", STANDARD.encode(&drawn)),
            }},
            {"type": "text", "text": prompt},
        ]}],
    }))
}

const SYMBOLS: [(&str, &str); 100] = [
    ("times", "×"),
    ("div", "÷"),
    ("pm", "±"),
    ("geq", "≥"),
    ("leq", "≤"),
    ("ge", "≥"),
    ("le", "≤"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("cdot", "·"),
    ("bullet", "•"),
    ("circ", "°"),
    ("degree", "°"),
    ("dagger", "†"),
    ("ddagger", "‡"),
    ("ldots", "…"),
    ("cdots", "…"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("checkmark", "✓"),
    ("square", "□"),
    ("quad", " "),
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "ϑ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "φ"),
    ("varphi", "φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    ("ne", "≠"),
    ("sim", "~"),
    ("equiv", "≡"),
    ("in", "∈"),
    ("to", "→"),
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("int", "∫"),
    ("iint", "∬"),
    ("sum", "∑"),
    ("prod", "∏"),
    ("sqrt", "√"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("subset", "⊂"),
    ("prime", "′"),
    ("Rightarrow", "⇒"),
    ("leftrightarrow", "↔"),
    ("star", "⋆"),
    ("ast", "*"),
    ("dollar", "$"),
    ("mid", "|"),
    ("ell", "ℓ"),
    ("sin", "sin"),
    ("cos", "cos"),
    ("tan", "tan"),
    ("cot", "cot"),
    ("sec", "sec"),
    ("csc", "csc"),
    ("log", "log"),
    ("ln", "ln"),
    ("exp", "exp"),
    ("lim", "lim"),
    ("max", "max"),
    ("min", "min"),
    ("det", "det"),
    ("dim", "dim"),
    ("arg", "arg"),
    ("sinh", "sinh"),
    ("cosh", "cosh"),
    ("tanh", "tanh"),
];

fn opens(rest: &str) -> bool {
    rest.split_once('$').is_some_and(|(inside, _)| {
        let marks = inside.contains(['\\', '^', '_', '=', '{']);
        !inside.is_empty() && (marks || inside.chars().count() <= 3)
    })
}

pub(super) fn plain(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    let mut formula = false;
    while let Some(letter) = rest.chars().next() {
        let after = &rest[letter.len_utf8()..];
        rest = match letter {
            '\\' => {
                let name: &str = &after[..after
                    .find(|c: char| !c.is_ascii_alphabetic())
                    .unwrap_or(after.len())];
                if name.is_empty() {
                    let mark = after.chars().next();
                    match mark {
                        Some('(' | '[') => formula = true,
                        Some(')' | ']') => formula = false,
                        Some(mark @ ('%' | '$' | '&' | '#' | '_' | '{' | '}')) => text.push(mark),
                        Some(',' | ';' | ' ') => text.push(' '),
                        Some(mark) => text.extend(['\\', mark]),
                        None => text.push('\\'),
                    }
                    &after[mark.map_or(0, char::len_utf8)..]
                } else {
                    if let Some((_, symbol)) = SYMBOLS.iter().find(|(known, _)| *known == name) {
                        text.push_str(symbol);
                    }
                    after[name.len()..].trim_start_matches(' ')
                }
            }
            '$' if formula || opens(after) => {
                formula = !formula;
                after
            }
            // Keep a fraction bar. Without it two numbers become one.
            '}' if formula && after.starts_with('{') => {
                text.push('/');
                after
            }
            '^' | '_' | '{' | '}' if formula => after,
            _ => {
                text.push(letter);
                after
            }
        };
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
