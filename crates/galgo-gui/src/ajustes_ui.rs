//! Pantalla de Ajustes (F6): Terminal, Temas, Interfaz y Atajos. Cada control se aplica al instante y se guarda en
//! `~/.galgo/ajustes.toml` (lo guarda `main.rs`). Lo que aún no tiene efecto en el renderizador se dice en su fila.

use crate::{ajustes, fonts, fuentes, settings, temas, theme, Message};
use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Font, Length};

type El<'a> = iced::Element<'a, Message>;

/// Tarjeta redondeada de una sección.
fn tarjeta<'a>(contenido: impl Into<El<'a>>) -> El<'a> {
    container(contenido).padding(12).width(Length::Fill).style(theme::card(theme::superficie())).into()
}

fn titulo<'a>(s: &str) -> El<'a> {
    text(s.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::texto()).into()
}

fn nota<'a>(s: &str) -> El<'a> {
    text(s.to_string()).size(theme::SMALL_SIZE).color(theme::apagado()).into()
}

/// Botón con texto que marca la opción elegida.
fn opcion<'a>(label: String, elegida: bool, msg: Message) -> El<'a> {
    theme::btn(text(label).size(theme::SMALL_SIZE + 1.0).color(if elegida { theme::texto() } else { theme::apagado() }))
        .padding([4, 10])
        .style(theme::row(elegida))
        .on_press(msg)
        .into()
}

/// Fila «etiqueta: control».
fn fila<'a>(etiqueta: &str, control: El<'a>) -> El<'a> {
    row![
        container(text(etiqueta.to_string()).size(theme::SMALL_SIZE + 1.0).color(theme::apagado())).width(Length::Fixed(150.0)),
        control,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Terminal: fuente (las preferidas primero), tamaño, altura de línea, ligaduras, cursor, y vista previa en vivo.
pub fn terminal(app: &crate::App) -> El<'_> {
    let t = &app.ajustes.terminal;
    let actual = fonts::current();
    // Vista previa: la fuente, el tamaño y la altura tal como quedarán en el terminal, con sus colores.
    let vista = container(
        column![
            text("~/Development/nexo  main ✓").font(Font::with_name(actual)).size(t.tamano).color(theme::paleta().term_fg),
            text("$ galgo ls --todos").font(Font::with_name(actual)).size(t.tamano).color(theme::paleta().ansi[2]),
        ]
        .spacing(0),
    )
    .padding(12)
    .width(Length::Fill)
    .style(theme::card(theme::paleta().term_bg));
    // Fuentes instaladas: primero las preferidas (orden de fuentes::ordenar), luego el resto.
    let mut lista = column![].spacing(2);
    for familia in fuentes::instaladas().iter().take(14) {
        let elegida = familia.as_str() == actual;
        lista = lista.push(
            theme::btn(text(familia.clone()).font(Font::with_name(familia.as_str())).size(theme::BODY_SIZE).color(if elegida { theme::texto() } else { theme::apagado() }))
                .padding([4, 10])
                .width(Length::Fill)
                .style(theme::row(elegida))
                .on_press(Message::AjustesFuente(familia.clone())),
        );
    }
    let tamano = row![
        opcion("−".into(), false, Message::AjustesTamano(-1.0)),
        text(format!("{:.0} pt", t.tamano)).size(theme::BODY_SIZE).color(theme::texto()),
        opcion("+".into(), false, Message::AjustesTamano(1.0)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let altura = row![
        opcion("−".into(), false, Message::AjustesAltura(-0.05)),
        text(format!("{:.2}", t.altura_linea)).size(theme::BODY_SIZE).color(theme::texto()),
        opcion("+".into(), false, Message::AjustesAltura(0.05)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let parpadeo = opcion(
        if t.cursor_parpadeo { "Parpadea".into() } else { "Fijo".into() },
        true,
        Message::AjustesParpadeo(!t.cursor_parpadeo),
    );
    let forma = row(ajustes::CursorEstilo::TODOS.iter().map(|c| {
        opcion(
            match c {
                ajustes::CursorEstilo::Bloque => "Bloque".into(),
                ajustes::CursorEstilo::Barra => "Barra".into(),
                ajustes::CursorEstilo::Subrayado => "Subrayado".into(),
            },
            t.cursor_estilo == *c,
            Message::AjustesCursorEstilo(c.clave().to_string()),
        )
    }))
    .spacing(6);
    column![
        vista,
        tarjeta(column![titulo("Fuente"), scrollable(lista).height(Length::Fixed(180.0)), nota("Las preferidas primero. El cambio es inmediato y el terminal se recalcula.")].spacing(8)),
        tarjeta(column![
            titulo("Tamaño y espaciado"),
            fila("Tamaño", tamano.into()),
            fila("Altura de línea", altura.into()),
        ]
        .spacing(10)),
        tarjeta(column![
            titulo("Cursor"),
            fila("Forma", forma.into()),
            fila("Parpadeo", parpadeo),
            nota("El parpadeo ya se aplica. La forma se guarda; el dibujo de barra y subrayado llega en la siguiente fase."),
        ]
        .spacing(10)),
        tarjeta(column![
            titulo("Ligaduras"),
            fila(
                "Ligaduras",
                opcion(if t.ligaduras { "Activadas".into() } else { "Desactivadas".into() }, t.ligaduras, Message::AjustesLigaduras(!t.ligaduras)),
            ),
            nota("Se guarda. El renderizador de texto actual no dibuja ligaduras: sin efecto visible todavía."),
        ]
        .spacing(10)),
    ]
    .spacing(12)
    .into()
}

/// Temas: cuatro tarjetas con su muestra, y el selector de acento.
pub fn temas(app: &crate::App) -> El<'_> {
    let elegido = app.ajustes.tema.nombre.as_str();
    let mut col = column![].spacing(8);
    for tema in temas::incluidos() {
        let p = theme::Paleta::de_tema(&tema);
        let muestra = row![
            color_chip(p.fondo),
            color_chip(p.superficie),
            color_chip(p.texto),
            color_chip(p.acento),
        ]
        .spacing(6);
        let activo = tema.id == elegido;
        let cuerpo = row![
            column![
                text(tema.nombre.clone()).size(theme::BODY_SIZE + 1.0).color(theme::texto()),
                nota(if tema.claro { "Claro" } else { "Oscuro" }),
            ]
            .spacing(2)
            .width(Length::Fill),
            muestra,
        ]
        .align_y(Alignment::Center);
        let tarjeta_tema = theme::btn(container(cuerpo).padding(12).width(Length::Fill).style(move |_| container::Style {
            background: Some(p.superficie.into()),
            text_color: Some(p.texto),
            border: iced::Border { color: if activo { p.acento } else { p.borde }, width: if activo { 2.0 } else { 1.0 }, radius: 14.0.into() },
            ..Default::default()
        }))
        .padding(0)
        .width(Length::Fill)
        .style(|_, _| iced::widget::button::Style::default())
        .on_press(Message::AjustesTema(tema.id.clone()));
        col = col.push(tarjeta_tema);
    }
    // Acento: el color de énfasis del tema activo, en su variante clara u oscura.
    let claro = temas::incluidos().iter().find(|t| t.id == elegido).is_some_and(|t| t.claro);
    let acento_actual = app.ajustes.tema.acento.clone();
    let mut acentos = row![].spacing(6);
    for a in temas::ACENTOS.iter() {
        let color = if claro { a.para_claro } else { a.para_oscuro };
        acentos = acentos.push(
            theme::btn(row![color_chip(iced::Color::from_rgb8(color.0, color.1, color.2)), text(a.nombre).size(theme::SMALL_SIZE + 1.0).color(theme::texto())].spacing(6).align_y(Alignment::Center))
                .padding([4, 8])
                .style(theme::row(acento_actual.as_deref() == Some(a.id)))
                .on_press(Message::AjustesAcento(a.id.to_string())),
        );
    }
    column![
        titulo("Tema"),
        col,
        tarjeta(column![titulo("Acento"), acentos, Space::with_height(0)].spacing(8)),
    ]
    .spacing(12)
    .into()
}

/// Interfaz: densidad, barra abierta o colapsada, y reducir movimiento.
pub fn interfaz(app: &crate::App) -> El<'_> {
    let i = &app.ajustes.interfaz;
    let densidad = row![
        opcion("Cómoda".into(), i.densidad == ajustes::Densidad::Comoda, Message::AjustesDensidad("comoda".into())),
        opcion("Compacta".into(), i.densidad == ajustes::Densidad::Compacta, Message::AjustesDensidad("compacta".into())),
    ]
    .spacing(6);
    let barra = opcion(
        if app.sidebar { "Abierta".into() } else { "Colapsada".into() },
        app.sidebar,
        Message::ToggleSidebar,
    );
    let movimiento = opcion(
        if i.reducir_movimiento { "Sí".into() } else { "No".into() },
        i.reducir_movimiento,
        Message::AjustesReducir(!i.reducir_movimiento),
    );
    column![
        tarjeta(column![titulo("Densidad"), fila("Espaciado", densidad.into()), nota("Se guarda; la densidad aún no cambia el espaciado de las filas.")].spacing(10)),
        tarjeta(column![titulo("Barra lateral"), fila("Estado", barra), nota("⌘B abre o cierra la barra. A 900 px o menos es un carril de íconos.")].spacing(10)),
        tarjeta(column![titulo("Movimiento"), fila("Reducir movimiento", movimiento), nota("Se guarda; la interfaz no tiene animaciones continuas todavía.")].spacing(10)),
    ]
    .spacing(12)
    .into()
}

/// Atajos: lista de solo lectura (se cambian en el código, no aquí).
pub fn atajos<'a>() -> El<'a> {
    let mut col = column![titulo("Atajos"), nota("Solo lectura.")].spacing(6);
    for (keys, what) in settings::SHORTCUTS {
        col = col.push(row![
            container(text(keys).size(theme::SMALL_SIZE + 1.0).color(theme::apagado())).width(Length::Fixed(190.0)),
            text(what).size(theme::SMALL_SIZE + 1.0).color(theme::texto()),
        ]
        .spacing(8));
    }
    tarjeta(col)
}

/// Muestra de un color (cuadrado redondeado).
fn color_chip<'a>(c: iced::Color) -> El<'a> {
    container(Space::new(Length::Fixed(16.0), Length::Fixed(16.0)))
        .style(move |_| container::Style {
            background: Some(c.into()),
            border: iced::Border { color: theme::borde(), width: 1.0, radius: 4.0.into() },
            ..Default::default()
        })
        .into()
}
