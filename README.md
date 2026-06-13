# llm-request-log

A small, dependency-light Rust library for keeping a structured audit log of
LLM API requests. Each request is recorded with a request ID, model name,
input/output token counts, latency, and optional JSON metadata or an error
message. It is designed for cost attribution, debugging, and request replay in
applications and agents that call large language models.

## Features

- Append-only `RequestLog` with cheap recording of successful and failed requests.
- Per-entry token accounting (`input_tokens`, `output_tokens`, `total_tokens()`).
- Optional structured `metadata` via `serde_json::Value`.
- Error recording with `record_error`, and filtering of failed requests with `errors()`.
- Lookups and aggregations: `get` by ID, `by_model`, `total_input_tokens`,
  `total_output_tokens`, `avg_latency_ms`, and `slowest`.

## Installation

Add it to your `Cargo.toml`:

```toml
[dependencies]
llm-request-log = "0.1"
```

## Usage

```rust
use llm_request_log::RequestLog;
use serde_json::json;

let mut log = RequestLog::new();

// Record a successful request: id, model, input tokens, output tokens, latency (ms).
log.record("req-1", "claude-opus-4-7", 200, 150, 1200);

// Record a request with structured metadata.
log.record_with_meta("req-2", "gpt-5.4", 120, 80, 900, json!({ "user": "alice" }));

// Record a failed request.
log.record_error("req-3", "claude-opus-4-7", "rate limit", 50);

// Inspect the log.
assert_eq!(log.len(), 3);
println!("total input tokens:  {}", log.total_input_tokens());
println!("total output tokens: {}", log.total_output_tokens());
println!("average latency:     {:.1} ms", log.avg_latency_ms());

if let Some(slowest) = log.slowest() {
    println!("slowest request: {}", slowest.request_id);
}

for err in log.errors() {
    eprintln!("failed request {}: {:?}", err.request_id, err.error);
}
```

## API overview

| Method | Description |
| --- | --- |
| `RequestLog::new()` | Create an empty log. |
| `record(id, model, in, out, latency)` | Record a successful request. |
| `record_with_meta(..., metadata)` | Record a request with JSON metadata. |
| `record_error(id, model, error, latency)` | Record a failed request. |
| `get(id)` | Look up an entry by request ID. |
| `by_model(model)` | All entries for a given model. |
| `errors()` | All entries that recorded an error. |
| `total_input_tokens()` / `total_output_tokens()` | Token totals across the log. |
| `avg_latency_ms()` | Mean latency in milliseconds. |
| `slowest()` | The entry with the highest latency. |
| `len()` / `is_empty()` / `clear()` | Size and lifecycle helpers. |

## Tech stack

- Rust (2021 edition)
- [`serde_json`](https://crates.io/crates/serde_json) for optional metadata values

## Development

```sh
cargo build
cargo test
```

## License

Licensed under the MIT License.
