use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("{0}")]
    Message(String),

    #[error("RadioPending: interfaccia wireless '{0}' non ancora iniettata dall'Host Agent")]
    RadioPending(String),

    #[error("Parametro RF non valido: {0}")]
    InvalidRf(String),

    #[error("Sicurezza non consentita su 6 GHz: {0}")]
    Forbidden6GhzSecurity(String),

    #[error("CIDR non valido: {0}")]
    InvalidCidr(String),

    #[error("Nome interfaccia non valido: {0}")]
    InvalidInterface(String),

    #[error("Argomento non valido: {0}")]
    InvalidArgument(String),

    #[error("Comando diagnostico non consentito: {0}")]
    ForbiddenDiagnostic(String),

    #[error("Errore di I/O: {0}")]
    Io(String),

    #[error("Comando di sistema fallito: {0}")]
    Command(String),
}

impl From<std::io::Error> for AgentError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<serde_json::Error> for AgentError {
    fn from(value: serde_json::Error) -> Self {
        Self::InvalidArgument(value.to_string())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

impl AgentError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Message(_) => "message",
            Self::RadioPending(_) => "radio_pending",
            Self::InvalidRf(_) => "invalid_rf",
            Self::Forbidden6GhzSecurity(_) => "forbidden_6ghz_security",
            Self::InvalidCidr(_) => "invalid_cidr",
            Self::InvalidInterface(_) => "invalid_interface",
            Self::InvalidArgument(_) => "invalid_argument",
            Self::ForbiddenDiagnostic(_) => "forbidden_diagnostic",
            Self::Io(_) => "io_error",
            Self::Command(_) => "command_error",
        }
    }

    pub fn body(&self) -> ErrorBody {
        ErrorBody {
            code: self.code().to_string(),
            message: self.to_string(),
        }
    }
}

impl Serialize for AgentError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.body().serialize(serializer)
    }
}

pub type AgentResult<T> = Result<T, AgentError>;
