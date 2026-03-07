use regex::Regex;
use std::sync::LazyLock;

// ObjectId(...) or ObjectId("...")
static OBJECTID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"ObjectId\([^)]*\)").unwrap()
});

// ISODate(...), new Date(...), Date(...)
static DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:ISODate|new Date|Date)\([^)]*\)").unwrap()
});

// UUID / BinData patterns
static UUID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:UUID|BinData)\([^)]*\)").unwrap()
});

// Collapse arrays of only ? values: [?, ?, ?] -> [?]
static ARRAY_COLLAPSE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[\s*\?(?:\s*,\s*\?)*\s*\]").unwrap()
});

/// Normalize a MongoDB query body to its "shape" by replacing literal values
/// with `?` while preserving field names (keys) and operators (`$gt`, `$in`, etc.).
///
/// This allows grouping structurally identical queries that differ only in their
/// parameter values.
///
/// Example:
/// ```text
/// { "name": "john", "age": { "$gt": 25 } }
///   →  { "name": ?, "age": { "$gt": ? } }
/// ```
pub fn normalize_to_shape(query_body: &str) -> String {
    // Pre-process: replace complex value patterns with placeholder before parsing
    let mut input = OBJECTID_RE.replace_all(query_body, "?").to_string();
    input = DATE_RE.replace_all(&input, "?").to_string();
    input = UUID_RE.replace_all(&input, "?").to_string();

    // State machine: walk characters, track key vs value position
    let chars: Vec<char> = input.chars().collect();
    let mut result = String::with_capacity(input.len());
    let mut i = 0;
    let len = chars.len();

    // Stack tracks whether we're inside an array or object
    // true = array (elements are values), false = object (alternating key:value)
    let mut context_stack: Vec<bool> = Vec::new();
    let mut expect_value = false;

    let in_array = |stack: &[bool]| -> bool {
        stack.last().copied().unwrap_or(false)
    };

    while i < len {
        let c = chars[i];
        match c {
            '{' => {
                result.push(c);
                context_stack.push(false); // object context
                expect_value = false; // next is a key
                i += 1;
            }
            '[' => {
                result.push(c);
                context_stack.push(true); // array context
                expect_value = true; // array elements are values
                i += 1;
            }
            '}' | ']' => {
                result.push(c);
                context_stack.pop();
                expect_value = false;
                i += 1;
            }
            ':' => {
                result.push(c);
                expect_value = true;
                i += 1;
            }
            ',' => {
                result.push(c);
                if in_array(&context_stack) {
                    expect_value = true; // array: next element is still a value
                } else {
                    expect_value = false; // object: next is a key
                }
                i += 1;
            }
            // Quoted string
            '"' | '\'' => {
                let quote = c;
                if expect_value {
                    // Check if this is an operator key (starts with $)
                    let start = i + 1;
                    let mut end = start;
                    while end < len && chars[end] != quote {
                        if chars[end] == '\\' {
                            end += 1; // skip escaped char
                        }
                        end += 1;
                    }
                    let content = if end <= len {
                        &input[start..end.min(input.len())]
                    } else {
                        ""
                    };
                    if content.starts_with('$') {
                        // This is an operator used as a value (like { "$gt": ... })
                        // but it will become a key after the colon — preserve it
                        result.push(quote);
                        while i + 1 < len {
                            i += 1;
                            result.push(chars[i]);
                            if chars[i] == quote && (i < 2 || chars[i - 1] != '\\') {
                                break;
                            }
                        }
                        i += 1;
                        expect_value = false;
                    } else {
                        // Regular string value → replace with ?
                        result.push('?');
                        // Skip past the string
                        i += 1;
                        while i < len && chars[i] != quote {
                            if chars[i] == '\\' {
                                i += 1;
                            }
                            i += 1;
                        }
                        if i < len {
                            i += 1; // skip closing quote
                        }
                        expect_value = false;
                    }
                } else {
                    // Key position — preserve the string (field name)
                    result.push(chars[i]);
                    i += 1;
                    while i < len && chars[i] != quote {
                        if chars[i] == '\\' {
                            result.push(chars[i]);
                            i += 1;
                        }
                        if i < len {
                            result.push(chars[i]);
                            i += 1;
                        }
                    }
                    if i < len {
                        result.push(chars[i]); // closing quote
                        i += 1;
                    }
                }
            }
            // Unquoted key/value tokens
            _ if c.is_ascii_alphabetic() || c == '_' || c == '$' => {
                // Collect the word
                let start = i;
                while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '$' || chars[i] == '.') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();

                if expect_value {
                    if word.starts_with('$') {
                        // Operator: preserve
                        result.push_str(&word);
                        expect_value = false; // operator is a sub-key
                    } else if word == "true" || word == "false" || word == "null" || word == "undefined" {
                        // Literal value → replace
                        result.push('?');
                        expect_value = false;
                    } else {
                        // Unknown identifier used as value → replace
                        result.push('?');
                        expect_value = false;
                    }
                } else {
                    // Key position: preserve field name
                    result.push_str(&word);
                }
            }
            // Numbers
            _ if expect_value && (c.is_ascii_digit() || (c == '-' && i + 1 < len && chars[i + 1].is_ascii_digit())) => {
                // Skip the number
                if c == '-' {
                    i += 1;
                }
                while i < len && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                result.push('?');
                expect_value = false;
            }
            // The `?` placeholder (already replaced by pre-processing)
            '?' if expect_value => {
                result.push('?');
                expect_value = false;
                i += 1;
            }
            // Whitespace and other characters — pass through
            _ => {
                result.push(c);
                i += 1;
            }
        }
    }

    // Collapse arrays of ? values: [?, ?, ?] -> [?]
    let result = ARRAY_COLLAPSE_RE.replace_all(&result, "[?]").to_string();

    // Normalize whitespace
    result
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_string_values() {
        let body = r#"{ "name": "john", "email": "john@test.com" }"#;
        let shape = normalize_to_shape(body);
        assert_eq!(shape, r#"{ "name": ?, "email": ? }"#);
    }

    #[test]
    fn test_numeric_values() {
        let body = r#"{ "age": 25, "score": 99.5 }"#;
        let shape = normalize_to_shape(body);
        assert_eq!(shape, r#"{ "age": ?, "score": ? }"#);
    }

    #[test]
    fn test_boolean_null_values() {
        let body = r#"{ "active": true, "deleted": false, "ref": null }"#;
        let shape = normalize_to_shape(body);
        assert_eq!(shape, r#"{ "active": ?, "deleted": ?, "ref": ? }"#);
    }

    #[test]
    fn test_operators_preserved() {
        let body = r#"{ "age": { "$gt": 25, "$lt": 65 } }"#;
        let shape = normalize_to_shape(body);
        assert_eq!(shape, r#"{ "age": { "$gt": ?, "$lt": ? } }"#);
    }

    #[test]
    fn test_in_operator_array_collapsed() {
        let body = r#"{ "status": { "$in": ["active", "pending", "review"] } }"#;
        let shape = normalize_to_shape(body);
        assert!(shape.contains("$in"));
        assert!(shape.contains("[?]"));
        assert!(!shape.contains("active"));
    }

    #[test]
    fn test_nested_objects() {
        let body = r#"{ "address": { "city": "NYC", "zip": 10001 } }"#;
        let shape = normalize_to_shape(body);
        assert!(shape.contains(r#""address""#));
        assert!(shape.contains(r#""city""#));
        assert!(shape.contains(r#""zip""#));
        assert!(!shape.contains("NYC"));
        assert!(!shape.contains("10001"));
    }

    #[test]
    fn test_objectid_replaced() {
        let body = r#"{ "_id": ObjectId("507f1f77bcf86cd799439011") }"#;
        let shape = normalize_to_shape(body);
        assert!(shape.contains(r#""_id": ?"#));
        assert!(!shape.contains("ObjectId"));
    }

    #[test]
    fn test_isodate_replaced() {
        let body = r#"{ "createdAt": ISODate("2024-01-15T14:23:01Z") }"#;
        let shape = normalize_to_shape(body);
        assert!(shape.contains(r#""createdAt": ?"#));
        assert!(!shape.contains("ISODate"));
    }

    #[test]
    fn test_unquoted_keys() {
        let body = r#"{ name: "john", age: 25 }"#;
        let shape = normalize_to_shape(body);
        assert!(shape.contains("name"));
        assert!(shape.contains("age"));
        assert!(!shape.contains("john"));
        assert!(!shape.contains("25"));
    }

    #[test]
    fn test_single_quoted_strings() {
        let body = "{ 'name': 'john', 'status': 'active' }";
        let shape = normalize_to_shape(body);
        assert!(shape.contains("'name'"));
        assert!(shape.contains("'status'"));
        assert!(!shape.contains("john"));
        assert!(!shape.contains("active"));
    }

    #[test]
    fn test_complex_query() {
        let body = r#"{ "$and": [{ "status": "active" }, { "age": { "$gte": 18 } }] }"#;
        let shape = normalize_to_shape(body);
        assert!(shape.contains("$and"));
        assert!(shape.contains("$gte"));
        assert!(shape.contains(r#""status""#));
        assert!(shape.contains(r#""age""#));
        assert!(!shape.contains("active"));
        assert!(!shape.contains("18"));
    }

    #[test]
    fn test_empty_query() {
        let body = "{}";
        let shape = normalize_to_shape(body);
        assert_eq!(shape, "{}");
    }

    #[test]
    fn test_negative_number() {
        let body = r#"{ "offset": -100 }"#;
        let shape = normalize_to_shape(body);
        assert_eq!(shape, r#"{ "offset": ? }"#);
    }
}
