//! Modelos para la configuración dinámica de proveedores de WhatsApp

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Configuración raíz del archivo whatsapp_providers.json
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WhatsAppProvidersConfig {
    pub providers: HashMap<String, ProviderConfig>,
}

/// Configuración de un proveedor específico
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProviderConfig {
    pub name: String,
    pub description: Option<String>,
    pub auth: AuthConfig,
    /// Si el instance/session va en el path
    #[serde(default)]
    pub instance_in_path: bool,
    pub endpoints: ProviderEndpoints,
}

/// Configuración de autenticación
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AuthConfig {
    /// Tipo: "url_param", "header", "body_token"
    #[serde(rename = "type")]
    pub auth_type: String,
    /// Nombre del parámetro en URL (para url_param)
    pub param_name: Option<String>,
    /// Nombre del header (para header)
    pub header_name: Option<String>,
    /// Campo en el body para el token (para body_token)
    pub token_field: Option<String>,
}

/// Endpoints disponibles del proveedor
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProviderEndpoints {
    pub check_status: EndpointConfig,
    pub send_text: EndpointConfig,
    pub send_media: EndpointConfig,
    /// Endpoint opcional para envío de documentos (PDF, etc.)
    pub send_document: Option<EndpointConfig>,
    /// Endpoint opcional para envío múltiple
    pub send_multiple: Option<EndpointConfig>,
}

/// Configuración de un endpoint específico
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EndpointConfig {
    pub method: String,
    pub path: String,
    /// Template del body (JSON value para flexibilidad)
    pub body: Option<serde_json::Value>,
    /// Para endpoints batch
    pub body_item: Option<serde_json::Value>,
    /// Indica si es un endpoint batch
    #[serde(default)]
    pub is_batch: bool,
    /// Configuración de respuesta para validar éxito
    pub response: Option<ResponseConfig>,
}

/// Configuración para validar respuestas
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ResponseConfig {
    /// Campo en la respuesta a verificar
    pub success_field: String,
    /// Valor esperado para considerar éxito
    pub success_value: String,
}

/// Datos para enviar un mensaje
#[derive(Debug, Clone)]
pub struct SendMessageData {
    pub recipient: String,
    pub message: String,
    pub media_type: Option<String>,
    pub mime_type: Option<String>,
    pub base64_data: Option<String>,
    pub filename: Option<String>,
    pub media_url: Option<String>,
}

impl SendMessageData {
    pub fn text(recipient: String, message: String) -> Self {
        Self {
            recipient,
            message,
            media_type: None,
            mime_type: None,
            base64_data: None,
            filename: None,
            media_url: None,
        }
    }

    pub fn media(
        recipient: String,
        message: String,
        media_type: String,
        mime_type: String,
        base64_data: String,
        filename: String,
    ) -> Self {
        Self {
            recipient,
            message,
            media_type: Some(media_type),
            mime_type: Some(mime_type),
            base64_data: Some(base64_data),
            filename: Some(filename),
            media_url: None,
        }
    }
}
