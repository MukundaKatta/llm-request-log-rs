/*!
llm-request-log: structured audit log of LLM API requests.

Records each request with a generated ID, model, token counts, latency,
and optional metadata. Useful for cost attribution, debugging, and replay.

```rust
use llm_request_log::RequestLog;

let mut log = RequestLog::new();
log.record("req-1", "claude-opus-4-7", 200, 150, 1200);
log.record_error("req-2", "claude-opus-4-7", "rate limited", 80);

assert_eq!(log.len(), 2);
assert_eq!(log.total_tokens(), 350);
assert!((log.error_rate() - 0.5).abs() < 1e-9);

// Export the audit trail as JSON Lines for shipping to a log store.
let jsonl = log.to_json_lines();
assert_eq!(jsonl.lines().count(), 2);
```
*/

use serde_json::{json, Value};

/// A single logged LLM request.
#[derive(Debug, Clone)]
pub struct LogEntry {
    /// Caller-supplied identifier for the request (e.g. a UUID or provider request id).
    pub request_id: String,
    /// Model name the request was sent to (e.g. `"claude-opus-4-7"`).
    pub model: String,
    /// Number of prompt/input tokens consumed.
    pub input_tokens: u64,
    /// Number of completion/output tokens produced.
    pub output_tokens: u64,
    /// End-to-end latency of the request in milliseconds.
    pub latency_ms: u64,
    /// Optional structured metadata attached to the request.
    pub metadata: Option<Value>,
    /// Error message if the request failed, otherwise `None`.
    pub error: Option<String>,
}

impl LogEntry {
    /// Total tokens billed for this request (input + output).
    ///
    /// Uses saturating addition so an arithmetic overflow can never panic.
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    /// Returns `true` if this entry represents a failed request.
    pub fn is_error(&self) -> bool {
        self.error.is_some()
    }

    /// Serialize this entry to a JSON object.
    ///
    /// Fields that are `None` (`metadata`, `error`) are omitted from the output.
    ///
    /// ```
    /// use llm_request_log::LogEntry;
    /// let entry = LogEntry {
    ///     request_id: "r1".into(),
    ///     model: "claude-opus-4-7".into(),
    ///     input_tokens: 100,
    ///     output_tokens: 50,
    ///     latency_ms: 500,
    ///     metadata: None,
    ///     error: None,
    /// };
    /// let v = entry.to_json();
    /// assert_eq!(v["request_id"], "r1");
    /// assert_eq!(v["total_tokens"], 150);
    /// ```
    pub fn to_json(&self) -> Value {
        let mut obj = json!({
            "request_id": self.request_id,
            "model": self.model,
            "input_tokens": self.input_tokens,
            "output_tokens": self.output_tokens,
            "total_tokens": self.total_tokens(),
            "latency_ms": self.latency_ms,
        });
        if let Some(meta) = &self.metadata {
            obj["metadata"] = meta.clone();
        }
        if let Some(err) = &self.error {
            obj["error"] = json!(err);
        }
        obj
    }
}

/// Append-only log of LLM API requests.
#[derive(Debug, Default)]
pub struct RequestLog {
    entries: Vec<LogEntry>,
}

impl RequestLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a successful request.
    pub fn record(
        &mut self,
        request_id: impl Into<String>,
        model: impl Into<String>,
        input_tokens: u64,
        output_tokens: u64,
        latency_ms: u64,
    ) {
        self.entries.push(LogEntry {
            request_id: request_id.into(),
            model: model.into(),
            input_tokens,
            output_tokens,
            latency_ms,
            metadata: None,
            error: None,
        });
    }

    /// Record a request with metadata.
    pub fn record_with_meta(
        &mut self,
        request_id: impl Into<String>,
        model: impl Into<String>,
        input_tokens: u64,
        output_tokens: u64,
        latency_ms: u64,
        metadata: Value,
    ) {
        self.entries.push(LogEntry {
            request_id: request_id.into(),
            model: model.into(),
            input_tokens,
            output_tokens,
            latency_ms,
            metadata: Some(metadata),
            error: None,
        });
    }

    /// Record a failed request.
    pub fn record_error(
        &mut self,
        request_id: impl Into<String>,
        model: impl Into<String>,
        error: impl Into<String>,
        latency_ms: u64,
    ) {
        self.entries.push(LogEntry {
            request_id: request_id.into(),
            model: model.into(),
            input_tokens: 0,
            output_tokens: 0,
            latency_ms,
            metadata: None,
            error: Some(error.into()),
        });
    }

    /// Number of recorded entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no entries have been recorded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Borrow all entries in insertion order.
    pub fn entries(&self) -> &[LogEntry] {
        &self.entries
    }

    /// Find the first entry with the given `request_id`, if any.
    pub fn get(&self, request_id: &str) -> Option<&LogEntry> {
        self.entries.iter().find(|e| e.request_id == request_id)
    }

    /// All entries that targeted `model`, in insertion order.
    pub fn by_model(&self, model: &str) -> Vec<&LogEntry> {
        self.entries.iter().filter(|e| e.model == model).collect()
    }

    /// All entries that recorded an error.
    pub fn errors(&self) -> Vec<&LogEntry> {
        self.entries.iter().filter(|e| e.is_error()).collect()
    }

    /// Sum of input tokens across all entries (saturating).
    pub fn total_input_tokens(&self) -> u64 {
        self.entries
            .iter()
            .fold(0u64, |acc, e| acc.saturating_add(e.input_tokens))
    }

    /// Sum of output tokens across all entries (saturating).
    pub fn total_output_tokens(&self) -> u64 {
        self.entries
            .iter()
            .fold(0u64, |acc, e| acc.saturating_add(e.output_tokens))
    }

    /// Sum of input and output tokens across all entries (saturating).
    pub fn total_tokens(&self) -> u64 {
        self.total_input_tokens()
            .saturating_add(self.total_output_tokens())
    }

    /// Mean latency in milliseconds across all entries; `0.0` for an empty log.
    pub fn avg_latency_ms(&self) -> f64 {
        if self.entries.is_empty() {
            return 0.0;
        }
        let sum: u64 = self
            .entries
            .iter()
            .fold(0u64, |acc, e| acc.saturating_add(e.latency_ms));
        sum as f64 / self.entries.len() as f64
    }

    /// The entry with the highest latency, or `None` if the log is empty.
    pub fn slowest(&self) -> Option<&LogEntry> {
        self.entries.iter().max_by_key(|e| e.latency_ms)
    }

    /// Fraction of recorded requests that failed, in the range `0.0..=1.0`.
    ///
    /// Returns `0.0` for an empty log.
    ///
    /// ```
    /// use llm_request_log::RequestLog;
    /// let mut log = RequestLog::new();
    /// log.record("ok", "m", 10, 5, 100);
    /// log.record_error("bad", "m", "rate limit", 20);
    /// assert!((log.error_rate() - 0.5).abs() < 1e-9);
    /// ```
    pub fn error_rate(&self) -> f64 {
        if self.entries.is_empty() {
            return 0.0;
        }
        let errors = self.entries.iter().filter(|e| e.is_error()).count();
        errors as f64 / self.entries.len() as f64
    }

    /// Number of entries that targeted `model`.
    pub fn count_by_model(&self, model: &str) -> usize {
        self.entries.iter().filter(|e| e.model == model).count()
    }

    /// Serialize the whole log to a JSON array of entry objects.
    ///
    /// ```
    /// use llm_request_log::RequestLog;
    /// let mut log = RequestLog::new();
    /// log.record("r1", "m", 10, 5, 100);
    /// let arr = log.to_json();
    /// assert!(arr.is_array());
    /// assert_eq!(arr[0]["request_id"], "r1");
    /// ```
    pub fn to_json(&self) -> Value {
        Value::Array(self.entries.iter().map(|e| e.to_json()).collect())
    }

    /// Serialize the log as [JSON Lines](https://jsonlines.org/): one compact
    /// JSON object per line, the conventional format for streaming audit logs.
    ///
    /// The returned string has no trailing newline; an empty log yields `""`.
    ///
    /// ```
    /// use llm_request_log::RequestLog;
    /// let mut log = RequestLog::new();
    /// log.record("r1", "m", 10, 5, 100);
    /// log.record("r2", "m", 20, 10, 200);
    /// let jsonl = log.to_json_lines();
    /// assert_eq!(jsonl.lines().count(), 2);
    /// ```
    pub fn to_json_lines(&self) -> String {
        self.entries
            .iter()
            .map(|e| e.to_json().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Remove all recorded entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_log() {
        let log = RequestLog::new();
        assert!(log.is_empty());
        assert_eq!(log.len(), 0);
    }

    #[test]
    fn record_single_entry() {
        let mut log = RequestLog::new();
        log.record("r1", "claude-opus-4-7", 100, 50, 500);
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn get_by_id() {
        let mut log = RequestLog::new();
        log.record("abc", "gpt-5.4", 200, 100, 300);
        let e = log.get("abc").unwrap();
        assert_eq!(e.model, "gpt-5.4");
    }

    #[test]
    fn get_missing_returns_none() {
        let log = RequestLog::new();
        assert!(log.get("nope").is_none());
    }

    #[test]
    fn total_tokens() {
        let e = LogEntry {
            request_id: "x".into(),
            model: "m".into(),
            input_tokens: 100,
            output_tokens: 50,
            latency_ms: 0,
            metadata: None,
            error: None,
        };
        assert_eq!(e.total_tokens(), 150);
    }

    #[test]
    fn record_error_entry() {
        let mut log = RequestLog::new();
        log.record_error("e1", "claude-opus-4-7", "rate limit", 50);
        assert_eq!(log.errors().len(), 1);
        assert!(log.get("e1").unwrap().is_error());
    }

    #[test]
    fn by_model_filter() {
        let mut log = RequestLog::new();
        log.record("r1", "model-a", 10, 5, 100);
        log.record("r2", "model-b", 10, 5, 100);
        log.record("r3", "model-a", 10, 5, 100);
        assert_eq!(log.by_model("model-a").len(), 2);
        assert_eq!(log.by_model("model-b").len(), 1);
    }

    #[test]
    fn total_input_tokens() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 100, 0, 0);
        log.record("r2", "m", 200, 0, 0);
        assert_eq!(log.total_input_tokens(), 300);
    }

    #[test]
    fn total_output_tokens() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 0, 50, 0);
        log.record("r2", "m", 0, 75, 0);
        assert_eq!(log.total_output_tokens(), 125);
    }

    #[test]
    fn avg_latency() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 0, 0, 100);
        log.record("r2", "m", 0, 0, 200);
        assert!((log.avg_latency_ms() - 150.0).abs() < 0.01);
    }

    #[test]
    fn avg_latency_empty() {
        assert_eq!(RequestLog::new().avg_latency_ms(), 0.0);
    }

    #[test]
    fn slowest_entry() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 0, 0, 100);
        log.record("r2", "m", 0, 0, 999);
        assert_eq!(log.slowest().unwrap().request_id, "r2");
    }

    #[test]
    fn record_with_metadata() {
        let mut log = RequestLog::new();
        log.record_with_meta("r1", "m", 10, 5, 100, json!({"tag": "test"}));
        let e = log.get("r1").unwrap();
        assert!(e.metadata.is_some());
    }

    #[test]
    fn clear_resets_log() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 10, 5, 100);
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn total_tokens_aggregates_log() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 100, 50, 0);
        log.record("r2", "m", 200, 75, 0);
        assert_eq!(log.total_tokens(), 425);
    }

    #[test]
    fn total_tokens_saturates_on_overflow() {
        let e = LogEntry {
            request_id: "x".into(),
            model: "m".into(),
            input_tokens: u64::MAX,
            output_tokens: 10,
            latency_ms: 0,
            metadata: None,
            error: None,
        };
        assert_eq!(e.total_tokens(), u64::MAX);
    }

    #[test]
    fn error_rate_half() {
        let mut log = RequestLog::new();
        log.record("ok", "m", 10, 5, 100);
        log.record_error("bad", "m", "rate limit", 20);
        assert!((log.error_rate() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn error_rate_empty_is_zero() {
        assert_eq!(RequestLog::new().error_rate(), 0.0);
    }

    #[test]
    fn error_rate_all_success() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 10, 5, 100);
        log.record("r2", "m", 10, 5, 100);
        assert_eq!(log.error_rate(), 0.0);
    }

    #[test]
    fn count_by_model_counts() {
        let mut log = RequestLog::new();
        log.record("r1", "a", 10, 5, 100);
        log.record("r2", "b", 10, 5, 100);
        log.record("r3", "a", 10, 5, 100);
        assert_eq!(log.count_by_model("a"), 2);
        assert_eq!(log.count_by_model("b"), 1);
        assert_eq!(log.count_by_model("missing"), 0);
    }

    #[test]
    fn entry_to_json_success() {
        let mut log = RequestLog::new();
        log.record("r1", "claude-opus-4-7", 100, 50, 500);
        let v = log.get("r1").unwrap().to_json();
        assert_eq!(v["request_id"], "r1");
        assert_eq!(v["model"], "claude-opus-4-7");
        assert_eq!(v["input_tokens"], 100);
        assert_eq!(v["output_tokens"], 50);
        assert_eq!(v["total_tokens"], 150);
        assert_eq!(v["latency_ms"], 500);
        // Optional fields omitted when absent.
        assert!(v.get("error").is_none());
        assert!(v.get("metadata").is_none());
    }

    #[test]
    fn entry_to_json_includes_error_and_metadata() {
        let mut log = RequestLog::new();
        log.record_with_meta("r1", "m", 10, 5, 100, json!({"tag": "test"}));
        log.record_error("e1", "m", "boom", 50);

        let ok = log.get("r1").unwrap().to_json();
        assert_eq!(ok["metadata"]["tag"], "test");

        let err = log.get("e1").unwrap().to_json();
        assert_eq!(err["error"], "boom");
    }

    #[test]
    fn log_to_json_array() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 10, 5, 100);
        log.record("r2", "m", 20, 10, 200);
        let arr = log.to_json();
        assert!(arr.is_array());
        assert_eq!(arr.as_array().unwrap().len(), 2);
        assert_eq!(arr[1]["request_id"], "r2");
    }

    #[test]
    fn to_json_lines_one_per_entry() {
        let mut log = RequestLog::new();
        log.record("r1", "m", 10, 5, 100);
        log.record("r2", "m", 20, 10, 200);
        let text = log.to_json_lines();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        // Each line must be valid, independently parseable JSON.
        for line in lines {
            let parsed: Value = serde_json::from_str(line).unwrap();
            assert!(parsed["request_id"].is_string());
        }
    }

    #[test]
    fn to_json_lines_empty() {
        assert_eq!(RequestLog::new().to_json_lines(), "");
    }
}
