//! Tema visual de la GUI: colores, espaciados y estilos en un solo módulo.
//!
//! Reglas: un único color de acento (`acento()`), solo para foco, selección y la acción principal. Lo demás son grises
//! sobrios y los colores de estado (un punto por agente). Filas planas: fondo transparente, con un tono sutil al pasar
//! el puntero o al estar seleccionadas. Bordes finos y esquinas poco redondeadas.

use galgo_proto::Status;
use iced::theme::Palette;
use iced::widget::{button, container};
use iced::{Background, Border, Color, Element, Shadow, Theme};

/// Paleta activa: los colores de la interfaz y del terminal, leídos de `temas.rs`. Vive en el estado por hilo (la app
/// entera corre en el hilo principal), igual que el marco. Cambiar de tema reemplaza la paleta y sube la generación:
/// las cachés que dependen de color la comparan y se rehacen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paleta {
    pub fondo: Color,
    pub marco: Color,
    pub lateral: Color,
    pub superficie: Color,
    pub elevada: Color,
    pub seleccion: Color,
    pub borde: Color,
    pub texto: Color,
    pub apagado: Color,
    pub acento: Color,
    pub sobre_acento: Color,
    pub trabajando: Color,
    pub bloqueado: Color,
    pub hecho: Color,
    pub fallido: Color,
    pub libre: Color,
    pub term_fg: Color,
    pub term_bg: Color,
    pub term_cursor: Color,
    pub ansi: [Color; 16],
    /// Selección del terminal y coincidencias de ⌘F: el fondo teñido de acento o de amarillo, lo justo para que el texto
    /// del terminal siga leyéndose (ver `tinte_legible`).
    pub seleccion_terminal: Color,
    pub coincidencia: Color,
}

/// `bg` teñido con `tinte` hasta `max` (0-1), menos si hace falta para que `texto` llegue a 4,5:1 encima (en pasos de
/// 0,05). Con acentos claros (One Dark Pro, Nord…) la mezcla completa dejaría el texto ilegible.
fn tinte_legible(bg: crate::temas::Rgb, tinte: crate::temas::Rgb, max: f64, texto: crate::temas::Rgb) -> Color {
    use crate::temas::{contraste, mezclar, CONTRASTE_TEXTO};
    let mut t = max;
    loop {
        let m = mezclar(bg, tinte, t);
        if contraste(texto, m) >= CONTRASTE_TEXTO || t <= 0.0 {
            return c_rgb(m);
        }
        t = (t - 0.05).max(0.0);
    }
}

fn c8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

fn c_rgb(c: crate::temas::Rgb) -> Color {
    c8(c.0, c.1, c.2)
}

impl Paleta {
    /// La paleta de un tema ya resuelto (con su acento aplicado).
    pub fn de_tema(t: &crate::temas::Tema) -> Paleta {
        let k = &t.colores;
        let term = &t.terminal;
        Paleta {
            fondo: c_rgb(k.fondo),
            marco: c_rgb(k.marco),
            lateral: c_rgb(k.lateral),
            superficie: c_rgb(k.superficie),
            elevada: c_rgb(k.elevada),
            seleccion: c_rgb(k.seleccion),
            borde: c_rgb(k.borde),
            texto: c_rgb(k.texto),
            apagado: c_rgb(k.apagado),
            acento: c_rgb(k.acento),
            sobre_acento: c_rgb(k.sobre_acento),
            trabajando: c_rgb(k.trabajando),
            bloqueado: c_rgb(k.bloqueado),
            hecho: c_rgb(k.hecho),
            fallido: c_rgb(k.fallido),
            libre: c_rgb(k.libre),
            term_fg: c_rgb(term.texto),
            term_bg: c_rgb(term.fondo),
            term_cursor: c_rgb(term.cursor),
            ansi: std::array::from_fn(|i| c_rgb(term.ansi[i])),
            seleccion_terminal: tinte_legible(term.fondo, k.acento, 0.35, term.texto),
            coincidencia: tinte_legible(term.fondo, term.ansi[3], 0.40, term.texto),
        }
    }
}

thread_local! {
    static PALETA: std::cell::Cell<Paleta> = std::cell::Cell::new(Paleta::de_tema(&crate::temas::por_defecto()));
    static GENERACION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Fija la paleta activa. Si cambia, sube la generación (las cachés de color la comparan).
pub fn aplicar(p: Paleta) {
    if PALETA.with(|c| c.get()) != p {
        PALETA.with(|c| c.set(p));
        GENERACION.with(|g| g.set(g.get() + 1));
    }
}

/// La paleta activa.
pub fn paleta() -> Paleta {
    PALETA.with(|c| c.get())
}

/// Generación de la paleta: cambia cada vez que cambia el tema o un color. Se mete en la clave de las cachés.
pub fn generacion() -> u64 {
    GENERACION.with(|g| g.get())
}

fn mezcla(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1.0 }
}

pub fn fondo() -> Color { paleta().fondo }
pub fn marco() -> Color { paleta().marco }
pub fn lateral() -> Color { paleta().lateral }
pub fn superficie() -> Color { paleta().superficie }
pub fn elevada() -> Color { paleta().elevada }
pub fn seleccion() -> Color { paleta().seleccion }
/// Texto sobre el acento (el botón primario y el relleno del acento).
pub fn sobre_acento() -> Color { paleta().sobre_acento }
/// Selección del terminal: el acento mezclado con el fondo del terminal (legible en claro y en oscuro).
pub fn seleccion_terminal() -> Color { paleta().seleccion_terminal }
/// Coincidencias de la búsqueda (⌘F): el amarillo de la paleta ANSI sobre el fondo del terminal.
pub fn coincidencia() -> Color { paleta().coincidencia }
/// La coincidencia actual: el acento, con su texto en `sobre_acento` (como en el resto de la interfaz).
pub fn coincidencia_actual() -> Color { paleta().acento }
/// Color de marca de cada programa de agente (la insignia). Fijos: son la marca, no el tema.
pub const MARCA_CLAUDE: Color = Color { r: 0.85, g: 0.47, b: 0.34, a: 1.0 };
pub const MARCA_PI: Color = Color { r: 0.62, g: 0.55, b: 0.85, a: 1.0 };
pub const MARCA_OPENCODE: Color = Color { r: 0.42, g: 0.70, b: 0.65, a: 1.0 };
/// Letra dentro de la insignia de marca (oscura sobre las marcas claras).
pub const SOBRE_MARCA: Color = Color { r: 0.12, g: 0.10, b: 0.09, a: 1.0 };
/// Fila o botón al pasar el puntero: a medio camino entre la barra y la selección.
pub fn hover() -> Color { mezcla(paleta().lateral, paleta().seleccion, 0.5) }
pub fn borde() -> Color { paleta().borde }
/// Línea fina de separación dentro de los menús: el `--borde-suave` de la maqueta Calma (#2c2822).
pub fn borde_suave() -> Color { Color::from_rgb8(0x2c, 0x28, 0x22) }
pub fn texto() -> Color { paleta().texto }
/// Texto de las filas no seleccionadas y de tercer nivel: el mismo tono apagado (cumple 4,5:1).
pub fn texto_suave() -> Color { paleta().apagado }
pub fn apagado() -> Color { paleta().apagado }
pub fn acento() -> Color { paleta().acento }
/// Relleno del cursor de bloque: el acento sólido. El carácter que tapa se dibuja en el color de fondo (ver `main.rs`).
/// Cursor del terminal: el del tema (en los de galgo, y al elegir acento, es el acento).
pub fn cursor() -> Color { paleta().term_cursor }
/// Cursor de un panel sin foco: más tenue.
pub fn cursor_inactivo() -> Color { Color { a: 0.22, ..paleta().term_cursor } }
pub fn trabajando() -> Color { paleta().trabajando }
pub fn bloqueado() -> Color { paleta().bloqueado }
pub fn hecho() -> Color { paleta().hecho }
pub fn fallido() -> Color { paleta().fallido }
pub fn libre() -> Color { paleta().libre }

/// Velo bajo una capa flotante (no depende del tema).
pub const SCRIM: Color = Color { r: 10.0 / 255.0, g: 9.0 / 255.0, b: 8.0 / 255.0, a: 0.55 };

/// Fuente de la interfaz: proporcional, como el chrome de Rex. El monoespacio queda para el terminal y los datos
/// técnicos (ramas, rutas), con `MONO`.
/// Fuente de interfaz del sistema (SF Pro en macOS); cae a la genérica si no está instalada.
pub const UI_FONT: iced::Font = iced::Font::with_name("SF Pro Text");
pub const MONO: iced::Font = iced::Font::MONOSPACE;

/// Esquina de botones, filas y paneles.
pub const RADIUS: f32 = 8.0;
/// Grosor de los bordes finos (divisores de splits, foco).
pub const LINE: f32 = 1.0;
/// Tamaños de letra: título, cuerpo y texto secundario.
pub const TITLE_SIZE: f32 = 16.0;
pub const BODY_SIZE: f32 = 13.0;
pub const SMALL_SIZE: f32 = 11.0;

/// El tema de iced con la paleta de galgo: el acento es el primario (barras de progreso, desplazamiento).
pub fn app() -> Theme {
    Theme::custom(
        "galgo".into(),
        Palette { background: fondo(), text: texto(), primary: acento(), success: hecho(), danger: fallido() },
    )
}

/// Color del punto de estado de un agente: working, blocked, done, failed o idle.
pub fn status_color(status: Status) -> Color {
    match status {
        Status::Working => trabajando(),
        Status::Blocked => bloqueado(),
        Status::Done => hecho(),
        Status::Failed | Status::Exited => fallido(),
        Status::Idle => libre(),
    }
}

/// Botón plano y secundario: sin fondo, con un tono al pasar el puntero.
pub fn btn<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> button::Button<'a, M> {
    button(content).style(flat)
}

/// Botón secundario: superficie con borde fino; la acción que no es la principal de la pantalla.
pub fn btn_secondary<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> button::Button<'a, M> {
    button(content).style(secondary)
}

pub fn secondary(_: &Theme, status: button::Status) -> button::Style {
    let encima = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if encima { hover() } else { lateral() })),
        text_color: texto(),
        border: Border { color: borde(), width: LINE, radius: RADIUS.into() },
        shadow: Shadow::default(),
    }
}

/// Botón primario (la acción principal de una pantalla): el único con el acento de fondo.
pub fn btn_primary<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> button::Button<'a, M> {
    button(content).style(primary)
}

pub fn flat(_: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Some(Background::Color(hover())),
        _ => None,
    };
    button::Style {
        background,
        text_color: texto(),
        border: Border { color: borde(), width: 0.0, radius: RADIUS.into() },
        shadow: Shadow::default(),
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Disabled => seleccion(),
        _ => acento(),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: texto(),
        border: Border { color: acento(), width: 0.0, radius: RADIUS.into() },
        shadow: Shadow::default(),
    }
}

/// Fila de la barra lateral o de la paleta: plana; seleccionada, con el tono de selección.
pub fn row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let encima = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if selected {
            Some(Background::Color(seleccion()))
        } else if encima {
            Some(Background::Color(hover()))
        } else {
            None
        };
        button::Style {
            background,
            text_color: texto(),
            border: Border { color: borde(), width: 0.0, radius: RADIUS.into() },
            shadow: Shadow::default(),
        }
    }
}

/// Fondo sólido de un contenedor (barra lateral, cabecera, ventana).
pub fn surface(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(color.into()), text_color: Some(texto()), ..Default::default() }
}

/// Radio de las tarjetas flotantes (barra izquierda y terminal).
pub const RADIUS_CARD: f32 = 14.0;
/// Fondo de una tarjeta redondeada, sin borde: el tono la separa del marco.
pub fn card(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        text_color: Some(texto()),
        border: Border { radius: RADIUS_CARD.into(), ..Default::default() },
        ..Default::default()
    }
}
/// Radio del panel del terminal y de las píldoras de pestaña.
pub const RADIUS_PANEL: f32 = 12.0;
/// Esquina de las capas flotantes.
pub const RADIUS_LG: f32 = 10.0;

/// Atajo en el formato de macOS: «Cmd+Shift+U» → «⌘⇧U».
pub fn keys(spec: &str) -> String {
    spec.split('+')
        .map(|k| match k {
            "Cmd" => "⌘".to_string(),
            "Shift" => "⇧".to_string(),
            "Opt" | "Alt" => "⌥".to_string(),
            "Ctrl" => "⌃".to_string(),
            "Enter" => "enter".to_string(),
            "Esc" => "esc".to_string(),
            other => other.to_uppercase(),
        })
        .collect()
}

/// Tecla dibujada: texto pequeño en una caja de borde fino.
pub fn keycap<'a, M: 'a>(spec: &str) -> Element<'a, M> {
    container(iced::widget::text(keys(spec)).size(SMALL_SIZE).color(apagado()))
        .padding([1, 6])
        .style(|_| container::Style {
            background: Some(Background::Color(superficie())),
            border: Border { color: borde(), width: LINE, radius: RADIUS.into() },
            ..Default::default()
        })
        .into()
}

/// Línea de 1 px (divisor) del color de borde. `vertical` = línea vertical.
pub fn rule<'a, M: 'a>(vertical: bool) -> Element<'a, M> {
    use iced::Length;
    let (w, h) = if vertical { (Length::Fixed(LINE), Length::Fill) } else { (Length::Fill, Length::Fixed(LINE)) };
    container(iced::widget::Space::new(w, h)).style(surface(borde())).into()
}

/// Capa flotante: superficie elevada, borde fino, esquinas amplias y sombra.
pub fn overlay(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(elevada())),
        text_color: Some(texto()),
        border: Border { color: borde(), width: LINE, radius: RADIUS_LG.into() },
        shadow: Shadow { color: Color { a: 0.5, ..Color::BLACK }, offset: iced::Vector::new(0.0, 12.0), blur_radius: 32.0 },
    }
}

/// Píldora de grupo: el workspace explícito que agrupa sus terminales en la barra superior.
pub fn group(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(hover())),
        text_color: Some(texto()),
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: RADIUS_PANEL.into() },
        ..Default::default()
    }
}

/// Pestaña de la barra superior: la activa toma el fondo del terminal (se funde con él) y el texto claro.
pub fn tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let encima = matches!(status, button::Status::Hovered | button::Status::Pressed);
        // Píldora: la activa, un tono más clara que el fondo; sin subrayados ni rectángulos duros.
        let background = if active {
            Some(Background::Color(seleccion()))
        } else if encima {
            Some(Background::Color(hover()))
        } else {
            None
        };
        button::Style {
            background,
            text_color: if active { texto() } else { apagado() },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: RADIUS_PANEL.into() },
            shadow: Shadow::default(),
        }
    }
}

/// Campo de búsqueda grande y sin borde (paleta, nuevo workspace): el foco no necesita marco, el cursor basta.
pub fn search_input(_: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    let _ = status;
    iced::widget::text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 0.0.into() },
        icon: apagado(),
        placeholder: apagado(),
        value: texto(),
        selection: Color { a: 0.35, ..acento() },
    }
}

/// Campo de formulario: superficie del terminal con borde fino; con el foco, borde de acento.
pub fn field(_: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    let focused = matches!(status, iced::widget::text_input::Status::Focused);
    iced::widget::text_input::Style {
        background: Background::Color(superficie()),
        border: Border { color: if focused { acento() } else { borde() }, width: LINE, radius: RADIUS.into() },
        icon: apagado(),
        placeholder: apagado(),
        value: texto(),
        selection: Color { a: 0.35, ..acento() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Luminancia relativa de WCAG de un color (0 negro, 1 blanco).
    fn luminancia(c: Color) -> f32 {
        let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    /// Razón de contraste de WCAG entre dos colores.
    fn razon(a: Color, b: Color) -> f32 {
        let (la, lb) = (luminancia(a), luminancia(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// Todo texto de la interfaz llega a 4,5:1 sobre cada superficie donde puede aparecer, también la selección.
    #[test]
    fn el_texto_cumple_4_5_sobre_todas_las_superficies() {
        let superficies = [fondo(), lateral(), seleccion()];
        for (nombre, c) in [("texto()", texto()), ("texto_suave()", texto_suave()), ("apagado()", apagado()), ("apagado()", apagado()), ("fallido()", fallido()), ("trabajando()", trabajando()), ("hecho()", hecho()), ("bloqueado()", bloqueado()), ("acento()", acento())] {
            for s in superficies {
                let r = razon(c, s);
                assert!(r >= 4.5, "{nombre} sobre {s:?}: {r:.2}:1 (hacen falta 4,5)");
            }
        }
    }

    /// Temas distintos producen colores distintos, y cada uno mantiene 4,5:1 en el texto y en la superficie del terminal.
    #[test]
    fn temas_distintos_colores_distintos_y_contraste_4_5() {
        let temas = crate::temas::incluidos();
        assert!(temas.len() >= 4, "hay al menos cuatro temas incluidos");
        let mut fondos = Vec::new();
        for t in &temas {
            let p = Paleta::de_tema(t);
            for (nombre, sobre) in [("fondo", p.fondo), ("superficie", p.superficie)] {
                let r = razon(p.texto, sobre);
                assert!(r >= 4.5, "{}: texto sobre {nombre}: {r:.2}:1", t.id);
                let r = razon(p.apagado, sobre);
                assert!(r >= 4.5, "{}: texto apagado sobre {nombre}: {r:.2}:1", t.id);
            }
            fondos.push(format!("{:?}", p.fondo));
        }
        fondos.sort();
        fondos.dedup();
        assert!(fondos.len() >= 2, "los temas no se distinguen por el fondo");
    }

    /// Aplicar otro tema cambia lo que devuelven los accesores y sube la generación (las cachés se rehacen).
    #[test]
    fn aplicar_cambia_los_accesores_y_la_generacion() {
        let temas = crate::temas::incluidos();
        aplicar(Paleta::de_tema(&temas[0]));
        let g0 = generacion();
        let fondo0 = fondo();
        let otro = temas.iter().find(|t| Paleta::de_tema(t).fondo != fondo0).expect("un tema con otro fondo");
        aplicar(Paleta::de_tema(otro));
        assert!(generacion() > g0, "un tema distinto sube la generación");
        assert_ne!(fondo(), fondo0, "la interfaz toma el fondo del nuevo tema");
        aplicar(Paleta::de_tema(otro));
        assert_eq!(generacion(), g0 + 1, "aplicar lo mismo no sube la generación");
        aplicar(Paleta::de_tema(&temas[0]));
    }

    /// Las marcas de estado que no son texto (el anillo de «en calma») llegan a 3:1 sobre el fondo y la barra.
    #[test]
    fn las_marcas_de_estado_llegan_a_3_a_1() {
        for s in [fondo(), lateral()] {
            assert!(razon(libre(), s) >= 3.0, "libre() sobre {s:?}: {:.2}:1", razon(libre(), s));
        }
    }

    /// Ningún archivo de la interfaz pinta con un color literal: todo sale de la paleta del tema (o de una marca
    /// de `theme`). Así un color fijo no sobrevive al cambiar de tema.
    #[test]
    fn la_interfaz_no_usa_colores_literales() {
        let archivos = [
            ("chrome.rs", include_str!("chrome.rs")),
            ("main.rs", include_str!("main.rs")),
            ("nuevo_proyecto_ui.rs", include_str!("nuevo_proyecto_ui.rs")),
            ("usage.rs", include_str!("usage.rs")),
            ("sidebar.rs", include_str!("sidebar.rs")),
            ("ajustes_ui.rs", include_str!("ajustes_ui.rs")),
        ];
        let mut hallazgos = Vec::new();
        for (nombre, texto) in archivos {
            for (n, linea) in texto.lines().enumerate() {
                let l = linea.trim_start();
                if l.starts_with("//") || l.starts_with("///") { continue; }
                if l.contains("from_rgb(") || l.contains("Color::WHITE") || l.contains("Color::BLACK") {
                    hallazgos.push(format!("{nombre}:{}: {}", n + 1, l.chars().take(90).collect::<String>()));
                }
            }
        }
        assert!(hallazgos.is_empty(), "colores literales fuera de la paleta:\n{}", hallazgos.join("\n"));
    }

    /// Cursor de bloque: sólido, con el acento, visible sobre el fondo del terminal (3:1), y el carácter que tapa se lee
    /// en el color de fondo (4,5:1 sobre el acento), en los cuatro temas.
    #[test]
    fn cursor_de_bloque_visible_en_los_cuatro_temas() {
        for t in crate::temas::incluidos() {
            aplicar(Paleta::de_tema(&t));
            let p = paleta();
            let c = cursor();
            assert!((c.a - 1.0).abs() < f32::EPSILON, "{}: el cursor es opaco", t.id);
            let r = razon(c, p.term_bg);
            assert!(r >= 3.0, "{}: cursor sobre el fondo: {r:.2}:1 (hacen falta 3:1)", t.id);
            let r = razon(p.term_bg, c);
            assert!(r >= 4.5, "{}: carácter bajo el cursor sobre el acento: {r:.2}:1 (hacen falta 4,5:1)", t.id);
        }
    }

    /// Para cada tema incluido: el texto tiene 4,5:1 sobre cada superficie de la interfaz (incluida la seleccionada,
    /// el terminal y sus selecciones), el texto sobre el acento también, y las marcas de estado 3:1 sobre la selección.
    #[test]
    fn cada_tema_cumple_contraste_en_todas_las_superficies() {
        for t in crate::temas::incluidos() {
            aplicar(Paleta::de_tema(&t));
            let p = paleta();
            // Interfaz: texto y texto apagado. Terminal: solo su texto (`term_fg`), sobre su fondo y sus selecciones.
            let interfaz = [
                ("fondo", fondo()), ("marco", marco()), ("lateral", lateral()), ("superficie", superficie()),
                ("elevada", elevada()), ("seleccionada", seleccion()), ("hover", hover()),
            ];
            for (sn, bg) in interfaz {
                for (tn, tc) in [("texto", texto()), ("apagado", apagado())] {
                    let r = razon(tc, bg);
                    assert!(r >= 4.5, "{}: {tn} sobre {sn}: {r:.2}:1 (hacen falta 4,5)", t.id);
                }
            }
            let terminal = [("terminal", p.term_bg), ("selección terminal", seleccion_terminal()), ("coincidencia", coincidencia())];
            for (sn, bg) in terminal {
                let r = razon(p.term_fg, bg);
                assert!(r >= 4.5, "{}: texto del terminal sobre {sn}: {r:.2}:1 (hacen falta 4,5)", t.id);
            }
            let r = razon(sobre_acento(), coincidencia_actual());
            assert!(r >= 4.5, "{}: texto de la coincidencia actual: {r:.2}:1", t.id);
            let r = razon(sobre_acento(), acento());
            assert!(r >= 4.5, "{}: texto sobre acento: {r:.2}:1", t.id);
            for (n, c) in [("bloqueado", bloqueado()), ("trabajando", trabajando()), ("hecho", hecho()), ("fallido", fallido()), ("libre", libre())] {
                let r = razon(c, seleccion());
                assert!(r >= 3.0, "{}: marca {n} sobre la tarjeta seleccionada: {r:.2}:1", t.id);
            }
            for (n, marca) in [("claude", MARCA_CLAUDE), ("pi", MARCA_PI), ("opencode", MARCA_OPENCODE)] {
                let r = razon(SOBRE_MARCA, marca);
                assert!(r >= 4.5, "{}: letra de la insignia {n}: {r:.2}:1", t.id);
            }
        }
    }
}

