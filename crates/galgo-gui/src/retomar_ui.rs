//! Retomar la sesión de Claude de un panel tras un reinicio: un aviso en la barra y la orden de retomar. Nada se lanza
//! solo: la persona lo pide (clic, atajo o paleta).

use super::*;
use iced::widget::text;

/// Aviso en la barra para el panel enfocado si tiene una sesión que retomar: «Aquí había un claude · Retomar» y, por
/// si la sesión ya no existe, «Nueva».
pub fn aviso(app: &App) -> Option<Element<'_, Message>> {
    let p = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id))?;
    if !p.retomable {
        return None;
    }
    let texto = text(format!("aquí había un claude · {}", p.name)).size(theme::SMALL_SIZE).color(theme::acento()).wrapping(iced::widget::text::Wrapping::None);
    let retomar = theme::btn(text("Retomar").size(theme::SMALL_SIZE).color(theme::texto())).padding([4, 8]).on_press(Message::Retomar(p.name.clone(), false)).style(theme::row(false));
    let nueva = theme::btn(text("Nueva").size(theme::SMALL_SIZE).color(theme::texto_suave())).padding([4, 8]).on_press(Message::Retomar(p.name.clone(), true)).style(theme::row(false));
    Some(row![texto, retomar, nueva].spacing(6).align_y(iced::Alignment::Center).into())
}

/// Pide retomar (o abrir una nueva) la sesión del panel. El daemon valida y escribe la orden si la terminal está libre.
pub fn pedir(nombre: String, nueva: bool) -> Task<Message> {
    let para_mensaje = nombre.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || request(Request::Retomar { pane: nombre, nueva })).await.map_err(|e| e.to_string()).and_then(|r| r)
        },
        move |r| Message::Retomado(para_mensaje.clone(), r),
    )
}
