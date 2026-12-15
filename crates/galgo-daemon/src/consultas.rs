//! Respuestas a las consultas de los programas (DA, DSR/CPR, DECRQM, XTVERSION, teclado kitty, colores OSC) y salida
//! sincronizada (`?2026`). El parser (vendor/vt100, `galgo.rs`) deja las respuestas en una cola; el hilo lector de cada
//! panel las recoge con `respuestas` y las escribe en la entrada del panel. Sin esto crossterm/ratatui (Codex), fish,
//! reedline o neovim esperan una respuesta que nunca llega y siguen tras un tiempo de espera.
use galgo_proto::ColoresTerminal;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// Colores del tema que mandó la ventana (los mismos para todos los paneles).
static COLORES: RwLock<Option<ColoresTerminal>> = RwLock::new(None);

/// Tiempo máximo que se retiene un fotograma sincronizado: si el programa no cierra el `?2026` (se colgó, salió a
/// medias), la pantalla vuelve a verse.
pub const MAX_SINCRONIZADO: Duration = Duration::from_millis(150);

pub fn fijar_colores(c: ColoresTerminal) {
    *COLORES.write().unwrap_or_else(|e| e.into_inner()) = Some(c);
}

fn colores() -> ColoresTerminal {
    COLORES.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// Tope de respuestas que esperan a que haya sitio en la entrada del panel (un programa que pregunta y no lee nunca).
pub const MAX_POR_RESPONDER: usize = 64 * 1024;

/// Deja como mucho `MAX_POR_RESPONDER` bytes, los más recientes.
pub fn recortar(mut b: Vec<u8>) -> Vec<u8> {
    if b.len() > MAX_POR_RESPONDER {
        b.drain(..b.len() - MAX_POR_RESPONDER);
    }
    b
}

/// Recoge las respuestas pendientes del parser y las devuelve como bytes para la entrada del panel (vacío si no hay).
pub fn respuestas(parser: &mut vt100::Parser) -> Vec<u8> {
    let pendientes = parser.screen_mut().tomar_respuestas();
    if pendientes.is_empty() {
        return Vec::new();
    }
    let c = colores();
    let mut out = Vec::new();
    for r in pendientes {
        match r {
            vt100::Respuesta::Bytes(b) => out.extend(b),
            vt100::Respuesta::Color { consulta, bel } => {
                let rgb = match consulta {
                    vt100::ConsultaColor::Texto => c.texto,
                    vt100::ConsultaColor::Fondo => c.fondo,
                    vt100::ConsultaColor::Cursor => c.cursor,
                    vt100::ConsultaColor::Paleta(n) => c.paleta(n),
                };
                out.extend(consulta.respuesta(rgb, bel));
            }
        }
    }
    out
}

/// Salida sincronizada de un panel: mientras el programa dibuja un fotograma (`?2026h` … `?2026l`) no se avisa a los
/// clientes, para que no vean un fotograma a medias (Claude Code, neovim). Si el fotograma no termina en
/// `MAX_SINCRONIZADO`, se avisa igual.
#[derive(Default)]
pub struct Sincronia {
    desde: Option<Instant>,
}

impl Sincronia {
    /// Tras procesar un trozo de salida: `true` si hay que avisar del cambio ahora. Al empezar un fotograma programa
    /// el aviso de rescate por si no termina.
    pub fn avisar(&mut self, sincronizado: bool, gen: &Arc<AtomicU64>, changed: &Arc<Notify>) -> bool {
        if !sincronizado {
            self.desde = None;
            return true;
        }
        match self.desde {
            Some(t) if t.elapsed() >= MAX_SINCRONIZADO => {
                // Fotograma demasiado largo: se muestra y se vuelve a esperar otro tanto.
                self.desde = Some(Instant::now());
                true
            }
            Some(_) => false,
            None => {
                self.desde = Some(Instant::now());
                let (gen, changed) = (Arc::clone(gen), Arc::clone(changed));
                let antes = gen.load(Ordering::SeqCst);
                std::thread::spawn(move || {
                    std::thread::sleep(MAX_SINCRONIZADO);
                    // Si nada avisó desde entonces, el fotograma sigue abierto: se muestra lo que haya.
                    if gen.load(Ordering::SeqCst) == antes {
                        gen.fetch_add(1, Ordering::SeqCst);
                        changed.notify_waiters();
                    }
                });
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU16;

    fn parser() -> vt100::Parser {
        vt100::Parser::new(NonZeroU16::new(24).unwrap(), NonZeroU16::new(80).unwrap(), 0)
    }

    #[test]
    fn responde_con_los_colores_del_tema() {
        let mut p = parser();
        p.process(b"\x1b]11;?\x07\x1b]4;1;?\x1b\\\x1b]4;200;?\x07");
        let d = ColoresTerminal::default();
        let esperado = format!(
            "\x1b]11;rgb:{0:02x}{0:02x}/{1:02x}{1:02x}/{2:02x}{2:02x}\x07\x1b]4;1;rgb:{3:02x}{3:02x}/{4:02x}{4:02x}/{5:02x}{5:02x}\x1b\\\x1b]4;200;rgb:ffff/0000/d7d7\x07",
            d.fondo.0, d.fondo.1, d.fondo.2, d.ansi[1].0, d.ansi[1].1, d.ansi[1].2
        );
        assert_eq!(String::from_utf8(respuestas(&mut p)).unwrap(), esperado);
        assert!(respuestas(&mut p).is_empty(), "una sola vez");
    }

    #[test]
    fn da_y_cpr_salen_en_orden() {
        let mut p = parser();
        p.process(b"hola\x1b[c\x1b[6n\x1b[?2026$p");
        assert_eq!(respuestas(&mut p), b"\x1b[?62;22c\x1b[1;5R\x1b[?2026;2$y");
    }

    #[test]
    fn sincronia_retiene_y_suelta() {
        let gen = Arc::new(AtomicU64::new(1));
        let changed = Arc::new(Notify::new());
        let mut s = Sincronia::default();
        assert!(s.avisar(false, &gen, &changed));
        assert!(!s.avisar(true, &gen, &changed), "empieza el fotograma: no se avisa");
        assert!(!s.avisar(true, &gen, &changed), "sigue el fotograma");
        assert!(s.avisar(false, &gen, &changed), "termina: se avisa");
        // Un fotograma que no termina se suelta solo tras MAX_SINCRONIZADO.
        assert!(!s.avisar(true, &gen, &changed));
        std::thread::sleep(MAX_SINCRONIZADO + Duration::from_millis(100));
        assert_eq!(gen.load(Ordering::SeqCst), 2, "el rescate avisó");
        assert!(s.avisar(true, &gen, &changed), "y un trozo después del plazo también se muestra");
    }
}
