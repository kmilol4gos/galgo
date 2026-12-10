#![allow(dead_code)] // catálogo de la maqueta: cada medida se aplica en su pantalla; no todas están usadas aún
//! Medidas de «Calma», copiadas de `:root` y las reglas de docs/maquetas/calma-2026-12.html. Es la única fuente de
//! espacios, radios, alturas, anchos y tamaños de texto de la interfaz: nada fuera de estas medidas.

/// Espacios de la escala de la maqueta.
pub const ESPACIO_1: f32 = 4.0;
pub const ESPACIO_2: f32 = 8.0;
pub const ESPACIO_3: f32 = 12.0;
pub const ESPACIO_4: f32 = 16.0;
pub const ESPACIO_6: f32 = 24.0;
pub const ESPACIO_8: f32 = 32.0;

/// Radios: hojas, teclas del riel y tarjetas, campos y botones, chips.
pub const RADIO_HOJA: f32 = 12.0;
pub const RADIO_TARJETA: f32 = 10.0;
pub const RADIO_CAMPO: f32 = 8.0;
pub const RADIO_CHIP: f32 = 6.0;

/// Alturas: barra superior, chips, pie, teclas del riel, campo y botones.
pub const ALTO_BARRA: f32 = 44.0;
pub const ALTO_CHIP: f32 = 28.0;
pub const ALTO_PIE: f32 = 28.0;
pub const ALTO_TECLA: f32 = 36.0;
pub const ALTO_CAMPO: f32 = 40.0;
pub const ALTO_BOTON: f32 = 32.0;

/// Anchos: barra lateral (200 px, con nombres), riel de iniciales (64), hoja de nuevo proyecto y buscador.
pub const ANCHO_BARRA: f32 = 200.0;
pub const ANCHO_RIEL: f32 = 64.0;
pub const ANCHO_HOJA: f32 = 440.0;
pub const ANCHO_BUSCADOR: f32 = 220.0;

/// Tamaños de texto: interfaz 13 (cuerpo), 12 (secundario), 15 (títulos de hoja) y monoespaciada 13,5.
pub const TEXTO: f32 = 13.0;
pub const TEXTO_SECUNDARIO: f32 = 12.0;
pub const TEXTO_TITULO: f32 = 15.0;
pub const TEXTO_MONO: f32 = 13.5;

/// Margen de la terminal: el mismo borde izquierdo para la terminal y el pie.
pub const MARGEN_TERMINAL: f32 = 32.0;
