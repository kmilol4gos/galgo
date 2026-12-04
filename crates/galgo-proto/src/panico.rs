//! Hook de pánico común al daemon y a la GUI: antes de salir, el motivo (dónde, qué, en qué hilo y cuándo) queda en un
//! log que se puede leer después. La GUI no tiene stderr visible cuando la abre el Finder; el daemon sí (galgod.log),
//! pero la línea lleva la hora y el hilo, que el mensaje por defecto no trae.
use std::io::Write;
use std::path::PathBuf;

/// La línea que se escribe para un pánico.
pub fn linea(programa: &str, unix: u64, hilo: &str, donde: &str, que: &str) -> String {
    let que: String = que.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("{programa} [unix {unix}] PÁNICO en el hilo «{hilo}», {donde}: {que}")
}

/// Instala el hook. `ruta`: archivo donde añadir la línea (además de stderr). Conserva el hook anterior (que imprime
/// el mensaje habitual y, con RUST_BACKTRACE, la traza).
pub fn instalar(programa: &'static str, ruta: Option<PathBuf>) {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let que = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(sin mensaje)".into());
        let donde = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_else(|| "lugar desconocido".into());
        let hilo = std::thread::current().name().unwrap_or("sin nombre").to_string();
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let l = linea(programa, unix, &hilo, &donde, &que);
        eprintln!("{l}");
        if let Some(r) = &ruta {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(r) {
                let _ = writeln!(f, "{l}");
                let _ = f.sync_all();
            }
        }
        anterior(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_linea_dice_donde_que_hilo_y_cuando_sin_controles() {
        assert_eq!(
            linea("galgo-gui", 7, "main", "src/main.rs:10:5", "índice fuera\nde rango\u{1b}[2J"),
            "galgo-gui [unix 7] PÁNICO en el hilo «main», src/main.rs:10:5: índice fuera de rango [2J"
        );
    }

    /// Un pánico real deja su línea en el archivo antes de que el hilo muera.
    #[test]
    fn un_panico_deja_su_linea_en_el_archivo() {
        let ruta = std::env::temp_dir().join(format!("galgo-panico-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        instalar("prueba", Some(ruta.clone()));
        let h = std::thread::Builder::new().name("hilo-que-cae".into()).spawn(|| panic!("a propósito")).unwrap();
        assert!(h.join().is_err());
        let _ = std::panic::take_hook();
        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert!(texto.contains("prueba [unix ") && texto.contains("PÁNICO en el hilo «hilo-que-cae»") && texto.contains(": a propósito"), "{texto}");
        let _ = std::fs::remove_file(&ruta);
    }
}
