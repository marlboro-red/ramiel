use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::app::FilterPreset;

#[derive(Serialize, Deserialize, Default)]
struct PresetsFile {
    #[serde(default)]
    presets: Vec<FilterPreset>,
}

fn presets_path() -> Option<PathBuf> {
    let config_dir = dirs::config_dir()?;
    Some(config_dir.join("bdview").join("presets.toml"))
}

pub async fn load_presets() -> Vec<FilterPreset> {
    let path = match presets_path() {
        Some(p) => p,
        None => return Vec::new(),
    };

    let content = match tokio::fs::read_to_string(&path).await {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    match toml::from_str::<PresetsFile>(&content) {
        Ok(file) => file.presets,
        Err(_) => Vec::new(),
    }
}

pub async fn save_presets(presets: &[FilterPreset]) -> Result<()> {
    let path = match presets_path() {
        Some(p) => p,
        None => return Ok(()),
    };

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let file = PresetsFile {
        presets: presets.to_vec(),
    };

    let content = toml::to_string_pretty(&file)?;
    tokio::fs::write(&path, content).await?;
    Ok(())
}
