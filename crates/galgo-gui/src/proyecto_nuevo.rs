//! Proyecto nuevo: solo el nombre. La carpeta no se pide: sale de la terminal enfocada al pulsar ⌘N (si no es la
//! carpeta personal) o de la personal, y luego sigue a la terminal del proyecto hasta que se fija. Lógica pura (sin GUI).

use std::path::{Path, PathBuf};

/// Largo máximo de un nombre de proyecto.
const MAX_NOMBRE: usize = 40;

/// Un proyecto nuevo en preparación: el nombre que escribe la persona y la carpeta en que nacerá su terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Borrador {
    pub nombre: String,
    pub carpeta: String,
    /// Lo que falló al crear (nombre vacío o repetido). Se muestra bajo el campo.
    pub error: Option<String>,
}

impl Borrador {
    pub fn nuevo(carpeta: String) -> Self {
        Self { carpeta, ..Self::default() }
    }

    /// Lo que escribe la persona entra en el nombre; escribir quita el error anterior.
    pub fn escribir(&mut self, texto: &str) {
        self.error = None;
        self.nombre.push_str(texto);
    }

    pub fn borrar(&mut self) {
        self.error = None;
        self.nombre.pop();
    }
}

/// La carpeta en que nace el proyecto: la de la terminal enfocada si existe y no es la personal; si no, la personal.
pub fn carpeta_de_partida(enfocada: Option<&str>, home: &Path) -> PathBuf {
    match enfocada.map(PathBuf::from) {
        Some(ruta) if ruta.is_dir() && !es_personal(&ruta, home) => ruta,
        _ => home.to_path_buf(),
    }
}

/// ¿Es la carpeta personal? Se avisa (no se impide): los agentes podrán tocar todos tus archivos.
pub fn es_personal(ruta: &Path, home: &Path) -> bool {
    let h = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let r = ruta.canonicalize().unwrap_or_else(|_| ruta.to_path_buf());
    r == h
}

/// El nombre que se usará: sin control, recortado y sin repetir uno que ya hay. Vacío o repetido es un error.
pub fn nombre_libre(texto: &str, ocupados: &[&str]) -> Result<String, String> {
    let limpio: String = texto.trim().chars().filter(|c| !c.is_control()).take(MAX_NOMBRE).collect();
    if limpio.is_empty() {
        return Err("escribe un nombre para el proyecto".into());
    }
    if ocupados.contains(&limpio.as_str()) {
        return Err(format!("ya hay un proyecto que se llama «{limpio}»"));
    }
    Ok(limpio)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casa(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("galgo-pn-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Development/nexo")).unwrap();
        d
    }

    #[test]
    fn el_nombre_se_limpia_y_no_admite_vacios_ni_repetidos() {
        assert_eq!(nombre_libre("  tienda  ", &[]), Ok("tienda".into()), "recorta los espacios");
        assert!(nombre_libre("   ", &[]).unwrap_err().contains("escribe un nombre"), "vacío es un error");
        assert!(nombre_libre("nexo", &["nexo", "otro"]).unwrap_err().contains("ya hay un proyecto"), "repetido es un error");
        assert_eq!(nombre_libre("Nexo", &["nexo"]), Ok("Nexo".into()), "distinto de mayúsculas no es repetido");
        assert_eq!(nombre_libre(&"x".repeat(60), &[]).unwrap().chars().count(), MAX_NOMBRE, "recorta a 40");
    }

    #[test]
    fn la_carpeta_de_partida_es_la_enfocada_si_no_es_la_personal() {
        let h = casa("partida");
        let trabajo = h.join("Development/nexo");
        assert_eq!(carpeta_de_partida(Some(trabajo.to_str().unwrap()), &h), trabajo, "una carpeta de trabajo se hereda");
        assert_eq!(carpeta_de_partida(Some(h.to_str().unwrap()), &h), h, "la personal, por defecto");
        assert_eq!(carpeta_de_partida(Some("/no/existe/jamas"), &h), h, "una ruta que ya no existe cae en la personal");
        assert_eq!(carpeta_de_partida(None, &h), h, "sin terminal enfocada, la personal");
        assert!(es_personal(&h, &h) && !es_personal(&trabajo, &h));
        std::fs::remove_dir_all(&h).ok();
    }
}
