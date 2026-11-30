//! Adaptadores: implementan los puertos. Solo `tauri/` conoce Tauri.

pub mod json;
pub mod tauri;

#[cfg(any(test, feature = "simulado"))]
pub mod simulado;

#[cfg(windows)]
pub mod windows;
