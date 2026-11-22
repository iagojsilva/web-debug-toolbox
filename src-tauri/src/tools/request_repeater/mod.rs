//! Request Repeater: one HTTP request (GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS) per value substituted into a URL template (and body).

pub mod models;
pub mod runner;
pub mod stylesheets;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tauri::ipc::Channel;
use tauri::State;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::app_core::http::{build_client, ClientOptions};
use crate::app_core::settings::SettingsState;
use crate::error::AppError;
use models::{RepeaterEvent, RepeaterRequest};
use stylesheets::{FetchedStylesheet, StylesheetRequest};

type ActiveRun = Option<(String, CancellationToken)>;

/// The single active run (id + cancellation token), if any.
///
/// The inner value is an `Arc` so the spawned run task can clear it when done.
#[derive(Default)]
pub struct RepeaterState(pub Arc<Mutex<ActiveRun>>);

fn lock(m: &Mutex<ActiveRun>) -> MutexGuard<'_, ActiveRun> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Clears the active run, but only if it is still `run_id`.
fn clear_if_current(active: &Mutex<ActiveRun>, run_id: &str) {
    let mut guard = lock(active);
    if guard.as_ref().is_some_and(|(id, _)| id == run_id) {
        *guard = None;
    }
}

#[tauri::command]
pub async fn repeater_run(
    req: RepeaterRequest,
    on_event: Channel<RepeaterEvent>,
    state: State<'_, RepeaterState>,
    settings: State<'_, SettingsState>,
) -> Result<String, AppError> {
    let prepared = runner::validate(&req)?;

    // Settings are snapshotted: a run keeps the settings it started with.
    let settings_snapshot = settings.snapshot();
    let client = build_client(
        &ClientOptions {
            timeout: Duration::from_secs(req.options.timeout_secs),
            follow_redirects: req.options.follow_redirects,
            accept_invalid_certs: req.options.accept_invalid_certs,
        },
        &settings_snapshot,
    )?;

    let run_id = Uuid::new_v4().to_string();
    let token = CancellationToken::new();
    {
        let mut active = lock(&state.0);
        if active.is_some() {
            return Err(AppError::validation("A run is already in progress"));
        }
        *active = Some((run_id.clone(), token.clone()));
    }

    let active = Arc::clone(&state.0);
    let options = req.options;
    let task_run_id = run_id.clone();

    let sink = {
        let active = Arc::clone(&active);
        let run_id = run_id.clone();
        move |event: RepeaterEvent| {
            // Clear the active run before the frontend learns the run is done,
            // so it can start a new one immediately.
            if matches!(event, RepeaterEvent::Done { .. }) {
                clear_if_current(&active, &run_id);
            }
            if let Err(e) = on_event.send(event) {
                eprintln!("request repeater: could not send event to the frontend: {e}");
            }
        }
    };

    tauri::async_runtime::spawn(async move {
        let _summary = runner::run(client, prepared, &options, token, sink).await;
        clear_if_current(&active, &task_run_id);
    });

    Ok(run_id)
}

#[tauri::command]
pub fn repeater_cancel(run_id: String, state: State<'_, RepeaterState>) -> Result<(), AppError> {
    let active = lock(&state.0);
    if let Some((id, token)) = active.as_ref() {
        if *id == run_id {
            token.cancel();
        }
    }
    Ok(())
}

/// Fetches the stylesheets linked from an HTML response, for the sandboxed HTML preview.
/// Uses the app-wide proxy like every other request. Results come back in `req.urls` order.
#[tauri::command]
pub async fn repeater_fetch_stylesheets(
    req: StylesheetRequest,
    settings: State<'_, SettingsState>,
) -> Result<Vec<FetchedStylesheet>, AppError> {
    let urls = stylesheets::validate(&req)?;
    let client = build_client(
        &ClientOptions {
            timeout: Duration::from_secs(10),
            follow_redirects: true,
            accept_invalid_certs: req.accept_invalid_certs,
        },
        &settings.snapshot(),
    )?;
    Ok(stylesheets::fetch_stylesheets(&client, urls, &req.headers).await)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
