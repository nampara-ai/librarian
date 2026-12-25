use anyhow::Result;
use ort::environment::Environment;
use std::{path::Path, sync::Mutex};

static SHARED: Mutex<Option<Environment>> = Mutex::new(None);

pub fn environment(engines: &Path) -> Result<Environment> {
    let runtime = crate::assets::locate(engines, "onnxruntime", crate::assets::runtime_name())?;
    let mut shared = SHARED.lock().unwrap_or_else(|held| held.into_inner());
    if let Some(environment) = shared.as_ref() {
        return Ok(environment.clone());
    }
    let environment = ort::init_from(runtime)?.with_telemetry(false).build()?;
    *shared = Some(environment.clone());
    Ok(environment)
}
