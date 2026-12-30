//! Single-attempt chat transport. The caller validates the returned content.
use anyhow::{Result, anyhow, bail, ensure};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use reqwest::{Certificate, Client, Url};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

const LIMIT: usize = 4 * 1024 * 1024;
const BAD_ADDRESS: &str = "Use a literal IPv4 or bracketed IPv6 address and optional port";

pub struct LocalClient {
    client: Client,
    endpoint: Url,
    model: String,
}

pub struct Reply {
    pub content: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// Natural log probability of the emitted letter minus that of its alternative.
    pub margin: Option<f64>,
    pub model_confirmed: bool,
}

#[derive(Clone, Copy)]
enum Mode {
    Structured,
    Vote { logprobs: bool },
}

// Parse the original spelling before any URL normalization (including legacy
// numeric hosts and dot segments). Build the destination only from typed parts.
fn tcp_endpoint(base: &str) -> Result<Url> {
    let (scheme, rest) = base
        .split_once("://")
        .ok_or_else(|| anyhow!("Specify http://, https:// or unix:/// explicitly"))?;
    ensure!(
        matches!(scheme, "http" | "https"),
        "Unsupported local inference scheme"
    );
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    ensure!(
        matches!(path, "" | "/" | "/v1" | "/v1/"),
        "Only the optional /v1 base path is allowed"
    );
    let (ip, suffix) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, suffix) = v6.split_once(']').ok_or_else(|| anyhow!(BAD_ADDRESS))?;
        (
            IpAddr::V6(host.parse::<Ipv6Addr>().map_err(|_| anyhow!(BAD_ADDRESS))?),
            suffix,
        )
    } else {
        let (host, suffix) = authority.split_at(authority.find(':').unwrap_or(authority.len()));
        (
            IpAddr::V4(host.parse::<Ipv4Addr>().map_err(|_| anyhow!(BAD_ADDRESS))?),
            suffix,
        )
    };
    let private = match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => v6.is_unique_local(),
    };
    ensure!(
        ip.is_loopback() || (private && scheme == "https"),
        "Use loopback, or HTTPS to an RFC1918 or IPv6 unique-local address"
    );
    let port = if suffix.is_empty() {
        if scheme == "https" { 443 } else { 80 }
    } else {
        suffix
            .strip_prefix(':')
            .filter(|s| s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p != 0)
            .ok_or_else(|| anyhow!("Expected a port from 1 to 65535"))?
    };
    let addr = std::net::SocketAddr::new(ip, port);
    Url::parse(&format!("{scheme}://{addr}/v1/chat/completions")).map_err(|_| anyhow!(BAD_ADDRESS))
}

impl LocalClient {
    pub fn new(
        base: &str,
        model: &str,
        ca_pem: Option<&[u8]>,
        bearer: Option<&str>,
    ) -> Result<Self> {
        ensure!(
            !cfg!(feature = "rank-only"),
            "Model service access is disabled in this build"
        );
        ensure!(
            !base.contains(|c: char| c.is_control() || c.is_whitespace()),
            "The inference address cannot contain whitespace or controls"
        );
        ensure!(
            !model.trim().is_empty() && !model.contains(char::is_control),
            "Specify a local model ID"
        );
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(300));
        let endpoint = if let Some(path) = base.strip_prefix("unix://") {
            #[cfg(not(unix))]
            {
                let _ = path;
                bail!("Unix socket inference is unavailable on this platform");
            }
            #[cfg(unix)]
            {
                ensure!(
                    path.starts_with('/')
                        && !path.contains(['?', '#', '%', '\\'])
                        && path[1..].split('/').all(|s| !matches!(s, "" | "." | "..")),
                    "Use unix:///absolute/file.sock without URL escapes or dot segments"
                );
                builder = builder.unix_socket(std::path::PathBuf::from(path));
                Url::parse("http://localhost/v1/chat/completions")?
            }
        } else {
            tcp_endpoint(base)?
        };
        if let Some(pem) = ca_pem {
            ensure!(endpoint.scheme() == "https", "A customer CA requires HTTPS");
            let certs = Certificate::from_pem_bundle(pem).map_err(|_| {
                anyhow!("Invalid local CA certificate bundle; supply PEM certificates")
            })?;
            ensure!(!certs.is_empty(), "No certificates in local CA bundle");
            builder = builder.tls_certs_merge(certs);
        }
        if let Some(token) = bearer {
            ensure!(
                !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()),
                "Expected a nonempty bearer token without whitespace"
            );
            let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
                .map_err(|_| anyhow!("Invalid bearer token"))?;
            value.set_sensitive(true);
            let mut headers = HeaderMap::new();
            headers.insert(AUTHORIZATION, value);
            builder = builder.default_headers(headers);
        }
        let client = builder.build().map_err(|_| {
            anyhow!("Cannot initialize local transport; check TLS and CA configuration")
        })?;
        Ok(Self {
            client,
            endpoint,
            model: model.to_owned(),
        })
    }
}

#[derive(serde::Serialize)]
pub(super) struct Request {
    body: Value,
    #[serde(skip)]
    mode: Mode,
}

impl Request {
    pub(super) fn structured(model: &str, system: &str, prompt: &str, schema: &Value) -> Self {
        let mut body = Self::request_body(model, system, prompt, 32);
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": "decision", "strict": true, "schema": schema}
        });
        Self {
            body,
            mode: Mode::Structured,
        }
    }

    pub(super) fn vote(model: &str, system: &str, prompt: &str, logprobs: bool) -> Self {
        let mut body = Self::request_body(model, system, prompt, 1);
        if logprobs {
            body["logprobs"] = json!(true);
            body["top_logprobs"] = json!(5);
        }
        Self {
            body,
            mode: Mode::Vote { logprobs },
        }
    }

    fn request_body(model: &str, system: &str, prompt: &str, max_tokens: u32) -> Value {
        json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt}
            ],
            "temperature": 0,
            "max_tokens": max_tokens,
            "stream": false,
            "chat_template_kwargs": {"enable_thinking": false}
        })
    }
}

impl LocalClient {
    pub(super) async fn post(&self, request: &Request) -> Result<Reply> {
        ensure!(
            !cfg!(feature = "rank-only"),
            "Model service access is disabled in this build"
        );
        let mode = request.mode;
        ensure!(
            request.body["model"].as_str() == Some(self.model.as_str()),
            "Local request model does not match the configured model"
        );
        let mut response = self
            .client
            .post(self.endpoint.clone())
            .json(&request.body)
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        if !status.is_success() {
            let hint = match status.as_u16() {
                300..=399 => "redirect blocked; configure the final local endpoint",
                401 | 403 => "check the supplied bearer token and model permissions",
                404 => "check the model ID and /v1/chat/completions support",
                400 | 413 | 422 => match mode {
                    Mode::Structured => {
                        "check strict JSON Schema and chat template support, or reduce the context and token budget"
                    }
                    Mode::Vote { logprobs: true } => {
                        "check logprobs and chat template support, or shorten the prompt"
                    }
                    Mode::Vote { logprobs: false } => {
                        "check chat template support or shorten the prompt"
                    }
                },
                429 | 503 => "check server capacity and model availability",
                _ => "check the local inference server and model configuration",
            };
            bail!("Local inference HTTP {}: {hint}", status.as_u16());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
            ensure!(
                chunk.len() <= LIMIT - bytes.len(),
                "Local reply exceeds 4 MiB; request a smaller decision"
            );
            bytes.extend_from_slice(&chunk);
        }
        decode(&bytes, mode, &self.model)
    }
}

fn transport_error(error: reqwest::Error) -> anyhow::Error {
    if error.is_timeout() {
        anyhow!(
            "Local inference timed out; check server load or reduce the prompt and output budget"
        )
    } else if error.is_connect() {
        anyhow!(
            "Cannot connect to local inference; check the listener, socket permissions, CA and certificate IP SAN"
        )
    } else {
        anyhow!("Local inference transfer failed; check the server before resubmitting")
    }
}

#[derive(Deserialize)]
struct Completion {
    model: Option<String>,
    choices: Vec<Candidate>,
    usage: Option<Usage>,
    error: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Usage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

// Decode the envelope independently: a bad answer cannot mask a routing error.
#[derive(Deserialize)]
#[serde(untagged)]
enum Candidate {
    Choice {
        finish_reason: Option<String>,
        message: Option<Assistant>,
        logprobs: Option<Value>,
        error: Option<IgnoredAny>,
    },
    Invalid(IgnoredAny),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Assistant {
    Message {
        role: String,
        content: String,
        refusal: Option<IgnoredAny>,
        tool_calls: Option<Vec<IgnoredAny>>,
        function_call: Option<IgnoredAny>,
    },
    Invalid(IgnoredAny),
}

// A missing rival yields an unknown margin, not an infinite one.
fn vote_margin(content: &str, logs: &Value) -> Option<Option<f64>> {
    let [emitted] = logs.get("content")?.as_array()?.as_slice() else {
        return None;
    };
    if emitted.get("token")?.as_str()? != content {
        return None;
    }
    let mut scores = std::collections::BTreeMap::new();
    for entry in emitted.get("top_logprobs")?.as_array()? {
        let token = entry.get("token")?.as_str()?;
        let score = entry.get("logprob")?.as_f64()?;
        if !score.is_finite() || score > 0.0 || scores.insert(token, score).is_some() {
            return None;
        }
    }
    let chosen = *scores.get(content)?;
    // A greedy response must agree with its own top tokens. A placeholder
    // for an out-of-range score cannot provide evidence for a correction.
    if scores.values().any(|s| *s > chosen)
        || emitted
            .get("logprob")
            .is_some_and(|s| s.as_f64().is_none_or(|n| (n - chosen).abs() > 1e-4))
    {
        return None;
    }
    let rival = match content.trim() {
        "A" => "B",
        "B" => "A",
        _ => return Some(None),
    };
    // The answer parser trims whitespace. Every reported token which would
    // cast the opposite vote competes with the emitted token, regardless
    // of its prefix. Do not credit unchosen aliases of our own answer.
    // Subtract first to keep each exponential bounded by one.
    let rival_mass = scores
        .iter()
        .filter(|(token, score)| token.trim() == rival && **score >= -100.0)
        .map(|(_, score)| (*score - chosen).exp())
        .sum::<f64>();
    Some((rival_mass > 0.0 && rival_mass < 1.0).then(|| -rival_mass.ln()))
}

fn decode(bytes: &[u8], mode: Mode, requested: &str) -> Result<Reply> {
    // Serde can deserialize a struct from a positional array. The local
    // protocol requires a named model field in a completion object.
    ensure!(
        bytes.trim_ascii_start().starts_with(b"{"),
        "The local service must return a JSON completion object"
    );
    let completion: Completion = serde_json::from_slice(bytes).map_err(|_| {
        anyhow!(
            "Expected a non-streaming chat completion; check the local endpoint and response format"
        )
    })?;
    ensure!(
        completion.error.is_none(),
        "Local server reported a completion error; check model availability and context size"
    );
    ensure!(
        completion.model.as_deref() == Some(requested),
        "The local service must return the selected model ID or alias in every completion."
    );
    let mut reply = Reply {
        model_confirmed: true,
        content: String::new(),
        margin: None,
        input_tokens: completion.usage.as_ref().and_then(|u| u.prompt_tokens),
        output_tokens: completion.usage.and_then(|u| u.completion_tokens),
    };
    for candidate in &completion.choices {
        if let Candidate::Choice {
            finish_reason,
            error,
            ..
        } = candidate
        {
            ensure!(
                error.is_none() && finish_reason.as_deref() != Some("error"),
                "Local inference reported a generation error; check server logs, model routing and context size"
            );
        }
    }
    // Empty content is never a choice. Preserve usage even on an invalid attempt.
    let [
        Candidate::Choice {
            finish_reason: Some(reason),
            message:
                Some(Assistant::Message {
                    role,
                    content,
                    refusal,
                    tool_calls,
                    function_call,
                }),
            logprobs,
            ..
        },
    ] = completion.choices.as_slice()
    else {
        return Ok(reply);
    };
    let complete = reason == "stop" || (matches!(mode, Mode::Vote { .. }) && reason == "length");
    if !complete
        || role != "assistant"
        || refusal.is_some()
        || function_call.is_some()
        || tool_calls.as_ref().is_some_and(|calls| !calls.is_empty())
        || content.trim().is_empty()
    {
        return Ok(reply);
    }
    if let Mode::Vote { logprobs: true } = mode {
        let Some(margin) = logprobs
            .as_ref()
            .and_then(|logs| vote_margin(content, logs))
        else {
            return Ok(reply);
        };
        reply.margin = margin;
    }
    reply.content.clone_from(content);
    Ok(reply)
}
