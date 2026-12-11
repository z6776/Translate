use serde::Serialize;
use std::time::{Duration, Instant};

const GOOGLE_ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
const MYMEMORY_ENDPOINT: &str = "https://api.mymemory.translated.net/get";

/// Long GET URLs break the Google endpoint, so text above this length is
/// sent as a POST form body instead.
const POST_TEXT_THRESHOLD: usize = 1200;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Serialize)]
pub struct BubblePayload {
    pub original: String,
    pub translated: String,
    pub engine: String,
    pub elapsed_ms: u64,
    pub ok: bool,
    pub error: Option<String>,
    pub auto_close_ms: u64,
}

#[derive(Debug)]
pub enum TranslateError {
    Network(String),
    Parse(String),
    Empty,
}

impl TranslateError {
    pub fn message(&self) -> String {
        match self {
            TranslateError::Network(e) => format!("网络错误: {e}"),
            TranslateError::Parse(e) => format!("响应解析失败: {e}"),
            TranslateError::Empty => "翻译结果为空".into(),
        }
    }
}

/// Parse the Google `translate_a/single` (client=gtx) response:
/// `[[["译","text",...],["文",...]],null,"en",...]` — concatenate every
/// first element of the inner arrays.
pub fn parse_google_response(body: &str) -> Result<String, TranslateError> {
    let v: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| TranslateError::Parse(format!("非法 JSON: {e}")))?;
    let segments = v
        .get(0)
        .and_then(|x| x.as_array())
        .ok_or_else(|| TranslateError::Parse("缺少译文段数组".into()))?;
    let mut out = String::new();
    for seg in segments {
        if let Some(t) = seg.get(0).and_then(|x| x.as_str()) {
            out.push_str(t);
        }
    }
    if out.trim().is_empty() {
        Err(TranslateError::Empty)
    } else {
        Ok(out)
    }
}

/// Parse the MyMemory free API response
/// `{"responseData":{"translatedText":"..."}}`.
pub fn parse_mymemory_response(body: &str) -> Result<String, TranslateError> {
    let v: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| TranslateError::Parse(format!("非法 JSON: {e}")))?;
    let text = v
        .pointer("/responseData/translatedText")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if text.trim().is_empty() || text.contains("MYMEMORY WARNING") {
        Err(TranslateError::Parse("译文为空或被限流".into()))
    } else {
        Ok(text.to_string())
    }
}

pub struct TranslatorChain {
    client: reqwest::Client,
}

impl TranslatorChain {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build http client");
        Self { client }
    }

    /// Try engines in order: Google free endpoint first, MyMemory as
    /// fallback (requirements 2.3). Returns the payload ready to emit.
    pub async fn translate(&self, text: &str, auto_close_ms: u64) -> BubblePayload {
        let started = Instant::now();
        let original = text.to_string();

        let first_error = match self.translate_google(text).await {
            Ok(translated) => {
                return BubblePayload {
                    original,
                    translated,
                    engine: "google-free".into(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    ok: true,
                    error: None,
                    auto_close_ms,
                }
            }
            Err(e) => e,
        };

        if let Ok(translated) = self.translate_mymemory(text).await {
            return BubblePayload {
                original,
                translated,
                engine: "mymemory".into(),
                elapsed_ms: started.elapsed().as_millis() as u64,
                ok: true,
                error: None,
                auto_close_ms,
            };
        }

        BubblePayload {
            original,
            translated: String::new(),
            engine: "none".into(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            ok: false,
            error: Some(first_error.message()),
            auto_close_ms,
        }
    }

    async fn translate_google(&self, text: &str) -> Result<String, TranslateError> {
        let params = [
            ("client", "gtx"),
            ("sl", "en"),
            ("tl", "zh-CN"),
            ("dt", "t"),
            ("q", text),
        ];
        let resp = if text.chars().count() > POST_TEXT_THRESHOLD {
            self.client
                .post(GOOGLE_ENDPOINT)
                .form(&params)
                .send()
                .await
        } else {
            self.client.get(GOOGLE_ENDPOINT).query(&params).send().await
        }
        .map_err(|e| TranslateError::Network(e.to_string()))?;

        let body = resp
            .text()
            .await
            .map_err(|e| TranslateError::Network(e.to_string()))?;
        parse_google_response(&body)
    }

    async fn translate_mymemory(&self, text: &str) -> Result<String, TranslateError> {
        let resp = self
            .client
            .get(MYMEMORY_ENDPOINT)
            .query(&[("q", text), ("langpair", "en|zh-CN")])
            .send()
            .await
            .map_err(|e| TranslateError::Network(e.to_string()))?;
        let body = resp
            .text()
            .await
            .map_err(|e| TranslateError::Network(e.to_string()))?;
        parse_mymemory_response(&body)
    }
}

impl Default for TranslatorChain {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE_SAMPLE: &str = r#"[[["你好","hello",null,null,10]],null,"en",null,null,null,null,[]]"#;
    const GOOGLE_MULTI_SEGMENT: &str = r#"[[["你好","hello",null,null,10],["，世界"," world",null,null,10]],null,"en",null,null,null,null,[]]"#;

    #[test]
    fn parse_google_single_segment() {
        let out = parse_google_response(GOOGLE_SAMPLE).unwrap();
        assert_eq!(out, "你好");
    }

    #[test]
    fn parse_google_multi_segment_concatenates() {
        let out = parse_google_response(GOOGLE_MULTI_SEGMENT).unwrap();
        assert_eq!(out, "你好，世界");
    }

    #[test]
    fn parse_google_malformed_json_errors() {
        assert!(matches!(
            parse_google_response("not json"),
            Err(TranslateError::Parse(_))
        ));
    }

    #[test]
    fn parse_google_missing_segments_errors() {
        assert!(matches!(
            parse_google_response(r#"{"foo":1}"#),
            Err(TranslateError::Parse(_))
        ));
    }

    #[test]
    fn parse_google_empty_result_errors() {
        assert!(matches!(
            parse_google_response("[[[]]]"),
            Err(TranslateError::Empty)
        ));
    }

    #[test]
    fn parse_mymemory_ok() {
        let body = r#"{"responseData":{"translatedText":"你好"}}"#;
        assert_eq!(parse_mymemory_response(body).unwrap(), "你好");
    }

    #[test]
    fn parse_mymemory_rate_limited_errors() {
        let body = r#"{"responseData":{"translatedText":"MYMEMORY WARNING: QUOTA}}"#;
        assert!(matches!(
            parse_mymemory_response(body),
            Err(TranslateError::Parse(_))
        ));
    }

    #[test]
    fn error_message_network_is_readable() {
        let e = TranslateError::Network("timeout".into());
        assert!(e.message().contains("timeout"));
    }
}
