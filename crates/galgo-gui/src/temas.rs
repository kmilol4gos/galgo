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
        let color = alejar(color, &[t.colores.superficie, t.colores.lateral, t.colores.seleccion], CONTRASTE_GRAFICO);
        t.colores.acento = color;
        t.colores.sobre_acento = texto_sobre(color);
        t.terminal.cursor = alejar(color, &[t.terminal.fondo], CONTRASTE_TEXTO);
        Some(t)
    }

    /// Pares que no llegan al contraste mínimo, como `(qué, relación)`. Vacío = el tema cumple.
    ///
    /// Texto (≥ 4,5): `texto` y `apagado` sobre `fondo`, `marco`, `lateral`, `superficie`, `elevada` y `seleccion`;
    /// `sobre_acento` sobre `acento`; texto del terminal y ANSI 7 y 15 sobre el fondo del terminal.
    /// Gráfico (≥ 3): el acento y los cinco estados sobre `superficie`, `lateral` y `seleccion`. El cursor sobre el fondo del
    /// terminal pide 4,5: el de bloque tapa una letra que se dibuja con ese fondo.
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
        // El cursor de bloque tapa una letra que se dibuja con el fondo del terminal: contraste de texto.
        exigir("terminal.cursor/terminal.fondo".into(), tm.cursor, tm.fondo, CONTRASTE_TEXTO);
        for (ng, g) in [("acento", c.acento), ("trabajando", c.trabajando), ("bloqueado", c.bloqueado), ("hecho", c.hecho), ("fallido", c.fallido), ("libre", c.libre)] {
            for (nf, f) in [("superficie", c.superficie), ("lateral", c.lateral), ("seleccion", c.seleccion)] {
                exigir(format!("{ng}/{nf}"), g, f, CONTRASTE_GRAFICO);
            }
        }
        fallos
    }

    pub fn cumple_contraste(&self) -> bool {
        self.fallos_contraste().is_empty()
    }

    /// Ajusta lo mínimo los colores que no llegan al contraste del contrato (los mismos pares que `fallos_contraste`):
    /// cada uno se mezcla hacia el blanco o el negro (lo que antes lo resuelva) en pasos del 1 % hasta cumplir. Devuelve
    /// lo que cambió, como `(campo, antes, después)`. Lo usan los temas incluidos (colores oficiales que no llegan) y los
    /// importados.
    pub fn ajustar_contraste(&mut self) -> Vec<(String, Rgb, Rgb)> {
        let mut cambios = Vec::new();
        fn fijar(cambios: &mut Vec<(String, Rgb, Rgb)>, que: &str, color: &mut Rgb, fondos: &[Rgb], min: f64) {
            let nuevo = alejar(*color, fondos, min);
            if nuevo != *color {
                cambios.push((que.to_string(), *color, nuevo));
                *color = nuevo;
            }
        }
        let c = &mut self.colores;
        let fondos = [c.fondo, c.marco, c.lateral, c.superficie, c.elevada, c.seleccion];
        fijar(&mut cambios, "colores.texto", &mut c.texto, &fondos, CONTRASTE_TEXTO);
        fijar(&mut cambios, "colores.apagado", &mut c.apagado, &fondos, CONTRASTE_TEXTO);
        let graficos = [c.superficie, c.lateral, c.seleccion];
        fijar(&mut cambios, "colores.acento", &mut c.acento, &graficos, CONTRASTE_GRAFICO);
        fijar(&mut cambios, "colores.trabajando", &mut c.trabajando, &graficos, CONTRASTE_GRAFICO);
        fijar(&mut cambios, "colores.bloqueado", &mut c.bloqueado, &graficos, CONTRASTE_GRAFICO);
        fijar(&mut cambios, "colores.hecho", &mut c.hecho, &graficos, CONTRASTE_GRAFICO);
        fijar(&mut cambios, "colores.fallido", &mut c.fallido, &graficos, CONTRASTE_GRAFICO);
        fijar(&mut cambios, "colores.libre", &mut c.libre, &graficos, CONTRASTE_GRAFICO);
        if contraste(c.sobre_acento, c.acento) + 1e-9 < CONTRASTE_TEXTO {
            let antes = c.sobre_acento;
            c.sobre_acento = alejar(texto_sobre(c.acento), &[c.acento], CONTRASTE_TEXTO);
            cambios.push(("colores.sobre_acento".into(), antes, c.sobre_acento));
        }
        let t = &mut self.terminal;
        let fondo = [t.fondo];
        fijar(&mut cambios, "terminal.texto", &mut t.texto, &fondo, CONTRASTE_TEXTO);
        fijar(&mut cambios, "terminal.ansi[7]", &mut t.ansi[7], &fondo, CONTRASTE_TEXTO);
        fijar(&mut cambios, "terminal.ansi[15]", &mut t.ansi[15], &fondo, CONTRASTE_TEXTO);
        fijar(&mut cambios, "terminal.cursor", &mut t.cursor, &fondo, CONTRASTE_TEXTO);
        cambios
    }
}

/// Mezcla de dos colores en sRGB: `t = 0` es `a`, `t = 1` es `b`.
pub fn mezclar(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// `color` tal cual si llega a `min` sobre todos los `fondos`; si no, lo menos mezclado hacia el blanco o el negro que
/// llegue (en pasos del 1 %). Si ninguno llega, el extremo con más contraste.
pub fn alejar(color: Rgb, fondos: &[Rgb], min: f64) -> Rgb {
    let cumple = |c: Rgb| fondos.iter().all(|f| contraste(c, *f) + 1e-9 >= min);
    if cumple(color) {
        return color;
    }
    let paso = |destino: Rgb| (1..=100).map(|i| (i, mezclar(color, destino, i as f64 / 100.0))).find(|(_, c)| cumple(*c));
    match (paso(Rgb(255, 255, 255)), paso(Rgb(0, 0, 0))) {
        (Some((a, ca)), Some((b, cb))) => if a <= b { ca } else { cb },
        (Some((_, c)), None) | (None, Some((_, c))) => c,
        (None, None) => {
            let peor = |c: Rgb| fondos.iter().map(|f| contraste(c, *f)).fold(f64::MAX, f64::min);
            if peor(Rgb(255, 255, 255)) >= peor(Rgb(0, 0, 0)) { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) }
        }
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

/// Un tema popular con sus colores oficiales, en el orden de `Colores` (`sobre_acento` se calcula) y la paleta ANSI 0-15.
#[allow(clippy::too_many_arguments)]
fn popular(id: &str, nombre: &str, claro: bool, ui: [u32; 16], terminal: [u32; 3], ansi: [u32; 16]) -> Tema {
    let [fondo, marco, lateral, superficie, elevada, seleccion, borde, control, texto, apagado, acento, trabajando, bloqueado, hecho, fallido, libre] = ui.map(h);
    Tema {
        id: id.into(),
        nombre: nombre.into(),
        claro,
        colores: Colores {
            fondo, marco, lateral, superficie, elevada, seleccion, borde, control, texto, apagado, acento,
            sobre_acento: texto_sobre(acento),
            trabajando, bloqueado, hecho, fallido, libre,
        },
        terminal: ColoresTerminal { fondo: h(terminal[0]), texto: h(terminal[1]), cursor: h(terminal[2]), ansi: ansi.map(h) },
    }
}

/// Temas populares con sus colores OFICIALES, sin ajustar (`incluidos` los ajusta al contraste del contrato; lo que
/// cambia está anotado en `docs/temas.md`). Interfaz: los tonos del tema de VS Code de cada proyecto (o de su paleta y
/// guía de estilo); terminal: su tema de terminal oficial. Orden de `ui`: fondo, marco, lateral, superficie, elevada,
/// seleccion, borde, control, texto, apagado, acento, trabajando, bloqueado, hecho, fallido, libre.
/// Fuentes (diciembre de 2026):
/// - One Dark Pro: extensión `zhuangtongfa.material-theme` 3.20.7, `themes/OneDark-Pro.json` (UI y `terminal.ansi*`).
/// - Dracula: extensión `dracula-theme.theme-dracula` 2.25.1, `theme/dracula.json`.
/// - Tokyo Night: `enkia/tokyo-night-vscode-theme`, `themes/tokyo-night-color-theme.json`.
/// - Catppuccin Mocha y Latte: `catppuccin/palette` (`palette.json`) con la guía de estilo; terminal de
///   `catppuccin/ghostty`.
/// - Nord: `nordtheme/visual-studio-code`, `themes/nord-color-theme.json`.
/// - Gruvbox Dark: `morhetz/gruvbox`, `colors/gruvbox.vim` (paleta); terminal de `morhetz/gruvbox-contrib`
///   (`xresources/gruvbox-dark.xresources`).
/// - Solarized Dark y Light: `altercation/solarized` (README: los 16 colores y su asignación ANSI).
/// - GitHub Dark: extensión `GitHub.github-vscode-theme` 6.6.1, `themes/dark-default.json` (GitHub Dark Default).
/// - Rosé Pine: `rose-pine/vscode` (`themes/rose-pine-color-theme.json`); terminal de `rose-pine/ghostty`.
/// Colores con transparencia (selecciones de VS Code) van ya compuestos sobre su fondo.
pub fn populares_oficiales() -> Vec<Tema> {
    vec![
        popular(
            "one-dark-pro", "One Dark Pro", false,
            [0x21252b, 0x21252b, 0x21252b, 0x282c34, 0x21252b, 0x2c313a, 0x3e4452, 0x9da5b4, 0xabb2bf, 0x9da5b4, 0x61afef, 0x4cd1e0, 0xf0a45d, 0xa5e075, 0xff616e, 0x9da5b4],
            [0x282c34, 0xabb2bf, 0x528bff],
            [0x3f4451, 0xe05561, 0x8cc265, 0xd18f52, 0x4aa5f0, 0xc162de, 0x42b3c2, 0xd7dae0, 0x4f5666, 0xff616e, 0xa5e075, 0xf0a45d, 0x4dc4ff, 0xde73ff, 0x4cd1e0, 0xe6e6e6],
        ),
        popular(
            "dracula", "Dracula", false,
            [0x191a21, 0x21222c, 0x21222c, 0x282a36, 0x343746, 0x44475a, 0x44475a, 0x6272a4, 0xf8f8f2, 0x6272a4, 0xbd93f9, 0x8be9fd, 0xf1fa8c, 0x50fa7b, 0xff5555, 0x6272a4],
            [0x282a36, 0xf8f8f2, 0xf8f8f2],
            [0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2, 0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff],
        ),
        popular(
            "tokyo-night", "Tokyo Night", false,
            [0x16161e, 0x16161e, 0x16161e, 0x1a1b26, 0x16161e, 0x202330, 0x101014, 0x787c99, 0xa9b1d6, 0x787c99, 0x7aa2f7, 0x7dcfff, 0xe0af68, 0x73daca, 0xf7768e, 0x787c99],
            [0x16161e, 0x787c99, 0xc0caf5],
            [0x363b54, 0xf7768e, 0x73daca, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0x787c99, 0x363b54, 0xf7768e, 0x73daca, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xacb0d0],
        ),
        popular(
            "catppuccin-mocha", "Catppuccin Mocha", false,
            [0x11111b, 0x181825, 0x181825, 0x1e1e2e, 0x313244, 0x45475a, 0x313244, 0x9399b2, 0xcdd6f4, 0xa6adc8, 0xcba6f7, 0x89dceb, 0xf9e2af, 0xa6e3a1, 0xf38ba8, 0x9399b2],
            [0x1e1e2e, 0xcdd6f4, 0xf5e0dc],
            [0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8, 0x585b70, 0xf37799, 0x89d88b, 0xebd391, 0x74a8fc, 0xf2aede, 0x6bd7ca, 0xbac2de],
        ),
        popular(
            "nord", "Nord", false,
            [0x2e3440, 0x2e3440, 0x2e3440, 0x2e3440, 0x3b4252, 0x434c5e, 0x3b4252, 0x81a1c1, 0xd8dee9, 0xc7cdd8, 0x88c0d0, 0x8fbcbb, 0xebcb8b, 0xa3be8c, 0xbf616a, 0xc7cdd8],
            [0x2e3440, 0xd8dee9, 0xd8dee9],
            [0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0, 0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4],
        ),
        popular(
            "gruvbox-dark", "Gruvbox Dark", false,
            [0x1d2021, 0x1d2021, 0x282828, 0x282828, 0x3c3836, 0x504945, 0x3c3836, 0x928374, 0xebdbb2, 0xa89984, 0xfe8019, 0x8ec07c, 0xfabd2f, 0xb8bb26, 0xfb4934, 0x928374],
            [0x282828, 0xebdbb2, 0xebdbb2],
            [0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984, 0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2],
        ),
        popular(
            "solarized-dark", "Solarized Dark", false,
            [0x002b36, 0x002b36, 0x073642, 0x002b36, 0x073642, 0x073642, 0x586e75, 0x586e75, 0x93a1a1, 0x839496, 0x268bd2, 0x2aa198, 0xb58900, 0x859900, 0xdc322f, 0x839496],
            [0x002b36, 0x839496, 0x93a1a1],
            [0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5, 0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3],
        ),
        popular(
            "github-dark", "GitHub Dark", false,
            [0x010409, 0x0d1117, 0x010409, 0x0d1117, 0x010409, 0x1a1e24, 0x3d444d, 0x9198a1, 0xf0f6fc, 0x9198a1, 0x4493f8, 0x56d4dd, 0xe3b341, 0x56d364, 0xff7b72, 0x9198a1],
            [0x0d1117, 0xf0f6fc, 0x4493f8],
            [0x656c76, 0xff7b72, 0x3fb950, 0xd29922, 0x58a6ff, 0xbe8fff, 0x39c5cf, 0xd1d7e0, 0x9198a1, 0xffa198, 0x56d364, 0xe3b341, 0x79c0ff, 0xd2a8ff, 0x56d4dd, 0xf0f6fc],
        ),
        popular(
            "rose-pine", "Rosé Pine", false,
            [0x191724, 0x191724, 0x191724, 0x191724, 0x1f1d2e, 0x403d52, 0x26233a, 0x908caa, 0xe0def4, 0x908caa, 0xebbcba, 0x9ccfd8, 0xf6c177, 0x31748f, 0xeb6f92, 0x908caa],
            [0x191724, 0xe0def4, 0xe0def4],
            [0x26233a, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4, 0x6e6a86, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4],
        ),
        popular(
            "catppuccin-latte", "Catppuccin Latte", true,
            [0xdce0e8, 0xe6e9ef, 0xe6e9ef, 0xeff1f5, 0xeff1f5, 0xccd0da, 0xbcc0cc, 0x7c7f93, 0x4c4f69, 0x6c6f85, 0x8839ef, 0x209fb5, 0xdf8e1d, 0x40a02b, 0xd20f39, 0x7c7f93],
            [0xeff1f5, 0x4c4f69, 0xdc8a78],
            [0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be, 0x6c6f85, 0xde293e, 0x49af3d, 0xeea02d, 0x456eff, 0xfe85d8, 0x2d9fa8, 0xbcc0cc],
        ),
        popular(
            "solarized-light", "Solarized Light", true,
            [0xeee8d5, 0xeee8d5, 0xfdf6e3, 0xfdf6e3, 0xfdf6e3, 0xeee8d5, 0x93a1a1, 0x93a1a1, 0x586e75, 0x657b83, 0x268bd2, 0x2aa198, 0xb58900, 0x859900, 0xdc322f, 0x657b83],
            [0xfdf6e3, 0x657b83, 0x586e75],
            [0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5, 0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3],
        ),
    ]
}

/// Los temas que vienen con galgo: los cuatro de galgo (el de por defecto primero) y los populares, ajustados al
/// contraste del contrato.
pub fn incluidos() -> Vec<Tema> {
    let mut temas = vec![calido_ambar(), grafito(), medianoche(), arena()];
    temas.extend(populares_oficiales().into_iter().map(|mut t| {
        t.ajustar_contraste();
        t
    }));
    temas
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
/// lo sustituye, con un aviso). Se llama al arrancar y al abrir Ajustes > Temas, no en cada vista.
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
/// Un archivo roto se ignora con un aviso; los demás se cargan igual. Un tema del usuario con el id de uno incluido lo
/// sustituye en su sitio (con un aviso): quien ya tenía, p. ej., `dracula.toml` antes de que Dracula viniera de serie
/// sigue viendo el suyo, y su `base = "dracula"` resuelve al incluido.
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
            avisos.push(Aviso::nuevo(
                Some(&ruta),
                format!("tu tema «{id}» sustituye al incluido del mismo nombre; renombra el archivo para tener los dos"),
            ));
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
                match temas.iter_mut().find(|x| x.id == t.id) {
                    Some(incluido) => *incluido = t,
                    None => temas.push(t),
                }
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
        assert_eq!(temas.len(), 15);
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
        assert_eq!(temas.iter().filter(|t| t.claro).map(|t| t.id.as_str()).collect::<Vec<_>>(), ["arena", "catppuccin-latte", "solarized-light"]);
        assert_eq!(&ids[..4], ["calido-ambar", "grafito", "medianoche", "arena"], "los de galgo siguen primero");
    }

    #[test]
    fn acento_hex_y_desconocido() {
        let t = por_defecto();
        let c = t.con_acento("#3366ff").unwrap();
        assert_eq!(c.colores.acento, Rgb::hex(0x3366ff));
        // El cursor toma el acento, aclarado lo justo para que la letra que tapa se lea (4,5:1 sobre el terminal).
        assert!(contraste(c.terminal.cursor, c.terminal.fondo) >= CONTRASTE_TEXTO);
        assert_eq!(c.terminal.cursor, alejar(Rgb::hex(0x3366ff), &[t.terminal.fondo], CONTRASTE_TEXTO));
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
        std::fs::write(d.join("grafito.toml"), "nombre = \"Mi grafito\"\nbase = \"grafito\"\n[colores]\nlateral = \"#202125\"\n").unwrap();
        std::fs::write(d.join("hijo.toml"), "base = \"bueno\"\n[colores]\nacento = \"#7d520f\"\n").unwrap();
        std::fs::write(d.join("notas.txt"), "no es un tema").unwrap();
        let (temas, avisos) = cargar_carpeta(&d);
        let ids: Vec<_> = temas.iter().map(|t| t.id.as_str()).collect();
        let n = incluidos().len();
        assert_eq!(ids.len(), n + 2);
        assert_eq!(&ids[n..], ["bueno", "hijo"]);
        assert!(temas[n].claro);
        assert_eq!(temas[n + 1].colores.texto, arena().colores.texto);
        // El grafito.toml del usuario sustituye al incluido en su sitio, sin perderse; su base resuelve al incluido.
        let g = temas.iter().find(|t| t.id == "grafito").unwrap();
        assert_eq!((g.nombre.as_str(), g.colores.lateral, g.colores.texto), ("Mi grafito", Rgb::hex(0x202125), grafito().colores.texto));
        assert_eq!(ids[1], "grafito");
        assert_eq!(avisos.len(), 2, "{avisos:?}");
        assert!(avisos.iter().any(|a| a.archivo.as_deref() == Some(&d.join("roto.toml")) && a.mensaje.contains("dañado")));
        assert!(avisos.iter().any(|a| a.archivo.as_deref() == Some(&d.join("grafito.toml")) && a.mensaje.contains("sustituye")));
    }

    /// Quien ya tenía un `dracula.toml` propio antes de que Dracula viniera de serie no pierde su tema: sigue siendo el
    /// que se elige con `nombre = "dracula"`.
    #[test]
    fn un_tema_del_usuario_con_el_id_de_uno_nuevo_no_se_pierde() {
        let d = carpeta();
        std::fs::write(d.join("dracula.toml"), "nombre = \"Mi Dracula\"\n[colores]\nacento = \"#ff79c6\"\n").unwrap();
        let (temas, avisos) = cargar_carpeta(&d);
        assert_eq!(temas.iter().filter(|t| t.id == "dracula").count(), 1);
        let t = elegir(&temas, "dracula", None);
        assert_eq!((t.nombre.as_str(), t.colores.acento), ("Mi Dracula", Rgb::hex(0xff79c6)));
        assert_eq!(avisos.len(), 1, "{avisos:?}");
    }

    #[test]
    fn alejar_es_minimo_y_cumple() {
        let fondo = Rgb::hex(0x282a36);
        let c = alejar(Rgb::hex(0x6272a4), &[fondo], CONTRASTE_TEXTO);
        assert!(contraste(c, fondo) >= CONTRASTE_TEXTO);
        // Un paso menos ya no llega: es el mínimo.
        let antes = (1..=100).map(|i| mezclar(Rgb::hex(0x6272a4), Rgb(255, 255, 255), i as f64 / 100.0)).position(|x| x == c).unwrap();
        if antes > 0 {
            let previo = mezclar(Rgb::hex(0x6272a4), Rgb(255, 255, 255), antes as f64 / 100.0);
            assert!(contraste(previo, fondo) < CONTRASTE_TEXTO);
        }
        assert_eq!(alejar(Rgb::hex(0xf8f8f2), &[fondo], CONTRASTE_TEXTO), Rgb::hex(0xf8f8f2), "lo que ya cumple no cambia");
    }

    /// Los temas que escribe `galgo tema importar` (salidas de referencia de sus tests) cargan sin un solo aviso: la
    /// derivación de la CLI y el contrato de la GUI dicen lo mismo.
    #[test]
    fn los_temas_importados_por_la_cli_cargan_sin_avisos() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../galgo-cli/tests/temas");
        let mut n = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let ruta = e.unwrap().path();
            let Some(nombre) = ruta.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".esperado.toml")) else { continue };
            let texto = std::fs::read_to_string(&ruta).unwrap();
            let (t, avisos) = desde_texto(nombre, &texto, Some(&ruta), |_| None).unwrap();
            assert!(avisos.is_empty(), "{nombre}: {avisos:?}");
            assert!(t.cumple_contraste());
            n += 1;
        }
        assert!(n >= 4, "faltan salidas de referencia en {}", dir.display());
    }

    #[test]
    fn la_cli_conoce_los_ids_de_los_incluidos() {
        let ids: Vec<String> = incluidos().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, galgo_proto::TEMAS_INCLUIDOS.map(String::from));
    }

    /// Cada color oficial que galgo ajusta al contraste está anotado en docs/temas.md con su valor antes y después.
    #[test]
    fn los_ajustes_de_los_populares_estan_documentados() {
        let doc = include_str!("../../../docs/temas.md");
        let mut faltan = Vec::new();
        for mut t in populares_oficiales() {
            for (campo, antes, despues) in t.ajustar_contraste() {
                let linea = format!("| `{}` | `{campo}` | `{}` | `{}` |", t.id, antes.a_texto(), despues.a_texto());
                if !doc.contains(&linea) {
                    faltan.push(linea);
                }
            }
        }
        assert!(faltan.is_empty(), "faltan en docs/temas.md:\n{}", faltan.join("\n"));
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
