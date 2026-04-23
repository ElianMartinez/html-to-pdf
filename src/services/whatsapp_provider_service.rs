//! Servicio para manejar proveedores de WhatsApp de forma dinámica.
//! Lee la configuración desde un archivo JSON y permite cambiar de proveedor
//! sin modificar el código.

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde_json::Value;
use std::env;
use std::fs;
use std::path::Path;

use crate::models::whatsapp_provider_model::{
    EndpointConfig, ProviderConfig, SendMessageData, WhatsAppProvidersConfig,
};

#[derive(Clone)]
pub struct WhatsAppProviderService {
    http_client: Client,
    config: WhatsAppProvidersConfig,
    /// Proveedor activo (de .env: WHATSAPP_PROVIDER)
    active_provider: String,
    /// URL base del API (de .env: WHATSAPP_API_URL)
    base_url: String,
    /// API Key para header Authorization (de .env: WHATSAPP_API_KEY)
    api_key: String,
    /// Token para el body (de .env: WHATSAPP_TOKEN, opcional)
    token: Option<String>,
    /// Instance name (de .env: WHATSAPP_INSTANCE, opcional)
    instance: Option<String>,
}

impl WhatsAppProviderService {
    /// Carga la configuración desde el archivo JSON y las variables de entorno
    pub fn new() -> Result<Self> {
        let config = Self::load_config()?;

        let active_provider = env::var("WHATSAPP_PROVIDER")
            .unwrap_or_else(|_| "whapi".to_string());

        let base_url = env::var("WHATSAPP_API_URL")
            .map_err(|_| anyhow!("WHATSAPP_API_URL no está definida"))?;

        let api_key = env::var("WHATSAPP_API_KEY")
            .or_else(|_| env::var("WHATSAPP_API_SESSION_ID"))
            .map_err(|_| anyhow!("WHATSAPP_API_KEY o WHATSAPP_API_SESSION_ID no está definida"))?;

        // Token separado para APIs que lo requieren en el body (ej: easypres)
        let token = env::var("WHATSAPP_TOKEN").ok();

        let instance = env::var("WHATSAPP_INSTANCE").ok();

        // Validar que el proveedor existe
        if !config.providers.contains_key(&active_provider) {
            return Err(anyhow!(
                "Proveedor '{}' no encontrado en la configuración. Disponibles: {:?}",
                active_provider,
                config.providers.keys().collect::<Vec<_>>()
            ));
        }

        log::info!(
            "(WhatsAppProviderService) Inicializado con proveedor='{}', base_url='{}'",
            active_provider,
            base_url
        );

        Ok(Self {
            http_client: Client::new(),
            config,
            active_provider,
            base_url,
            api_key,
            token,
            instance,
        })
    }

    /// Carga el archivo de configuración JSON
    fn load_config() -> Result<WhatsAppProvidersConfig> {
        // Buscar en varias ubicaciones posibles
        let possible_paths = vec![
            "config/whatsapp_providers.json",
            "./config/whatsapp_providers.json",
            "/app/config/whatsapp_providers.json",
            "../config/whatsapp_providers.json",
        ];

        for path_str in &possible_paths {
            let path = Path::new(path_str);
            if path.exists() {
                log::info!(
                    "(WhatsAppProviderService) Cargando config desde: {}",
                    path_str
                );
                let content = fs::read_to_string(path)
                    .context(format!("Error leyendo {}", path_str))?;
                let config: WhatsAppProvidersConfig = serde_json::from_str(&content)
                    .context("Error parseando whatsapp_providers.json")?;
                return Ok(config);
            }
        }

        Err(anyhow!(
            "No se encontró whatsapp_providers.json en ninguna ubicación: {:?}",
            possible_paths
        ))
    }

    /// Obtiene la configuración del proveedor activo
    fn get_provider_config(&self) -> Result<&ProviderConfig> {
        self.config
            .providers
            .get(&self.active_provider)
            .ok_or_else(|| anyhow!("Proveedor '{}' no encontrado", self.active_provider))
    }

    /// Construye la URL completa para un endpoint
    fn build_url(&self, endpoint: &EndpointConfig, _provider: &ProviderConfig) -> String {
        let mut path = endpoint.path.clone();

        // Reemplazar {auth} con el api_key/session
        path = path.replace("{auth}", &self.api_key);

        // Reemplazar {token} con el token (o api_key si no hay token separado)
        let token_value = self.token.as_ref().unwrap_or(&self.api_key);
        path = path.replace("{token}", token_value);

        // Reemplazar {instance} si existe
        if let Some(ref instance) = self.instance {
            path = path.replace("{instance}", instance);
        } else {
            // Si no hay instance, usar api_key como fallback
            path = path.replace("{instance}", &self.api_key);
        }

        format!("{}{}", self.base_url, path)
    }

    /// Construye el body del request reemplazando placeholders
    fn build_body(
        &self,
        template: &Value,
        data: &SendMessageData,
        _provider: &ProviderConfig,
    ) -> Value {
        let json_str = serde_json::to_string(template).unwrap_or_default();

        // Token para el body (usa WHATSAPP_TOKEN si existe, sino WHATSAPP_API_KEY)
        let token_value = self.token.as_ref().unwrap_or(&self.api_key);

        // Escapar valores para insertarlos de forma segura dentro del string JSON.
        // El mensaje puede contener \n literales (ej: "línea1\n\nlínea2") que hay que
        // convertir a saltos de línea reales antes de escaparlos para JSON, así WhatsApp
        // los muestra como saltos de línea en el mensaje final.
        let message_processed = data.message
            .replace("\\n", "\n")
            .replace("\\t", "\t");
        let message_escaped = serde_json::to_string(&message_processed)
            .unwrap_or_default()
            .trim_matches('"')
            .to_string();
        let recipient_escaped = serde_json::to_string(&data.recipient)
            .unwrap_or_default()
            .trim_matches('"')
            .to_string();

        // Reemplazar todos los placeholders
        let mut result = json_str
            .replace("{recipient}", &recipient_escaped)
            .replace("{message}", &message_escaped)
            .replace("{auth}", &self.api_key)
            .replace("{token}", token_value);

        // Reemplazar campos opcionales de media
        if let Some(ref media_type) = data.media_type {
            result = result.replace("{media_type}", media_type);
        }
        if let Some(ref mime_type) = data.mime_type {
            result = result.replace("{mime_type}", mime_type);
        }
        if let Some(ref base64_data) = data.base64_data {
            result = result.replace("{base64_data}", base64_data);
            result = result.replace("{media_url_or_base64}", base64_data);
        }
        if let Some(ref filename) = data.filename {
            result = result.replace("{filename}", filename);
        }
        if let Some(ref media_url) = data.media_url {
            result = result.replace("{media_url_or_base64}", media_url);
        }

        serde_json::from_str(&result).unwrap_or(Value::Null)
    }

    /// Añade autenticación al request según el tipo de auth del proveedor
    fn add_auth(
        &self,
        mut request: reqwest::RequestBuilder,
        provider: &ProviderConfig,
    ) -> reqwest::RequestBuilder {
        match provider.auth.auth_type.as_str() {
            "header" => {
                if let Some(ref header_name) = provider.auth.header_name {
                    request = request.header(header_name.as_str(), &self.api_key);
                }
            }
            // url_param y body_token ya se manejan en build_url y build_body
            _ => {}
        }
        request
    }

    /// Verifica si la sesión/conexión está activa
    /// Si el proveedor no tiene endpoint de status o falla, asume conectado
    pub async fn check_status(&self) -> Result<bool> {
        let provider = self.get_provider_config()?;
        let endpoint = &provider.endpoints.check_status;

        // Si el path contiene placeholders sin resolver, skip check
        let url = self.build_url(endpoint, provider);
        if url.contains("{") {
            log::warn!(
                "(WhatsAppProviderService) check_status: URL contiene placeholders sin resolver, asumiendo conectado"
            );
            return Ok(true);
        }

        log::info!("(WhatsAppProviderService) check_status URL: {}", url);

        let mut request = match endpoint.method.to_uppercase().as_str() {
            "GET" => self.http_client.get(&url),
            "POST" => self.http_client.post(&url),
            _ => return Err(anyhow!("Método HTTP no soportado: {}", endpoint.method)),
        };

        request = self.add_auth(request, provider);

        let response = match request.send().await {
            Ok(resp) => resp,
            Err(e) => {
                log::warn!(
                    "(WhatsAppProviderService) check_status falló, asumiendo conectado: {:?}",
                    e
                );
                return Ok(true); // Asumir conectado si falla el check
            }
        };

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            log::warn!(
                "(WhatsAppProviderService) check_status respondió con error: status={}, body={}. Asumiendo conectado.",
                status,
                body
            );
            return Ok(true); // Asumir conectado si el endpoint no existe
        }

        let json: Value = response.json().await.context("Error parseando respuesta")?;
        log::info!("(WhatsAppProviderService) check_status response: {:?}", json);

        // Verificar según la configuración de respuesta
        if let Some(ref response_config) = endpoint.response {
            let field_value = json.get(&response_config.success_field);

            // Manejar diferentes tipos de valores (string, bool, number)
            let field_str = match field_value {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Bool(b)) => b.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };

            let is_connected = field_str.to_lowercase() == response_config.success_value.to_lowercase();
            log::info!(
                "(WhatsAppProviderService) check_status: field='{}', value='{}', expected='{}', connected={}",
                response_config.success_field,
                field_str,
                response_config.success_value,
                is_connected
            );
            return Ok(is_connected);
        }

        // Si no hay config de respuesta, asumir conectado si la respuesta fue exitosa
        Ok(true)
    }

    /// Envía un mensaje de texto
    pub async fn send_text(&self, data: SendMessageData) -> Result<()> {
        let provider = self.get_provider_config()?;
        let endpoint = &provider.endpoints.send_text;
        let url = self.build_url(endpoint, provider);

        log::info!(
            "(WhatsAppProviderService) send_text a '{}', URL: {}",
            data.recipient,
            url
        );

        let body = if let Some(ref template) = endpoint.body {
            self.build_body(template, &data, provider)
        } else {
            Value::Null
        };

        log::debug!("(WhatsAppProviderService) send_text body: {:?}", body);

        let mut request = match endpoint.method.to_uppercase().as_str() {
            "POST" => self.http_client.post(&url),
            "PUT" => self.http_client.put(&url),
            _ => return Err(anyhow!("Método HTTP no soportado: {}", endpoint.method)),
        };

        request = self.add_auth(request, provider);
        request = request.json(&body);

        let response = request
            .send()
            .await
            .context("Error enviando mensaje de texto")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error enviando texto: status={}, body={}",
                status,
                body
            ));
        }

        log::info!(
            "(WhatsAppProviderService) send_text exitoso a '{}'",
            data.recipient
        );
        Ok(())
    }

    /// Envía un mensaje con media (imagen, documento, etc.)
    pub async fn send_media(&self, data: SendMessageData) -> Result<()> {
        let provider = self.get_provider_config()?;

        // Seleccionar endpoint según el tipo de media
        // Si es documento y existe send_document, usarlo
        let is_document = data.media_type.as_ref().map(|t| t == "document").unwrap_or(false);
        let endpoint = if is_document {
            provider.endpoints.send_document.as_ref().unwrap_or(&provider.endpoints.send_media)
        } else {
            &provider.endpoints.send_media
        };

        let url = self.build_url(endpoint, provider);

        log::info!(
            "(WhatsAppProviderService) send_media a '{}', tipo={:?}, is_document={}, URL: {}",
            data.recipient,
            data.media_type,
            is_document,
            url
        );

        let body = if let Some(ref template) = endpoint.body {
            self.build_body(template, &data, provider)
        } else {
            Value::Null
        };

        log::debug!("(WhatsAppProviderService) send_media body: {:?}", body);

        let mut request = match endpoint.method.to_uppercase().as_str() {
            "POST" => self.http_client.post(&url),
            "PUT" => self.http_client.put(&url),
            _ => return Err(anyhow!("Método HTTP no soportado: {}", endpoint.method)),
        };

        request = self.add_auth(request, provider);
        request = request.json(&body);

        let response = request
            .send()
            .await
            .context("Error enviando mensaje con media")?;

        if !response.status().is_success() {
            let status = response.status();
            let body_text = response.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error enviando media: status={}, body={}",
                status,
                body_text
            ));
        }

        log::info!(
            "(WhatsAppProviderService) send_media exitoso a '{}'",
            data.recipient
        );
        Ok(())
    }

    /// Envía múltiples mensajes (si el proveedor lo soporta)
    pub async fn send_multiple(&self, messages: Vec<SendMessageData>) -> Result<()> {
        let provider = self.get_provider_config()?;

        // Verificar si el proveedor tiene endpoint de envío múltiple
        if let Some(ref endpoint) = provider.endpoints.send_multiple {
            log::info!(
                "(WhatsAppProviderService) send_multiple: {} mensajes via batch endpoint",
                messages.len()
            );

            let url = self.build_url(endpoint, provider);

            // Construir array de mensajes
            let body_items: Vec<Value> = if let Some(ref item_template) = endpoint.body_item {
                messages
                    .iter()
                    .map(|data| self.build_body(item_template, data, provider))
                    .collect()
            } else {
                return Err(anyhow!("send_multiple requiere body_item en la configuración"));
            };

            let mut request = self.http_client.post(&url);
            request = self.add_auth(request, provider);
            request = request.json(&body_items);

            let response = request
                .send()
                .await
                .context("Error en envío múltiple")?;

            if !response.status().is_success() {
                let status = response.status();
                let body = response.text().await.unwrap_or_default();
                return Err(anyhow!(
                    "Error en envío múltiple: status={}, body={}",
                    status,
                    body
                ));
            }

            log::info!("(WhatsAppProviderService) send_multiple exitoso");
            Ok(())
        } else {
            // Fallback: enviar uno por uno
            log::info!(
                "(WhatsAppProviderService) send_multiple: {} mensajes uno por uno (sin batch)",
                messages.len()
            );
            for data in messages {
                if data.base64_data.is_some() {
                    self.send_media(data).await?;
                } else {
                    self.send_text(data).await?;
                }
            }
            Ok(())
        }
    }

    /// Retorna el nombre del proveedor activo
    pub fn get_active_provider_name(&self) -> &str {
        &self.active_provider
    }

    /// Retorna los proveedores disponibles
    pub fn list_providers(&self) -> Vec<String> {
        self.config.providers.keys().cloned().collect()
    }
}
