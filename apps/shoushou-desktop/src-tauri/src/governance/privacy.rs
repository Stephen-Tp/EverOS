//! Pre-ingest privacy filter (Ingress Blocklist & Redaction).
//!
//! Enforces hard privacy guarantees BEFORE any user text is sent to EverOS
//! (`/api/v2/memory/add`) or upstream DeepSeek LLM APIs. Distinct from
//! EverOS's `user.md` `do_not_record` (which only suppresses Profile entries).

use crate::governance::db::IngressRule;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngressFilterOutcome {
    pub blocked: bool,
    pub blocked_by: Option<String>,
    pub sanitized_text: String,
    pub applied_redactions: Vec<String>,
}

/// Apply all enabled ingress rules to `input`.
/// - Any enabled `"block"` rule match halts ingest immediately (`blocked = true`).
/// - Enabled `"redact"` rules replace matches with `[REDACTED:<rule_name>]`.
pub fn apply_ingress_rules(input: &str, rules: &[IngressRule]) -> IngressFilterOutcome {
    let mut sanitized = input.to_string();
    let mut applied_redactions = Vec::new();

    // First pass: check all hard-block rules
    for rule in rules.iter().filter(|r| r.enabled && r.action == "block") {
        let matched = if rule.is_regex {
            Regex::new(&rule.pattern)
                .map(|re| re.is_match(input))
                .unwrap_or(false)
        } else {
            input.to_lowercase().contains(&rule.pattern.to_lowercase())
        };
        if matched {
            return IngressFilterOutcome {
                blocked: true,
                blocked_by: Some(rule.name.clone()),
                sanitized_text: String::new(),
                applied_redactions: vec![],
            };
        }
    }

    // Second pass: apply redaction rules
    for rule in rules.iter().filter(|r| r.enabled && r.action == "redact") {
        let replacement = format!("[REDACTED:{}]", rule.name);
        if rule.is_regex {
            if let Ok(re) = Regex::new(&rule.pattern) {
                if re.is_match(&sanitized) {
                    sanitized = re.replace_all(&sanitized, replacement.as_str()).to_string();
                    applied_redactions.push(rule.name.clone());
                }
            }
        } else if !rule.pattern.is_empty() {
            // Case-insensitive literal replacement via escaped regex
            let escaped = regex::escape(&rule.pattern);
            if let Ok(re) = Regex::new(&format!("(?i){escaped}")) {
                if re.is_match(&sanitized) {
                    sanitized = re.replace_all(&sanitized, replacement.as_str()).to_string();
                    applied_redactions.push(rule.name.clone());
                }
            }
        }
    }

    IngressFilterOutcome {
        blocked: false,
        blocked_by: None,
        sanitized_text: sanitized,
        applied_redactions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_rule(name: &str, pattern: &str, is_regex: bool, action: &str) -> IngressRule {
        IngressRule {
            rule_id: "r1".into(),
            name: name.into(),
            pattern: pattern.into(),
            is_regex,
            action: action.into(),
            enabled: true,
            created_at: "2026-12-04T00:00:00Z".into(),
        }
    }

    #[test]
    fn hard_block_stops_ingest_before_everos_or_deepseek() {
        let rules = vec![mk_rule("私密财务", "银行卡密码", false, "block")];
        let res = apply_ingress_rules("我的银行卡密码是 123456", &rules);
        assert!(res.blocked);
        assert_eq!(res.blocked_by.as_deref(), Some("私密财务"));
        assert!(res.sanitized_text.is_empty());
    }

    #[test]
    fn redacts_api_keys_in_place() {
        let rules = vec![mk_rule("API密钥", r"sk-[A-Za-z0-9]{16,}", true, "redact")];
        let res = apply_ingress_rules("测试 DeepSeek key sk-1234567890abcdef1234 已保存", &rules);
        assert!(!res.blocked);
        assert!(!res.sanitized_text.contains("sk-1234567890abcdef1234"));
        assert!(res.sanitized_text.contains("[REDACTED:API密钥]"));
        assert_eq!(res.applied_redactions, vec!["API密钥".to_string()]);
    }
}
