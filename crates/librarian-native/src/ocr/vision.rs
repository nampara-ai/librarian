use crate::studio::{diagnostics, runtime::Standalone};
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{RgbImage, codecs::png};
use reqwest::{Response, StatusCode};
use std::{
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

    pub fn transcribe(&self, image: &RgbImage, longest: usize) -> Result<Option<String>> {
        crate::parse::usage::record(FOLDER);
        let request = question(image, "grounding", longest, true)?;
        self.persist(async || {
            let asked = self.ask(&request, FIRST_WORD * 2);
            let mut reply = self.attended(FIRST_WORD, asked).await??;
            let (mut waiting, mut text, mut size) = (Vec::new(), String::new(), 0);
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
                    if let Some(reason) = choice["finish_reason"].as_str() {
                        return Ok((reason == "stop").then_some(text));
                    }
                }
                (self.beat)();
            }
            anyhow::bail!("The reply ended early")
        })
    }

    pub fn read(&self, image: &RgbImage, longest: usize) -> Result<Vec<String>> {
        (self.beat)();
        crate::parse::usage::record(FOLDER);
        let request = question(image, "OCR:", longest, false)?;
        let reply = self.persist(async || {
            let mut reply = self.ask(&request, PATIENCE).await?;
            let mut body = Vec::new();
            while let Some(part) = reply.chunk().await? {
                body.extend_from_slice(&part);
                ensure!(body.len() <= LONGEST_REPLY, "The reply is too long");
            }
            Ok(serde_json::from_slice::<serde_json::Value>(&body)?)
        })?;
        let choice = &reply["choices"][0];
        let text = choice["message"]["content"]
            .as_str()
            .context("The careful reader returned no text")?;
        if choice["finish_reason"].as_str() != Some("stop") {
            return Ok(Vec::new());
        }
        let mut lines = Vec::new();
        let mut depth = 0usize;
        for line in text.lines() {
            if depth == 0
                && let Some(candidate) = plain(line)
            {
                lines.push(candidate);
                continue;
            }
            // A rejected display can span several lines. Its interior is not
            // a set of independent readings of the other strips on the sheet.
            for command in line.split('\\').skip(1) {
                match command.chars().next() {
                    Some('(' | '[') => depth += 1,
                    Some(')' | ']') => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
        Ok(lines)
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

const SYMBOLS: [(&str, &str); 22] = [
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
];

fn symbol(input: &str, raised: bool) -> Option<(&'static str, &str)> {
    let end = input
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(input.len());
    let (name, rest) = input.split_at(end);
    // A raised circle denotes degrees. A baseline circle can mean composition.
    if (raised && !matches!(name, "circ" | "degree" | "dagger" | "ddagger"))
        || (!raised && name == "circ")
    {
        return None;
    }
    let (_, sign) = SYMBOLS.iter().find(|(known, _)| *known == name)?;
    Some((*sign, rest.trim_start_matches(' ')))
}

// Paddle can skip an entire candidate. A partial one can still score well
// against the strip, even when dropping a fraction bar has joined two numbers.
fn plain(line: &str) -> Option<String> {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    let mut formula = None;
    let mut dollar = None;
    while let Some(letter) = rest.chars().next() {
        let after = &rest[letter.len_utf8()..];
        rest = match letter {
            '\\' if after.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                let (sign, tail) = symbol(after, false)?;
                text.push_str(sign);
                tail
            }
            '\\' => {
                let mark = after.chars().next()?;
                let tail = &after[mark.len_utf8()..];
                match mark {
                    '(' | '[' if formula.is_none() => {
                        formula = Some((if mark == '(' { ')' } else { ']' }, text.len()));
                    }
                    ')' | ']' => {
                        let (end, start) = formula.take()?;
                        let (before, body) = text.split_at(start);
                        let joins = |a: &str, b: &str| {
                            a.ends_with(char::is_alphanumeric)
                                && b.starts_with(char::is_alphanumeric)
                        };
                        if mark != end
                            || body.trim().is_empty()
                            || joins(before, body)
                            || joins(body, tail)
                        {
                            return None;
                        }
                    }
                    '%' | '$' | '&' | '#' | '_' | '{' | '}' => text.push(mark),
                    ',' | ';' | ' ' => text.push(' '),
                    _ => return None,
                }
                tail
            }
            '^' if formula.is_some() || after.starts_with('\\') || after.starts_with("{\\") => {
                let braced = after.strip_prefix('{');
                let (sign, tail) = symbol(braced.unwrap_or(after).strip_prefix('\\')?, true)?;
                text.push_str(sign);
                if braced.is_some() {
                    tail.strip_prefix('}')?
                } else {
                    tail
                }
            }
            '^' | '_' if after.starts_with('{') => return None,
            '$' if formula.is_none() => {
                // A truncated formula may have no closing dollar at all.
                let token = after
                    .split(|c: char| c == '$' || c.is_whitespace())
                    .next()?;
                if token.contains(['^', '_', '{', '}'])
                    || token
                        .strip_prefix('\\')
                        .is_some_and(|s| s.starts_with(char::is_alphabetic))
                {
                    return None;
                }
                // A second price isn't a closing delimiter. Decline apparent
                // dollar math without removing either sign from ordinary text.
                if let Some(start) = dollar {
                    let body = &line[start..line.len() - rest.len()];
                    if !after.starts_with(char::is_alphanumeric)
                        && (body.contains(['\\', '^', '_', '{', '}'])
                            || (body.starts_with(char::is_alphanumeric)
                                && body.ends_with(char::is_alphanumeric)))
                    {
                        return None;
                    }
                }
                text.push('$');
                dollar = Some(line.len() - after.len());
                after
            }
            '_' | '{' | '}' | '$' | '%' | '&' | '#' | '~' if formula.is_some() => return None,
            _ => {
                text.push(letter);
                after
            }
        };
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (formula.is_none() && !text.is_empty()).then_some(text)
}
