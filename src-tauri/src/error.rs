use serde::Serialize;
use thiserror::Error;

/// Structured application error returned to the Tauri webview.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Nessun progetto aperto")]
    NoProjectOpen,

    #[error("Percorso file non valido: {0}")]
    InvalidPath(String),

    #[error("Formato file non supportato (usa .netlab.json o .netlab.yaml): {0}")]
    UnsupportedFormat(String),

    #[error("File topologia corrotto o non leggibile: {0}")]
    CorruptTopology(String),

    #[error("Errore di I/O: {0}")]
    Io(String),

    #[error("Errore di serializzazione: {0}")]
    Serialization(String),

    #[error("Errore hypervisor/engine: {0}")]
    Engine(String),

    #[error("Errore orchestratore: {0}")]
    Orchestrator(String),

    #[error("{0}")]
    Message(String),
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::CorruptTopology(value.to_string())
    }
}

impl From<serde_yaml::Error> for AppError {
    fn from(value: serde_yaml::Error) -> Self {
        Self::CorruptTopology(value.to_string())
    }
}

/// JSON-friendly error payload for the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoProjectOpen => "no_project_open",
            Self::InvalidPath(_) => "invalid_path",
            Self::UnsupportedFormat(_) => "unsupported_format",
            Self::CorruptTopology(_) => "corrupt_topology",
            Self::Io(_) => "io_error",
            Self::Serialization(_) => "serialization_error",
            Self::Engine(_) => "engine_error",
            Self::Orchestrator(_) => "orchestrator_error",
            Self::Message(_) => "message",
        }
    }

    pub fn payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code().to_string(),
            message: self.to_string(),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.payload().serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, AppError>;
