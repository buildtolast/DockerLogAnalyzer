use std::collections::HashMap;
use chrono::{DateTime, Utc, Timelike};

use crate::analyzer::patterns::normalize_message as normalize_pattern;
use crate::models::{LogEntry, LogLevel, LogReference};

/// Result of local narrative generation
pub struct NarrativeResult {
    pub text: String,
    pub references: Vec<LogReference>,
}

/// Error category for high-level grouping
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ErrorCategory {
    Connectivity,
    Timeout,
    Authentication,
    ResourceExhaustion,
    NotFound,
    ApplicationCrash,
    Storage,
    Permission,
    General,
}

impl ErrorCategory {
    fn label(&self) -> &'static str {
        match self {
            Self::Connectivity => "connectivity issues",
            Self::Timeout => "request timeouts",
            Self::Authentication => "authentication failures",
            Self::ResourceExhaustion => "resource exhaustion",
            Self::NotFound => "missing resource errors",
            Self::ApplicationCrash => "application errors",
            Self::Storage => "storage problems",
            Self::Permission => "permission errors",
            Self::General => "errors",
        }
    }

    fn action_hint(&self) -> &'static str {
        match self {
            Self::Connectivity => "Check network connectivity and whether the target service is running",
            Self::Timeout => "Investigate slow downstream services or increase timeout thresholds",
            Self::Authentication => "Verify credentials and token expiry",
            Self::ResourceExhaustion => "Check memory, connection pool, and thread pool limits",
            Self::NotFound => "Verify endpoint URLs and resource availability",
            Self::ApplicationCrash => "Check application logs for stack traces and debug details",
            Self::Storage => "Check disk space and storage quotas",
            Self::Permission => "Review access policies and service account permissions",
            Self::General => "Review the error details for root cause",
        }
    }
}

/// Classify an error message into a high-level category
fn classify_error(msg: &str) -> ErrorCategory {
    let lower = msg.to_lowercase();

    if lower.contains("connection refused")
        || lower.contains("connect error")
        || lower.contains("connection reset")
        || lower.contains("connection closed")
        || lower.contains("broken pipe")
        || lower.contains("no route to host")
        || lower.contains("network unreachable")
        || lower.contains("dns resolution")
        || lower.contains("econnrefused")
        || lower.contains("econnreset")
    {
        ErrorCategory::Connectivity
    } else if lower.contains("timeout")
        || lower.contains("timed out")
        || lower.contains("deadline exceeded")
        || lower.contains("request took too long")
        || lower.contains("gateway timeout")
        || lower.contains("504")
    {
        ErrorCategory::Timeout
    } else if lower.contains("unauthorized")
        || lower.contains("unauthenticated")
        || lower.contains("forbidden")
        || lower.contains("invalid token")
        || lower.contains("token expired")
        || lower.contains("invalid credentials")
        || lower.contains("401")
        || lower.contains("403")
    {
        ErrorCategory::Authentication
    } else if lower.contains("out of memory")
        || lower.contains("pool exhausted")
        || lower.contains("too many")
        || lower.contains("resource limit")
        || lower.contains("thread pool")
        || lower.contains("file descriptor")
        || lower.contains("oom")
        || lower.contains("heap space")
    {
        ErrorCategory::ResourceExhaustion
    } else if lower.contains("not found")
        || lower.contains("404")
        || lower.contains("no such")
        || lower.contains("does not exist")
    {
        ErrorCategory::NotFound
    } else if lower.contains("panic")
        || lower.contains("fatal")
        || lower.contains("segfault")
        || lower.contains("core dump")
        || lower.contains("nullpointerexception")
        || lower.contains("stack overflow")
        || lower.contains("unhandled exception")
    {
        ErrorCategory::ApplicationCrash
    } else if lower.contains("disk")
        || lower.contains("no space")
        || lower.contains("storage")
        || lower.contains("enospc")
    {
        ErrorCategory::Storage
    } else if lower.contains("permission denied")
        || lower.contains("access denied")
        || lower.contains("not permitted")
    {
        ErrorCategory::Permission
    } else {
        ErrorCategory::General
    }
}

/// Information about a group of similar errors
struct PatternInfo {
    category: ErrorCategory,
    count: usize,
    sources: Vec<String>,
    first_seen: DateTime<Utc>,
    last_seen: DateTime<Utc>,
    example_message: String,
    _representative_entry: usize, // index into entries
}

/// Generate a plain-English narrative summary from log entries without any AI API.
/// Produces high-level, abstract prose that describes what's happening in the system
/// rather than listing individual log lines.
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

    // Count by level and source
    let mut source_set: Vec<String> = Vec::new();
    let mut error_entries: Vec<(usize, &LogEntry)> = Vec::new();
    let mut warn_entries: Vec<&LogEntry> = Vec::new();
    let mut error_count = 0usize;
    let mut warn_count = 0usize;
    let mut source_error_counts: HashMap<String, usize> = HashMap::new();

    for (i, entry) in entries.iter().enumerate() {
        if !source_set.contains(&entry.source) {
            source_set.push(entry.source.clone());
        }
        match entry.level {
            LogLevel::Error | LogLevel::Fatal => {
                error_count += 1;
                error_entries.push((i, entry));
                *source_error_counts.entry(entry.source.clone()).or_insert(0) += 1;
            }
            LogLevel::Warn => {
                warn_count += 1;
                warn_entries.push(entry);
            }
            _ => {}
        }
    }

    let duration_mins = (last_ts - first_ts).num_minutes();
    let duration_str = if duration_mins < 1 {
        "under a minute".to_string()
    } else if duration_mins == 1 {
        "1 minute".to_string()
    } else if duration_mins < 60 {
        format!("{} minutes", duration_mins)
    } else {
        let hours = duration_mins / 60;
        let mins = duration_mins % 60;
        if mins == 0 {
            format!("{} hour{}", hours, if hours > 1 { "s" } else { "" })
        } else {
            format!("{} hour{} {} min", hours, if hours > 1 { "s" } else { "" }, mins)
        }
    };

    // === Paragraph 1: High-level situation assessment ===
    let situation = if error_count == 0 && warn_count == 0 {
        if let Some(q) = query {
            format!(
                "Across {} log entries matching \"{}\" over the past {}, all {} report normal activity with no errors or warnings.",
                total, q, duration_str, format_sources(&source_set)
            )
        } else {
            format!(
                "Over the past {}, {} processed {} log entries with no errors or warnings. All services appear healthy.",
                duration_str, format_sources(&source_set), total
            )
        }
    } else {
        let severity = if error_count > total / 3 {
            "significant issues"
        } else if error_count > total / 10 {
            "some issues"
        } else if error_count > 0 {
            "occasional errors"
        } else {
            "elevated warnings"
        };

        let affected = if source_error_counts.len() > 1 {
            format!("{} services are affected", source_error_counts.len())
        } else if let Some(src) = source_error_counts.keys().next() {
            format!("{} is the primary service affected", src)
        } else {
            "multiple services show warnings".to_string()
        };

        if let Some(q) = query {
            format!(
                "Logs matching \"{}\" show {} — {} over the past {}. {} error{} and {} warning{} detected across {} entries.",
                q, severity, affected, duration_str,
                error_count, if error_count != 1 { "s" } else { "" },
                warn_count, if warn_count != 1 { "s" } else { "" },
                total
            )
        } else {
            format!(
                "The system is experiencing {} — {} over the past {}. {} error{} and {} warning{} detected across {} entries.",
                severity, affected, duration_str,
                error_count, if error_count != 1 { "s" } else { "" },
                warn_count, if warn_count != 1 { "s" } else { "" },
                total
            )
        }
    };
    paragraphs.push(situation);

    // === Paragraph 2: What's going wrong — grouped by category ===
    if !error_entries.is_empty() {
        // Group errors by normalized pattern
        let mut pattern_groups: HashMap<String, PatternInfo> = HashMap::new();
        let mut pattern_order: Vec<String> = Vec::new();

        for (idx, entry) in &error_entries {
            let first_line = entry.message.split('\n').next().unwrap_or("");
            let normalized = normalize_pattern(first_line);
            let category = classify_error(&entry.message);

            let info = pattern_groups.entry(normalized.clone()).or_insert_with(|| {
                pattern_order.push(normalized.clone());
                PatternInfo {
                    category,
                    count: 0,
                    sources: Vec::new(),
                    first_seen: entry.timestamp,
                    last_seen: entry.timestamp,
                    example_message: first_line.to_string(),
                    _representative_entry: *idx,
                }
            });
            info.count += 1;
            info.last_seen = entry.timestamp;
            if !info.sources.contains(&entry.source) {
                info.sources.push(entry.source.clone());
            }
        }

        // Group patterns by category for high-level description
        let mut category_groups: HashMap<ErrorCategory, Vec<&PatternInfo>> = HashMap::new();
        let mut cat_order: Vec<ErrorCategory> = Vec::new();
        for key in &pattern_order {
            let info = &pattern_groups[key];
            let group = category_groups.entry(info.category.clone()).or_insert_with(|| {
                cat_order.push(info.category.clone());
                Vec::new()
            });
            group.push(info);
        }

        // Sort categories by total error count (descending)
        cat_order.sort_by(|a, b| {
            let count_a: usize = category_groups[a].iter().map(|p| p.count).sum();
            let count_b: usize = category_groups[b].iter().map(|p| p.count).sum();
            count_b.cmp(&count_a)
        });

        let mut issue_parts: Vec<String> = Vec::new();

        for cat in &cat_order {
            let patterns = &category_groups[cat];
            let total_in_cat: usize = patterns.iter().map(|p| p.count).sum();
            let mut all_sources: Vec<String> = Vec::new();
            for p in patterns {
                for s in &p.sources {
                    if !all_sources.contains(s) {
                        all_sources.push(s.clone());
                    }
                }
            }

            // Add references for the most significant pattern in each category
            let top_pattern = patterns.iter().max_by_key(|p| p.count).unwrap();
            references.push(LogReference {
                timestamp: top_pattern.first_seen,
                source: top_pattern.sources.first().cloned().unwrap_or_default(),
                level: "ERROR".to_string(),
                message: top_pattern.example_message.clone(),
            });

            let source_str = format_sources(&all_sources);
            let cat_label = cat.label();

            if patterns.len() == 1 {
                // Single pattern in this category — describe it concisely
                let p = patterns[0];
                let time_info = if p.first_seen == p.last_seen {
                    format!("at {}", format_clock_time(p.first_seen))
                } else {
                    format!("since {}", format_clock_time(p.first_seen))
                };

                if p.count == 1 {
                    issue_parts.push(format!(
                        "{} in {} — a single {} occurrence {}.",
                        capitalize(cat_label), source_str, cat_label.trim_end_matches('s'), time_info
                    ));
                } else {
                    issue_parts.push(format!(
                        "{} in {} — {} occurrences {}.",
                        capitalize(cat_label), source_str, total_in_cat, time_info
                    ));
                }
            } else {
                // Multiple patterns in this category
                let earliest = patterns.iter().map(|p| p.first_seen).min().unwrap();
                issue_parts.push(format!(
                    "{} in {} — {} distinct error patterns ({} total occurrences) since {}.",
                    capitalize(cat_label), source_str, patterns.len(), total_in_cat,
                    format_clock_time(earliest)
                ));
            }
        }

        if !issue_parts.is_empty() {
            paragraphs.push(issue_parts.join(" "));
        }

        // === Paragraph 3: Trend analysis ===
        // Split the time range into halves and compare error rates
        let midpoint = first_ts + (last_ts - first_ts) / 2;
        let first_half_errors = error_entries.iter().filter(|(_, e)| e.timestamp <= midpoint).count();
        let second_half_errors = error_entries.iter().filter(|(_, e)| e.timestamp > midpoint).count();

        // Check for cascading — did errors spread to new services over time?
        let early_sources: Vec<&str> = error_entries.iter()
            .filter(|(_, e)| e.timestamp <= midpoint)
            .map(|(_, e)| e.source.as_str())
            .collect::<std::collections::HashSet<_>>()
            .into_iter().collect();
        let late_sources: Vec<&str> = error_entries.iter()
            .filter(|(_, e)| e.timestamp > midpoint)
            .map(|(_, e)| e.source.as_str())
            .collect::<std::collections::HashSet<_>>()
            .into_iter().collect();
        let new_sources: Vec<&&str> = late_sources.iter()
            .filter(|s| !early_sources.contains(*s))
            .collect();

        let mut trend_parts: Vec<String> = Vec::new();

        if second_half_errors > first_half_errors * 2 && first_half_errors > 0 {
            trend_parts.push("Error rate is increasing — the situation appears to be getting worse.".to_string());
        } else if first_half_errors > second_half_errors * 2 && second_half_errors > 0 {
            trend_parts.push("Error rate is decreasing — the situation may be stabilizing.".to_string());
        } else if first_half_errors > 0 && second_half_errors > 0 {
            trend_parts.push("Error rate has been relatively steady throughout the period.".to_string());
        }

        if !new_sources.is_empty() && !early_sources.is_empty() {
            trend_parts.push(format!(
                "Errors have spread to {} after initially appearing in {}, suggesting a cascading impact.",
                format_sources(&new_sources.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                format_sources(&early_sources.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            ));
        }

        if !trend_parts.is_empty() {
            paragraphs.push(trend_parts.join(" "));
        }
    }

    // === Paragraph 4: Warnings (only if noteworthy) ===
    if warn_count >= 5 && error_count == 0 {
        // Warnings-only scenario — give them attention
        let warn_sources: Vec<String> = warn_entries.iter()
            .map(|e| e.source.clone())
            .collect::<std::collections::HashSet<_>>()
            .into_iter().collect();
        paragraphs.push(format!(
            "{} warnings detected in {} — while no errors have occurred, the elevated warning level may indicate emerging issues worth monitoring.",
            warn_count, format_sources(&warn_sources)
        ));
    }

    // === Paragraph 5: Current state and recommendation ===
    let last_few: Vec<&LogEntry> = entries.iter().rev().take(5).collect();
    let recent_errors = last_few.iter()
        .filter(|e| matches!(e.level, LogLevel::Error | LogLevel::Fatal))
        .count();

    if error_count > 0 {
        // Find the dominant category for recommendation
        let dominant_cat = error_entries.iter()
            .map(|(_, e)| classify_error(&e.message))
            .fold(HashMap::new(), |mut acc, cat| {
                *acc.entry(cat).or_insert(0usize) += 1;
                acc
            })
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .map(|(cat, _)| cat)
            .unwrap_or(ErrorCategory::General);

        let status = if recent_errors >= 3 {
            "Issues are actively occurring and appear ongoing."
        } else if recent_errors > 0 {
            "Errors are still appearing in the most recent logs."
        } else {
            "The most recent logs show normal activity — the issues may have resolved."
        };

        // Sort sources by error count for the "most impacted" line
        let mut sorted_sources: Vec<(&String, &usize)> = source_error_counts.iter().collect();
        sorted_sources.sort_by(|a, b| b.1.cmp(a.1));

        let impact = if sorted_sources.len() > 1 {
            let top = sorted_sources[0];
            format!(" {} is the most impacted service ({} errors).", top.0, top.1)
        } else {
            String::new()
        };

        paragraphs.push(format!(
            "{}{} Recommended action: {}.",
            status, impact, dominant_cat.action_hint()
        ));
    } else {
        paragraphs.push(format!(
            "As of {}, all services appear to be operating normally.",
            format_clock_time(last_ts)
        ));
    }

    NarrativeResult {
        text: paragraphs.join("\n\n"),
        references,
    }
}

// === Helper functions ===

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
    }
}

/// Format a timestamp as "HH:MM"
fn format_clock_time(ts: DateTime<Utc>) -> String {
    format!("{:02}:{:02}", ts.hour(), ts.minute())
}

/// Format a list of source names into English
fn format_sources<S: AsRef<str>>(sources: &[S]) -> String {
    match sources.len() {
        0 => "unknown services".to_string(),
        1 => sources[0].as_ref().to_string(),
        2 => format!("{} and {}", sources[0].as_ref(), sources[1].as_ref()),
        _ => {
            let last = sources.last().unwrap().as_ref();
            let rest: Vec<&str> = sources[..sources.len() - 1].iter().map(|s| s.as_ref()).collect();
            format!("{}, and {}", rest.join(", "), last)
        }
    }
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
        assert!(result.text.contains("web-api"));
        assert!(result.text.contains("no errors"));
        assert!(result.text.contains("healthy") || result.text.contains("normally"));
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
        assert!(result.text.contains("connectivity") || result.text.contains("issues"));
        assert!(!result.references.is_empty());
    }

    #[test]
    fn test_query_narrative() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "auth-svc", "Connection timeout"),
            make_entry(30, LogLevel::Error, "auth-svc", "Connection refused"),
        ];
        let result = generate_narrative(&entries, Some("Connection"));
        assert!(result.text.contains("\"Connection\""));
    }

    #[test]
    fn test_multi_source_narrative() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "web-api", "Connection refused to database"),
            make_entry(30, LogLevel::Info, "auth-svc", "Request processed"),
            make_entry(60, LogLevel::Error, "web-api", "Connection refused to database"),
            make_entry(90, LogLevel::Error, "auth-svc", "Timeout waiting for response"),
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
    }

    #[test]
    fn test_high_level_categories() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "api", "Connection refused to 192.168.1.100:5432"),
            make_entry(30, LogLevel::Error, "api", "Connection refused to 192.168.1.100:5432"),
            make_entry(60, LogLevel::Error, "auth", "Timeout waiting for response from provider"),
        ];
        let result = generate_narrative(&entries, None);
        // Should describe categories, not raw messages
        assert!(result.text.contains("onnectivity") || result.text.contains("imeout"));
        // Should NOT contain raw IP addresses in the narrative
        assert!(!result.text.contains("192.168.1.100"));
    }

    #[test]
    fn test_recommendation_present() {
        let entries = vec![
            make_entry(0, LogLevel::Error, "api", "Connection refused to database"),
        ];
        let result = generate_narrative(&entries, None);
        assert!(result.text.contains("Recommended action"));
    }
}
