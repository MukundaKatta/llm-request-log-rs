//! End-to-end example mirroring the README usage section.
//!
//! Run with: `cargo run --example basic`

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
        println!(
            "slowest:      {} ({} ms)",
            slowest.request_id, slowest.latency_ms
        );
    }

    // Export the audit trail as JSON Lines for shipping to a log store.
    println!("---");
    println!("{}", log.to_json_lines());
}
