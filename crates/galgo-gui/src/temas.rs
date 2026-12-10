//! Temas de galgo como datos: cuatro incluidos, temas del usuario en `~/.galgo/temas/*.toml`, acentos elegibles,
//! paleta ANSI de 16 colores por tema y validación de contraste WCAG. El contrato de los archivos está en
//! `docs/temas.md`.
//!
//! Lógica pura salvo `cargar_carpeta`, que recibe la carpeta (los tests usan carpetas temporales).

use crate::ajustes::Aviso;
use std::path::{Path, PathBuf};

/// Color sRGB de 8 bits por canal. En los archivos se escribe `"#rrggbb"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn hex(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// `"#rrggbb"` o `"rrggbb"` (mayúsculas o minúsculas).
    pub fn desde_texto(s: &str) -> Option<Rgb> {
        let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
        if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(h, 16).ok().map(Rgb::hex)
    }

    pub fn a_texto(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Luminancia relativa WCAG 2.x.
    pub fn luminancia(self) -> f64 {
        fn canal(c: u8) -> f64 {
            let c = c as f64 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        0.2126 * canal(self.0) + 0.7152 * canal(self.1) + 0.0722 * canal(self.2)
    }
}

impl From<Rgb> for iced::Color {
    fn from(c: Rgb) -> Self {
        iced::Color::from_rgb8(c.0, c.1, c.2)
    }
}

/// Relación de contraste WCAG entre dos colores (1–21).
pub fn contraste(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminancia(), b.luminancia());
    let (claro, oscuro) = if la > lb { (la, lb) } else { (lb, la) };
    (claro + 0.05) / (oscuro + 0.05)
}

/// Mínimo WCAG AA para texto normal.
pub const CONTRASTE_TEXTO: f64 = 4.5;
/// Mínimo WCAG AA para elementos gráficos (puntos de estado, acento sobre el fondo).
pub const CONTRASTE_GRAFICO: f64 = 3.0;

/// Colores de la interfaz. Los nombres son también las claves de `[colores]` en los archivos de tema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colores {
    /// Fondo de la ventana, detrás del marco (maqueta v2: `--page`).
    pub fondo: Rgb,
    /// Marco de la ventana sobre el que flotan las tarjetas (`--frame`).
    pub marco: Rgb,
    /// Barra lateral (`--side`).
    pub lateral: Rgb,
    /// Tarjeta del terminal y paneles (`--surface`).
    pub superficie: Rgb,
    /// Capas flotantes: paleta, diálogos (`--raised`).
    pub elevada: Rgb,
    /// Fila o pestaña seleccionada (`--selected`).
    pub seleccion: Rgb,
    /// Líneas y bordes (`--line`).
    pub borde: Rgb,
    /// Controles secundarios: iconos, flechas (`--control`).
    pub control: Rgb,
    pub texto: Rgb,
    /// Texto secundario (`--muted`). Debe cumplir el mismo contraste que `texto`.
    pub apagado: Rgb,
    pub acento: Rgb,
    /// Texto sobre un fondo de acento (`--on-honey`).
    pub sobre_acento: Rgb,
    pub trabajando: Rgb,
    pub bloqueado: Rgb,
    pub hecho: Rgb,
    pub fallido: Rgb,
    pub libre: Rgb,
}

/// Claves de `[colores]`, en el orden de `Colores`.
pub const CLAVES_COLORES: [&str; 17] = [
    "fondo", "marco", "lateral", "superficie", "elevada", "seleccion", "borde", "control", "texto", "apagado", "acento",
    "sobre_acento", "trabajando", "bloqueado", "hecho", "fallido", "libre",
];

impl Colores {
    fn campo_mut(&mut self, clave: &str) -> Option<&mut Rgb> {
        Some(match clave {
            "fondo" => &mut self.fondo,
            "marco" => &mut self.marco,
            "lateral" => &mut self.lateral,
            "superficie" => &mut self.superficie,
            "elevada" => &mut self.elevada,
            "seleccion" | "selección" => &mut self.seleccion,
            "borde" => &mut self.borde,
            "control" => &mut self.control,
            "texto" => &mut self.texto,
            "apagado" => &mut self.apagado,
            "acento" => &mut self.acento,
            "sobre_acento" => &mut self.sobre_acento,
            "trabajando" => &mut self.trabajando,
            "bloqueado" => &mut self.bloqueado,
            "hecho" => &mut self.hecho,
            "fallido" => &mut self.fallido,
            "libre" => &mut self.libre,
            _ => return None,
        })
    }
    pub fn campo(&self, clave: &str) -> Option<Rgb> {
        let mut c = *self;
        c.campo_mut(clave).map(|r| *r)
    }
}

/// Colores del terminal: texto, fondo, cursor y paleta ANSI 0-15 (los índices 16-255 son los xterm estándar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColoresTerminal {
    pub fondo: Rgb,
    pub texto: Rgb,
    pub cursor: Rgb,
    pub ansi: [Rgb; 16],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tema {
    /// Identificador estable: lo que se guarda en `ajustes.toml` (`tema.nombre`).
    pub id: String,
    /// Nombre para mostrar.
    pub nombre: String,
    /// Tema claro: elige la variante oscura de los acentos.
    pub claro: bool,
    pub colores: Colores,
    pub terminal: ColoresTerminal,
}

/// Acento elegible: la variante `para_oscuro` se usa en temas oscuros y `para_claro` en temas claros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Acento {
    pub id: &'static str,
    pub nombre: &'static str,
    pub para_oscuro: Rgb,
    pub para_claro: Rgb,
}

pub const ACENTOS: [Acento; 5] = [
    Acento { id: "miel", nombre: "Miel", para_oscuro: Rgb::hex(0xf0c77e), para_claro: Rgb::hex(0x7d520f) },
    Acento { id: "azul", nombre: "Azul", para_oscuro: Rgb::hex(0x8ab4f8), para_claro: Rgb::hex(0x1f5bb8) },
    Acento { id: "salvia", nombre: "Salvia", para_oscuro: Rgb::hex(0xa8cf9a), para_claro: Rgb::hex(0x3b6a2d) },
    Acento { id: "coral", nombre: "Coral", para_oscuro: Rgb::hex(0xf2a48c), para_claro: Rgb::hex(0xa13d27) },
    Acento { id: "lavanda", nombre: "Lavanda", para_oscuro: Rgb::hex(0xbcaeff), para_claro: Rgb::hex(0x5a43b5) },
];

pub fn acento(id: &str) -> Option<&'static Acento> {
    ACENTOS.iter().find(|a| a.id == id)
}

/// El color de texto que mejor se lee sobre `fondo`, entre un casi negro y un casi blanco.
pub fn texto_sobre(fondo: Rgb) -> Rgb {
    let (oscuro, claro) = (Rgb::hex(0x17130e), Rgb::hex(0xfffaf2));
    if contraste(oscuro, fondo) >= contraste(claro, fondo) { oscuro } else { claro }
}

impl Tema {
    /// El mismo tema con otro acento: un id de `ACENTOS` o un `"#rrggbb"`. `None` si no se reconoce.
    /// Ajusta `sobre_acento` y el cursor del terminal.
    pub fn con_acento(&self, acento_o_hex: &str) -> Option<Tema> {
        let color = match acento(acento_o_hex) {
            Some(a) => if self.claro { a.para_claro } else { a.para_oscuro },
            None => Rgb::desde_texto(acento_o_hex)?,
        };
        let mut t = self.clone();
        t.colores.acento = color;
        t.colores.sobre_acento = texto_sobre(color);
        t.terminal.cursor = color;
        Some(t)
    }

    /// Pares que no llegan al contraste mínimo, como `(qué, relación)`. Vacío = el tema cumple.
    ///
    /// Texto (≥ 4,5): `texto` y `apagado` sobre `fondo`, `marco`, `lateral`, `superficie`, `elevada` y `seleccion`;
    /// `sobre_acento` sobre `acento`; texto del terminal y ANSI 7 y 15 sobre el fondo del terminal.
    /// Gráfico (≥ 3): el acento y los cinco estados sobre `superficie` y `lateral`.
    pub fn fallos_contraste(&self) -> Vec<(String, f64)> {
        let c = &self.colores;
        let mut fallos = Vec::new();
        let mut exigir = |que: String, a: Rgb, b: Rgb, min: f64| {
            let r = contraste(a, b);
            if r + 1e-9 < min {
                fallos.push((que, (r * 100.0).round() / 100.0));
            }
        };
        let fondos = [("fondo", c.fondo), ("marco", c.marco), ("lateral", c.lateral), ("superficie", c.superficie), ("elevada", c.elevada), ("seleccion", c.seleccion)];
        for (nt, t) in [("texto", c.texto), ("apagado", c.apagado)] {
            for (nf, f) in fondos {
                exigir(format!("{nt}/{nf}"), t, f, CONTRASTE_TEXTO);
            }
        }
        exigir("sobre_acento/acento".into(), c.sobre_acento, c.acento, CONTRASTE_TEXTO);
        let tm = &self.terminal;
        exigir("terminal.texto/terminal.fondo".into(), tm.texto, tm.fondo, CONTRASTE_TEXTO);
        for i in [7usize, 15] {
            exigir(format!("terminal.ansi[{i}]/terminal.fondo"), tm.ansi[i], tm.fondo, CONTRASTE_TEXTO);
        }
        exigir("terminal.cursor/terminal.fondo".into(), tm.cursor, tm.fondo, CONTRASTE_GRAFICO);
        for (ng, g) in [("acento", c.acento), ("trabajando", c.trabajando), ("bloqueado", c.bloqueado), ("hecho", c.hecho), ("fallido", c.fallido), ("libre", c.libre)] {
            for (nf, f) in [("superficie", c.superficie), ("lateral", c.lateral)] {
                exigir(format!("{ng}/{nf}"), g, f, CONTRASTE_GRAFICO);
            }
        }
        fallos
    }

    pub fn cumple_contraste(&self) -> bool {
        self.fallos_contraste().is_empty()
    }
}

/// Id del tema por defecto.
pub const POR_DEFECTO: &str = "calido-ambar";

const fn h(v: u32) -> Rgb {
    Rgb::hex(v)
}

/// Cálido ámbar: el tema por defecto de galgo, con la paleta de la maqueta Calma (`docs/maquetas/calma-2026-12.html`,
/// `:root`). Estados y ANSI del terminal de `theme.rs` y `term.rs`.
fn calido_ambar() -> Tema {
    Tema {
        id: "calido-ambar".into(),
        nombre: "Cálido ámbar".into(),
        claro: false,
        colores: Colores {
            fondo: h(0x191714),
            marco: h(0x201d19),
            lateral: h(0x201d19),
            superficie: h(0x26221d),
            elevada: h(0x2e2923),
            seleccion: h(0x2e2923),
            borde: h(0x3a342c),
            control: h(0x998b79),
            texto: h(0xf4ecdf),
            apagado: h(0x9a9080),
            acento: h(0xf0c77e),
            sobre_acento: h(0x2a2116),
            trabajando: h(0xb5d5cf),
            bloqueado: h(0xe0a94c),
            hecho: h(0x90bf80),
            fallido: h(0xe6a29d),
            libre: h(0xc4c7b5),
        },
        terminal: ColoresTerminal {
            fondo: h(0x191714),
            texto: h(0xe6dccb),
            cursor: h(0xf0c77e),
            ansi: [
                h(0x2b2620), h(0xc4786a), h(0x9aaa6a), h(0xc9a56f), h(0x7f9bb0), h(0xb08aa6), h(0x86aaa0), h(0xd8cfbd),
                h(0x5f574c), h(0xd89a8c), h(0xb8c48a), h(0xe0bc86), h(0x9fb6c8), h(0xc9aabf), h(0x9cc4b8), h(0xf2ebdc),
            ],
        },
    }
}

/// Grafito: grises neutros sin dominante de color, acento azul.
fn grafito() -> Tema {
    Tema {
        id: "grafito".into(),
        nombre: "Grafito".into(),
        claro: false,
        colores: Colores {
            fondo: h(0x141516),
            marco: h(0x1b1c1e),
            lateral: h(0x222326),
            superficie: h(0x26272a),
            elevada: h(0x2d2f33),
            seleccion: h(0x383a3f),
            borde: h(0x4a4d53),
            control: h(0x8c9097),
            texto: h(0xe8e9eb),
            apagado: h(0xb6b9bf),
            acento: h(0x8ab4f8),
            sobre_acento: h(0x0f1a2b),
            trabajando: h(0x8fc7d1),
            bloqueado: h(0xe5b45c),
            hecho: h(0x8fc98a),
            fallido: h(0xf0a29b),
            libre: h(0xa9adb3),
        },
        terminal: ColoresTerminal {
            fondo: h(0x1e1f22),
            texto: h(0xdfe1e5),
            cursor: h(0x8ab4f8),
            ansi: [
                h(0x2a2c30), h(0xe0787a), h(0x9cc98a), h(0xe2c27a), h(0x7aa7e6), h(0xc49ae0), h(0x7cc4c9), h(0xc9ccd1),
                h(0x5c6068), h(0xf0989a), h(0xb6dca6), h(0xf0d69a), h(0x9cc0f2), h(0xd8b8f0), h(0x9edadd), h(0xf2f3f5),
            ],
        },
    }
}

/// Medianoche OLED: negro puro para pantallas OLED, acento lavanda.
fn medianoche() -> Tema {
    Tema {
        id: "medianoche".into(),
        nombre: "Medianoche OLED".into(),
        claro: false,
        colores: Colores {
            fondo: h(0x000000),
            marco: h(0x000000),
            lateral: h(0x0a0a0d),
            superficie: h(0x000000),
            elevada: h(0x121217),
            seleccion: h(0x1e2029),
            borde: h(0x2c2f3a),
            control: h(0x7f8493),
            texto: h(0xe6e8ee),
            apagado: h(0xa8adba),
            acento: h(0xbcaeff),
            sobre_acento: h(0x140e33),
            trabajando: h(0x86c8d6),
            bloqueado: h(0xe9b35a),
            hecho: h(0x86c98a),
            fallido: h(0xf09a96),
            libre: h(0x9da2ad),
        },
        terminal: ColoresTerminal {
            fondo: h(0x000000),
            texto: h(0xe2e4ea),
            cursor: h(0xbcaeff),
            ansi: [
                h(0x1a1b22), h(0xe8737a), h(0x8fd18a), h(0xe9c46a), h(0x7ea8f0), h(0xc39af2), h(0x72cdd6), h(0xc6c9d2),
                h(0x585c6a), h(0xf4959a), h(0xaee3a8), h(0xf4d78e), h(0xa0c0f6), h(0xd8bbf8), h(0x98e0e6), h(0xf4f5f8),
            ],
        },
    }
}

/// Arena claro: tema claro cálido, acento miel oscurecido para que se lea sobre fondos claros.
fn arena() -> Tema {
    Tema {
        id: "arena".into(),
        nombre: "Arena claro".into(),
        claro: true,
        colores: Colores {
            fondo: h(0xe9e0d0),
            marco: h(0xe4dac8),
            lateral: h(0xeee6d8),
            superficie: h(0xf8f3ea),
            elevada: h(0xfffaf2),
            seleccion: h(0xe2d4bb),
            borde: h(0xc6b79e),
            control: h(0x857560),
            texto: h(0x2a241c),
            apagado: h(0x5a5043),
            acento: h(0x7d520f),
            sobre_acento: h(0xfffaf2),
            trabajando: h(0x2c6c70),
            bloqueado: h(0x8a5800),
            hecho: h(0x3b6a2d),
            fallido: h(0xa13d30),
            libre: h(0x6a6557),
        },
        terminal: ColoresTerminal {
            fondo: h(0xf8f3ea),
            texto: h(0x2a241c),
            cursor: h(0x7d520f),
            ansi: [
                h(0x2a241c), h(0xa63d2f), h(0x4f6b22), h(0x8a5c0a), h(0x2c5c8a), h(0x7d3f72), h(0x2a6b66), h(0x4a4237),
                h(0x6b6052), h(0xc0503f), h(0x5f7f2c), h(0xa06d10), h(0x3a70a6), h(0x96508a), h(0x34817a), h(0x2a241c),
            ],
        },
    }
}

/// Los temas que vienen con galgo, el de por defecto primero.
pub fn incluidos() -> Vec<Tema> {
    vec![calido_ambar(), grafito(), medianoche(), arena()]
}

/// El tema por defecto (cálido ámbar).
pub fn por_defecto() -> Tema {
    calido_ambar()
}

/// `~/.galgo/temas`. `None` si no hay `HOME`.
pub fn carpeta_por_defecto() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".galgo").join("temas"))
}

/// Carpeta de temas del usuario: `GALGO_TEMAS` si está (pruebas), si no `~/.galgo/temas`.
pub fn carpeta_del_usuario() -> Option<PathBuf> {
    std::env::var_os("GALGO_TEMAS").map(PathBuf::from).or_else(carpeta_por_defecto)
}

/// Todos los temas disponibles: los incluidos más los del usuario (un tema del usuario con el id de uno incluido
/// no lo reemplaza: se ignora con aviso). Se llama una vez al arrancar, no en cada vista.
pub fn disponibles() -> (Vec<Tema>, Vec<Aviso>) {
    match carpeta_del_usuario() {
        Some(c) => cargar_carpeta(&c),
        None => (incluidos(), Vec::new()),
    }
}

/// Interpreta un archivo de tema. `id` es el nombre del archivo sin `.toml`; `base` resuelve el tema base por id
/// (los temas incluidos se resuelven siempre, aunque `base` no los conozca).
/// Errores de sintaxis: `Err` (el archivo entero se ignora). Valores malos: se heredan del base con un aviso.
pub fn desde_texto(id: &str, texto: &str, ruta: Option<&Path>, base: impl Fn(&str) -> Option<Tema>) -> Result<(Tema, Vec<Aviso>), Aviso> {
    let raiz: toml::Table = texto
        .parse()
        .map_err(|e: toml::de::Error| Aviso::nuevo(ruta, format!("tema ignorado: archivo dañado ({})", e.to_string().lines().next().unwrap_or_default())))?;
    let mut avisos = Vec::new();
    let mut avisar = |m: String| avisos.push(Aviso::nuevo(ruta, m));

    let base_id = match raiz.get("base") {
        None => POR_DEFECTO.to_string(),
        Some(toml::Value::String(s)) => s.trim().to_string(),
        Some(_) => {
            avisar(format!("base debe ser texto; se usa {POR_DEFECTO}"));
            POR_DEFECTO.to_string()
        }
    };
    let mut t = match base(&base_id).or_else(|| incluidos().into_iter().find(|t| t.id == base_id)) {
        Some(t) => t,
        None => {
            avisar(format!("el tema base «{base_id}» no existe; se usa {POR_DEFECTO}"));
            por_defecto()
        }
    };
    t.id = id.to_string();
    t.nombre = match raiz.get("nombre") {
        Some(toml::Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        Some(_) => {
            avisar("nombre debe ser texto no vacío; se usa el del archivo".into());
            id.to_string()
        }
        None => id.to_string(),
    };
    match raiz.get("claro") {
        None => {}
        Some(toml::Value::Boolean(b)) => t.claro = *b,
        Some(_) => avisar("claro debe ser true o false; se hereda del tema base".into()),
    }
    match raiz.get("colores") {
        None => {}
        Some(toml::Value::Table(tabla)) => {
            for (clave, valor) in tabla {
                let Some(campo) = t.colores.campo_mut(clave) else {
                    avisar(format!("colores.{clave} no existe; se ignora"));
                    continue;
                };
                match valor.as_str().and_then(Rgb::desde_texto) {
                    Some(c) => *campo = c,
                    None => avisar(format!("colores.{clave} debe ser \"#rrggbb\"; se hereda del tema base")),
                }
            }
        }
        Some(_) => avisar("[colores] debe ser una sección; se heredan los del tema base".into()),
    }
    match raiz.get("terminal") {
        None => {}
        Some(toml::Value::Table(tabla)) => {
            for (clave, valor) in tabla {
                let campo = match clave.as_str() {
                    "fondo" => &mut t.terminal.fondo,
                    "texto" => &mut t.terminal.texto,
                    "cursor" => &mut t.terminal.cursor,
                    "ansi" => {
                        let lista = valor.as_array().map(|a| a.iter().map(|v| v.as_str().and_then(Rgb::desde_texto)).collect::<Vec<_>>());
                        match lista {
                            Some(l) if l.len() == 16 && l.iter().all(Option::is_some) => {
                                for (i, c) in l.into_iter().enumerate() {
                                    t.terminal.ansi[i] = c.unwrap();
                                }
                            }
                            _ => avisar("terminal.ansi debe ser una lista de 16 \"#rrggbb\"; se hereda del tema base".into()),
                        }
                        continue;
                    }
                    otro => {
                        avisar(format!("terminal.{otro} no existe; se ignora"));
                        continue;
                    }
                };
                match valor.as_str().and_then(Rgb::desde_texto) {
                    Some(c) => *campo = c,
                    None => avisar(format!("terminal.{clave} debe ser \"#rrggbb\"; se hereda del tema base")),
                }
            }
        }
        Some(_) => avisar("[terminal] debe ser una sección; se heredan los del tema base".into()),
    }
    // El acento por nombre se aplica al final: ajusta también sobre_acento y el cursor.
    if let Some(v) = raiz.get("acento") {
        match v.as_str().and_then(|s| t.con_acento(s.trim())) {
            Some(nuevo) => t = nuevo,
            None => avisar("acento debe ser un acento de galgo (miel, azul, salvia, coral, lavanda) o \"#rrggbb\"; se hereda".into()),
        }
    }
    for (que, r) in t.fallos_contraste() {
        avisar(format!("contraste bajo en {que}: {r}:1"));
    }
    Ok((t, avisos))
}

/// Temas incluidos más los de `carpeta/*.toml`, en orden: incluidos primero, luego los del usuario por id.
/// Un archivo roto o con id de un tema incluido se ignora con un aviso; los demás se cargan igual.
/// Un tema del usuario puede tomar como `base` otro tema del usuario ya cargado (por orden alfabético) o uno incluido.
pub fn cargar_carpeta(carpeta: &Path) -> (Vec<Tema>, Vec<Aviso>) {
    let mut temas = incluidos();
    let mut avisos = Vec::new();
    let mut archivos: Vec<PathBuf> = match std::fs::read_dir(carpeta) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml") && p.is_file()).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            avisos.push(Aviso::nuevo(Some(carpeta), format!("no se pudo leer la carpeta de temas ({e})")));
            Vec::new()
        }
    };
    archivos.sort();
    for ruta in archivos {
        let id = ruta.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if temas.iter().any(|t| t.id == id) {
            avisos.push(Aviso::nuevo(Some(&ruta), format!("tema ignorado: «{id}» ya es un tema de galgo; cambia el nombre del archivo")));
            continue;
        }
        let texto = match std::fs::read_to_string(&ruta) {
            Ok(t) => t,
            Err(e) => {
                avisos.push(Aviso::nuevo(Some(&ruta), format!("tema ignorado: no se pudo leer ({e})")));
                continue;
            }
        };
        let ya = temas.clone();
        match desde_texto(&id, &texto, Some(&ruta), |b| ya.iter().find(|t| t.id == b).cloned()) {
            Ok((t, mut a)) => {
                avisos.append(&mut a);
                temas.push(t);
            }
            Err(a) => avisos.push(a),
        }
    }
    (temas, avisos)
}

/// El tema `id` con el acento elegido aplicado; el por defecto si `id` no está en `temas`.
pub fn elegir(temas: &[Tema], id: &str, acento: Option<&str>) -> Tema {
    let t = temas.iter().find(|t| t.id == id).cloned().unwrap_or_else(por_defecto);
    match acento {
        Some(a) => t.con_acento(a).unwrap_or(t),
        None => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carpeta() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("galgo-temas-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn contraste_wcag_de_referencia() {
        assert!((contraste(Rgb::hex(0x000000), Rgb::hex(0xffffff)) - 21.0).abs() < 1e-6);
        assert!((contraste(Rgb::hex(0x777777), Rgb::hex(0xffffff)) - 4.48).abs() < 0.01);
        assert_eq!(contraste(Rgb::hex(0x123456), Rgb::hex(0x123456)), 1.0);
    }

    #[test]
    fn hex_ida_y_vuelta() {
        assert_eq!(Rgb::desde_texto("#F0c77e"), Some(Rgb(0xf0, 0xc7, 0x7e)));
        assert_eq!(Rgb::desde_texto("f0c77e"), Some(Rgb(0xf0, 0xc7, 0x7e)));
        assert_eq!(Rgb(0xf0, 0xc7, 0x7e).a_texto(), "#f0c77e");
        for malo in ["", "#fff", "#gggggg", "#f0c77e00", "#+0c77e", "rojo"] {
            assert_eq!(Rgb::desde_texto(malo), None, "{malo}");
        }
    }

    #[test]
    fn incluidos_cumplen_contraste_wcag() {
        let temas = incluidos();
        assert_eq!(temas.len(), 4);
        for t in &temas {
            let f = t.fallos_contraste();
            assert!(f.is_empty(), "{}: {f:?}", t.id);
        }
    }

    #[test]
    fn todos_los_acentos_cumplen_en_todos_los_temas() {
        for t in incluidos() {
            for a in ACENTOS {
                let c = t.con_acento(a.id).unwrap();
                let f = c.fallos_contraste();
                assert!(f.is_empty(), "{} + {}: {f:?}", t.id, a.id);
            }
        }
    }

    #[test]
    fn por_defecto_es_la_paleta_calma_de_la_maqueta() {
        let t = por_defecto();
        assert_eq!(t.id, POR_DEFECTO);
        assert_eq!(t.colores.marco, Rgb::hex(0x201d19));
        assert_eq!(t.colores.superficie, Rgb::hex(0x26221d));
        assert_eq!(t.colores.acento, Rgb::hex(0xf0c77e));
        // El acento miel en un tema oscuro es exactamente el de la maqueta.
        assert_eq!(t.con_acento("miel").unwrap().colores.acento, t.colores.acento);
    }

    #[test]
    fn ids_unicos_y_un_solo_claro() {
        let temas = incluidos();
        let mut ids: Vec<_> = temas.iter().map(|t| t.id.as_str()).collect();
        ids.dedup();
        assert_eq!(ids.len(), temas.len());
        assert_eq!(temas.iter().filter(|t| t.claro).map(|t| t.id.as_str()).collect::<Vec<_>>(), ["arena"]);
    }

    #[test]
    fn acento_hex_y_desconocido() {
        let t = por_defecto();
        let c = t.con_acento("#3366ff").unwrap();
        assert_eq!(c.colores.acento, Rgb::hex(0x3366ff));
        assert_eq!(c.terminal.cursor, Rgb::hex(0x3366ff));
        assert!(contraste(c.colores.sobre_acento, c.colores.acento) >= CONTRASTE_TEXTO);
        assert!(t.con_acento("fucsia").is_none());
        let claro = arena().con_acento("azul").unwrap();
        assert_eq!(claro.colores.acento, acento("azul").unwrap().para_claro);
    }

    #[test]
    fn archivo_parcial_hereda_del_base() {
        let texto = r##"
            nombre = "Bosque"
            base = "grafito"
            acento = "salvia"
            [colores]
            lateral = "#1d2420"
            [terminal]
            fondo = "#1a1f1c"
        "##;
        let (t, avisos) = desde_texto("bosque", texto, None, |b| incluidos().into_iter().find(|t| t.id == b)).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        let g = grafito();
        assert_eq!(t.id, "bosque");
        assert_eq!(t.nombre, "Bosque");
        assert_eq!(t.colores.lateral, Rgb::hex(0x1d2420));
        assert_eq!(t.colores.texto, g.colores.texto);
        assert_eq!(t.colores.acento, acento("salvia").unwrap().para_oscuro);
        assert_eq!(t.terminal.fondo, Rgb::hex(0x1a1f1c));
        assert_eq!(t.terminal.ansi, g.terminal.ansi);
    }

    #[test]
    fn sin_base_hereda_del_calido_y_valores_malos_avisan() {
        let texto = r##"
            [colores]
            texto = "blanco"
            inventado = "#ffffff"
            [terminal]
            ansi = ["#000000"]
        "##;
        let (t, avisos) = desde_texto("x", texto, None, |_| None).unwrap();
        assert_eq!(t.colores, por_defecto().colores);
        assert_eq!(t.terminal, por_defecto().terminal);
        assert_eq!(t.nombre, "x");
        assert_eq!(avisos.len(), 3, "{avisos:?}");
    }

    #[test]
    fn contraste_bajo_en_tema_del_usuario_avisa_pero_carga() {
        let texto = "[colores]\napagado = \"#3a3630\"\n";
        let (t, avisos) = desde_texto("gris", texto, None, |_| None).unwrap();
        assert_eq!(t.colores.apagado, Rgb::hex(0x3a3630));
        assert!(!avisos.is_empty() && avisos.iter().all(|a| a.mensaje.starts_with("contraste bajo")), "{avisos:?}");
    }

    #[test]
    fn los_temas_del_usuario_se_listan_con_los_incluidos() {
        let d = carpeta();
        std::fs::write(d.join("bueno.toml"), "nombre = \"Bueno\"\nbase = \"arena\"\n").unwrap();
        let (temas, _) = cargar_carpeta(&d);
        assert!(temas.iter().any(|t| t.id == "bueno"), "el tema del usuario aparece en la lista");
        assert!(elegir(&temas, "bueno", None).id == "bueno", "y se puede elegir");
    }

    #[test]
    fn carpeta_con_roto_y_bueno() {
        let d = carpeta();
        std::fs::write(d.join("bueno.toml"), "nombre = \"Bueno\"\nbase = \"arena\"\n").unwrap();
        std::fs::write(d.join("roto.toml"), "[colores\ntexto = ").unwrap();
        std::fs::write(d.join("grafito.toml"), "nombre = \"Impostor\"\n").unwrap();
        std::fs::write(d.join("hijo.toml"), "base = \"bueno\"\n[colores]\nacento = \"#7d520f\"\n").unwrap();
        std::fs::write(d.join("notas.txt"), "no es un tema").unwrap();
        let (temas, avisos) = cargar_carpeta(&d);
        let ids: Vec<_> = temas.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["calido-ambar", "grafito", "medianoche", "arena", "bueno", "hijo"]);
        assert!(temas[4].claro);
        assert_eq!(temas[5].colores.texto, arena().colores.texto);
        assert_eq!(temas.iter().find(|t| t.id == "grafito").unwrap().nombre, "Grafito");
        assert_eq!(avisos.len(), 2, "{avisos:?}");
        assert!(avisos.iter().any(|a| a.archivo.as_deref() == Some(&d.join("roto.toml")) && a.mensaje.contains("dañado")));
        assert!(avisos.iter().any(|a| a.archivo.as_deref() == Some(&d.join("grafito.toml"))));
    }

    #[test]
    fn carpeta_ausente_da_los_incluidos_sin_avisos() {
        let (temas, avisos) = cargar_carpeta(&carpeta().join("no-existe"));
        assert_eq!(temas, incluidos());
        assert!(avisos.is_empty());
    }

    #[test]
    fn elegir_cae_al_defecto_y_aplica_acento() {
        let temas = incluidos();
        assert_eq!(elegir(&temas, "nada", None), por_defecto());
        assert_eq!(elegir(&temas, "medianoche", Some("coral")).colores.acento, acento("coral").unwrap().para_oscuro);
        assert_eq!(elegir(&temas, "medianoche", Some("raro")), medianoche());
    }

    #[test]
    fn ejemplo_de_la_documentacion_carga_sin_avisos() {
        let doc = include_str!("../../../docs/temas.md");
        let inicio = doc.find("```toml\n").expect("docs/temas.md debe traer un ejemplo ```toml") + 8;
        let fin = inicio + doc[inicio..].find("```").unwrap();
        let (t, avisos) = desde_texto("ejemplo", &doc[inicio..fin], None, |b| incluidos().into_iter().find(|t| t.id == b)).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert!(t.cumple_contraste());
    }
}
