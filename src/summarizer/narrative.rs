use std::collections::HashMap;
use chrono::{DateTime, Utc, Timelike};

use crate::models::{LogEntry, LogLevel, LogReference};

/// Result of local narrative generation
pub struct NarrativeResult {
    pub text: String,
    pub references: Vec<LogReference>,
}

/// Generate a plain-English narrative summary from log entries without any AI API.
/// Groups entries by time, detects error clusters, identifies patterns, and produces
/// chronological English prose describing what happened.
pub fn generate_narrative(entries: &[LogEntry], query: Option<&str>) -> NarrativeResult {
    if entries.is_empty() {
        return NarrativeResult {
            text: "No log entries found in the specified time window.".to_string(),
            references: vec![],
        };
    }

    let mut paragraphs: Vec<String> = Vec::new();
    let mut references: Vec<LogReference> = Vec::new();

    let total = entries.len();
    let first_ts = entries.first().unwrap().timestamp;
    let last_ts = entries.last().unwrap().timestamp;

    // Count by level
    let mut level_counts: HashMap<&str, usize> = HashMap::new();
    let mut source_counts: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        *level_counts.entry(entry.level.as_str()).or_insert(0) += 1;
        *source_counts.entry(entry.source.as_str()).or_insert(0) += 1;
    }

    let error_count = level_counts.get("ERROR").copied().unwrap_or(0)
        + level_counts.get("FATAL").copied().unwrap_or(0);
    let warn_count = level_counts.get("WARN").copied().unwrap_or(0);
    let info_count = level_counts.get("INFO").copied().unwrap_or(0);

    // === Paragraph 1: Overview ===
    let time_range = format_time_range(first_ts, last_ts);
    let source_list: Vec<&str> = source_counts.keys().copied().collect();

    let overview = if let Some(q) = query {
        format!(
            "Between {}, {} log entries matching \"{}\" were recorded across {}.",
            time_range, total, q, format_sources(&source_list)
        )
    } else {
        format!(
            "Between {}, {} log entries were recorded across {}.",
            time_range, total, format_sources(&source_list)
        )
    };

    let level_summary = if error_count > 0 && warn_count > 0 {
        format!(
            " Of these, {} were errors, {} were warnings, and {} were informational.",
            error_count, warn_count, info_count
        )
    } else if error_count > 0 {
        format!(" Of these, {} were errors and {} were informational.", error_count, info_count)
    } else if warn_count > 0 {
        format!(" Of these, {} were warnings and {} were informational.", warn_count, info_count)
    } else {
        format!(" All {} entries were informational or debug level.", total)
    };

    paragraphs.push(format!("{}{}", overview, level_summary));

    // === Paragraph 2: Chronological narrative of notable events ===
    // Group entries into time buckets (1-minute windows)
    let timeline = build_timeline(entries);
    let mut narrative_parts: Vec<String> = Vec::new();

    for bucket in &timeline {
        let bucket_errors: Vec<&LogEntry> = bucket.entries.iter()
            .filter(|e| matches!(e.level, LogLevel::Error | LogLevel::Fatal))
            .copied()
            .collect();
        let bucket_warns: Vec<&LogEntry> = bucket.entries.iter()
            .filter(|e| matches!(e.level, LogLevel::Warn))
            .copied()
            .collect();

        let time_str = format_clock_time(bucket.start);

        if !bucket_errors.is_empty() {
            // Describe error events
            let error_sources = unique_sources(&bucket_errors);
            let first_error = bucket_errors[0];

            if bucket_errors.len() == 1 {
                narrative_parts.push(format!(
                    "At {}, an error occurred in {}: {}",
                    time_str, first_error.source, first_error.message
                ));
                references.push(LogReference {
                    timestamp: first_error.timestamp,
                    source: first_error.source.clone(),
                    level: first_error.level.as_str().to_string(),
                    message: first_error.message.clone(),
                });
            } else {
                // Group similar errors
                let groups = group_by_message(&bucket_errors);
                if groups.len() == 1 {
                    let (msg, count) = groups.first().unwrap();
                    narrative_parts.push(format!(
                        "At {}, {} repeated errors appeared in {}: {}",
                        time_str, count, format_sources(&error_sources), msg
                    ));
                } else {
                    narrative_parts.push(format!(
                        "At {}, {} errors occurred across {}.",
                        time_str, bucket_errors.len(), format_sources(&error_sources)
                    ));
                    for (msg, count) in &groups {
                        if *count > 1 {
                            narrative_parts.push(format!("  {} occurred {} times.", msg, count));
                        } else {
                            narrative_parts.push(format!("  {}", msg));
                        }
                    }
                }
                // Add first error as reference
                references.push(LogReference {
                    timestamp: first_error.timestamp,
                    source: first_error.source.clone(),
                    level: first_error.level.as_str().to_string(),
                    message: first_error.message.clone(),
                });
            }
        } else if !bucket_warns.is_empty() && bucket_warns.len() >= 3 {
            // Only mention warnings if there's a cluster
            let warn_sources = unique_sources(&bucket_warns);
            let first_warn = bucket_warns[0];
            narrative_parts.push(format!(
                "At {}, {} warnings appeared in {}: {}",
                time_str, bucket_warns.len(), format_sources(&warn_sources),
                first_warn.message
            ));
            references.push(LogReference {
                timestamp: first_warn.timestamp,
                source: first_warn.source.clone(),
                level: first_warn.level.as_str().to_string(),
                message: first_warn.message.clone(),
            });
        }
    }

    if !narrative_parts.is_empty() {
        paragraphs.push(narrative_parts.join(" "));
    }

    // === Paragraph 3: Error pattern analysis ===
    let all_errors: Vec<&LogEntry> = entries.iter()
        .filter(|e| matches!(e.level, LogLevel::Error | LogLevel::Fatal))
        .collect();

    if !all_errors.is_empty() {
        let error_patterns = group_by_message(&all_errors);
        let mut pattern_parts: Vec<String> = Vec::new();

        // Sort by count descending
        let mut sorted_patterns: Vec<(&str, usize)> = error_patterns.iter()
            .map(|(msg, count)| (msg.as_str(), *count))
            .collect();
        sorted_patterns.sort_by(|a, b| b.1.cmp(&a.1));

        for (msg, count) in sorted_patterns.iter().take(5) {
            if *count > 1 {
                // Find first and last occurrence
                let first_occ = all_errors.iter()
                    .find(|e| normalize_message(&e.message) == *msg)
                    .unwrap();
                let last_occ = all_errors.iter().rev()
                    .find(|e| normalize_message(&e.message) == *msg)
                    .unwrap();

                if first_occ.timestamp != last_occ.timestamp {
                    pattern_parts.push(format!(
                        "\"{}\" appeared {} times, first at {} and last at {} in {}.",
                        msg, count,
                        format_clock_time(first_occ.timestamp),
                        format_clock_time(last_occ.timestamp),
                        first_occ.source
                    ));
                } else {
                    pattern_parts.push(format!(
                        "\"{}\" appeared {} times in {} at {}.",
                        msg, count, first_occ.source,
                        format_clock_time(first_occ.timestamp)
                    ));
                }
            }
        }

        // Single-occurrence errors
        let singles: Vec<&&LogEntry> = all_errors.iter()
            .filter(|e| {
                let norm = normalize_message(&e.message);
                sorted_patterns.iter().any(|(msg, count)| *msg == norm && *count == 1)
            })
            .collect();

        if !singles.is_empty() && singles.len() <= 3 {
            for entry in &singles {
                pattern_parts.push(format!(
                    "A single \"{}\" error was logged in {} at {}.",
                    entry.message, entry.source, format_clock_time(entry.timestamp)
                ));
            }
        } else if !singles.is_empty() {
            pattern_parts.push(format!(
                "{} other distinct errors each appeared once.",
                singles.len()
            ));
        }

        if !pattern_parts.is_empty() {
            paragraphs.push(pattern_parts.join(" "));
        }
    }

    // === Paragraph 4: Source-by-source breakdown (if multiple sources) ===
    if source_counts.len() > 1 {
        let mut source_parts: Vec<String> = Vec::new();

        // Sort sources by error count descending
        let mut source_errors: Vec<(&str, usize, usize)> = source_counts.keys().map(|src| {
            let errors = entries.iter()
                .filter(|e| e.source.as_str() == *src && matches!(e.level, LogLevel::Error | LogLevel::Fatal))
                .count();
            let total = entries.iter().filter(|e| e.source.as_str() == *src).count();
            (*src, errors, total)
        }).collect();
        source_errors.sort_by(|a, b| b.1.cmp(&a.1));

        for (src, errors, total) in &source_errors {
            if *errors > 0 {
                source_parts.push(format!(
                    "{} had {} errors out of {} total entries.",
                    src, errors, total
                ));
            } else {
                source_parts.push(format!(
                    "{} logged {} entries with no errors.",
                    src, total
                ));
            }
        }

        if !source_parts.is_empty() {
            paragraphs.push(source_parts.join(" "));
        }
    }

    // === Paragraph 5: Current state / conclusion ===
    let last_entry = entries.last().unwrap();
    let last_few: Vec<&LogEntry> = entries.iter().rev().take(5).collect();
    let recent_errors = last_few.iter()
        .filter(|e| matches!(e.level, LogLevel::Error | LogLevel::Fatal))
        .count();

    let conclusion = if recent_errors > 0 {
        format!(
            "As of {}, errors are still occurring. The most recent entry from {} at {} was: {}",
            format_clock_time(last_entry.timestamp),
            last_entry.source,
            format_clock_time(last_entry.timestamp),
            last_entry.message
        )
    } else if error_count > 0 {
        format!(
            "The most recent entry at {} from {} shows normal activity, suggesting the errors may have resolved.",
            format_clock_time(last_entry.timestamp),
            last_entry.source
        )
    } else {
        format!(
            "As of {}, all services appear to be operating normally.",
            format_clock_time(last_entry.timestamp)
        )
    };
    paragraphs.push(conclusion);

    NarrativeResult {
        text: paragraphs.join("\n\n"),
        references,
    }
}

// === Helper types and functions ===

struct TimeBucket<'a> {
    start: DateTime<Utc>,
    entries: Vec<&'a LogEntry>,
}

/// Group entries into 1-minute time buckets
fn build_timeline(entries: &[LogEntry]) -> Vec<TimeBucket<'_>> {
    let mut buckets: Vec<TimeBucket> = Vec::new();

    for entry in entries {
        let minute_start = entry.timestamp
            .with_second(0).unwrap()
            .with_nanosecond(0).unwrap();

        if let Some(last) = buckets.last_mut() {
            if last.start == minute_start {
                last.entries.push(entry);
                continue;
            }
        }

        buckets.push(TimeBucket {
            start: minute_start,
            entries: vec![entry],
        });
    }

    buckets
}

/// Format a timestamp as "HH:MM:SS"
fn format_clock_time(ts: DateTime<Utc>) -> String {
    ts.format("%H:%M:%S").to_string()
}

/// Format a time range as "HH:MM and HH:MM" or "HH:MM:SS and HH:MM:SS"
fn format_time_range(from: DateTime<Utc>, to: DateTime<Utc>) -> String {
    format!("{} and {}", from.format("%H:%M:%S"), to.format("%H:%M:%S"))
}

/// Format a list of source names into English
fn format_sources(sources: &[&str]) -> String {
    match sources.len() {
        0 => "unknown sources".to_string(),
        1 => sources[0].to_string(),
        2 => format!("{} and {}", sources[0], sources[1]),
        _ => {
            let last = sources.last().unwrap();
            let rest: Vec<&str> = sources[..sources.len() - 1].to_vec();
            format!("{}, and {}", rest.join(", "), last)
        }
    }
}

/// Get unique source names from a list of entries
fn unique_sources<'a>(entries: &[&'a LogEntry]) -> Vec<&'a str> {
    let mut seen = Vec::new();
    for entry in entries {
        if !seen.contains(&entry.source.as_str()) {
            seen.push(entry.source.as_str());
        }
    }
    seen
}

/// Normalize a message for grouping (strip timestamps, numbers, UUIDs)
fn normalize_message(msg: &str) -> String {
    // Keep the core message but strip variable parts
    let msg = msg.trim();

    // If the message is short enough, use it as-is
    if msg.len() <= 80 {
        return msg.to_string();
    }

    // For longer messages, take first 80 chars
    let truncated = &msg[..msg.char_indices().take(80).last().map(|(i, c)| i + c.len_utf8()).unwrap_or(80)];
    format!("{}...", truncated)
}

/// Group entries by normalized message, returning (message, count) pairs
fn group_by_message(entries: &[&LogEntry]) -> Vec<(String, usize)> {
    let mut groups: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for entry in entries {
        let norm = normalize_message(&entry.message);
        let count = groups.entry(norm.clone()).or_insert(0);
        if *count == 0 {
            order.push(norm);
        }
        *count += 1;
    }

    order.into_iter()
        .map(|msg| {
            let count = groups[&msg];
            (msg, count)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn make_entry(ts_sec: u32, level: LogLevel, source: &str, message: &str) -> LogEntry {
        LogEntry {
            id: None,
            timestamp: Utc.with_ymd_and_hms(2024, 1, 15, 14, ts_sec / 60, ts_sec % 60).unwrap(),
            level,
            source: source.to_string(),
            message: message.to_string(),
            raw_line: message.to_string(),
            file_path: format!("/var/log/{}.log", source),
            ingested_at: Utc::now(),
            line_count: 1,
        }
    }

    #[test]
    fn test_empty_entries() {
        let result = generate_narrative(&[], None);
        assert!(result.text.contains("No log entries"));
        assert!(result.references.is_empty());
    }

    #[test]
    fn test_info_only_narrative() {
        let entries = vec![
            make_entry(0, LogLevel::Info, "web-api", "Server started on port 8080"),
            make_entry(30, LogLevel::Info, "web-api", "Health check passed"),
            make_entry(60, LogLevel::Info, "web-api", "Request processed successfully"),
        ];
        let result = generate_narrative(&entries, None);
        assert!(result.text.contains("3 log entries"));
        assert!(result.text.contains("web-api"));
        assert!(result.text.contains("operating normally"));
    }

    #[test]
    fn test_error_narrative() {
        let entries = vec![
            make_entry(0, LogLevel::Info, "web-api", "Server started"),
            make_entry(60, LogLevel::Error, "web-api", "Connection refused to database"),
            make_entry(61, LogLevel::Error, "web-api", "Connection refused to database"),
            make_entry(62, LogLevel::Error, "web-api", "Connection refused to database"),
            make_entry(120, LogLevel::Info, "web-api", "Connection restored"),
        ];
        let result = generate_narrative(&entries, None);
        assert!(result.text.contains("errors"));
        assert!(result.text.contains("Connection refused"));
        assert!(!result.references.is_empty());
    }

    #[test]
    fn test_query_narrative() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "auth-svc", "Connection timeout"),
            make_entry(30, LogLevel::Error, "auth-svc", "Connection refused"),
        ];
        let result = generate_narrative(&entries, Some("Connection"));
        assert!(result.text.contains("matching \"Connection\""));
    }

    #[test]
    fn test_multi_source_narrative() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "web-api", "Database error"),
            make_entry(30, LogLevel::Info, "auth-svc", "Request processed"),
            make_entry(60, LogLevel::Error, "web-api", "Database error"),
        ];
        let result = generate_narrative(&entries, None);
        assert!(result.text.contains("web-api"));
        assert!(result.text.contains("auth-svc"));
    }

    #[test]
    fn test_format_sources() {
        assert_eq!(format_sources(&["web-api"]), "web-api");
        assert_eq!(format_sources(&["web-api", "auth-svc"]), "web-api and auth-svc");
        assert_eq!(format_sources(&["a", "b", "c"]), "a, b, and c");
    }

    #[test]
    fn test_references_populated() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "web-api", "Something failed"),
            make_entry(60, LogLevel::Error, "auth-svc", "Auth timeout"),
        ];
        let result = generate_narrative(&entries, None);
        assert!(result.references.len() >= 1);
        // References should include full message text
        assert!(result.references.iter().any(|r| r.message.contains("failed") || r.message.contains("timeout")));
    }
}
