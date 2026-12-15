//! Vista por diferencias: en una suscripción con `diff`, el daemon manda solo las filas que cambiaron respecto a la
//! vista anterior de esa conexión, y cuántas filas subió la pantalla (la salida que avanza desplaza todo hacia arriba:
//! sin eso, cada fila «cambia»). El cliente reconstruye la vista completa con `aplicar`.
use crate::{Run, Snapshot};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    /// `gen` de la vista a la que se aplica.
    pub base: u64,
    /// La vista nueva sin sus líneas (`lines` va vacío): cursor, modos, historial, `wrapped`…
    pub cabecera: Snapshot,
    /// Filas que subió el contenido: la fila `i` nueva es la `i + sube` anterior, salvo las de `filas`.
    pub sube: u16,
    /// (fila, contenido) de las filas que no salen de la anterior desplazada.
    pub filas: Vec<(u16, Vec<Run>)>,
}

fn huella(fila: &[Run]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fila.hash(&mut h);
    h.finish()
}

/// Diferencias de `nueva` respecto a `anterior`. `None` si no se puede expresar así (otro tamaño): va la vista entera.
pub fn calcular(anterior: &Snapshot, nueva: &Snapshot) -> Option<Delta> {
    let n = nueva.lines.len();
    if anterior.lines.len() != n || anterior.rows != nueva.rows || anterior.cols != nueva.cols {
        return None;
    }
    let ha: Vec<u64> = anterior.lines.iter().map(|f| huella(f)).collect();
    let hn: Vec<u64> = nueva.lines.iter().map(|f| huella(f)).collect();
    // El desplazamiento que más filas deja iguales (a igualdad, el menor). Las huellas ahorran comparar texto.
    let mut sube = 0;
    let mut mejor = (0..n).filter(|&i| hn[i] == ha[i]).count();
    for k in 1..n {
        if n - k <= mejor {
            break;
        }
        let iguales = (0..n - k).filter(|&i| hn[i] == ha[i + k]).count();
        if iguales > mejor {
            mejor = iguales;
            sube = k;
        }
    }
    let filas = (0..n)
        .filter(|&i| anterior.lines.get(i + sube).map_or(true, |f| *f != nueva.lines[i]))
        .map(|i| (i as u16, nueva.lines[i].clone()))
        .collect();
    let mut cabecera = nueva.clone();
    cabecera.lines = Vec::new();
    Some(Delta { base: anterior.gen, cabecera, sube: sube as u16, filas })
}

/// La vista completa que describe `d` sobre `anterior`. `None` si `d` no es para esa vista.
pub fn aplicar(anterior: &Snapshot, d: Delta) -> Option<Snapshot> {
    let n = anterior.lines.len();
    if d.base != anterior.gen || d.cabecera.rows != anterior.rows || d.cabecera.cols != anterior.cols || d.sube as usize > n {
        return None;
    }
    let k = d.sube as usize;
    let mut lines: Vec<Vec<Run>> = (0..n).map(|i| anterior.lines.get(i + k).cloned().unwrap_or_default()).collect();
    for (i, f) in d.filas {
        *lines.get_mut(i as usize)? = f;
    }
    let mut snap = d.cabecera;
    snap.lines = lines;
    Some(snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vista(gen: u64, filas: &[&str]) -> Snapshot {
        Snapshot {
            gen,
            rows: filas.len() as u16,
            cols: 20,
            cursor: (0, 0),
            cursor_hidden: false,
            lines: filas.iter().map(|t| if t.is_empty() { vec![] } else { vec![Run { t: t.to_string(), fg: crate::Color::Default, bg: crate::Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() }] }).collect(),
            scrollback: 0,
            scrollback_max: 0,
            bracketed_paste: false,
            wrapped: vec![],
            mouse: Default::default(),
            mouse_sgr: false,
            alt_screen: false,
            portapapeles: None,
            historia: None,
            epoca: 0,
            ..Default::default()
        }
    }

    /// La salida que avanza dos líneas: van solo las dos nuevas, y se reconstruye la vista exacta.
    #[test]
    fn la_salida_que_avanza_manda_solo_las_lineas_nuevas() {
        let a = vista(1, &["l1", "l2", "l3", "l4", "l5"]);
        let b = vista(2, &["l3", "l4", "l5", "l6", "l7"]);
        let d = calcular(&a, &b).unwrap();
        assert_eq!(d.sube, 2);
        assert_eq!(d.filas.len(), 2);
        assert_eq!(aplicar(&a, d).unwrap(), b);
    }

    /// Una tecla cambia una fila: va esa sola, sin desplazamiento.
    #[test]
    fn una_tecla_manda_una_fila() {
        let a = vista(1, &["$ ", "", "", ""]);
        let b = vista(2, &["$ l", "", "", ""]);
        let d = calcular(&a, &b).unwrap();
        assert_eq!((d.sube, d.filas.len()), (0, 1));
        assert_eq!(aplicar(&a, d).unwrap(), b);
    }

    /// Pantalla completamente distinta, otro tamaño o una base que no es la del cliente.
    #[test]
    fn lo_que_no_se_puede_aplicar_se_rechaza() {
        let a = vista(1, &["a", "b", "c"]);
        let b = vista(2, &["x", "y", "z"]);
        let d = calcular(&a, &b).unwrap();
        assert_eq!(d.filas.len(), 3);
        assert_eq!(aplicar(&a, d.clone()).unwrap(), b);
        assert!(aplicar(&vista(9, &["a", "b", "c"]), d).is_none(), "otra base");
        assert!(calcular(&a, &vista(3, &["a", "b"])).is_none(), "otro tamaño");
    }

    /// Cualquier par de vistas del mismo tamaño se reconstruye exacto (filas repetidas y vacías incluidas).
    #[test]
    fn la_reconstruccion_es_exacta() {
        let filas = ["", "a", "b", "", "a", "c", "", ""];
        for x in 0..40u64 {
            let ea: Vec<&str> = (0..6).map(|i| filas[((x * 7 + i * 3) % 8) as usize]).collect();
            let eb: Vec<&str> = (0..6).map(|i| filas[((x * 5 + i * 11 + 1) % 8) as usize]).collect();
            let (a, b) = (vista(x, &ea), vista(x + 1, &eb));
            assert_eq!(aplicar(&a, calcular(&a, &b).unwrap()).unwrap(), b, "{ea:?} → {eb:?}");
        }
    }
}
