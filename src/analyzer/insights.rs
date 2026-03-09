use crate::models::{DashboardState, Insight, SuppressedPattern};
use std::collections::HashSet;

/// Generate a stable suppression key for an insight.
/// Pattern-based insights use the normalized pattern; others use a type+source key.
pub fn insight_key(insight: &Insight) -> String {
    // If the insight has a normalized pattern, use it (most stable)
    if let Some(ref pat) = insight.pattern {
        return format!("PAT|{}|{}", insight.source.as_deref().unwrap_or(""), pat);
    }
    // Source-based insights: type + source
    let title = &insight.title;
    if title.starts_with("Anomaly detected in ") {
        return format!("ANOM|{}", insight.source.as_deref().unwrap_or(""));
    }
    if title.starts_with("High error rate in ") {
        return format!("HERR|{}", insight.source.as_deref().unwrap_or(""));
    }
    if title.starts_with("Elevated errors in ") {
        return format!("EERR|{}", insight.source.as_deref().unwrap_or(""));
    }
    if title.ends_with(" has many warnings") {
        return format!("WARN|{}", insight.source.as_deref().unwrap_or(""));
    }
    if title == "Errors across multiple services" {
        return "MULTI".to_string();
    }
    // Fallback: title itself
    title.clone()
}

/// Generate proactive insights from current analytics state.
/// Examines error rates, patterns, anomalies, and source health
/// to surface actionable suggestions the user can explore.
/// Filters out insights whose keys match any suppressed pattern.
pub fn generate_insights(state: &DashboardState, suppressed: &[SuppressedPattern]) -> Vec<Insight> {
    let suppressed_keys: HashSet<&str> = suppressed.iter().map(|s| s.key.as_str()).collect();
    let mut insights: Vec<Insight> = Vec::new();

    // Analyze each source's latest analytics
    for (source, snapshot) in &state.latest_analytics {
        // 1. Anomaly detection
        if snapshot.anomaly_detected {
            let ins = Insight {
                severity: "critical".to_string(),
                title: format!("Anomaly detected in {}", source),
                description: format!(
                    "{} is showing unusual error activity — error rate {:.2}/s is significantly above the 24-hour average.",
                    source, snapshot.error_rate
                ),
                source: Some(source.clone()),
                suggested_query: None,
                suggested_level: Some("ERROR".to_string()),
                pattern: None,
            };
            if !suppressed_keys.contains(insight_key(&ins).as_str()) {
                insights.push(ins);
            }
        }

        // 2. High error rate (not flagged as anomaly but still notable)
        if !snapshot.anomaly_detected && snapshot.error_count > 0 {
            let error_pct = if snapshot.total_count > 0 {
                (snapshot.error_count as f64 / snapshot.total_count as f64) * 100.0
            } else {
                0.0
            };

            if error_pct > 20.0 {
                let ins = Insight {
                    severity: "critical".to_string(),
                    title: format!("High error rate in {}", source),
                    description: format!(
                        "{:.0}% of logs from {} in the last hour are errors ({} errors out of {} total).",
                        error_pct, source, snapshot.error_count, snapshot.total_count
                    ),
                    source: Some(source.clone()),
                    suggested_query: None,
                    suggested_level: Some("ERROR".to_string()),
                    pattern: None,
                };
                if !suppressed_keys.contains(insight_key(&ins).as_str()) {
                    insights.push(ins);
                }
            } else if error_pct > 5.0 {
                let ins = Insight {
                    severity: "warning".to_string(),
                    title: format!("Elevated errors in {}", source),
                    description: format!(
                        "{} has {} errors ({:.1}% of total) in the last hour.",
                        source, snapshot.error_count, error_pct
                    ),
                    source: Some(source.clone()),
                    suggested_query: None,
                    suggested_level: Some("ERROR".to_string()),
                    pattern: None,
                };
                if !suppressed_keys.contains(insight_key(&ins).as_str()) {
                    insights.push(ins);
                }
            }
        }

        // 3. Top error patterns — surface the most repeated ones
        for pat in &snapshot.top_patterns {
            if pat.count >= 10 && (pat.level == "ERROR" || pat.level == "FATAL") {
                let keyword = extract_keyword(&pat.example);
                let ins = Insight {
                    severity: if pat.count >= 50 { "critical" } else { "warning" }.to_string(),
                    title: format!("Repeated error: {}", truncate(&pat.example, 50)),
                    description: format!(
                        "\"{}\" has occurred {} times in {} in the last hour.",
                        truncate(&pat.example, 80),
                        pat.count,
                        source
                    ),
                    source: Some(source.clone()),
                    suggested_query: keyword,
                    suggested_level: Some("ERROR".to_string()),
                    pattern: Some(pat.pattern.clone()),
                };
                if !suppressed_keys.contains(insight_key(&ins).as_str()) {
                    insights.push(ins);
                }
            } else if pat.count >= 20 && pat.level == "WARN" {
                let keyword = extract_keyword(&pat.example);
                let ins = Insight {
                    severity: "info".to_string(),
                    title: format!("Warning cluster: {}", truncate(&pat.example, 50)),
                    description: format!(
                        "\"{}\" appeared {} times in {} — may indicate a developing issue.",
                        truncate(&pat.example, 80),
                        pat.count,
                        source
                    ),
                    source: Some(source.clone()),
                    suggested_query: keyword,
                    suggested_level: Some("WARN".to_string()),
                    pattern: Some(pat.pattern.clone()),
                };
                if !suppressed_keys.contains(insight_key(&ins).as_str()) {
                    insights.push(ins);
                }
            }
        }

        // 4. Warn-heavy source (lots of warnings, few errors — something is brewing)
        if snapshot.warn_count > 50 && snapshot.error_count < 5 {
            let ins = Insight {
                severity: "info".to_string(),
                title: format!("{} has many warnings", source),
                description: format!(
                    "{} logged {} warnings with only {} errors — worth monitoring for escalation.",
                    source, snapshot.warn_count, snapshot.error_count
                ),
                source: Some(source.clone()),
                suggested_query: None,
                suggested_level: Some("WARN".to_string()),
                pattern: None,
            };
            if !suppressed_keys.contains(insight_key(&ins).as_str()) {
                insights.push(ins);
            }
        }
    }

    // 5. Cross-source: if multiple sources have errors simultaneously
    let sources_with_errors: Vec<&String> = state.latest_analytics.iter()
        .filter(|(_, s)| s.error_count > 5)
        .map(|(name, _)| name)
        .collect();

    if sources_with_errors.len() >= 2 {
        let source_names = sources_with_errors.iter()
            .map(|s| s.as_str())
            .collect::<Vec<&str>>()
            .join(", ");
        let ins = Insight {
            severity: "critical".to_string(),
            title: "Errors across multiple services".to_string(),
            description: format!(
                "Errors are appearing simultaneously in: {}. This may indicate a shared dependency failure.",
                source_names
            ),
            source: None,
            suggested_query: None,
            suggested_level: Some("ERROR".to_string()),
            pattern: None,
        };
        if !suppressed_keys.contains(insight_key(&ins).as_str()) {
            insights.push(ins);
        }
    }

    // 6. If nothing notable, add a positive "all clear" insight
    if insights.is_empty() && !state.latest_analytics.is_empty() {
        let total_sources = state.latest_analytics.len();
        let total_logs: i64 = state.latest_analytics.values()
            .map(|s| s.total_count)
            .sum();
        insights.push(Insight {
            severity: "info".to_string(),
            title: "All services healthy".to_string(),
            description: format!(
                "No significant issues detected across {} source{}. {} log entries in the last hour.",
                total_sources,
                if total_sources != 1 { "s" } else { "" },
                total_logs
            ),
            source: None,
            suggested_query: None,
            suggested_level: None,
            pattern: None,
        });
    }

    // Sort: critical first, then warning, then info
    insights.sort_by(|a, b| {
        severity_order(&a.severity).cmp(&severity_order(&b.severity))
    });

    // Limit to top 8 insights
    insights.truncate(8);

    insights
}

fn severity_order(severity: &str) -> u8 {
    match severity {
        "critical" => 0,
        "warning" => 1,
        "info" => 2,
        _ => 3,
    }
}

/// Truncate text with "..." if too long
fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let end = s.char_indices()
            .take(max)
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(max);
        format!("{}...", &s[..end])
    }
}

/// Extract a useful search keyword from a log message example
fn extract_keyword(msg: &str) -> Option<String> {
    // Find the most "interesting" word — skip common stop words, pick the longest meaningful word
    let stop_words = [
        "the", "and", "for", "was", "not", "are", "but", "had", "has", "have",
        "with", "from", "this", "that", "were", "been", "will", "can", "did",
        "error", "warn", "info", "failed", "failed:", "exception",
    ];

    let words: Vec<&str> = msg.split_whitespace()
        .filter(|w| w.len() > 3)
        .filter(|w| !stop_words.contains(&w.to_lowercase().as_str()))
        .filter(|w| !w.starts_with('<') && !w.ends_with('>')) // Skip <UUID>, <IP>, etc.
        .collect();

    // Pick the most specific word (longer = more specific, but avoid very long ones)
    words.iter()
        .filter(|w| w.len() >= 4 && w.len() <= 30)
        .max_by_key(|w| w.len())
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| !w.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use crate::models::{AnalyticsSnapshot, PatternGroup};

    fn make_snapshot(source: &str, error_count: i64, total_count: i64, anomaly: bool) -> AnalyticsSnapshot {
        let now = Utc::now();
        AnalyticsSnapshot {
            id: None,
            window_start: now - chrono::Duration::hours(1),
            window_end: now,
            source: source.to_string(),
            error_count,
            warn_count: 5,
            info_count: total_count - error_count - 5,
            debug_count: 0,
            total_count,
            error_rate: error_count as f64 / 3600.0,
            log_rate: total_count as f64 / 3600.0,
            top_patterns: vec![],
            anomaly_detected: anomaly,
            computed_at: now,
        }
    }

    #[test]
    fn test_empty_state() {
        let state = DashboardState::default();
        let insights = generate_insights(&state, &[]);
        assert!(insights.is_empty());
    }

    #[test]
    fn test_healthy_state() {
        let mut state = DashboardState::default();
        state.latest_analytics.insert("web-api".into(), make_snapshot("web-api", 0, 100, false));
        let insights = generate_insights(&state, &[]);
        assert_eq!(insights.len(), 1);
        assert_eq!(insights[0].severity, "info");
        assert!(insights[0].title.contains("healthy"));
    }

    #[test]
    fn test_anomaly_detection() {
        let mut state = DashboardState::default();
        state.latest_analytics.insert("web-api".into(), make_snapshot("web-api", 50, 200, true));
        let insights = generate_insights(&state, &[]);
        assert!(insights.iter().any(|i| i.severity == "critical" && i.title.contains("Anomaly")));
    }

    #[test]
    fn test_high_error_rate() {
        let mut state = DashboardState::default();
        state.latest_analytics.insert("web-api".into(), make_snapshot("web-api", 60, 200, false));
        let insights = generate_insights(&state, &[]);
        assert!(insights.iter().any(|i| i.severity == "critical" && i.title.contains("High error")));
    }

    #[test]
    fn test_multi_source_errors() {
        let mut state = DashboardState::default();
        state.latest_analytics.insert("web-api".into(), make_snapshot("web-api", 20, 200, false));
        state.latest_analytics.insert("auth-svc".into(), make_snapshot("auth-svc", 15, 100, false));
        let insights = generate_insights(&state, &[]);
        assert!(insights.iter().any(|i| i.title.contains("multiple services")));
    }

    #[test]
    fn test_pattern_insight() {
        let mut state = DashboardState::default();
        let mut snapshot = make_snapshot("web-api", 30, 200, false);
        snapshot.top_patterns.push(PatternGroup {
            pattern: "Connection refused to <IP>".into(),
            count: 25,
            level: "ERROR".into(),
            example: "Connection refused to 192.168.1.100:5432".into(),
        });
        state.latest_analytics.insert("web-api".into(), snapshot);
        let insights = generate_insights(&state, &[]);
        assert!(insights.iter().any(|i| i.title.contains("Repeated error")));
        // Should have the normalized pattern attached
        let pat_insight = insights.iter().find(|i| i.title.contains("Repeated error")).unwrap();
        assert_eq!(pat_insight.pattern.as_deref(), Some("Connection refused to <IP>"));
    }

    #[test]
    fn test_sort_order() {
        let mut state = DashboardState::default();
        state.latest_analytics.insert("svc-a".into(), make_snapshot("svc-a", 60, 200, false)); // critical
        state.latest_analytics.insert("svc-b".into(), make_snapshot("svc-b", 3, 100, false));  // mild
        let insights = generate_insights(&state, &[]);
        if insights.len() >= 2 {
            assert_eq!(insights[0].severity, "critical");
        }
    }

    #[test]
    fn test_extract_keyword() {
        assert_eq!(extract_keyword("Connection refused to database"), Some("Connection".into()));
        assert_eq!(extract_keyword("a b c"), None); // all too short
        assert_eq!(extract_keyword("the and for timeout"), Some("timeout".into()));
    }

    #[test]
    fn test_suppression_filters_insight() {
        let mut state = DashboardState::default();
        state.latest_analytics.insert("web-api".into(), make_snapshot("web-api", 50, 200, true));
        // Suppress the anomaly insight for web-api
        let suppressed = vec![SuppressedPattern {
            id: None,
            key: "ANOM|web-api".to_string(),
            title: "Anomaly detected in web-api".to_string(),
            source: Some("web-api".to_string()),
            suppressed_at: Utc::now(),
        }];
        let insights = generate_insights(&state, &suppressed);
        assert!(!insights.iter().any(|i| i.title.contains("Anomaly")));
    }

    #[test]
    fn test_suppression_pattern_key_stable() {
        let mut state = DashboardState::default();
        let mut snapshot = make_snapshot("web-api", 30, 200, false);
        snapshot.top_patterns.push(PatternGroup {
            pattern: "Connection refused to <IP>".into(),
            count: 25,
            level: "ERROR".into(),
            example: "Connection refused to 192.168.1.100:5432".into(),
        });
        state.latest_analytics.insert("web-api".into(), snapshot);

        // Suppress using the pattern key
        let suppressed = vec![SuppressedPattern {
            id: None,
            key: "PAT|web-api|Connection refused to <IP>".to_string(),
            title: "".to_string(),
            source: Some("web-api".to_string()),
            suppressed_at: Utc::now(),
        }];
        let insights = generate_insights(&state, &suppressed);
        assert!(!insights.iter().any(|i| i.title.contains("Repeated error")));
    }
}
