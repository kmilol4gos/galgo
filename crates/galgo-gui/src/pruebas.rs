//! Modo de prueba: la ventana ejecuta un guion dentro de sí misma (cambiar su tamaño, teclear, elegir en un menú),
//! sin tocar el teclado ni el ratón del escritorio. Solo existe con `--features pruebas`; la app instalada no lo lleva.
//!
//! `GALGO_GUI_GUION=archivo`: una orden por línea, una cada 250 ms.
//!   ventana ANCHO ALTO      redimensiona la ventana
//!   completa | normal       pantalla completa y vuelta
//!   tecla cmd+shift+n       atajo o tecla (enter, esc, tab, backspace, left, right, up, down, una letra)
//!   texto hola mundo        teclea el texto carácter a carácter
//!   elegir 1                elige el ítem 1 (desde 0) del menú abierto
//!   paleta 8                ejecuta el resultado 8 (desde 0) de la paleta abierta
//!   buscar jefe             escribe en el buscador de la paleta abierta
//!   agregar                 abre el menú «+ Agregar»
//!   esperar 8               no hace nada durante 8 pasos
//!   arrastrar X1 Y1 X2 Y2   arrastra con el botón izquierdo (puntos lógicos de la ventana): selecciona texto
//!   riel                    pasa el puntero por la primera tecla del riel (muestra su × y su nombre)
//!   riel-menu               abre el menú del clic derecho en la primera tecla del riel
//!   panorama                abre o cierra el panorama (⌘\\)
//!   ajustes-final           lleva el desplazamiento de Ajustes al final
//!   salir                   sale como con ⌘Q o la X de la ventana (`PedirSalida`)
//! La ventana no se cierra sola: quien prueba captura y la detiene.
//!
//! `GALGO_GUI_ORDENES=archivo` (banco de rendimiento, `scripts/banco.sh`): las mismas órdenes, pero las que se añaden al
//! archivo mientras la ventana corre, en cuanto aparecen (se mira cada 50 ms). Además:
//!   latido on|off           tic cada 20 ms cuyo retraso mide si el hilo de la UI se bloquea (ver `medir`)
//!   desplazar 5             rueda sobre la cuadrícula del panel enfocado durante 5 s, una muesca por latido
//!   panel 3                 enfoca el panel 3 (en orden de id, desde 0)
//!   enfocar hist            enfoca el panel de ese nombre (lo espera hasta 10 s si aún no aparece)
//!   panico                  la GUI cae a propósito (prueba del hook de pánico)
//!   renombrar-panel NOMBRE  empieza a renombrar ese panel (como un doble clic en su fila)
//!   renombrar-proyecto K    empieza a renombrar el proyecto K
//!   fila                    escribe en el registro la fila de pestañas («fila: a b [c] d», entre corchetes la enfocada)
//!   barra-agente rev        clic en la fila del agente `rev` de la barra lateral
//!   arrastrar-pestana a b   arrastra la pestaña de `a` sobre la de `b` (reordenar)
//!   agarrar rev             empieza a arrastrar el agente (o la pestaña aparte) `rev`, ya pasado el umbral
//!   sobre agente|proyecto|fila X   el arrastre pasa por la fila del agente X, la cabecera del workspace X o la fila de arriba
//!   soltar                  suelta el arrastre en su destino
//!   agarrar ws:K            empieza a arrastrar la cabecera del workspace K; `sobre galgo N` lo lleva sobre la pestaña galgo N
//!   menu-mas | menu-galgo N el menú del clic derecho en el «+» de la fila, o en la pestaña galgo N
//!   galgo N                 clic en la pestaña galgo N (dos seguidos: renombrar); renombrar-galgo N; cerrar-galgo N (su ×)
//!   mover-ws K N            lleva el workspace K a la pestaña galgo N

use crate::{settings, Menu, Message};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::{Event, Size, Task};
use std::collections::VecDeque;
use std::sync::Mutex;

static GUION: Mutex<Option<VecDeque<String>>> = Mutex::new(None);

fn siguiente() -> Option<String> {
    let mut guion = GUION.lock().unwrap();
    let lineas = guion.get_or_insert_with(|| {
        let ruta = std::env::var("GALGO_GUI_GUION").unwrap_or_default();
        std::fs::read_to_string(ruta).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
    });
    lineas.pop_front()
}

/// Un paso del guion, o `None` si no queda nada.
pub fn paso() -> Option<Task<Message>> {
    let linea = siguiente()?;
    Some(ejecutar(&linea))
}

static ORDENES_LEIDAS: Mutex<usize> = Mutex::new(0);

/// Las líneas que se añadieron al archivo de órdenes desde la última vez.
pub fn ordenes_nuevas() -> Vec<String> {
    let Some(ruta) = std::env::var_os("GALGO_GUI_ORDENES") else { return Vec::new() };
    let texto = std::fs::read_to_string(ruta).unwrap_or_default();
    // Solo las líneas completas: una que aún se está escribiendo se lee la próxima vez.
    let completas: Vec<&str> = texto.split_inclusive('\n').filter(|l| l.ends_with('\n')).collect();
    let mut leidas = ORDENES_LEIDAS.lock().unwrap();
    let nuevas = completas.iter().skip(*leidas).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    *leidas = completas.len();
    nuevas
}

/// Ejecuta una orden (del guion o del archivo de órdenes).
/// Las órdenes leídas de una vez, una tras otra: con `Task::batch` corrían en paralelo y el `tecla enter` que sigue a
/// un `texto` (una cadena de teclas) se colaba tras su primera letra.
pub fn ejecutar_lineas(lineas: &[String]) -> Task<Message> {
    lineas.iter().fold(Task::none(), |antes, l| antes.chain(ejecutar(l)))
}

pub fn ejecutar(linea: &str) -> Task<Message> {
    let linea = linea.to_string();
    let (orden, resto) = linea.split_once(' ').unwrap_or((linea.as_str(), ""));
    eprintln!("guion: {linea}");
    match orden {
        // Cae a propósito (prueba del hook de pánico: el motivo queda en galgo-gui.log y el daemon sigue).
        "panico" => panic!("pánico pedido por el guion"),
        "latido" => Task::done(Message::MedirLatido(resto.trim() == "on")),
        "desplazar" => Task::done(Message::MedirDesplazar(resto.trim().parse().unwrap_or(5.0))),
        "desplazar-a" => Task::done(Message::PruebasDesplazarA(resto.trim().parse().unwrap_or(0.0))),
        "panel" => Task::done(Message::MedirPanel(resto.trim().parse().unwrap_or(0))),
        "enfocar" => Task::done(Message::MedirEnfocar(resto.trim().to_string(), 50)),
        "fila" => Task::done(Message::PruebasFila),
        "agarrar" => Task::done(Message::PruebasAgarrar(resto.trim().to_string())),
        "sobre" => {
            let (tipo, nombre) = resto.trim().split_once(' ').unwrap_or((resto.trim(), ""));
            Task::done(Message::PruebasSobre(tipo.to_string(), nombre.trim().to_string()))
        }
        "soltar" => Task::done(Message::PruebasSoltar),
        "renombrar-panel" => Task::done(Message::PruebasRenombrarPanel(resto.trim().to_string())),
        "renombrar-proyecto" => Task::done(Message::PruebasRenombrarProyecto(resto.trim().to_string())),
        "barra-agente" => Task::done(Message::PruebasBarraAgente(resto.trim().to_string())),
        "arrastrar-pestana" => match resto.split_once(' ') {
            Some((a, b)) => Task::done(Message::PruebasArrastrarPestana(a.trim().to_string(), b.trim().to_string())),
            None => Task::none(),
        },
        "ventana" => {
            let mut n = resto.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
            match (n.next(), n.next()) {
                (Some(w), Some(h)) => iced::window::get_latest().and_then(move |id| iced::window::resize(id, Size::new(w, h))),
                _ => Task::none(),
            }
        }
        "completa" => iced::window::get_latest().and_then(|id| iced::window::change_mode(id, iced::window::Mode::Fullscreen)),
        "normal" => iced::window::get_latest().and_then(|id| iced::window::change_mode(id, iced::window::Mode::Windowed)),
        "tecla" => tecla(resto),
        "texto" => {
            let mut pasos = Vec::new();
            for c in resto.chars() {
                let key = if c == ' ' { Key::Named(Named::Space) } else { Key::Character(c.to_string().into()) };
                pasos.push(Task::done(pulsar(key, Modifiers::empty(), Some(c.to_string()))));
            }
            pasos.into_iter().fold(Task::none(), |antes, paso| antes.chain(paso))
        }
        "elegir" => Task::done(Message::MenuElegir(resto.trim().parse().unwrap_or(0))),
        "paleta" => Task::done(Message::PaletteRun(resto.trim().parse().unwrap_or(0))),
        "buscar" => Task::done(Message::PaletteQuery(resto.to_string())),
        "agregar" | "terminal-nueva" => Task::done(Message::NuevaTerminalActiva),
        "menu-proyecto" => Task::done(Message::AbrirMenu(Menu::Proyecto(resto.trim().parse().unwrap_or(0)))),
        "menu-mas" => Task::done(Message::AbrirMenu(Menu::Mas)),
        "menu-galgo" => Task::done(Message::AbrirMenu(Menu::Galgo(resto.trim().parse().unwrap_or(1)))),
        "galgo" => Task::done(Message::GalgoPulsada(resto.trim().parse().unwrap_or(1))),
        // Retomar tras un reinicio: «Elegir sesión…» de un panel y el detalle del aviso «Se retomaron N de M».
        "elegir-sesion" => Task::done(Message::ElegirSesion(Some(resto.trim().to_string()))),
        "detalle-reanudar" => Task::done(Message::DetalleResumen),
        "cerrar-galgo" => Task::done(Message::CerrarGalgo(resto.trim().parse().unwrap_or(1))),
        "renombrar-galgo" => Task::done(Message::RenombrarGalgo(resto.trim().parse().unwrap_or(1))),
        "mover-ws" => match resto.trim().rsplit_once(' ') {
            Some((k, g)) => Task::done(Message::MoverWorkspaceAGalgo(k.trim().to_string(), g.trim().parse().unwrap_or(1))),
            None => Task::none(),
        },
        "menu-panel" => Task::done(Message::AbrirMenu(Menu::Contexto(resto.trim().parse().unwrap_or(0)))),
        // Capturas de F6: abrir Ajustes en una sección, elegir tema por id y abrir el mapa del equipo.
        "ajustes" => {
            let seccion = match resto.trim() {
                "temas" => settings::Section::Temas,
                "interfaz" => settings::Section::Interface,
                "atajos" => settings::Section::Shortcuts,
                _ => settings::Section::Terminal,
            };
            Task::batch([Task::done(Message::OpenSettings), Task::done(Message::SettingsSection(seccion))])
        }
        "tema" => Task::done(Message::AjustesTema(resto.trim().to_string())),
        // Lleva el desplazamiento de Ajustes al final (la rueda del guion no llega al scroll de Ajustes).
        "ajustes-final" => iced::widget::scrollable::snap_to(crate::chrome::id_scroll_ajustes(), iced::widget::scrollable::RelativeOffset::END),
        // Ajustes > Segundo plano: el interruptor (con GALGO_LAUNCHAGENTS_DIR y GALGO_SERVICIO_ETIQUETA de pruebas).
        "servicio" => Task::done(Message::AjustesServicio(resto.trim() == "on")),
        // Ajustes de terminal y tema, como los pondría la persona: fuente, tamaño en pt y acento.
        "fuente" => Task::done(Message::AjustesFuente(resto.trim().to_string())),
        "tamano" => Task::done(Message::AjustesTamanoFijo(resto.trim().parse().unwrap_or(14.0))),
        "acento" => Task::done(Message::AjustesAcento(resto.trim().to_string())),
        "mapa" => Task::done(Message::AbrirMapa),
        // Capturas del riel y del panorama: el puntero pasa por una tecla del riel; el panorama, ⌘\.
        "riel" => Task::done(Message::RielPasaPrimero),
        "riel-menu" => Task::done(Message::RielMenuPrimero),
        "panorama" => Task::done(Message::TogglePanorama),
        "salir" => Task::done(Message::PedirSalida),
        "esperar" => {
            let n: usize = resto.trim().parse().unwrap_or(1);
            let mut guion = GUION.lock().unwrap();
            if let Some(lineas) = guion.as_mut() {
                if n > 1 {
                    lineas.push_front(format!("esperar {}", n - 1));
                }
            }
            Task::none()
        }
        "arrastrar" => {
            let v: Vec<f32> = resto.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if v.len() != 4 {
                eprintln!("guion: arrastrar X1 Y1 X2 Y2");
                return Task::none();
            }
            use iced::mouse;
            let mover = |x: f32, y: f32| Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(x, y) }));
            // En orden (chain, no batch): mover, pulsar, arrastrar y soltar.
            Task::done(mover(v[0], v[1]))
                .chain(Task::done(Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)))))
                .chain(Task::done(mover((v[0] + v[2]) / 2.0, (v[1] + v[3]) / 2.0)))
                .chain(Task::done(mover(v[2], v[3])))
                .chain(Task::done(Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)))))
        }
        "puntero" => {
            let v: Vec<f32> = resto.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if v.len() != 2 {
                eprintln!("guion: puntero X Y");
                return Task::none();
            }
            use iced::mouse;
            Task::done(Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(v[0], v[1]) })))
        }
        "clic" => {
            let v: Vec<f32> = resto.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if v.len() != 2 {
                eprintln!("guion: clic X Y");
                return Task::none();
            }
            use iced::mouse;
            let mover = Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(v[0], v[1]) }));
            let pulsa = Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
            let suelta = Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)));
            Task::done(mover).chain(Task::done(pulsa)).chain(Task::done(suelta))
        }
        "derecho" => {
            let v: Vec<f32> = resto.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if v.len() != 2 {
                eprintln!("guion: derecho X Y");
                return Task::none();
            }
            use iced::mouse;
            let mover = Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(v[0], v[1]) }));
            let pulsa = Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)));
            Task::done(mover).chain(Task::done(pulsa))
        }
        "rueda" | "rueda-px" => {
            let Ok(n) = resto.trim().parse::<f32>() else {
                eprintln!("guion: {orden} N (positivo, hacia arriba)");
                return Task::none();
            };
            use iced::mouse;
            let delta = if orden == "rueda" { mouse::ScrollDelta::Lines { x: 0.0, y: n } } else { mouse::ScrollDelta::Pixels { x: 0.0, y: n } };
            Task::done(Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta })))
        }
        otra => {
            eprintln!("guion: orden desconocida «{otra}»");
            Task::none()
        }
    }
}

fn tecla(texto: &str) -> Task<Message> {
    let mut mods = Modifiers::empty();
    let mut nombre = "";
    for parte in texto.trim().split('+') {
        match parte {
            "cmd" => mods |= Modifiers::COMMAND,
            "shift" => mods |= Modifiers::SHIFT,
            "ctrl" => mods |= Modifiers::CTRL,
            "alt" => mods |= Modifiers::ALT,
            otra => nombre = otra,
        }
    }
    let (key, text) = match nombre {
        "enter" => (Key::Named(Named::Enter), Some("\r".to_string())),
        "esc" => (Key::Named(Named::Escape), None),
        "tab" => (Key::Named(Named::Tab), Some("\t".to_string())),
        "backspace" => (Key::Named(Named::Backspace), None),
        "left" => (Key::Named(Named::ArrowLeft), None),
        "right" => (Key::Named(Named::ArrowRight), None),
        "up" => (Key::Named(Named::ArrowUp), None),
        "down" => (Key::Named(Named::ArrowDown), None),
        c if !c.is_empty() => (Key::Character(c.into()), (!mods.command()).then(|| c.to_string())),
        _ => return Task::none(),
    };
    Task::done(pulsar(key, mods, text))
}

fn pulsar(key: Key, modifiers: Modifiers, text: Option<String>) -> Message {
    Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers,
        text: text.map(Into::into),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;

    /// Lo que teclean las órdenes, en el orden en que la GUI recibe las teclas.
    fn tecleado(lineas: &[&str]) -> String {
        let lineas: Vec<String> = lineas.iter().map(|l| l.to_string()).collect();
        let Some(flujo) = iced_runtime::task::into_stream(ejecutar_lineas(&lineas)) else { return String::new() };
        let acciones: Vec<_> = iced::futures::executor::block_on(flujo.collect());
        acciones
            .into_iter()
            .filter_map(|a| match a {
                iced_runtime::Action::Output(Message::Event(Event::Keyboard(keyboard::Event::KeyPressed { text, .. }))) => {
                    text.map(|t| t.to_string())
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn las_ordenes_leidas_juntas_teclean_en_orden() {
        // Antes: `texto` (una cadena de teclas) y `tecla enter` iban en paralelo; el Enter se colaba tras la primera
        // letra y la shell recibía «e», Enter, «cho hola».
        assert_eq!(tecleado(&["texto echo hola", "tecla enter"]), "echo hola\r");
        assert_eq!(tecleado(&["texto ab", "texto cd", "tecla enter", "texto ef"]), "abcd\ref");
    }
}
