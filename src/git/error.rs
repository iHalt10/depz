use thiserror::Error;

#[derive(Debug, Error)]
pub enum GitError {
    #[error("Failed to run 'git {command}'")]
    Spawn {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("'git {command}' failed (exit code {}): {stderr}", code.map(|c| c.to_string()).unwrap_or_else(|| "none".to_string()))]
    Failed { command: String, code: Option<i32>, stderr: String },
}
