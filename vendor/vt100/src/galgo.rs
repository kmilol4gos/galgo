//! Añadidos de galgo al parser (ver PATCH-GALGO.md, «Fidelidad de la terminal»): respuestas a consultas (DA1/DA2,
//! DSR/CPR, DECRQM, XTVERSION, colores OSC 10/11/12/4, teclado kitty), modos que vt100 0.18 ignoraba (DECAWM,
//! focus reporting, salida sincronizada), juegos de caracteres DEC (líneas de ncurses), tabuladores (HTS/TBC/CHT/CBT)
//! y DECSTR.
//!
//! El parser no escribe en ningún sitio: deja las respuestas en una cola (`Screen::tomar_respuestas`) y quien lo usa
//! (el daemon) las escribe en el PTY del panel. Los colores del tema los conoce el daemon, no el parser: una consulta
//! de color sale como `Respuesta::Color` y el daemon la completa.
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// Respuestas guardadas como mucho: si nadie las recoge (un `Parser` sin PTY), la cola no crece sin límite.
const MAX_RESPUESTAS: usize = 64;
/// Niveles de la pila del teclado kitty por pantalla (la especificación pide un límite).
const MAX_KITTY: usize = 16;
/// Identificación del terminal en XTVERSION.
pub const NOMBRE_TERMINAL: &str = "galgo";

/// Lo que el programa del panel preguntó y hay que escribirle de vuelta por su entrada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Respuesta {
    /// Bytes listos para escribir.
    Bytes(Vec<u8>),
    /// Consulta de un color (OSC 10/11/12/4 con `?`): la completa quien conoce el tema, con el mismo terminador
    /// (`bel`: BEL; si no, ST).
    Color { consulta: ConsultaColor, bel: bool },
}

/// Qué color se consultó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsultaColor {
    /// OSC 10: texto por defecto.
    Texto,
    /// OSC 11: fondo por defecto.
    Fondo,
    /// OSC 12: cursor.
    Cursor,
    /// OSC 4;n: color n de la paleta.
    Paleta(u8),
}

impl ConsultaColor {
    /// La secuencia de respuesta con el color `(r, g, b)`, en el formato de xterm (`rgb:rrrr/gggg/bbbb`).
    #[must_use]
    pub fn respuesta(self, (r, g, b): (u8, u8, u8), bel: bool) -> Vec<u8> {
        let fin = if bel { "\x07" } else { "\x1b\\" };
        let rgb = format!("rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}");
        match self {
            Self::Texto => format!("\x1b]10;{rgb}{fin}"),
            Self::Fondo => format!("\x1b]11;{rgb}{fin}"),
            Self::Cursor => format!("\x1b]12;{rgb}{fin}"),
            Self::Paleta(n) => format!("\x1b]4;{n};{rgb}{fin}"),
        }
        .into_bytes()
    }
}

/// Estado añadido por galgo a cada `Screen`.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// DECAWM (`?7`) desactivado: el texto que no cabe se queda en la última columna.
    pub sin_autowrap: bool,
    /// Focus reporting (`?1004`): la GUI manda `CSI I` / `CSI O` al ganar o perder el foco.
    pub foco: bool,
    /// Salida sincronizada (`?2026`): el programa está a mitad de un fotograma.
    pub sincronizado: bool,
    /// Juego de caracteres DEC Special Graphics en G0 / G1 (`ESC ( 0`, `ESC ) 0`).
    pub g0_graficos: bool,
    pub g1_graficos: bool,
    /// Shift Out (SO, 0x0E): G1 activo hasta Shift In (SI, 0x0F).
    pub shift_out: bool,
    /// Tabuladores puestos a mano; `None` = cada 8 columnas.
    pub tabs: Option<BTreeSet<u16>>,
    /// Pila del teclado kitty: [pantalla principal, alternativa].
    pub kitty: [Vec<u8>; 2],
    /// Respuestas pendientes de escribir al PTY.
    pub respuestas: Vec<Respuesta>,
}

impl Extra {
    pub fn responder(&mut self, r: Respuesta) {
        if self.respuestas.len() < MAX_RESPUESTAS {
            self.respuestas.push(r);
        }
    }

    pub fn responder_bytes(&mut self, s: &str) {
        self.responder(Respuesta::Bytes(s.as_bytes().to_vec()));
    }

    /// Carácter que se pinta: con DEC Special Graphics activo, `` ` ``…`~` son líneas y símbolos.
    pub fn traducir(&self, c: char) -> char {
        let graficos = if self.shift_out { self.g1_graficos } else { self.g0_graficos };
        if graficos { dec_especial(c) } else { c }
    }

    /// Siguiente tabulador a la derecha de `col` (o la última columna).
    pub fn siguiente_tab(&self, col: u16, cols: u16) -> u16 {
        let ultima = cols.saturating_sub(1);
        match &self.tabs {
            None => (col - col % 8).saturating_add(8).min(ultima),
            Some(t) => t.range(col + 1..).next().copied().unwrap_or(ultima).min(ultima),
        }
    }

    /// Tabulador anterior a la izquierda de `col` (o la columna 0).
    pub fn anterior_tab(&self, col: u16) -> u16 {
        if col == 0 {
            return 0;
        }
        match &self.tabs {
            None => (col - 1) - (col - 1) % 8,
            Some(t) => t.range(..col).next_back().copied().unwrap_or(0),
        }
    }

    /// HTS: tabulador en `col`.
    pub fn poner_tab(&mut self, col: u16, cols: u16) {
        self.tabs.get_or_insert_with(|| (8..cols).step_by(8).collect()).insert(col);
    }

    /// TBC: 0 borra el de `col`, 3 todos.
    pub fn borrar_tab(&mut self, modo: u16, col: u16, cols: u16) {
        match modo {
            0 => {
                self.tabs.get_or_insert_with(|| (8..cols).step_by(8).collect()).remove(&col);
            }
            3 => self.tabs = Some(BTreeSet::new()),
            _ => {}
        }
    }

    pub fn kitty_flags(&self, alt: bool) -> u8 {
        self.kitty[usize::from(alt)].last().copied().unwrap_or(0)
    }

    /// `CSI > flags u`: apila.
    pub fn kitty_push(&mut self, alt: bool, flags: u8) {
        let pila = &mut self.kitty[usize::from(alt)];
        if pila.len() >= MAX_KITTY {
            pila.remove(0);
        }
        pila.push(flags & 0b1_1111);
    }

    /// `CSI < n u`: desapila n (por defecto 1).
    pub fn kitty_pop(&mut self, alt: bool, n: u16) {
        let pila = &mut self.kitty[usize::from(alt)];
        let n = usize::from(n.max(1)).min(pila.len());
        pila.truncate(pila.len() - n);
    }

    /// `CSI = flags ; modo u`: 1 pone, 2 añade, 3 quita.
    pub fn kitty_set(&mut self, alt: bool, flags: u8, modo: u16) {
        let actual = self.kitty_flags(alt);
        let nuevo = match modo {
            2 => actual | flags,
            3 => actual & !flags,
            _ => flags,
        } & 0b1_1111;
        let pila = &mut self.kitty[usize::from(alt)];
        match pila.last_mut() {
            Some(f) => *f = nuevo,
            None => pila.push(nuevo),
        }
    }
}

/// DEC Special Graphics: lo que ncurses usa para las cajas (`ESC ( 0` y luego `lqqk`, `x`, `mqqj`).
pub fn dec_especial(c: char) -> char {
    match c {
        '`' => '◆',
        'a' => '▒',
        'b' => '␉',
        'c' => '␌',
        'd' => '␍',
        'e' => '␊',
        'f' => '°',
        'g' => '±',
        'h' => '␤',
        'i' => '␋',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' => '⎺',
        'p' => '⎻',
        'q' => '─',
        'r' => '⎼',
        's' => '⎽',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        _ => c,
    }
}

use crate::screen::{
    WrappedScreen, MODE_ALTERNATE_SCREEN, MODE_APPLICATION_CURSOR,
    MODE_APPLICATION_KEYPAD, MODE_BRACKETED_PASTE, MODE_HIDE_CURSOR,
};

/// Primer valor de un parámetro (0 si falta).
fn p(params: &vte::Params, i: usize) -> u16 {
    params.iter().nth(i).and_then(|x| x.first().copied()).unwrap_or(0)
}

impl<CB: crate::Callbacks> WrappedScreen<CB> {
    /// Secuencias CSI que añade galgo. `true` si la trató.
    pub(crate) fn csi_galgo(
        &mut self,
        params: &vte::Params,
        intermediates: &[u8],
        c: char,
    ) -> bool {
        let alt = self.screen.mode(MODE_ALTERNATE_SCREEN);
        match (intermediates, c) {
            // DA1: VT220 con color ANSI (lo mismo que Ghostty).
            ([], 'c') if p(params, 0) == 0 => {
                self.screen.extra.responder_bytes("\x1b[?62;22c");
            }
            // DA2: tipo 1 (VT220), versión 10, sin ROM.
            ([b'>'], 'c') if p(params, 0) == 0 => {
                self.screen.extra.responder_bytes("\x1b[>1;10;0c");
            }
            // XTVERSION.
            ([b'>'], 'q') if p(params, 0) == 0 => {
                let r = format!("\x1bP>|{NOMBRE_TERMINAL}\x1b\\");
                self.screen.extra.responder_bytes(&r);
            }
            // DSR: estado y posición del cursor.
            ([], 'n') => match p(params, 0) {
                5 => self.screen.extra.responder_bytes("\x1b[0n"),
                6 => {
                    let (fila, col) = self.cursor_1();
                    self.screen.extra.responder_bytes(&format!("\x1b[{fila};{col}R"));
                }
                _ => return false,
            },
            ([b'?'], 'n') if p(params, 0) == 6 => {
                let (fila, col) = self.cursor_1();
                self.screen.extra.responder_bytes(&format!("\x1b[?{fila};{col}R"));
            }
            // DECRQM privado y ANSI.
            ([b'?', b'$'], 'p') => {
                let n = p(params, 0);
                let v = self.estado_modo_privado(n);
                self.screen.extra.responder_bytes(&format!("\x1b[?{n};{v}$y"));
            }
            ([b'$'], 'p') => {
                let n = p(params, 0);
                // IRM (4) y LNM (20) existen y están apagados; el resto no se conoce.
                let v = if matches!(n, 4 | 20) { 2 } else { 0 };
                self.screen.extra.responder_bytes(&format!("\x1b[{n};{v}$y"));
            }
            // DECSTR: reinicio suave.
            ([b'!'], 'p') => self.decstr(),
            // XTWINOPS 18: tamaño del área de texto en caracteres.
            ([], 't') if p(params, 0) == 18 => {
                let (filas, cols) = self.screen.size();
                self.screen.extra.responder_bytes(&format!("\x1b[8;{filas};{cols}t"));
            }
            // Tabuladores: TBC, CHT, CBT.
            ([], 'g') => {
                let cols = self.screen.grid().size().cols();
                let col = self.screen.grid().pos().col;
                self.screen.extra.borrar_tab(p(params, 0), col, cols);
            }
            ([], 'I') => {
                for _ in 0..p(params, 0).max(1) {
                    self.tab();
                }
            }
            ([], 'Z') => {
                for _ in 0..p(params, 0).max(1) {
                    let col = self.screen.grid().pos().col;
                    let anterior = self.screen.extra.anterior_tab(col);
                    self.screen.grid_mut().col_set(anterior);
                }
            }
            // Teclado kitty: consulta, apilar, desapilar, poner.
            ([b'?'], 'u') => {
                let f = self.screen.extra.kitty_flags(alt);
                self.screen.extra.responder_bytes(&format!("\x1b[?{f}u"));
            }
            ([b'>'], 'u') => {
                let f = u8::try_from(p(params, 0)).unwrap_or(0);
                self.screen.extra.kitty_push(alt, f);
            }
            ([b'<'], 'u') => self.screen.extra.kitty_pop(alt, p(params, 0)),
            ([b'='], 'u') => {
                let f = u8::try_from(p(params, 0)).unwrap_or(0);
                self.screen.extra.kitty_set(alt, f, p(params, 1));
            }
            _ => return false,
        }
        true
    }

    /// Escapes que añade galgo (juegos de caracteres, HTS). `true` si lo trató.
    pub(crate) fn esc_galgo(&mut self, intermediates: &[u8], b: u8) -> bool {
        match (intermediates, b) {
            ([b'('], b'0') => self.screen.extra.g0_graficos = true,
            ([b'('], _) => self.screen.extra.g0_graficos = false,
            ([b')'], b'0') => self.screen.extra.g1_graficos = true,
            ([b')'], _) => self.screen.extra.g1_graficos = false,
            ([], b'H') => {
                let cols = self.screen.grid().size().cols();
                let col = self.screen.grid().pos().col;
                self.screen.extra.poner_tab(col, cols);
            }
            _ => return false,
        }
        true
    }

    /// SO / SI: G1 o G0.
    pub(crate) fn shift(&mut self, fuera: bool) {
        self.screen.extra.shift_out = fuera;
    }

    /// OSC que añade galgo: consultas de color (10/11/12 y 4;n con `?`). `true` si lo trató.
    pub(crate) fn osc_galgo(&mut self, params: &[&[u8]], bel: bool) -> bool {
        let consulta = |c: ConsultaColor| Respuesta::Color { consulta: c, bel };
        match params {
            [b"10", b"?"] => self.screen.extra.responder(consulta(ConsultaColor::Texto)),
            [b"11", b"?"] => self.screen.extra.responder(consulta(ConsultaColor::Fondo)),
            [b"12", b"?"] => self.screen.extra.responder(consulta(ConsultaColor::Cursor)),
            [b"4", resto @ ..] if !resto.is_empty() => {
                let mut algo = false;
                for par in resto.chunks(2) {
                    if let [n, b"?"] = par {
                        let n = core::str::from_utf8(n).ok().and_then(|n| n.parse::<u8>().ok());
                        if let Some(n) = n {
                            self.screen.extra.responder(consulta(ConsultaColor::Paleta(n)));
                            algo = true;
                        }
                    }
                }
                return algo;
            }
            _ => return false,
        }
        true
    }

    /// Cursor en coordenadas de 1 (la columna pendiente de salto de línea cuenta como la última).
    fn cursor_1(&self) -> (u16, u16) {
        let (fila, col) = self.screen.cursor_position();
        let cols = self.screen.size().1.get();
        (fila + 1, col.min(cols.saturating_sub(1)) + 1)
    }

    /// Valor de DECRQM para un modo privado: 1 activo, 2 inactivo, 0 desconocido.
    fn estado_modo_privado(&self, n: u16) -> u8 {
        use crate::{MouseProtocolEncoding as E, MouseProtocolMode as M};
        let s = &self.screen;
        let v = |b: bool| if b { 1 } else { 2 };
        match n {
            1 => v(s.mode(MODE_APPLICATION_CURSOR)),
            6 => v(s.grid().origin_mode()),
            7 => v(!s.extra.sin_autowrap),
            9 => v(s.mouse_protocol_mode() == M::Press),
            25 => v(!s.mode(MODE_HIDE_CURSOR)),
            47 | 1047 | 1049 => v(s.mode(MODE_ALTERNATE_SCREEN)),
            66 => v(s.mode(MODE_APPLICATION_KEYPAD)),
            1000 => v(s.mouse_protocol_mode() == M::PressRelease),
            1002 => v(s.mouse_protocol_mode() == M::ButtonMotion),
            1003 => v(s.mouse_protocol_mode() == M::AnyMotion),
            1004 => v(s.extra.foco),
            1005 => v(s.mouse_protocol_encoding() == E::Utf8),
            1006 => v(s.mouse_protocol_encoding() == E::Sgr),
            2004 => v(s.mode(MODE_BRACKETED_PASTE)),
            2026 => v(s.extra.sincronizado),
            _ => 0,
        }
    }

    /// DECSTR (`CSI ! p`): modos, atributos, márgenes y juegos de caracteres a su valor inicial, sin borrar la
    /// pantalla.
    fn decstr(&mut self) {
        let s = &mut self.screen;
        s.clear_mode(MODE_HIDE_CURSOR);
        s.clear_mode(MODE_APPLICATION_CURSOR);
        s.clear_mode(MODE_APPLICATION_KEYPAD);
        s.attrs = crate::attrs::Attrs::default();
        let filas = s.grid().size().rows();
        let pos = s.grid().pos();
        s.grid_mut().set_origin_mode(false);
        s.grid_mut().set_scroll_region(0, filas.saturating_sub(1));
        s.grid_mut().set_pos(pos);
        s.extra.sin_autowrap = false;
        s.extra.g0_graficos = false;
        s.extra.g1_graficos = false;
        s.extra.shift_out = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::num::NonZeroU16;

    fn parser(filas: u16, cols: u16) -> crate::Parser {
        crate::Parser::new(NonZeroU16::new(filas).unwrap(), NonZeroU16::new(cols).unwrap(), 100)
    }

    fn respuestas(p: &mut crate::Parser) -> Vec<u8> {
        let mut out = Vec::new();
        for r in p.screen_mut().tomar_respuestas() {
            match r {
                Respuesta::Bytes(b) => out.extend(b),
                Respuesta::Color { consulta, bel } => out.extend(consulta.respuesta((0x12, 0x34, 0x56), bel)),
            }
        }
        out
    }

    fn responde(entrada: &[u8], esperado: &str) {
        let mut p = parser(24, 80);
        p.process(b"abc\r\nde");
        p.process(entrada);
        assert_eq!(String::from_utf8(respuestas(&mut p)).unwrap(), esperado, "{entrada:?}");
    }

    #[test]
    fn da1_da2_y_xtversion() {
        responde(b"\x1b[c", "\x1b[?62;22c");
        responde(b"\x1b[0c", "\x1b[?62;22c");
        responde(b"\x1b[>c", "\x1b[>1;10;0c");
        responde(b"\x1b[>0c", "\x1b[>1;10;0c");
        responde(b"\x1b[>q", "\x1bP>|galgo\x1b\\");
    }

    #[test]
    fn dsr_y_cpr() {
        responde(b"\x1b[5n", "\x1b[0n");
        responde(b"\x1b[6n", "\x1b[2;3R");
        responde(b"\x1b[?6n", "\x1b[?2;3R");
        // Con el cursor pendiente de saltar de línea (tras escribir la última columna) cuenta la última columna.
        let mut p = parser(2, 4);
        p.process(b"abcd\x1b[6n");
        assert_eq!(respuestas(&mut p), b"\x1b[1;4R");
    }

    #[test]
    fn decrqm() {
        responde(b"\x1b[?2026$p", "\x1b[?2026;2$y");
        responde(b"\x1b[?2026h\x1b[?2026$p", "\x1b[?2026;1$y");
        responde(b"\x1b[?2004h\x1b[?2004$p", "\x1b[?2004;1$y");
        responde(b"\x1b[?7$p", "\x1b[?7;1$y");
        responde(b"\x1b[?1$p", "\x1b[?1;2$y");
        responde(b"\x1b[?1049h\x1b[?1049$p", "\x1b[?1049;1$y");
        responde(b"\x1b[?9999$p", "\x1b[?9999;0$y");
        responde(b"\x1b[4$p", "\x1b[4;2$y");
    }

    #[test]
    fn colores_osc_con_bel_y_con_st() {
        responde(b"\x1b]11;?\x07", "\x1b]11;rgb:1212/3434/5656\x07");
        responde(b"\x1b]10;?\x1b\\", "\x1b]10;rgb:1212/3434/5656\x1b\\");
        responde(b"\x1b]12;?\x07", "\x1b]12;rgb:1212/3434/5656\x07");
        responde(b"\x1b]4;1;?;2;?\x07", "\x1b]4;1;rgb:1212/3434/5656\x07\x1b]4;2;rgb:1212/3434/5656\x07");
        // Poner un color no es una consulta: no responde.
        responde(b"\x1b]11;#000000\x07", "");
    }

    #[test]
    fn xtwinops_18() {
        responde(b"\x1b[18t", "\x1b[8;24;80t");
    }

    #[test]
    fn la_cola_de_respuestas_tiene_tope() {
        let mut p = parser(24, 80);
        for _ in 0..1000 {
            p.process(b"\x1b[c");
        }
        assert_eq!(p.screen_mut().tomar_respuestas().len(), MAX_RESPUESTAS);
        assert!(p.screen_mut().tomar_respuestas().is_empty(), "se vacía al tomarla");
    }

    #[test]
    fn modos_de_cursor_teclado_foco_y_sincronizado() {
        let mut p = parser(24, 80);
        assert!(!p.screen().application_cursor() && !p.screen().application_keypad());
        p.process(b"\x1b[?1h\x1b=");
        assert!(p.screen().application_cursor() && p.screen().application_keypad());
        p.process(b"\x1b[?1l\x1b>");
        assert!(!p.screen().application_cursor() && !p.screen().application_keypad());
        p.process(b"\x1b[?1004h\x1b[?2026h");
        assert!(p.screen().foco_reportado() && p.screen().salida_sincronizada());
        p.process(b"\x1b[?1004l\x1b[?2026l");
        assert!(!p.screen().foco_reportado() && !p.screen().salida_sincronizada());
        p.process(b"\x1b[5 q");
        assert_eq!(p.screen().cursor_style(), crate::CursorStyle::BlinkVerticalBar);
        p.process(b"\x1b[2 q");
        assert_eq!(p.screen().cursor_style(), crate::CursorStyle::SteadyBlock);
    }

    #[test]
    fn decawm_apagado_escribe_sobre_la_ultima_columna() {
        let mut p = parser(3, 5);
        p.process(b"\x1b[?7labcdefg");
        assert_eq!(p.screen().contents(), "abcdg");
        assert_eq!(p.screen().cursor_position(), (0, 4));
        p.process(b"\x1b[?7h\r\n12345678");
        assert_eq!(p.screen().contents(), "abcdg\n12345678", "con DECAWM vuelve a partir (fila envuelta)");
    }

    #[test]
    fn dec_special_graphics_dibuja_cajas() {
        let mut p = parser(3, 10);
        p.process(b"\x1b(0lqqk\r\nx  x\r\nmqqj\x1b(B");
        assert_eq!(p.screen().contents(), "┌──┐\n│  │\n└──┘");
        p.process(b"\r\x1b[2Aq");
        assert_eq!(p.screen().contents(), "q──┐\n│  │\n└──┘", "ESC ( B vuelve a ASCII");
        // G1 con SO / SI.
        let mut p = parser(1, 10);
        p.process(b"\x1b)0a\x0eq\x0fq");
        assert_eq!(p.screen().contents(), "a─q");
    }

    #[test]
    fn tabuladores_hts_tbc_cht_cbt() {
        let mut p = parser(2, 40);
        p.process(b"\tX");
        assert_eq!(p.screen().cursor_position(), (0, 9), "por defecto cada 8");
        p.process(b"\r\x1b[3g\x1b[5G\x1bH\x1b[12G\x1bH\r\ta\tb\tc");
        assert_eq!(p.screen().contents(), "    a   X  b                           c");
        p.process(b"\r\n\x1b[3g\tZ");
        assert_eq!(p.screen().cursor_position(), (1, 40), "sin tabuladores va a la última columna");
        let mut p = parser(1, 40);
        p.process(b"\x1b[2Ia\x1b[Zb");
        assert_eq!(p.screen().contents(), "                b");
        assert_eq!(p.screen().cursor_position(), (0, 17));
    }

    #[test]
    fn decstr_reinicia_modos_sin_borrar() {
        let mut p = parser(5, 20);
        p.process(b"\x1b[2;4rhola\x1b[?25l\x1b[?1h\x1b=\x1b[?7l\x1b[1;31m\x1b(0\x1b[!p");
        let s = p.screen();
        assert!(!s.hide_cursor() && !s.application_cursor() && !s.application_keypad() && s.autowrap());
        assert_eq!(s.contents(), "hola");
        p.process(b"q");
        assert_eq!(p.screen().contents(), "holaq", "vuelve a ASCII");
        assert!(!p.screen().cell(0, 4).unwrap().bold());
    }

    #[test]
    fn truecolor_con_dos_puntos() {
        let mut p = parser(1, 20);
        p.process(b"\x1b[38:2::10:20:30ma\x1b[48:2:1:2:3mb\x1b[38:2:7:8:9mc\x1b[38;2;4;5;6md");
        let s = p.screen();
        assert_eq!(s.cell(0, 0).unwrap().fgcolor(), crate::Color::Rgb(10, 20, 30));
        assert_eq!(s.cell(0, 1).unwrap().bgcolor(), crate::Color::Rgb(1, 2, 3));
        assert_eq!(s.cell(0, 2).unwrap().fgcolor(), crate::Color::Rgb(7, 8, 9));
        assert_eq!(s.cell(0, 3).unwrap().fgcolor(), crate::Color::Rgb(4, 5, 6));
    }

    #[test]
    fn subrayados_con_estilo_color_y_sobrerrayado() {
        let mut p = parser(1, 20);
        p.process(b"\x1b[4ma\x1b[4:3mb\x1b[21mc\x1b[4:4md\x1b[4:5me\x1b[4:0mf\x1b[4;58:2::255:0:0mg\x1b[58;5;9mh\x1b[59mi\x1b[24;53mj\x1b[55mk");
        let s = p.screen();
        let c = |i| s.cell(0, i).unwrap();
        let estilos: Vec<u8> = (0..11).map(|i| c(i).subrayado()).collect();
        assert_eq!(estilos, [1, 3, 2, 4, 5, 0, 1, 1, 1, 0, 0]);
        assert!(c(1).underline() && !c(5).underline());
        assert_eq!(c(6).ul_color(), crate::Color::Rgb(255, 0, 0));
        assert_eq!(c(7).ul_color(), crate::Color::Idx(9));
        assert_eq!(c(8).ul_color(), crate::Color::Default);
        assert!(c(9).overline() && !c(10).overline());
        // El formato que reconstruye la pantalla conserva el estilo y el color.
        let formateado = s.contents_formatted();
        let mut q = parser(1, 20);
        q.process(formateado.as_bytes());
        for i in 0..11 {
            let (a, b) = (s.cell(0, i).unwrap(), q.screen().cell(0, i).unwrap());
            assert_eq!((a.subrayado(), a.ul_color(), a.overline()), (b.subrayado(), b.ul_color(), b.overline()), "celda {i}");
        }
    }

    #[test]
    fn teclado_kitty_pila_por_pantalla() {
        let mut p = parser(5, 20);
        responde(b"\x1b[?u", "\x1b[?0u");
        p.process(b"\x1b[>1u");
        assert_eq!(p.screen().teclado_kitty(), 1);
        p.process(b"\x1b[>3u\x1b[?u");
        assert_eq!(respuestas(&mut p), b"\x1b[?3u");
        p.process(b"\x1b[<u");
        assert_eq!(p.screen().teclado_kitty(), 1);
        p.process(b"\x1b[=4;2u");
        assert_eq!(p.screen().teclado_kitty(), 5);
        p.process(b"\x1b[=1;3u");
        assert_eq!(p.screen().teclado_kitty(), 4);
        // La pantalla alternativa tiene su pila.
        p.process(b"\x1b[?1049h");
        assert_eq!(p.screen().teclado_kitty(), 0);
        p.process(b"\x1b[>1u");
        assert_eq!(p.screen().teclado_kitty(), 1);
        p.process(b"\x1b[?1049l");
        assert_eq!(p.screen().teclado_kitty(), 4);
        p.process(b"\x1b[<10u");
        assert_eq!(p.screen().teclado_kitty(), 0);
    }
}
