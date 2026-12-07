//! Text model over the OpenAI Chat Completions API.

use async_trait::async_trait;
use serde_json::{Value, json};
use splashdown_core::{
    Completion, OnText, ProviderError, ProviderResult, Source, TextModel, TextRequest,
    WEB_SEARCH_RULE,
};

use crate::endpoint::{Endpoint, Flavor, Streamed, chat_content, truncate};

pub struct ChatModel {
    endpoint: Endpoint,
    model: String,
    fallbacks: Vec<String>,
    context_window: usize,
}

impl ChatModel {
    pub fn new(endpoint: Endpoint, model: impl Into<String>) -> Self {
        Self {
            endpoint,
            model: model.into(),
            fallbacks: Vec::new(),
            context_window: 128_000,
        }
    }

    /// Models OpenRouter tries, in order, if the main model errors.
    /// Ignored by other endpoints.
    pub fn with_fallbacks(mut self, models: Vec<String>) -> Self {
        self.fallbacks = models;
        self
    }

    /// Overrides the assumed context window (small local models).
    pub fn with_context_window(mut self, tokens: usize) -> Self {
        self.context_window = tokens;
        self
    }

    /// OpenAI reasoning models reject `temperature` and spend part of the
    /// token budget on hidden reasoning.
    fn is_openai_reasoning_model(&self) -> bool {
        let m = self.model.as_str();
        self.endpoint.flavor() == Flavor::OpenAi
            && (m.starts_with("gpt-5")
                || m.starts_with("o1")
                || m.starts_with("o3")
                || m.starts_with("o4"))
    }

    /// `error`, ending a stream after `text` had come: then with what that
    /// probably cost.
    fn interrupted(&self, req: &TextRequest, text: &str, error: ProviderError) -> ProviderError {
        if text.is_empty() {
            return error;
        }
        ProviderError::Interrupted {
            message: error.to_string(),
            usage: crate::pricing::estimated_text_usage(
                self.endpoint.flavor(),
                self.endpoint.is_local(),
                &self.model,
                req.system.len() + req.user.len(),
                text.len(),
            ),
        }
    }

    /// What a reply cost, from its JSON (or the last chunk of a stream).
    fn usage(&self, json: &Value) -> splashdown_core::Usage {
        crate::pricing::text_usage(
            self.endpoint.flavor(),
            self.endpoint.is_local(),
            &self.model,
            json,
        )
    }

    /// Tokens a model spends thinking before it answers, which count
    /// toward `max_tokens`: kept low (see `add_reasoning_settings`), but
    /// not none.
    fn thinking_room(&self) -> u32 {
        match self.endpoint.flavor() {
            Flavor::Groq | Flavor::OpenRouter if self.model.starts_with("openai/gpt-oss") => 1024,
            Flavor::Gemini if !self.model.starts_with("gemini-2.") => 512,
            _ => 0,
        }
    }

    pub(crate) fn body(&self, req: &TextRequest) -> Value {
        let mut body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user },
            ],
        });

        if self.is_openai_reasoning_model() {
            body["max_completion_tokens"] = json!(req.max_tokens + 2048);
        } else {
            body["temperature"] = json!(req.temperature);
            let key = match self.endpoint.flavor() {
                Flavor::OpenAi => "max_completion_tokens",
                _ => "max_tokens",
            };
            body[key] = json!(req.max_tokens + self.thinking_room());
        }
        add_reasoning_settings(&mut body, self.endpoint.flavor(), &self.model);

        if self.endpoint.flavor() == Flavor::OpenRouter {
            // Report each request's actual cost in the reply.
            body["usage"] = json!({ "include": true });
        }
        if self.can_search_web() && req.web_search {
            // OpenRouter runs the search itself; the model decides whether
            // to, and the pages it used come back as annotations. Only a
            // model with the tool is told it can search.
            body["messages"][0]["content"] = json!(format!("{}\n\n{WEB_SEARCH_RULE}", req.system));
            body["tools"] = json!([{
                "type": "openrouter:web_search",
                "parameters": { "max_results": 3, "max_uses": 3 },
            }]);
        }
        if self.endpoint.flavor() == Flavor::OpenRouter && !self.fallbacks.is_empty() {
            let mut models = vec![self.model.clone()];
            models.extend(self.fallbacks.iter().cloned());
            body["models"] = json!(models);
        }

        if let Some(schema) = &req.json_schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": { "name": "result", "strict": true, "schema": schema },
            });
        }
        body
    }
}

#[async_trait]
impl TextModel for ChatModel {
    fn name(&self) -> String {
        format!("{}/{}", self.endpoint.flavor().label(), self.model)
    }

    async fn complete(&self, req: &TextRequest) -> ProviderResult<Completion> {
        let request = self.endpoint.post("chat/completions").json(&self.body(req));
        let json = self.endpoint.send_json(request).await?;
        Ok(Completion {
            text: chat_content(&json)?,
            usage: self.usage(&json),
            sources: sources(&json["choices"][0]["message"]["annotations"]),
        })
    }

    async fn complete_streaming(
        &self,
        req: &TextRequest,
        on_text: &mut OnText<'_>,
    ) -> ProviderResult<Completion> {
        // Groq can't stream a reply that must follow a JSON schema.
        if self.endpoint.flavor() == Flavor::Groq && req.json_schema.is_some() {
            let completion = self.complete(req).await?;
            on_text(&completion.text);
            return Ok(completion);
        }
        let mut body = self.body(req);
        body["stream"] = json!(true);
        if matches!(self.endpoint.flavor(), Flavor::OpenAi | Flavor::Gemini) {
            // OpenRouter sends usage at the end already (`usage.include`),
            // and Groq in `x_groq`.
            body["stream_options"] = json!({ "include_usage": true });
        }
        for attempt in 0..2 {
            let request = self.endpoint.post("chat/completions").json(&body);
            let mut events = match self.endpoint.send_streaming(request).await? {
                Streamed::Events(events) => events,
                Streamed::Whole(json) => {
                    return Ok(Completion {
                        text: chat_content(&json)?,
                        usage: self.usage(&json),
                        sources: sources(&json["choices"][0]["message"]["annotations"]),
                    });
                }
            };
            let mut reply = StreamedReply::default();
            let failed = loop {
                match events.next().await {
                    Ok(Some(data)) if data == "[DONE]" => {
                        reply.finished = true;
                        break None;
                    }
                    Ok(Some(data)) => match reply.take(&data) {
                        Ok(true) => on_text(&reply.text),
                        Ok(false) => {}
                        Err(e) => break Some(e),
                    },
                    Ok(None) => break None,
                    Err(e) => break Some(e),
                }
            };
            match failed {
                // A rate limit or upstream hiccup before any text: once
                // more, as `send_json` does.
                Some(_) if attempt == 0 && reply.transient && reply.text.is_empty() => {
                    tokio::time::sleep(crate::endpoint::RETRY_DELAY).await;
                }
                Some(e) => return Err(self.interrupted(req, &reply.text, e)),
                None if !reply.finished => {
                    let cut = ProviderError::Network("the reply was cut off".into());
                    return Err(self.interrupted(req, &reply.text, cut));
                }
                None => {
                    return Ok(Completion {
                        usage: self.usage(&reply.usage),
                        text: reply.text,
                        sources: reply.sources,
                    });
                }
            }
        }
        unreachable!("the second attempt always returns")
    }

    fn supports_json_schema(&self) -> bool {
        match self.endpoint.flavor() {
            // Local servers vary; only trust the hosted APIs.
            Flavor::Custom => false,
            // Only some of Groq's models follow a schema strictly.
            Flavor::Groq => GROQ_STRICT_SCHEMA.contains(&self.model.as_str()),
            _ => true,
        }
    }

    /// OpenRouter's server-side web search; other endpoints have none here.
    fn can_search_web(&self) -> bool {
        self.endpoint.flavor() == Flavor::OpenRouter
    }

    fn context_window(&self) -> usize {
        self.context_window
    }
}

/// The web pages in a reply's `annotations` (OpenRouter's web search):
/// web URLs only, each once, in order, at most `Source::MAX`.
fn sources(annotations: &Value) -> Vec<Source> {
    let mut list = Vec::new();
    add_sources(&mut list, annotations);
    list
}

/// Adds the web pages in `annotations` to `list` (see `sources`).
fn add_sources(list: &mut Vec<Source>, annotations: &Value) {
    let Some(annotations) = annotations.as_array() else {
        return;
    };
    for a in annotations {
        let citation = &a["url_citation"];
        let Some(url) = citation["url"].as_str() else {
            continue;
        };
        let title = citation["title"].as_str().unwrap_or_default();
        if let Some(source) = Source::new(title, url) {
            Source::add(list, source);
        }
    }
}

/// A chat completion put together from its streamed chunks.
/// Groq's models that follow a JSON schema strictly (`strict: true`).
const GROQ_STRICT_SCHEMA: [&str; 3] = [
    "openai/gpt-oss-20b",
    "openai/gpt-oss-120b",
    "qwen/qwen3.8-27b",
];

/// Keeps a model's thinking short, or off where it can be: dictation waits
/// on it. Groq's gpt-oss thinks however it's asked (least at "low") and
/// shouldn't send its thinking back; its Qwen can stop thinking. Gemini
/// 2.5 can stop; Gemini 3 thinks at least a little ("minimal").
pub(crate) fn add_reasoning_settings(body: &mut Value, flavor: Flavor, model: &str) {
    match flavor {
        Flavor::Groq if model.starts_with("openai/gpt-oss") => {
            body["reasoning_effort"] = json!("low");
            body["include_reasoning"] = json!(false);
        }
        Flavor::Groq if model.starts_with("qwen/") => {
            body["reasoning_effort"] = json!("none");
            body["reasoning_format"] = json!("hidden");
        }
        // The same model through OpenRouter, in its own words.
        Flavor::OpenRouter if model.starts_with("openai/gpt-oss") => {
            body["reasoning"] = json!({ "effort": "low", "exclude": true });
        }
        Flavor::Gemini if model.starts_with("gemini-2.") => {
            body["reasoning_effort"] = json!("none");
        }
        Flavor::Gemini => body["reasoning_effort"] = json!("minimal"),
        _ => {}
    }
}

#[derive(Default)]
struct StreamedReply {
    text: String,
    /// Web pages the search used, from the chunks' annotations.
    sources: Vec<Source>,
    /// The chunk that reported usage (the last one).
    usage: Value,
    /// A reason to stop arrived (a `finish_reason`, or `[DONE]`): the reply
    /// is whole.
    finished: bool,
    /// The error that ended it is worth a retry (rate limit, server error).
    transient: bool,
}

impl StreamedReply {
    /// Adds one chunk; true if the text grew.
    fn take(&mut self, data: &str) -> ProviderResult<bool> {
        let chunk: Value = serde_json::from_str(data)
            .map_err(|_| ProviderError::InvalidResponse(truncate(data, 200)))?;
        // OpenRouter reports an upstream failure mid-stream this way.
        if let Some(error) = chunk.get("error") {
            let message = error["message"]
                .as_str()
                .map_or_else(|| error.to_string(), str::to_string);
            let code = error["code"]
                .as_u64()
                .or_else(|| error["code"].as_str().and_then(|c| c.parse().ok()));
            self.transient = matches!(code, Some(429 | 500 | 502 | 503 | 504));
            return Err(ProviderError::Api(message));
        }
        if chunk.get("usage").is_some_and(|u| !u.is_null()) {
            self.usage = chunk.clone();
        } else if let Some(usage) = chunk.get("x_groq").and_then(|x| x.get("usage")) {
            // Groq's last chunk carries the usage here.
            self.usage = json!({ "usage": usage });
        }
        if chunk["choices"][0]["finish_reason"].is_string() {
            self.finished = true;
        }
        add_sources(
            &mut self.sources,
            &chunk["choices"][0]["delta"]["annotations"],
        );
        match chunk["choices"][0]["delta"]["content"].as_str() {
            Some(delta) if !delta.is_empty() => {
                self.text.push_str(delta);
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> TextRequest {
        TextRequest {
            system: "sys".into(),
            user: "usr".into(),
            temperature: 0.2,
            max_tokens: 300,
            web_search: false,
            json_schema: None,
        }
    }

    #[test]
    fn groq_and_gemini_keep_thinking_short() {
        let groq = ChatModel::new(Endpoint::groq("k"), "openai/gpt-oss-20b");
        let b = groq.body(&req());
        assert_eq!(b["reasoning_effort"], "low");
        assert_eq!(b["include_reasoning"], false);
        assert_eq!(b["max_tokens"], 300 + 1024);
        assert!(groq.supports_json_schema());
        assert!(
            !ChatModel::new(Endpoint::groq("k"), "llama-3.1-8b-instant").supports_json_schema()
        );

        let gemini = ChatModel::new(Endpoint::gemini("k"), "gemini-3.1-flash-lite");
        let b = gemini.body(&req());
        assert_eq!(b["reasoning_effort"], "minimal");
        assert_eq!(b["max_tokens"], 300 + 512);
        let old = ChatModel::new(Endpoint::gemini("k"), "gemini-2.5-flash-lite").body(&req());
        assert_eq!(old["reasoning_effort"], "none");
        assert!(old.get("usage").is_none());
    }

    #[test]
    fn groq_usage_comes_in_x_groq() {
        let mut reply = StreamedReply::default();
        reply
            .take(r#"{"choices":[{"delta":{},"finish_reason":"stop"}],"x_groq":{"usage":{"prompt_tokens":10,"completion_tokens":3}}}"#)
            .unwrap();
        assert_eq!(reply.usage["usage"]["completion_tokens"], 3);
    }

    #[test]
    fn openai_uses_max_completion_tokens() {
        let m = ChatModel::new(Endpoint::openai("k"), "gpt-4.1-nano");
        let b = m.body(&req());
        assert_eq!(b["max_completion_tokens"], 300);
        assert!(b.get("max_tokens").is_none());
        assert!((b["temperature"].as_f64().unwrap() - 0.2).abs() < 1e-6);
        assert_eq!(b["messages"][0]["role"], "system");
    }

    #[test]
    fn reasoning_models_drop_temperature() {
        let m = ChatModel::new(Endpoint::openai("k"), "gpt-5-nano");
        let b = m.body(&req());
        assert!(b.get("temperature").is_none());
        assert_eq!(b["max_completion_tokens"], 2348);
    }

    #[test]
    fn openrouter_sends_fallback_list() {
        let m = ChatModel::new(Endpoint::openrouter("k"), "a/primary")
            .with_fallbacks(vec!["b/backup".into()]);
        assert_eq!(m.body(&req())["models"], json!(["a/primary", "b/backup"]));
        let m =
            ChatModel::new(Endpoint::openai("k"), "gpt-4.1-nano").with_fallbacks(vec!["x".into()]);
        assert!(m.body(&req()).get("models").is_none());
    }

    #[test]
    fn streamed_chunks_make_the_reply() {
        let mut reply = StreamedReply::default();
        let grew = [
            r#"{"choices":[{"delta":{"role":"assistant","content":""}}]}"#,
            r#"{"choices":[{"delta":{"content":"Hello"}}]}"#,
            r#"{"choices":[{"delta":{"content":" there."}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":3,"cost":0.0001}}"#,
        ]
        .map(|c| reply.take(c).unwrap());
        assert_eq!(grew, [false, true, true, false]);
        assert_eq!(reply.text, "Hello there.");
        assert_eq!(reply.usage["usage"]["completion_tokens"], 3);
        assert!(reply.finished);

        let mut reply = StreamedReply::default();
        assert!(
            reply
                .take(r#"{"error":{"code":502,"message":"upstream failed"}}"#)
                .is_err()
        );
        assert!(reply.transient && !reply.finished);
        let mut reply = StreamedReply::default();
        assert!(
            reply
                .take(r#"{"error":{"code":400,"message":"bad request"}}"#)
                .is_err()
        );
        assert!(!reply.transient);
    }

    #[test]
    fn only_openrouter_searches_the_web() {
        let web = TextRequest {
            web_search: true,
            ..req()
        };
        let m = ChatModel::new(Endpoint::openrouter("k"), "a/model");
        assert!(m.can_search_web());
        let system = m.body(&web)["messages"][0]["content"].clone();
        assert_eq!(system, format!("sys\n\n{WEB_SEARCH_RULE}"));
        assert_eq!(m.body(&req())["messages"][0]["content"], "sys");
        assert_eq!(
            m.body(&web)["tools"],
            json!([{
                "type": "openrouter:web_search",
                "parameters": { "max_results": 3, "max_uses": 3 },
            }])
        );
        assert!(m.body(&req()).get("tools").is_none());
        for m in [
            ChatModel::new(Endpoint::openai("k"), "gpt-4.1-nano"),
            ChatModel::new(Endpoint::custom("http://localhost:11434/v1", None), "llama"),
        ] {
            assert!(!m.can_search_web());
            assert!(m.body(&web).get("tools").is_none());
            assert_eq!(m.body(&web)["messages"][0]["content"], "sys");
        }
    }

    fn citation(url: &str, title: Option<&str>) -> Value {
        let mut c = json!({
            "url": url,
            "content": "A snippet.",
            "start_index": 0,
            "end_index": 0,
            "uncited": true,
        });
        if let Some(title) = title {
            c["title"] = json!(title);
        }
        json!({ "type": "url_citation", "url_citation": c })
    }

    #[test]
    fn a_reply_lists_the_pages_it_used() {
        let reply = json!({"choices": [{"message": {
            "content": "It opens at nine.",
            "annotations": [
                citation("https://example.com/hours", Some(" Opening hours ")),
                citation("javascript:alert(1)", Some("Bad")),
                citation("https://example.com/hours", Some("Again")),
                citation("http://news.example.org/a", None),
                {"type": "file", "file": {}},
            ],
        }}]});
        let found = sources(&reply["choices"][0]["message"]["annotations"]);
        assert_eq!(
            found,
            [
                Source {
                    title: "Opening hours".into(),
                    url: "https://example.com/hours".into()
                },
                Source {
                    title: "news.example.org".into(),
                    url: "http://news.example.org/a".into()
                },
            ]
        );
        let plain = json!({"choices": [{"message": {"content": "Four."}}]});
        assert!(sources(&plain["choices"][0]["message"]["annotations"]).is_empty());
    }

    #[test]
    fn a_streamed_reply_lists_the_pages_it_used() {
        let mut reply = StreamedReply::default();
        let chunk = |annotations: Vec<Value>| {
            json!({"choices": [{"delta": {"content": "", "annotations": annotations}}]}).to_string()
        };
        let first = chunk(vec![
            citation("https://a.example/1", Some("One")),
            citation("https://a.example/2", Some("Two")),
        ]);
        let second = chunk(vec![
            citation("https://a.example/1", Some("One again")),
            citation("mailto:someone@a.example", Some("Mail")),
            citation("https://b.example/3", Some("")),
        ]);
        assert!(!reply.take(&first).unwrap());
        assert!(!reply.take(&second).unwrap());
        assert!(
            reply
                .take(r#"{"choices":[{"delta":{"content":"Answer."}}]}"#)
                .unwrap()
        );
        let titles: Vec<_> = reply.sources.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["One", "Two", "b.example"]);
        assert_eq!(reply.text, "Answer.");

        let mut plain = StreamedReply::default();
        plain
            .take(r#"{"choices":[{"delta":{"content":"Hi"}}]}"#)
            .unwrap();
        assert!(plain.sources.is_empty());
    }

    #[test]
    fn openrouter_uses_max_tokens() {
        let m = ChatModel::new(Endpoint::openrouter("k"), "google/gemini-2.5-flash-lite");
        let b = m.body(&req());
        assert_eq!(b["max_tokens"], 300);
        assert_eq!(m.name(), "openrouter/google/gemini-2.5-flash-lite");
    }
}
