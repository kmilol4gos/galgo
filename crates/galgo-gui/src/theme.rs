//! Tema visual de la GUI: colores, espaciados y estilos en un solo módulo.
//!
//! Reglas: un único color de acento (`ACCENT`), solo para foco, selección y la acción principal. Lo demás son grises
//! sobrios y los colores de estado (un punto por agente). Filas planas: fondo transparente, con un tono sutil al pasar
//! el puntero o al estar seleccionadas. Bordes finos y esquinas poco redondeadas.

use galgo_proto::Status;
use iced::theme::Palette;
use iced::widget::{button, container};
use iced::{Background, Border, Color, Element, Shadow, Theme};

/// Fondo cálido único: el del chrome y el del terminal son el mismo tono (#35312c), así que el terminal no choca.
pub const BG: Color = Color::from_rgb(0.208, 0.192, 0.173);
/// Barra lateral: un punto más oscura que el fondo, para separarla sin divisores marcados.
pub const SIDEBAR: Color = Color::from_rgb(0.173, 0.161, 0.145);
pub const HOVER: Color = Color::from_rgb(0.247, 0.231, 0.208);
pub const SELECTED: Color = Color::from_rgb(0.290, 0.271, 0.239);
/// Bordes sutiles: solo para dar forma a paneles y campos; las divisiones se hacen con espacio y tono.
pub const BORDER: Color = Color::from_rgb(0.275, 0.259, 0.231);
pub const TEXT: Color = Color::from_rgb(0.925, 0.890, 0.824);
/// Texto de las filas no seleccionadas: un punto más apagado que `TEXT`.
pub const TEXT_SOFT: Color = Color::from_rgb(0.788, 0.749, 0.682);
/// Texto de tercer nivel. Aclarado hasta 4,5:1 sobre la selección (antes 2,6:1).
pub const MUTED: Color = Color::from_rgb(0.726, 0.699, 0.662);
/// Texto de apoyo: como `MUTED` (antes 1,6:1 sobre la selección). Ya no es un gris casi invisible.
pub const DIM: Color = Color::from_rgb(0.716, 0.700, 0.679);
/// Acento suave: azul apagado, para foco y selección. El cursor lo usa semitransparente.
pub const ACCENT: Color = Color::from_rgb(0.585, 0.712, 0.868);
/// Relleno del cursor de bloque: el acento con transparencia, para no tapar el carácter bajo él.
pub const CURSOR: Color = Color { a: 0.55, ..ACCENT };
/// Cursor de un panel sin foco: el mismo acento, más tenue, para que se vea dónde está sin competir.
pub const CURSOR_IDLE: Color = Color { a: 0.22, ..ACCENT };
pub const WORKING: Color = Color::from_rgb(0.545, 0.725, 0.826);
pub const BLOCKED: Color = Color::from_rgb(0.879, 0.663, 0.299);
pub const DONE: Color = Color::from_rgb(0.563, 0.750, 0.501);
pub const FAILED: Color = Color::from_rgb(0.901, 0.635, 0.614);
/// Marca de «en calma» y «sin datos»: no es texto, basta 3:1 (antes 1,8:1).
pub const IDLE: Color = Color::from_rgb(0.587, 0.566, 0.532);

/// Fuente de la interfaz: proporcional, como el chrome de Rex. El monoespacio queda para el terminal y los datos
/// técnicos (ramas, rutas), con `MONO`.
pub const UI_FONT: iced::Font = iced::Font::DEFAULT;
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
        Palette { background: BG, text: TEXT, primary: ACCENT, success: DONE, danger: FAILED },
    )
}

/// Color del punto de estado de un agente: working, blocked, done, failed o idle.
pub fn status_color(status: Status) -> Color {
    match status {
        Status::Working => WORKING,
        Status::Blocked => BLOCKED,
        Status::Done => DONE,
        Status::Failed | Status::Exited => FAILED,
        Status::Idle => IDLE,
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
    let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hover { HOVER } else { SIDEBAR })),
        text_color: TEXT,
        border: Border { color: BORDER, width: LINE, radius: RADIUS.into() },
        shadow: Shadow::default(),
    }
}

/// Botón primario (la acción principal de una pantalla): el único con el acento de fondo.
pub fn btn_primary<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> button::Button<'a, M> {
    button(content).style(primary)
}

pub fn flat(_: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Some(Background::Color(HOVER)),
        _ => None,
    };
    button::Style {
        background,
        text_color: TEXT,
        border: Border { color: BORDER, width: 0.0, radius: RADIUS.into() },
        shadow: Shadow::default(),
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Disabled => SELECTED,
        _ => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: TEXT,
        border: Border { color: ACCENT, width: 0.0, radius: RADIUS.into() },
        shadow: Shadow::default(),
    }
}

/// Fila de la barra lateral o de la paleta: plana; seleccionada, con el tono de selección.
pub fn row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if selected {
            Some(Background::Color(SELECTED))
        } else if hover {
            Some(Background::Color(HOVER))
        } else {
            None
        };
        button::Style {
            background,
            text_color: TEXT,
            border: Border { color: BORDER, width: 0.0, radius: RADIUS.into() },
            shadow: Shadow::default(),
        }
    }
}

/// Fondo sólido de un contenedor (barra lateral, cabecera, ventana).
pub fn surface(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(color.into()), text_color: Some(TEXT), ..Default::default() }
}

/// Fondo del área de terminales: el mismo tono cálido que el chrome (`BG`), así el panel se funde con su marco.
pub const TERM_BG: Color = CARD;
/// Marco de la ventana (la maqueta v2: `--frame`). Las tarjetas flotan sobre él.
pub const FRAME: Color = Color::from_rgb(0.141, 0.129, 0.114);
/// Tarjeta del terminal (la maqueta v2: `--surface`).
pub const CARD: Color = Color::from_rgb(0.196, 0.180, 0.157);
/// Radio de las tarjetas flotantes (barra izquierda y terminal).
pub const RADIUS_CARD: f32 = 14.0;
/// Fondo de una tarjeta redondeada, sin borde: el tono la separa del marco.
pub fn card(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        text_color: Some(TEXT),
        border: Border { radius: RADIUS_CARD.into(), ..Default::default() },
        ..Default::default()
    }
}
/// Radio del panel del terminal y de las píldoras de pestaña.
pub const RADIUS_PANEL: f32 = 12.0;
/// Superficie elevada: paleta, lanzador y diálogos que flotan sobre el terminal.
pub const ELEVATED: Color = Color::from_rgb(0.141, 0.122, 0.098);
/// Velo bajo una capa flotante.
pub const SCRIM: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.55 };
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
    container(iced::widget::text(keys(spec)).size(SMALL_SIZE).color(MUTED))
        .padding([1, 6])
        .style(|_| container::Style {
            background: Some(Background::Color(Color { a: 0.04, ..Color::WHITE })),
            border: Border { color: BORDER, width: LINE, radius: RADIUS.into() },
            ..Default::default()
        })
        .into()
}

/// Línea de 1 px (divisor) del color de borde. `vertical` = línea vertical.
pub fn rule<'a, M: 'a>(vertical: bool) -> Element<'a, M> {
    use iced::Length;
    let (w, h) = if vertical { (Length::Fixed(LINE), Length::Fill) } else { (Length::Fill, Length::Fixed(LINE)) };
    container(iced::widget::Space::new(w, h)).style(surface(BORDER)).into()
}

/// Capa flotante: superficie elevada, borde fino, esquinas amplias y sombra.
pub fn overlay(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(ELEVATED)),
        text_color: Some(TEXT),
        border: Border { color: BORDER, width: LINE, radius: RADIUS_LG.into() },
        shadow: Shadow { color: Color { a: 0.5, ..Color::BLACK }, offset: iced::Vector::new(0.0, 12.0), blur_radius: 32.0 },
    }
}

/// Píldora de grupo: el workspace explícito que agrupa sus terminales en la barra superior.
pub fn group(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(HOVER)),
        text_color: Some(TEXT),
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: RADIUS_PANEL.into() },
        ..Default::default()
    }
}

/// Pestaña de la barra superior: la activa toma el fondo del terminal (se funde con él) y el texto claro.
pub fn tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        // Píldora: la activa, un tono más clara que el fondo; sin subrayados ni rectángulos duros.
        let background = if active {
            Some(Background::Color(SELECTED))
        } else if hover {
            Some(Background::Color(HOVER))
        } else {
            None
        };
        button::Style {
            background,
            text_color: if active { TEXT } else { MUTED },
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
        icon: MUTED,
        placeholder: DIM,
        value: TEXT,
        selection: Color { a: 0.35, ..ACCENT },
    }
}

/// Campo de formulario: superficie del terminal con borde fino; con el foco, borde de acento.
pub fn field(_: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    let focused = matches!(status, iced::widget::text_input::Status::Focused);
    iced::widget::text_input::Style {
        background: Background::Color(TERM_BG),
        border: Border { color: if focused { ACCENT } else { BORDER }, width: LINE, radius: RADIUS.into() },
        icon: MUTED,
        placeholder: DIM,
        value: TEXT,
        selection: Color { a: 0.35, ..ACCENT },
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
        let superficies = [BG, SIDEBAR, SELECTED];
        for (nombre, c) in [("TEXT", TEXT), ("TEXT_SOFT", TEXT_SOFT), ("MUTED", MUTED), ("DIM", DIM), ("FAILED", FAILED), ("WORKING", WORKING), ("DONE", DONE), ("BLOCKED", BLOCKED), ("ACCENT", ACCENT)] {
            for s in superficies {
                let r = razon(c, s);
                assert!(r >= 4.5, "{nombre} sobre {s:?}: {r:.2}:1 (hacen falta 4,5)");
            }
        }
    }

    /// Las marcas de estado que no son texto (el anillo de «en calma») llegan a 3:1 sobre el fondo y la barra.
    #[test]
    fn las_marcas_de_estado_llegan_a_3_a_1() {
        for s in [BG, SIDEBAR] {
            assert!(razon(IDLE, s) >= 3.0, "IDLE sobre {s:?}: {:.2}:1", razon(IDLE, s));
        }
    }
}

