use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HostError {
    #[error("{0}")]
    Message(String),

    #[error("Non autorizzato")]
    Unauthorized,

    #[error("VLAN pool esaurito (range 100–4000)")]
    VlanPoolExhausted,

    #[error("Link non trovato: {0}")]
    LinkNotFound(String),

    #[error("Argomento non valido: {0}")]
    InvalidArgument(String),

    #[error("Interfaccia veth non risolta per VMID {0} iface '{1}'")]
    VethNotFound(u32, String),

    #[error("Radio wireless non trovata: {0}")]
    RadioNotFound(String),

    #[error("Regulatory domain non valido (atteso IT per canali 6 GHz): {0}")]
    RegulatoryDomain(String),

    #[error("Timeout comando: {0}")]
    Timeout(String),

    #[error("Errore di I/O: {0}")]
    Io(String),

    #[error("Comando di sistema fallito: {0}")]
    Command(String),
}

impl From<std::io::Error> for HostError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

impl HostError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Message(_) => "message",
            Self::Unauthorized => "unauthorized",
            Self::VlanPoolExhausted => "vlan_pool_exhausted",
            Self::LinkNotFound(_) => "link_not_found",
            Self::InvalidArgument(_) => "invalid_argument",
            Self::VethNotFound(_, _) => "veth_not_found",
            Self::RadioNotFound(_) => "radio_not_found",
            Self::RegulatoryDomain(_) => "regulatory_domain",
            Self::Timeout(_) => "timeout",
            Self::Io(_) => "io_error",
            Self::Command(_) => "command_error",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::LinkNotFound(_) | Self::VethNotFound(_, _) | Self::RadioNotFound(_) => {
                StatusCode::NOT_FOUND
            }
            Self::VlanPoolExhausted => StatusCode::INSUFFICIENT_STORAGE,
            Self::InvalidArgument(_) | Self::RegulatoryDomain(_) => StatusCode::BAD_REQUEST,
            Self::Timeout(_) | Self::Command(_) | Self::Io(_) | Self::Message(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }

    pub fn body(&self) -> ErrorBody {
        ErrorBody {
            code: self.code().to_string(),
            message: self.to_string(),
        }
    }
}

impl IntoResponse for HostError {
    fn into_response(self) -> Response {
        (self.status(), Json(self.body())).into_response()
    }
}

pub type HostResult<T> = Result<T, HostError>;
