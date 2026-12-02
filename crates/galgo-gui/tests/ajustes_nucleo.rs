//! Pruebas del núcleo de Ajustes (ajustes, temas y fuentes). Los módulos son archivos de `src/` que todavía no
//! declara `main.rs`; se compilan aquí con `#[path]` para ejecutar sus tests unitarios sin tocar la ventana.
//! Cuando `main.rs` los declare (`mod ajustes; mod temas; mod fuentes;`), sus tests correrán también allí.
#![allow(dead_code)]

#[path = "../src/ajustes.rs"]
mod ajustes;
#[path = "../src/fuentes.rs"]
mod fuentes;
#[path = "../src/temas.rs"]
mod temas;
