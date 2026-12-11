//! `galgo tema importar <archivo> [--nombre X] [--forzar]`: convierte un tema de terminal de Ghostty, iTerm2
//! (`.itermcolors`) o Alacritty (`.toml`, y el `.yml` antiguo) en un tema de galgo, `~/.galgo/temas/<id>.toml`
//! (`GALGO_TEMAS` en pruebas). Sin red: solo lee el archivo local.
//!
//! De un tema de terminal solo vienen fondo, texto, cursor, selección y los 16 ANSI; los colores de la interfaz se
//! derivan de ellos con las reglas de `derivar` (documentadas en `docs/temas.md`) y se ajustan al contraste del
//! contrato con el mismo método que la GUI (`temas::alejar`): la GUI carga las salidas de los tests sin avisos.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

const BLANCO: Rgb = Rgb(255, 255, 255);
const NEGRO: Rgb = Rgb(0, 0, 0);
const TEXTO: f64 = 4.5;
const GRAFICO: f64 = 3.0;

impl Rgb {
    /// `#rrggbb`, `rrggbb` o `0xrrggbb`, con o sin comillas.
    pub fn leer(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        let h = s.strip_prefix('#').or_else(|| s.strip_prefix("0x")).or_else(|| s.strip_prefix("0X")).unwrap_or(s);
        if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }

    pub fn texto(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Luminancia relativa WCAG 2.x (la misma que `temas::Rgb::luminancia` de la GUI).
    fn luminancia(self) -> f64 {
        fn canal(c: u8) -> f64 {
            let c = c as f64 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        0.2126 * canal(self.0) + 0.7152 * canal(self.1) + 0.0722 * canal(self.2)
    }

    /// Diferencia entre el canal mayor y el menor: 0 en un gris.
    fn croma(self) -> u8 {
        self.0.max(self.1).max(self.2) - self.0.min(self.1).min(self.2)
    }
}

pub fn contraste(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminancia(), b.luminancia());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn mezclar(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Igual que `temas::alejar` de la GUI: el color tal cual si llega a `min` sobre todos los fondos; si no, lo menos
/// mezclado hacia el blanco o el negro que llegue (pasos del 1 %).
fn alejar(color: Rgb, fondos: &[Rgb], min: f64) -> Rgb {
    let cumple = |c: Rgb| fondos.iter().all(|f| contraste(c, *f) + 1e-9 >= min);
    if cumple(color) {
        return color;
    }
    let paso = |destino: Rgb| (1..=100).map(|i| (i, mezclar(color, destino, i as f64 / 100.0))).find(|(_, c)| cumple(*c));
    match (paso(BLANCO), paso(NEGRO)) {
        (Some((a, ca)), Some((b, cb))) => if a <= b { ca } else { cb },
        (Some((_, c)), None) | (None, Some((_, c))) => c,
        (None, None) => {
            let peor = |c: Rgb| fondos.iter().map(|f| contraste(c, *f)).fold(f64::MAX, f64::min);
            if peor(BLANCO) >= peor(NEGRO) { BLANCO } else { NEGRO }
        }
    }
}

/// Igual que `temas::texto_sobre` de la GUI.
fn texto_sobre(fondo: Rgb) -> Rgb {
    let (oscuro, claro) = (Rgb(0x17, 0x13, 0x0e), Rgb(0xff, 0xfa, 0xf2));
    if contraste(oscuro, fondo) >= contraste(claro, fondo) { oscuro } else { claro }
}

/// Lo que trae un tema de terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct TemaTerminal {
    pub fondo: Rgb,
    pub texto: Rgb,
    pub cursor: Option<Rgb>,
    pub seleccion: Option<Rgb>,
    pub ansi: [Rgb; 16],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    Ghostty,
    Iterm,
    AlacrittyToml,
    AlacrittyYml,
}

impl Formato {
    pub fn nombre(self) -> &'static str {
        match self {
            Formato::Ghostty => "Ghostty",
            Formato::Iterm => "iTerm2",
            Formato::AlacrittyToml => "Alacritty (TOML)",
            Formato::AlacrittyYml => "Alacritty (YAML)",
        }
    }
}

/// Por la extensión y, si no la hay o no se conoce, por el contenido. Ghostty no usa extensión.
pub fn detectar(ruta: &Path, texto: &str) -> Formato {
    match ruta.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("itermcolors") => return Formato::Iterm,
        Some("toml") => return Formato::AlacrittyToml,
        Some("yml" | "yaml") => return Formato::AlacrittyYml,
        _ => {}
    }
    let t = texto.trim_start();
    if t.starts_with("<?xml") || t.contains("<plist") {
        Formato::Iterm
    } else if texto.lines().any(|l| l.trim_start().starts_with("[colors")) {
        Formato::AlacrittyToml
    } else if texto.lines().any(|l| l.trim_end() == "colors:") {
        Formato::AlacrittyYml
    } else {
        Formato::Ghostty
    }
}

pub fn leer(formato: Formato, texto: &str) -> Result<TemaTerminal> {
    match formato {
        Formato::Ghostty => leer_ghostty(texto),
        Formato::Iterm => leer_iterm(texto),
        Formato::AlacrittyToml => leer_alacritty(&claves_toml(texto)),
        Formato::AlacrittyYml => leer_alacritty(&claves_yml(texto)),
    }
}

/// Junta lo leído: fondo y texto obligatorios, ANSI 0-7 obligatorios (8-15 copian 0-7 si faltan).
fn completar(fondo: Option<Rgb>, texto: Option<Rgb>, cursor: Option<Rgb>, seleccion: Option<Rgb>, ansi: [Option<Rgb>; 16]) -> Result<TemaTerminal> {
    let fondo = fondo.context("el tema no trae color de fondo")?;
    let texto = texto.context("el tema no trae color de texto")?;
    let faltan: Vec<String> = (0..8).filter(|i| ansi[*i].is_none()).map(|i| i.to_string()).collect();
    if !faltan.is_empty() {
        bail!("al tema le faltan colores ANSI: {}", faltan.join(", "));
    }
    let mut a = [NEGRO; 16];
    for i in 0..16 {
        a[i] = ansi[i].or(ansi[i % 8]).unwrap();
    }
    Ok(TemaTerminal { fondo, texto, cursor, seleccion, ansi: a })
}

/// Ghostty: `clave = valor`; `palette = N=#rrggbb`, `background`, `foreground`, `cursor-color`, `selection-background`.
fn leer_ghostty(texto: &str) -> Result<TemaTerminal> {
    let (mut fondo, mut frente, mut cursor, mut sel) = (None, None, None, None);
    let mut ansi = [None; 16];
    for linea in texto.lines() {
        let l = linea.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "palette" => {
                if let Some((n, c)) = v.split_once('=') {
                    if let (Ok(n), Some(c)) = (n.trim().parse::<usize>(), Rgb::leer(c)) {
                        if n < 16 {
                            ansi[n] = Some(c);
                        }
                    }
                }
            }
            "background" => fondo = Rgb::leer(v),
            "foreground" => frente = Rgb::leer(v),
            "cursor-color" => cursor = Rgb::leer(v),
            "selection-background" => sel = Rgb::leer(v),
            _ => {}
        }
    }
    completar(fondo, frente, cursor, sel, ansi)
}

/// iTerm2: plist XML con un `<dict>` por color (`Red/Green/Blue Component`, de 0 a 1). Se toman como sRGB.
fn leer_iterm(texto: &str) -> Result<TemaTerminal> {
    // Recorre las etiquetas en orden: a nivel 1, una <key> nombra el <dict> que la sigue; dentro, cada <key> nombra el
    // <real> siguiente.
    let mut colores: Vec<(String, [f64; 3])> = Vec::new();
    let mut nivel = 0;
    let (mut clave_color, mut clave_comp): (Option<String>, Option<String>) = (None, None);
    let mut comp = [None::<f64>; 3];
    let mut resto = texto;
    while let Some(i) = resto.find('<') {
        resto = &resto[i..];
        let Some(fin) = resto.find('>') else { break };
        let etiqueta = &resto[1..fin];
        let despues = &resto[fin + 1..];
        let contenido = || despues.split('<').next().unwrap_or("").trim().to_string();
        match etiqueta.trim() {
            "dict" => {
                nivel += 1;
                comp = [None; 3];
            }
            "/dict" => {
                if nivel == 2 {
                    if let (Some(nombre), [Some(r), Some(g), Some(b)]) = (clave_color.take(), comp) {
                        colores.push((nombre, [r, g, b]));
                    }
                }
                nivel -= 1;
            }
            "key" if nivel == 1 => clave_color = Some(contenido()),
            "key" if nivel == 2 => clave_comp = Some(contenido()),
            "real" | "integer" if nivel == 2 => {
                let v: f64 = contenido().parse().unwrap_or(0.0);
                match clave_comp.as_deref() {
                    Some("Red Component") => comp[0] = Some(v),
                    Some("Green Component") => comp[1] = Some(v),
                    Some("Blue Component") => comp[2] = Some(v),
                    _ => {}
                }
            }
            _ => {}
        }
        resto = despues;
    }
    if colores.is_empty() {
        bail!("no parece un .itermcolors (no hay colores en el plist)");
    }
    let c = |nombre: &str| {
        colores.iter().find(|(n, _)| n == nombre).map(|(_, [r, g, b])| {
            let a = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            Rgb(a(*r), a(*g), a(*b))
        })
    };
    let ansi = std::array::from_fn(|i| c(&format!("Ansi {i} Color")));
    completar(c("Background Color"), c("Foreground Color"), c("Cursor Color"), c("Selection Color"), ansi)
}

/// Alacritty TOML: `[colors.primary]` `background = '#…'` → `colors.primary.background`. Solo lo que usan los temas
/// (secciones y `clave = valor`, también con claves con puntos); sin tablas en línea.
fn claves_toml(texto: &str) -> Vec<(String, String)> {
    let mut seccion = String::new();
    let mut out = Vec::new();
    for linea in texto.lines() {
        let l = linea.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            seccion = s.trim().trim_matches('[').trim_matches(']').to_string();
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let k = k.trim().trim_matches('"');
            let ruta = if seccion.is_empty() { k.to_string() } else { format!("{seccion}.{k}") };
            out.push((ruta, v.trim().to_string()));
        }
    }
    out
}

/// Alacritty YAML (formato anterior a 0.13): claves anidadas por sangría. `background: '0x282a36'` dentro de
/// `colors:` → `primary:` → `colors.primary.background`.
fn claves_yml(texto: &str) -> Vec<(String, String)> {
    let mut pila: Vec<(usize, String)> = Vec::new();
    let mut out = Vec::new();
    for linea in texto.lines() {
        let l = linea.trim_end();
        let t = l.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let sangria = l.len() - t.len();
        let Some((k, v)) = t.split_once(':') else { continue };
        while pila.last().is_some_and(|(s, _)| *s >= sangria) {
            pila.pop();
        }
        let k = k.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
        let v = v.trim();
        if v.is_empty() {
            pila.push((sangria, k));
        } else {
            let ruta: Vec<&str> = pila.iter().map(|(_, k)| k.as_str()).chain([k.as_str()]).collect();
            out.push((ruta.join("."), v.to_string()));
        }
    }
    out
}

const NOMBRES_ANSI: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

fn leer_alacritty(claves: &[(String, String)]) -> Result<TemaTerminal> {
    let c = |ruta: &str| claves.iter().find(|(k, _)| k == ruta).and_then(|(_, v)| Rgb::leer(v));
    if !claves.iter().any(|(k, _)| k.starts_with("colors.")) {
        bail!("no parece un tema de Alacritty (no hay sección colors)");
    }
    let ansi = std::array::from_fn(|i| {
        let grupo = if i < 8 { "normal" } else { "bright" };
        c(&format!("colors.{grupo}.{}", NOMBRES_ANSI[i % 8]))
    });
    completar(
        c("colors.primary.background"),
        c("colors.primary.foreground"),
        c("colors.cursor.cursor"),
        c("colors.selection.background"),
        ansi,
    )
}

/// Un tema de galgo completo: los 17 colores de `[colores]` (en el orden de `CLAVES`) y los del terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct Derivado {
    pub claro: bool,
    pub colores: [Rgb; 17],
    pub terminal_fondo: Rgb,
    pub terminal_texto: Rgb,
    pub cursor: Rgb,
    pub ansi: [Rgb; 16],
    /// Lo que se ajustó al contraste: (campo, antes, después).
    pub ajustes: Vec<(String, Rgb, Rgb)>,
}

/// Claves de `[colores]`, en el orden de `Derivado::colores` (el de `temas::CLAVES_COLORES` de la GUI).
pub const CLAVES: [&str; 17] = [
    "fondo", "marco", "lateral", "superficie", "elevada", "seleccion", "borde", "control", "texto", "apagado", "acento",
    "sobre_acento", "trabajando", "bloqueado", "hecho", "fallido", "libre",
];

/// Deriva la interfaz de un tema de terminal (reglas en `docs/temas.md`, «Importar un tema»):
/// - claro u oscuro: el fondo es más luminoso que el texto, o no.
/// - superficie = fondo del terminal; marco y lateral, el fondo un 15 % hacia el negro (4 % en claros); fondo de la
///   ventana, un 30 % (8 %); elevada, un 7 % hacia el texto (en claros, un 60 % hacia el blanco).
/// - selección: la del tema si el texto se lee encima; si no, el fondo un 15 % hacia el texto (12 % en claros).
///   borde: un 20 % (18 %). control y apagado: el texto un 35 % y un 30 % hacia el fondo.
/// - acento: el cursor si tiene color (no es un gris); si no, el azul ANSI (brillante, 12, en oscuros; 4 en claros).
/// - estados: cian, amarillo, verde y rojo ANSI (brillantes en oscuros, normales en claros); libre = apagado.
/// - todo se ajusta al contraste del contrato, lo mínimo (como `temas::alejar`).
pub fn derivar(t: &TemaTerminal) -> Derivado {
    let (b, f) = (t.fondo, t.texto);
    let claro = b.luminancia() > f.luminancia();
    let a = &t.ansi;
    let (oscurecer_marco, oscurecer_fondo) = if claro { (0.04, 0.08) } else { (0.15, 0.30) };
    let marco = mezclar(b, NEGRO, oscurecer_marco);
    let elevada = if claro { mezclar(b, BLANCO, 0.6) } else { mezclar(b, f, 0.07) };
    let seleccion = t.seleccion.filter(|s| contraste(f, *s) >= TEXTO).unwrap_or_else(|| mezclar(b, f, if claro { 0.12 } else { 0.15 }));
    let apagado = mezclar(f, b, 0.30);
    let cursor = t.cursor.unwrap_or(f);
    let acento = if cursor.croma() >= 60 { cursor } else if claro { a[4] } else { a[12] };
    let (trabajando, bloqueado, hecho, fallido) = if claro { (a[6], a[3], a[2], a[1]) } else { (a[14], a[11], a[10], a[9]) };
    let mut d = Derivado {
        claro,
        colores: [
            mezclar(b, NEGRO, oscurecer_fondo),
            marco,
            marco,
            b,
            elevada,
            seleccion,
            mezclar(b, f, if claro { 0.18 } else { 0.20 }),
            mezclar(f, b, 0.35),
            f,
            apagado,
            acento,
            texto_sobre(acento),
            trabajando,
            bloqueado,
            hecho,
            fallido,
            apagado,
        ],
        terminal_fondo: b,
        terminal_texto: f,
        cursor,
        ansi: t.ansi,
        ajustes: Vec::new(),
    };
    ajustar(&mut d);
    d
}

/// Los mismos pares y el mismo orden que `Tema::ajustar_contraste` de la GUI.
fn ajustar(d: &mut Derivado) {
    fn fijar(cambios: &mut Vec<(String, Rgb, Rgb)>, que: String, color: &mut Rgb, fondos: &[Rgb], min: f64) {
        let nuevo = alejar(*color, fondos, min);
        if nuevo != *color {
            cambios.push((que, *color, nuevo));
            *color = nuevo;
        }
    }
    let mut cambios = Vec::new();
    let c = &mut d.colores;
    let fondos = [c[0], c[1], c[2], c[3], c[4], c[5]];
    for i in [8, 9] {
        fijar(&mut cambios, format!("colores.{}", CLAVES[i]), &mut c[i], &fondos, TEXTO);
    }
    let graficos = [c[3], c[2], c[5]];
    for i in [10, 12, 13, 14, 15, 16] {
        fijar(&mut cambios, format!("colores.{}", CLAVES[i]), &mut c[i], &graficos, GRAFICO);
    }
    if contraste(c[11], c[10]) + 1e-9 < TEXTO {
        let nuevo = alejar(texto_sobre(c[10]), &[c[10]], TEXTO);
        cambios.push(("colores.sobre_acento".into(), c[11], nuevo));
        c[11] = nuevo;
    }
    let fondo = [d.terminal_fondo];
    fijar(&mut cambios, "terminal.texto".into(), &mut d.terminal_texto, &fondo, TEXTO);
    fijar(&mut cambios, "terminal.ansi[7]".into(), &mut d.ansi[7], &fondo, TEXTO);
    fijar(&mut cambios, "terminal.ansi[15]".into(), &mut d.ansi[15], &fondo, TEXTO);
    fijar(&mut cambios, "terminal.cursor".into(), &mut d.cursor, &fondo, TEXTO);
    d.ajustes = cambios;
}

/// El archivo `.toml` de galgo para un tema derivado.
pub fn a_toml(nombre: &str, origen: &str, formato: Formato, d: &Derivado) -> String {
    let mut s = format!(
        "# Importado con `galgo tema importar` de «{origen}» ({}). Los colores de la interfaz se derivan del tema de\n\
         # terminal (docs/temas.md, «Importar un tema»).\n",
        formato.nombre()
    );
    for (campo, antes, despues) in &d.ajustes {
        s += &format!("# Ajustado al contraste: {campo} {} → {}\n", antes.texto(), despues.texto());
    }
    s += &format!("nombre = {}\nclaro = {}\n\n[colores]\n", cadena_toml(nombre), d.claro);
    for (k, c) in CLAVES.iter().zip(d.colores) {
        s += &format!("{k} = \"{}\"\n", c.texto());
    }
    s += &format!(
        "\n[terminal]\nfondo = \"{}\"\ntexto = \"{}\"\ncursor = \"{}\"\nansi = [\n",
        d.terminal_fondo.texto(),
        d.terminal_texto.texto(),
        d.cursor.texto()
    );
    for fila in d.ansi.chunks(8) {
        s += &format!("  {},\n", fila.iter().map(|c| format!("\"{}\"", c.texto())).collect::<Vec<_>>().join(", "));
    }
    s += "]\n";
    s
}

fn cadena_toml(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Id de archivo a partir de un nombre: minúsculas sin acentos, lo demás a guiones. «Rosé Pine» → `rose-pine`.
pub fn id_de(nombre: &str) -> String {
    let mut id = String::new();
    for c in nombre.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_matches('-').to_string()
}

/// `GALGO_TEMAS` si está (pruebas), si no `~/.galgo/temas`.
fn carpeta() -> Result<PathBuf> {
    if let Some(d) = std::env::var_os("GALGO_TEMAS") {
        return Ok(PathBuf::from(d));
    }
    let home = std::env::var_os("HOME").context("sin HOME no sé dónde guardar el tema")?;
    Ok(PathBuf::from(home).join(".galgo").join("temas"))
}

/// Lo que hace `galgo tema importar`. Devuelve el texto para la persona.
pub fn importar(archivo: &Path, nombre: Option<&str>, forzar: bool) -> Result<String> {
    let texto = std::fs::read_to_string(archivo).with_context(|| format!("no se pudo leer {}", archivo.display()))?;
    let formato = detectar(archivo, &texto);
    let tt = leer(formato, &texto).with_context(|| format!("{} ({})", archivo.display(), formato.nombre()))?;
    let base = archivo.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let visible = nombre.map(str::to_string).unwrap_or(base);
    let id = id_de(&visible);
    if id.is_empty() {
        bail!("el nombre «{visible}» no deja un id válido; elige otro con --nombre");
    }
    let dir = carpeta()?;
    let destino = dir.join(format!("{id}.toml"));
    if destino.exists() && !forzar {
        bail!("ya hay un tema «{id}» en {}; elige otro nombre con --nombre o sobrescríbelo con --forzar", destino.display());
    }
    let d = derivar(&tt);
    std::fs::create_dir_all(&dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    let origen = archivo.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::write(&destino, a_toml(&visible, &origen, formato, &d)).with_context(|| format!("no se pudo escribir {}", destino.display()))?;
    let mut msg = format!(
        "tema «{visible}» ({}, {}) guardado en {}\n",
        formato.nombre(),
        if d.claro { "claro" } else { "oscuro" },
        destino.display()
    );
    if galgo_proto::TEMAS_INCLUIDOS.contains(&id.as_str()) {
        msg += &format!("ojo: «{id}» es también un tema incluido; el tuyo lo sustituye (con --nombre tendrías los dos)\n");
    }
    if !d.ajustes.is_empty() {
        msg += &format!("{} color(es) ajustado(s) al contraste mínimo (anotados al principio del archivo)\n", d.ajustes.len());
    }
    msg += "elígelo en Ajustes > Temas: la lista se vuelve a leer al abrirla, sin reiniciar galgo";
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muestra(nombre: &str) -> (PathBuf, String) {
        let ruta = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/temas").join(nombre);
        let texto = std::fs::read_to_string(&ruta).unwrap();
        (ruta, texto)
    }

    fn rgb(s: &str) -> Rgb {
        Rgb::leer(s).unwrap()
    }

    #[test]
    fn ghostty() {
        let (ruta, texto) = muestra("Monokai Remastered");
        assert_eq!(detectar(&ruta, &texto), Formato::Ghostty);
        let t = leer(Formato::Ghostty, &texto).unwrap();
        assert_eq!(t.fondo, rgb("#0c0c0c"));
        assert_eq!(t.texto, rgb("#d9d9d9"));
        assert_eq!(t.cursor, Some(rgb("#fc971f")));
        assert_eq!(t.seleccion, Some(rgb("#343434")));
        assert_eq!((t.ansi[0], t.ansi[1], t.ansi[15]), (rgb("#1a1a1a"), rgb("#f4005f"), rgb("#f6f6ef")));
    }

    #[test]
    fn iterm() {
        let (ruta, texto) = muestra("Ayu Light.itermcolors");
        assert_eq!(detectar(&ruta, &texto), Formato::Iterm);
        let t = leer(Formato::Iterm, &texto).unwrap();
        // Ansi 1: Red 0.9176, Green 0.4235, Blue 0.4275 → (234, 108, 109).
        assert_eq!(t.ansi[1], Rgb(234, 108, 109));
        assert_eq!(t.ansi[0], Rgb(0, 0, 0));
        assert!(t.fondo.luminancia() > 0.8, "Ayu Light tiene fondo claro: {:?}", t.fondo);
        assert!(t.cursor.is_some() && t.seleccion.is_some());
    }

    #[test]
    fn alacritty_toml() {
        let (ruta, texto) = muestra("Tomorrow Night.toml");
        assert_eq!(detectar(&ruta, &texto), Formato::AlacrittyToml);
        let t = leer(Formato::AlacrittyToml, &texto).unwrap();
        assert_eq!((t.fondo, t.texto), (rgb("#1d1f21"), rgb("#c5c8c6")));
        assert_eq!(t.cursor, Some(rgb("#c5c8c6")));
        assert_eq!(t.seleccion, Some(rgb("#373b41")));
        assert_eq!((t.ansi[0], t.ansi[4], t.ansi[8], t.ansi[15]), (rgb("#000000"), rgb("#81a2be"), rgb("#4c4c4c"), rgb("#ffffff")));
    }

    #[test]
    fn alacritty_yml_antiguo() {
        let (ruta, texto) = muestra("dracula.yaml");
        assert_eq!(detectar(&ruta, &texto), Formato::AlacrittyYml);
        let t = leer(Formato::AlacrittyYml, &texto).unwrap();
        assert_eq!((t.fondo, t.texto), (rgb("#282a36"), rgb("#f8f8f2")));
        assert_eq!(t.cursor, None, "este tema no trae cursor");
        assert_eq!((t.ansi[4], t.ansi[12], t.ansi[7]), (rgb("#bd93f9"), rgb("#caa9fa"), rgb("#bbbbbb")));
    }

    #[test]
    fn deteccion_por_contenido_sin_extension() {
        let (_, toml) = muestra("Tomorrow Night.toml");
        assert_eq!(detectar(Path::new("tema"), &toml), Formato::AlacrittyToml);
        let (_, xml) = muestra("Ayu Light.itermcolors");
        assert_eq!(detectar(Path::new("tema"), &xml), Formato::Iterm);
        let (_, yml) = muestra("dracula.yaml");
        assert_eq!(detectar(Path::new("tema"), &yml), Formato::AlacrittyYml);
    }

    #[test]
    fn faltan_colores_es_un_error_claro() {
        let e = leer(Formato::Ghostty, "background = #000000\nforeground = #ffffff\npalette = 0=#000000\n").unwrap_err();
        assert!(e.to_string().contains("faltan colores ANSI: 1, 2"), "{e}");
        let e = leer(Formato::Ghostty, "palette = 0=#000000\n").unwrap_err();
        assert!(e.to_string().contains("fondo"), "{e}");
    }

    fn cumple(d: &Derivado) {
        let c = &d.colores;
        for t in [c[8], c[9]] {
            for f in &c[..6] {
                assert!(contraste(t, *f) >= TEXTO - 1e-9);
            }
        }
        for g in [c[10], c[12], c[13], c[14], c[15], c[16]] {
            for f in [c[3], c[2], c[5]] {
                assert!(contraste(g, f) >= GRAFICO - 1e-9);
            }
        }
        assert!(contraste(c[11], c[10]) >= TEXTO - 1e-9);
        for t in [d.terminal_texto, d.ansi[7], d.ansi[15], d.cursor] {
            assert!(contraste(t, d.terminal_fondo) >= TEXTO - 1e-9);
        }
    }

    #[test]
    fn derivacion_oscura() {
        let (_, texto) = muestra("Tomorrow Night.toml");
        let d = derivar(&leer(Formato::AlacrittyToml, &texto).unwrap());
        assert!(!d.claro);
        let c = &d.colores;
        assert_eq!(c[3], rgb("#1d1f21"), "superficie = fondo del terminal");
        assert!(c[0].luminancia() < c[1].luminancia() && c[1].luminancia() < c[3].luminancia(), "fondo < marco < superficie");
        assert!(c[4].luminancia() > c[3].luminancia(), "elevada, más clara que la superficie");
        assert_eq!(c[5], rgb("#373b41"), "la selección del tema se lee: se usa");
        assert_eq!(c[10], rgb("#81a2be"), "cursor gris: el acento es el azul brillante");
        assert_eq!((c[12], c[13], c[14], c[15]), (d.ansi[14], d.ansi[11], d.ansi[10], d.ansi[9]));
        cumple(&d);
    }

    #[test]
    fn derivacion_clara() {
        let (_, texto) = muestra("Ayu Light.itermcolors");
        let t = leer(Formato::Iterm, &texto).unwrap();
        let d = derivar(&t);
        assert!(d.claro);
        let c = &d.colores;
        assert!(c[0].luminancia() < c[1].luminancia() && c[1].luminancia() < c[3].luminancia(), "fondo < marco < superficie");
        assert!(c[4].luminancia() >= c[3].luminancia(), "elevada, más clara");
        cumple(&d);
    }

    #[test]
    fn el_cursor_con_color_es_el_acento() {
        let (_, texto) = muestra("Monokai Remastered");
        let d = derivar(&leer(Formato::Ghostty, &texto).unwrap());
        assert_eq!(d.colores[10], rgb("#fc971f"));
        cumple(&d);
    }

    #[test]
    fn ids() {
        assert_eq!(id_de("Rosé Pine"), "rose-pine");
        assert_eq!(id_de("Tomorrow Night"), "tomorrow-night");
        assert_eq!(id_de("  Mi tema (v2)!! "), "mi-tema-v2");
        assert_eq!(id_de("¡¿?!"), "");
    }

    /// Las salidas de referencia (`tests/temas/*.esperado.toml`) son las de hoy: la GUI las carga en sus tests y exige
    /// que no haya avisos. Para regenerarlas: `GALGO_REGENERAR=1 cargo test -p galgo-cli esperados`.
    #[test]
    fn esperados() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/temas");
        for (archivo, nombre) in [
            ("Monokai Remastered", "Monokai Remastered"),
            ("Ayu Light.itermcolors", "Ayu Light"),
            ("Tomorrow Night.toml", "Tomorrow Night"),
            ("dracula.yaml", "Dracula (Alacritty)"),
        ] {
            let (ruta, texto) = muestra(archivo);
            let formato = detectar(&ruta, &texto);
            let salida = a_toml(nombre, archivo, formato, &derivar(&leer(formato, &texto).unwrap()));
            let esperado = dir.join(format!("{}.esperado.toml", id_de(nombre)));
            if std::env::var_os("GALGO_REGENERAR").is_some() {
                std::fs::write(&esperado, &salida).unwrap();
            }
            assert_eq!(std::fs::read_to_string(&esperado).unwrap_or_default(), salida, "{}", esperado.display());
        }
    }

    fn carpeta_temporal() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("galgo-importar-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Un solo test con `GALGO_TEMAS` (las variables de entorno son del proceso entero).
    #[test]
    fn importar_escribe_y_no_sobrescribe_sin_forzar() {
        let dir = carpeta_temporal();
        std::env::set_var("GALGO_TEMAS", &dir);
        let (ruta, _) = muestra("Tomorrow Night.toml");
        let msg = importar(&ruta, None, false).unwrap();
        assert!(msg.contains("tomorrow-night.toml") && msg.contains("sin reiniciar"), "{msg}");
        let escrito = std::fs::read_to_string(dir.join("tomorrow-night.toml")).unwrap();
        assert!(escrito.contains("nombre = \"Tomorrow Night\""));
        // El id ya existe: no se toca sin --forzar.
        std::fs::write(dir.join("tomorrow-night.toml"), "nombre = \"mío\"\n").unwrap();
        let e = importar(&ruta, None, false).unwrap_err();
        assert!(e.to_string().contains("--forzar"), "{e}");
        assert_eq!(std::fs::read_to_string(dir.join("tomorrow-night.toml")).unwrap(), "nombre = \"mío\"\n");
        importar(&ruta, None, true).unwrap();
        assert!(std::fs::read_to_string(dir.join("tomorrow-night.toml")).unwrap().contains("Tomorrow Night"));
        // Con --nombre, otro id; y avisa si coincide con uno incluido.
        let (yml, _) = muestra("dracula.yaml");
        let msg = importar(&yml, Some("Dracula"), false).unwrap();
        assert!(msg.contains("sustituye"), "{msg}");
        assert!(dir.join("dracula.toml").exists());
        std::env::remove_var("GALGO_TEMAS");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
