/*!
llm-request-log: append-only JSONL request/response log for LLM calls.

Write a structured log entry for every LLM request your agent makes. Entries
are newline-delimited JSON. Useful for debugging, cost auditing, and replay.

```rust
use llm_request_log::{RequestLog, LogEntry};
use serde_json::json;

let log = RequestLog::in_memory();
log.record(
    "claude-sonnet-4-6",
    &[json!({"role": "user", "content": "hello"})],
    &json!({"content": [{"type": "text", "text": "Hi!"}]}),
    120,
).unwrap();
assert_eq!(log.len(), 1);
```
*/

use serde_json::Value;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// One log entry.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub model: String,
    pub messages: Vec<Value>,
    pub response: Value,
    pub duration_ms: u64,
    pub timestamp: f64,
}

impl LogEntry {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "model": self.model,
            "messages": self.messages,
            "response": self.response,
            "duration_ms": self.duration_ms,
            "timestamp": self.timestamp,
        })
    }

    /// Serialize to a single JSONL line.
    pub fn to_jsonl(&self) -> String {
        serde_json::to_string(&self.to_json()).unwrap_or_default()
    }
}

// ---- Sink trait -----------------------------------------------------------

trait Sink: Send + Sync {
    fn append(&self, entry: &LogEntry) -> io::Result<()>;
    fn entries(&self) -> Vec<LogEntry>;
}

// ---- InMemory sink --------------------------------------------------------

struct InMemory {
    entries: Mutex<Vec<LogEntry>>,
}

impl Sink for InMemory {
    fn append(&self, entry: &LogEntry) -> io::Result<()> {
        self.entries.lock().unwrap().push(entry.clone());
        Ok(())
    }

    fn entries(&self) -> Vec<LogEntry> {
        self.entries.lock().unwrap().clone()
    }
}

// ---- File sink ------------------------------------------------------------

struct FileSink {
    path: std::path::PathBuf,
    file: Mutex<std::fs::File>,
}

impl FileSink {
    fn new(path: impl Into<std::path::PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        Ok(Self {
            path,
            file: Mutex::new(file),
        })
    }
}

impl Sink for FileSink {
    fn append(&self, entry: &LogEntry) -> io::Result<()> {
        let line = entry.to_jsonl() + "\n";
        let mut f = self.file.lock().unwrap();
        f.write_all(line.as_bytes())
    }

    fn entries(&self) -> Vec<LogEntry> {
        // Read back from disk.
        let content = std::fs::read_to_string(&self.path).unwrap_or_default();
        content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| {
                Some(LogEntry {
                    model: v["model"].as_str()?.to_owned(),
                    messages: v["messages"].as_array()?.clone(),
                    response: v["response"].clone(),
                    duration_ms: v["duration_ms"].as_u64()?,
                    timestamp: v["timestamp"].as_f64()?,
                })
            })
            .collect()
    }
}

// ---- RequestLog -----------------------------------------------------------

/// An LLM request/response logger.
pub struct RequestLog {
    sink: Arc<dyn Sink>,
}

impl RequestLog {
    /// Create an in-memory log (no file I/O).
    pub fn in_memory() -> Self {
        Self {
            sink: Arc::new(InMemory { entries: Mutex::new(Vec::new()) }),
        }
    }

    /// Create a file-backed JSONL log, appending to `path`.
    pub fn file(path: impl Into<std::path::PathBuf>) -> io::Result<Self> {
        Ok(Self {
            sink: Arc::new(FileSink::new(path)?),
        })
    }

    /// Record one LLM call.
    pub fn record(
        &self,
        model: &str,
        messages: &[Value],
        response: &Value,
        duration_ms: u64,
    ) -> io::Result<()> {
        let entry = LogEntry {
            model: model.to_owned(),
            messages: messages.to_vec(),
            response: response.clone(),
            duration_ms,
            timestamp: now_f64(),
        };
        self.sink.append(&entry)
    }

    /// All recorded entries.
    pub fn entries(&self) -> Vec<LogEntry> {
        self.sink.entries()
    }

    /// Number of recorded entries.
    pub fn len(&self) -> usize {
        self.entries().len()
    }

    /// True if no entries have been recorded.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Entries for a specific model.
    pub fn by_model(&self, model: &str) -> Vec<LogEntry> {
        self.entries()
            .into_iter()
            .filter(|e| e.model == model)
            .collect()
    }

    /// Total duration across all recorded calls.
    pub fn total_duration_ms(&self) -> u64 {
        self.entries().iter().map(|e| e.duration_ms).sum()
    }
}

impl std::fmt::Debug for RequestLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestLog")
            .field("entries", &self.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_log() -> RequestLog {
        let log = RequestLog::in_memory();
        log.record(
            "claude-sonnet-4-6",
            &[json!({"role": "user", "content": "hello"})],
            &json!({"content": [{"type": "text", "text": "Hi!"}]}),
            100,
        ).unwrap();
        log
    }

    #[test]
    fn record_creates_entry() {
        let log = make_log();
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn entry_fields_correct() {
        let log = make_log();
        let e = &log.entries()[0];
        assert_eq!(e.model, "claude-sonnet-4-6");
        assert_eq!(e.duration_ms, 100);
    }

    #[test]
    fn is_empty_initially() {
        let log = RequestLog::in_memory();
        assert!(log.is_empty());
    }

    #[test]
    fn multiple_records() {
        let log = RequestLog::in_memory();
        for i in 0..5u64 {
            log.record("m", &[], &json!(null), i * 10).unwrap();
        }
        assert_eq!(log.len(), 5);
    }

    #[test]
    fn by_model_filters() {
        let log = RequestLog::in_memory();
        log.record("m1", &[], &json!(null), 10).unwrap();
        log.record("m2", &[], &json!(null), 20).unwrap();
        log.record("m1", &[], &json!(null), 30).unwrap();
        assert_eq!(log.by_model("m1").len(), 2);
        assert_eq!(log.by_model("m2").len(), 1);
    }

    #[test]
    fn total_duration_sums() {
        let log = RequestLog::in_memory();
        log.record("m", &[], &json!(null), 100).unwrap();
        log.record("m", &[], &json!(null), 200).unwrap();
        assert_eq!(log.total_duration_ms(), 300);
    }

    #[test]
    fn entry_to_json_has_fields() {
        let log = make_log();
        let j = log.entries()[0].to_json();
        assert_eq!(j["model"], "claude-sonnet-4-6");
        assert_eq!(j["duration_ms"], 100);
        assert!(j["timestamp"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn entry_to_jsonl_is_single_line() {
        let log = make_log();
        let line = log.entries()[0].to_jsonl();
        assert!(!line.contains('\n'));
        assert!(line.starts_with('{'));
    }

    #[test]
    fn file_log_round_trips() {
        use std::io::Write;
        let dir = std::env::temp_dir();
        let path = dir.join(format!("llm_request_log_test_{}.jsonl", std::process::id()));
        {
            let log = RequestLog::file(&path).unwrap();
            log.record("m", &[json!({"role": "user", "content": "q"})], &json!("r"), 50).unwrap();
            log.record("m2", &[], &json!(null), 75).unwrap();
        }
        let log2 = RequestLog::file(&path).unwrap();
        assert_eq!(log2.len(), 2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn debug_format() {
        let log = RequestLog::in_memory();
        let s = format!("{:?}", log);
        assert!(s.contains("RequestLog"));
    }

    #[test]
    fn timestamp_is_positive() {
        let log = make_log();
        assert!(log.entries()[0].timestamp > 0.0);
    }
}
