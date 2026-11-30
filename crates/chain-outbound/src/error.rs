use thiserror::Error;

#[derive(Debug, Error)]
pub enum ChainError {
    #[error("failed to parse YAML ({context}): {source}")]
    YamlBoundary {
        context: String,
        #[source]
        source: serde_yaml_ng::Error,
    },

    #[error("failed to serialize or parse JSON ({context}): {source}")]
    JsonBoundary {
        context: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("invalid proxy entry in source '{source_id}': {reason}")]
    InvalidProxyEntry { source_id: String, reason: String },

    #[error("duplicate chain exit id '{exit_id}'")]
    DuplicateExitId { exit_id: String },

    #[error("chain exit '{exit_id}' does not exist")]
    ExitNotFound { exit_id: String },

    #[error("invalid DAG configuration for exit '{exit_id}': {reason}")]
    DagValidation { exit_id: String, reason: String },

    #[error("invalid layer 1 claim '{claim_id}': {reason}")]
    InvalidClaim { claim_id: String, reason: String },

    #[error("unsupported routing engine in L0: {reason}")]
    UnsupportedEngine { reason: String },

    #[error("persistence error ({context}): {source}")]
    Persistence {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("mihomo gateway error during {operation}: {detail}")]
    MihomoGateway { operation: String, detail: String },

    #[error("exit IP verification failed: {detail}")]
    IpProbe { detail: String },

    #[error("operation cancelled")]
    Cancelled,
}
