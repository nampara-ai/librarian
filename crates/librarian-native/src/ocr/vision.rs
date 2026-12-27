use crate::studio::{diagnostics, runtime::Standalone};
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{RgbImage, codecs::png};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const PATIENCE: Duration = Duration::from_secs(240);
const LONGEST_REPLY: usize = 4 << 20;

pub struct Service {
    server: Option<Standalone>,
    endpoint: String,
}

impl Service {
    pub fn start(engines: &Path, program: Option<&Path>, threads: usize) -> Result<Self> {
        let model = crate::assets::locate(engines, "rec-vision", "model.gguf")?;
        let projector = crate::assets::locate(engines, "rec-vision", "projector.gguf")?;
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
        let mut client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .timeout(PATIENCE);
        let base = match endpoint.strip_prefix("unix://") {
            #[cfg(unix)]
            Some(socket) => {
                client = client.unix_socket(PathBuf::from(socket));
                "http://localhost"
            }
            #[cfg(not(unix))]
            Some(socket) => {
                let _ = PathBuf::from(socket);
                anyhow::bail!("A Unix socket cannot be used on this platform")
            }
            None => endpoint.trim_end_matches('/'),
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

    pub fn read(&self, image: &RgbImage, longest: usize) -> Result<Vec<String>> {
        (self.beat)();
        let mut drawn = Vec::new();
        image.write_with_encoder(png::PngEncoder::new_with_quality(
            &mut drawn,
            png::CompressionType::Fast,
            png::FilterType::Sub,
        ))?;
        let request = serde_json::json!({
            "temperature": 0,
            "seed": 0,
            "stream": false,
            "cache_prompt": false,
            "max_tokens": longest,
            "messages": [{"role": "user", "content": [
                {"type": "image_url", "image_url": {
                    "url": format!("data:image/png;base64,{}", STANDARD.encode(&drawn)),
                }},
                {"type": "text", "text": "OCR:"},
            ]}],
        });
        let send = || self.client.post(&self.address).json(&request).send();
        let reply = self.runtime.block_on(async {
            let mut reply = match send().await {
                Err(error) if !error.is_timeout() => send().await?,
                first => first?,
            }
            .error_for_status()?;
            let mut body = Vec::new();
            while let Some(part) = reply.chunk().await? {
                body.extend_from_slice(&part);
                ensure!(body.len() <= LONGEST_REPLY, "The reply is too long");
            }
            anyhow::Ok(serde_json::from_slice::<serde_json::Value>(&body)?)
        });
        let reply = reply.context("The careful reader did not answer")?;
        let text = reply["choices"][0]["message"]["content"]
            .as_str()
            .context("The careful reader returned no text")?;
        Ok(text
            .lines()
            .map(plain)
            .filter(|line| !line.is_empty())
            .collect())
    }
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

fn plain(line: &str) -> String {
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
            '^' | '_' | '{' | '}' if formula => after,
            _ => {
                text.push(letter);
                after
            }
        };
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
