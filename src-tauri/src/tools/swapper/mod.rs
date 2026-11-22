//! Swapper: repeats a request with some of its values (query parameters, cookies, headers, body
//! fields, path segments) taken from another request. The swapping happens in the frontend; the
//! backend sends fully specified requests.

pub mod models;
pub mod sender;

use tauri::State;

use crate::app_core::http::{client_builder, ClientOptions};
use crate::app_core::settings::SettingsState;
use crate::error::{error_chain, AppError};
use models::{SwapperRequest, SwapperResult};

/// Sends one request (the frontend sends the base and the swapped request in parallel).
#[tauri::command]
pub async fn swapper_send(
    request: SwapperRequest,
    settings: State<'_, SettingsState>,
) -> Result<SwapperResult, AppError> {
    let prepared = sender::validate(&request)?;
    let client = client_builder(
        &ClientOptions {
            timeout: sender::TIMEOUT,
            follow_redirects: request.follow_redirects,
            accept_invalid_certs: request.accept_invalid_certs,
        },
        &settings.snapshot(),
    )?
    .build()
    .map_err(|e| AppError::Internal(format!("Could not build HTTP client: {}", error_chain(&e))))?;
    Ok(sender::send(&client, prepared).await)
}
