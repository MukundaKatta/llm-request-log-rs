# llm-request-log

[![CI](https://github.com/MukundaKatta/llm-request-log-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/MukundaKatta/llm-request-log-rs/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](#license)

A small, dependency-light Rust library for keeping a **structured audit log of
LLM API requests**. Each entry records a request id, the model used, input and
output token counts, end-to-end latency, optional structured metadata, and an
optional error message.

It is designed for cost attribution, debugging, observability dashboards, and
request replay. The log is append-only and can be exported as a JSON array or as
[JSON Lines](https://jsonlines.org/) for shipping to a log store.

## Features

- Record successful requests, requests with metadata, and failed requests.
- Look up entries by request id or filter by model.
- Aggregate stats: total input/output/combined tokens, average latency, error
  rate, slowest request, per-model counts.
- Export to JSON (`Value`) or JSON Lines (`String`).
- Token aggregation uses saturating arithmetic, so it never panics on overflow.
- Only one runtime dependency (`serde_json`).

## Installation

Add the crate to your `Cargo.toml`:

```toml
[dependencies]
llm-request-log = "0.1"
```

## Usage

```rust
use llm_request_log::RequestLog;
use serde_json::json;

fn main() {
    let mut log = RequestLog::new();

    // Record a successful request: id, model, input tokens, output tokens, latency (ms).
    log.record("req-1", "claude-opus-4-7", 200, 150, 1200);

    // Attach structured metadata to a request.
    log.record_with_meta(
        "req-2",
        "claude-opus-4-7",
        320,
        90,
        980,
        json!({ "user": "u-42", "feature": "summarize" }),
    );

    // Record a failed request.
    log.record_error("req-3", "claude-opus-4-7", "rate limited", 80);

    // Aggregate stats.
    println!("requests:     {}", log.len());
    println!("total tokens: {}", log.total_tokens());
    println!("avg latency:  {:.1} ms", log.avg_latency_ms());
    println!("error rate:   {:.0}%", log.error_rate() * 100.0);

    if let Some(slowest) = log.slowest() {
        println!("slowest:      {} ({} ms)", slowest.request_id, slowest.latency_ms);
    }

    // Export the audit trail as JSON Lines for shipping to a log store.
    println!("{}", log.to_json_lines());
}
```

## API overview

### `RequestLog`

An append-only log of LLM requests.

| Method | Description |
| --- | --- |
| `new()` | Create an empty log. |
| `record(id, model, input_tokens, output_tokens, latency_ms)` | Record a successful request. |
| `record_with_meta(id, model, input_tokens, output_tokens, latency_ms, metadata)` | Record a request with JSON metadata. |
| `record_error(id, model, error, latency_ms)` | Record a failed request. |
| `len()` / `is_empty()` | Number of entries / whether the log is empty. |
| `entries()` | Borrow all entries in insertion order. |
| `get(id)` | Find the first entry with the given request id. |
| `by_model(model)` / `count_by_model(model)` | Entries for a model / count of them. |
| `errors()` | All entries that recorded an error. |
| `total_input_tokens()` / `total_output_tokens()` / `total_tokens()` | Token aggregates (saturating). |
| `avg_latency_ms()` | Mean latency across all entries (`0.0` when empty). |
| `error_rate()` | Fraction of requests that failed, in `0.0..=1.0`. |
| `slowest()` | Entry with the highest latency. |
| `to_json()` | Serialize the log to a JSON array. |
| `to_json_lines()` | Serialize the log to JSON Lines (one object per line). |
| `clear()` | Remove all entries. |

### `LogEntry`

A single recorded request. Public fields: `request_id`, `model`,
`input_tokens`, `output_tokens`, `latency_ms`, `metadata`, `error`.

| Method | Description |
| --- | --- |
| `total_tokens()` | Input plus output tokens (saturating). |
| `is_error()` | Whether this entry represents a failure. |
| `to_json()` | Serialize the entry to a JSON object (omits absent optional fields). |

## Development

```sh
cargo build
cargo test          # unit tests + doc-tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

## License

Licensed under the [MIT License](https://opensource.org/licenses/MIT).
