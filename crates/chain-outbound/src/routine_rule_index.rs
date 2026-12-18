use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompiledRuleLayer {
    SystemBypass,
    Layer1Claim,
    Layer2Builtin,
    Layer2RuleSet,
    Layer2Subscription,
    Layer3Default,
}

impl CompiledRuleLayer {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SystemBypass => "system_bypass",
            Self::Layer1Claim => "layer1_claim",
            Self::Layer2Builtin => "layer2_builtin",
            Self::Layer2RuleSet => "layer2_ruleset",
            Self::Layer2Subscription => "layer2_subscription",
            Self::Layer3Default => "layer3_default",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CompiledRuleIndex {
    entries: HashMap<(String, String), CompiledRuleLayer>,
}

impl CompiledRuleIndex {
    pub(crate) fn record_rule_line(&mut self, line: &str, layer: CompiledRuleLayer) {
        let mut parts = line.split(',').map(str::trim);
        let Some(kind) = parts.next() else {
            return;
        };
        let norm_kind = normalize_rule_kind(kind);
        if norm_kind == "match" {
            self.entries.entry(("match".to_owned(), String::new())).or_insert(layer);
            return;
        }
        let Some(payload) = parts.next() else {
            return;
        };
        let key = (norm_kind, payload.to_ascii_lowercase());
        self.entries.entry(key).or_insert(layer);
    }

    #[must_use]
    pub fn classify(&self, rule_type: &str, rule_payload: &str) -> Option<&'static str> {
        let norm_kind = normalize_rule_kind(rule_type);
        if norm_kind == "match" {
            return self
                .entries
                .get(&("match".to_owned(), String::new()))
                .map(|l| l.as_str());
        }
        let key = (norm_kind, rule_payload.trim().to_ascii_lowercase());
        self.entries.get(&key).map(|l| l.as_str())
    }
}

fn normalize_rule_kind(kind: &str) -> String {
    let cleaned: String = kind
        .trim()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if cleaned == "ipcidr6" {
        "ipcidr".to_owned()
    } else {
        cleaned
    }
}
