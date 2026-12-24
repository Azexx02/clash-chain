use crate::asset_groups::parse_group_capsules;
use crate::error::ChainError;
use crate::fingerprint::compute_proxy_fingerprint;
use crate::model::NodeRef;
use crate::routine_rules_model::{ExtractedRulesSummary, ExtractedSubscriptionRule};
use crate::sub_rule_extract::extract_subscription_rules;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};
use sha2::{Digest as _, Sha256};
use specta::Type;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct PhysicalNode {
    pub source_id: String,
    pub raw_name: String,
    pub namespaced_name: String,
    pub fingerprint: String,
    pub display_name: String,
    pub entry_domain: String,
    pub proxy_type: String,
    pub raw_mapping: Mapping,
}

impl PhysicalNode {
    #[must_use]
    pub const fn effective_proxy_name(&self) -> &str {
        self.namespaced_name.as_str()
    }

    #[must_use]
    pub fn mapping_for(&self) -> Mapping {
        let mut m = self.raw_mapping.clone();
        m.insert(Value::from("name"), Value::from(self.namespaced_name.as_str()));
        m
    }

    #[must_use]
    pub fn to_node_ref(&self) -> NodeRef {
        NodeRef {
            source_id: self.source_id.clone(),
            fingerprint: self.fingerprint.clone(),
            display_name: self.display_name.clone(),
            entry_domain: self.entry_domain.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SourceGroupCapsule {
    pub source_id: String,
    pub group_name: String,
    pub member_fingerprints: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SubscriptionAsset {
    pub source_id: String,
    pub label: String,
    pub nodes: Vec<PhysicalNode>,
    pub groups: Vec<SourceGroupCapsule>,
    pub extracted_rules: Vec<ExtractedSubscriptionRule>,
    pub extracted_summary: ExtractedRulesSummary,
    pub warnings: Vec<String>,
    pub parse_failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GroupCapsuleSummary {
    pub source_id: String,
    pub group_name: String,
    pub member_fingerprints: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionSummary {
    pub source_id: String,
    pub label: String,
    pub nodes: Vec<NodeRef>,
    pub groups: Vec<GroupCapsuleSummary>,
    #[serde(default)]
    pub extracted_rules: ExtractedRulesSummary,
    pub warnings: Vec<String>,
}

fn disambiguate_fingerprint(seen_fps: &mut HashSet<String>, fingerprint: &mut String, raw_name: &str) {
    if seen_fps.insert(fingerprint.clone()) {
        return;
    }
    let digest = Sha256::digest(format!("{fingerprint}:{raw_name}").as_bytes());
    let mut disambiguated = hex::encode(&digest[..16]);
    while !seen_fps.insert(disambiguated.clone()) {
        let next = Sha256::digest(disambiguated.as_bytes());
        disambiguated = hex::encode(&next[..16]);
    }
    *fingerprint = disambiguated;
}

impl SubscriptionAsset {
    /// Parses a read-only subscription YAML mapping into normalized physical nodes and group capsules.
    pub fn from_mapping(source_id: String, label: String, mapping: &Mapping) -> Self {
        let (mut nodes, mut warnings) = (Vec::new(), Vec::new());
        let (mut seen_names, mut seen_fps, mut name_to_fp) = (HashSet::new(), HashSet::new(), HashMap::new());
        let proxies = mapping
            .get("proxies")
            .and_then(Value::as_sequence)
            .map_or_default(Vec::as_slice);
        for item in proxies {
            let Some(proxy_map) = item.as_mapping() else {
                warnings.push(format!("source '{label}': skipped non-mapping proxy entry"));
                continue;
            };
            match parse_physical_node(&source_id, proxy_map) {
                Ok(node) if !seen_names.insert(node.raw_name.clone()) => {
                    warnings.push(format!("source '{label}': skipped duplicate proxy '{}'", node.raw_name));
                }
                Ok(mut node) => {
                    disambiguate_fingerprint(&mut seen_fps, &mut node.fingerprint, &node.raw_name);
                    name_to_fp.insert(node.raw_name.clone(), node.fingerprint.clone());
                    nodes.push(node);
                }
                Err(err) => warnings.push(err.to_string()),
            }
        }

        let groups = parse_group_capsules(&source_id, mapping, &name_to_fp);
        let (extracted_rules, extracted_summary) = extract_subscription_rules(mapping, &name_to_fp, &groups);
        Self {
            source_id,
            label,
            nodes,
            groups,
            extracted_rules,
            extracted_summary,
            warnings,
            parse_failed: false,
        }
    }

    #[must_use]
    pub fn failed(source_id: String, label: String, warning: String) -> Self {
        Self {
            source_id,
            label,
            nodes: Vec::new(),
            groups: Vec::new(),
            extracted_rules: Vec::new(),
            extracted_summary: ExtractedRulesSummary::default(),
            warnings: vec![warning],
            parse_failed: true,
        }
    }

    #[must_use]
    pub fn to_summary(&self) -> SubscriptionSummary {
        SubscriptionSummary {
            source_id: self.source_id.clone(),
            label: self.label.clone(),
            nodes: self.nodes.iter().map(PhysicalNode::to_node_ref).collect(),
            groups: self
                .groups
                .iter()
                .map(|g| GroupCapsuleSummary {
                    source_id: g.source_id.clone(),
                    group_name: g.group_name.clone(),
                    member_fingerprints: g.member_fingerprints.clone(),
                })
                .collect(),
            extracted_rules: self.extracted_summary.clone(),
            warnings: self.warnings.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AssetPool {
    subscriptions: Vec<SubscriptionAsset>,
    node_index: HashMap<(String, String), (usize, usize)>,
    custom_groups: HashMap<String, Vec<NodeRef>>,
}

impl AssetPool {
    pub fn from_raw_yaml<'a, I>(sources: I) -> Result<Self, ChainError>
    where
        I: IntoIterator<Item = (&'a str, &'a str, &'a str)>,
    {
        let mut parsed = Vec::new();
        for (source_id, label, yaml) in sources {
            let mapping: Mapping = serde_yaml_ng::from_str(yaml).map_err(|source| ChainError::YamlBoundary {
                context: format!("parsing subscription '{source_id}'"),
                source,
            })?;
            parsed.push(SubscriptionAsset::from_mapping(
                source_id.to_owned(),
                label.to_owned(),
                &mapping,
            ));
        }
        Ok(Self::from_subscriptions(parsed))
    }

    #[must_use]
    pub fn from_subscriptions(subscriptions: Vec<SubscriptionAsset>) -> Self {
        let mut node_index = HashMap::new();
        for (sub_idx, sub) in subscriptions.iter().enumerate() {
            for (node_idx, node) in sub.nodes.iter().enumerate() {
                node_index.insert((node.source_id.clone(), node.fingerprint.clone()), (sub_idx, node_idx));
            }
        }
        Self {
            subscriptions,
            node_index,
            custom_groups: HashMap::new(),
        }
    }

    #[must_use]
    pub fn with_custom_groups(mut self, groups: &[crate::routing_model::CustomProxyGroup]) -> Self {
        self.custom_groups = groups.iter().map(|g| (g.id.clone(), g.members.clone())).collect();
        self
    }

    #[must_use]
    pub fn custom_group_members(&self, group_id: &str) -> &[NodeRef] {
        self.custom_groups.get(group_id).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub const fn subscriptions(&self) -> &[SubscriptionAsset] {
        self.subscriptions.as_slice()
    }

    #[must_use]
    pub fn summaries(&self) -> Vec<SubscriptionSummary> {
        self.subscriptions.iter().map(SubscriptionAsset::to_summary).collect()
    }

    #[must_use]
    pub fn find_by_key(&self, source_id: &str, fingerprint: &str) -> Option<&PhysicalNode> {
        let &(sub_idx, node_idx) = self.node_index.get(&(source_id.to_owned(), fingerprint.to_owned()))?;
        self.subscriptions.get(sub_idx).and_then(|sub| sub.nodes.get(node_idx))
    }

    #[must_use]
    pub fn find_node(&self, node: &NodeRef) -> Option<&PhysicalNode> {
        self.find_by_key(&node.source_id, &node.fingerprint)
    }

    #[must_use]
    pub fn subscription(&self, source_id: &str) -> Option<&SubscriptionAsset> {
        self.subscriptions.iter().find(|sub| sub.source_id == source_id)
    }

    #[must_use]
    pub fn is_source_prunable(&self, source_id: &str) -> bool {
        self.subscription(source_id).is_none_or(|sub| !sub.parse_failed)
    }

    #[must_use]
    pub fn source_label<'a>(&'a self, source_id: &'a str) -> &'a str {
        self.subscription(source_id).map_or(source_id, |sub| sub.label.as_str())
    }

    #[must_use]
    pub fn all_nodes(&self) -> Vec<&PhysicalNode> {
        self.subscriptions.iter().flat_map(|sub| sub.nodes.iter()).collect()
    }
}

fn parse_physical_node(source_id: &str, proxy_map: &Mapping) -> Result<PhysicalNode, ChainError> {
    let (raw_name, entry_domain, fingerprint) = compute_proxy_fingerprint(source_id, proxy_map)?;
    let proxy_type = proxy_map
        .get("type")
        .and_then(Value::as_str)
        .map_or_default(|s| s.trim().to_ascii_lowercase());

    let mut clean_mapping = proxy_map.clone();
    // Strip upstream dialer-proxy so relay pools stay pure physical transports without hidden loops.
    clean_mapping.remove("dialer-proxy");
    let namespaced_name = format!("{source_id}::{raw_name}");
    clean_mapping.insert(Value::from("name"), Value::from(namespaced_name.clone()));

    Ok(PhysicalNode {
        source_id: source_id.to_owned(),
        raw_name: raw_name.clone(),
        namespaced_name,
        fingerprint,
        display_name: raw_name,
        entry_domain,
        proxy_type,
        raw_mapping: clean_mapping,
    })
}
