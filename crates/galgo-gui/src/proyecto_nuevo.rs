//! Carpeta de un proyecto nuevo: completar la ruta con Tab, validarla y avisar si es la carpeta personal. Lógica pura
//! (sin GUI). Las rutas se escriben como las vería la persona: `~` por su carpeta personal.

use std::path::{Path, PathBuf};

/// Un proyecto nuevo en preparación: nombre y carpeta, con el foco en uno de los dos campos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Borrador {
    pub nombre: String,
    pub carpeta: String,
    /// `true` si el foco está en la carpeta (el texto y Tab van a la ruta); `false`, en el nombre.
    pub en_carpeta: bool,
    /// Lo que falló al crear (una ruta que no existe, un nombre vacío). Se muestra en el campo.
    pub error: Option<String>,
}

impl Borrador {
    pub fn nuevo(carpeta: String) -> Self {
        Self { carpeta, ..Self::default() }
    }

    /// Lo que escribe la persona entra en el campo enfocado; escribir quita el error anterior.
    pub fn escribir(&mut self, texto: &str) {
        self.error = None;
        self.campo().push_str(texto);
    }

    pub fn borrar(&mut self) {
        self.error = None;
        self.campo().pop();
    }

    pub fn campo(&mut self) -> &mut String {
        if self.en_carpeta { &mut self.carpeta } else { &mut self.nombre }
    }
}

/// Expande `~` y `~/…` con la carpeta personal. Lo demás tal cual.
pub fn expandir(texto: &str, home: &Path) -> PathBuf {
    if texto == "~" {
        return home.to_path_buf();
    }
    match texto.strip_prefix("~/") {
        Some(resto) => home.join(resto),
        None => PathBuf::from(texto),
    }
}

/// Lo que se muestra: la ruta absoluta con `~` si cae dentro de la carpeta personal.
pub fn mostrar(ruta: &Path, home: &Path) -> String {
    match ruta.strip_prefix(home) {
        Ok(resto) if resto.as_os_str().is_empty() => "~".to_string(),
        Ok(resto) => format!("~/{}", resto.display()),
        Err(_) => ruta.display().to_string(),
    }
}

/// Valida la carpeta escrita: debe existir y ser un directorio. Devuelve la ruta absoluta (sin barra final).
pub fn validar(texto: &str, home: &Path) -> Result<PathBuf, String> {
    let limpio = texto.trim();
    if limpio.is_empty() {
        return Err("escribe la carpeta donde trabajarán los agentes".into());
    }
    let ruta = expandir(limpio, home);
    let ruta = if ruta.is_absolute() { ruta } else { home.join(ruta) };
    if !ruta.is_dir() {
        return Err(format!("no existe la carpeta «{limpio}»"));
    }
    let ruta = ruta.canonicalize().unwrap_or(ruta);
    Ok(ruta)
}

/// ¿Es la carpeta personal? Se avisa (no se impide): los agentes podrán tocar todos tus archivos.
pub fn es_personal(ruta: &Path, home: &Path) -> bool {
    let h = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    ruta == h || ruta == home
}

/// Tab: completa la última parte de la ruta con los directorios que empiezan igual. Un solo candidato lo completa con su
/// barra final; varios completan su prefijo común. Sin candidatos, el texto no cambia.
pub fn completar(texto: &str, home: &Path) -> String {
    let (base, frag) = match texto.rfind('/') {
        Some(i) => (&texto[..=i], &texto[i + 1..]),
        None => ("", texto),
    };
    let dir = if base.is_empty() {
        home.to_path_buf()
    } else {
        expandir(base, home)
    };
    let mut nombres: Vec<String> = match std::fs::read_dir(&dir) {
        Ok(entradas) => entradas
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(frag) && (frag.starts_with('.') || !n.starts_with('.')))
            .collect(),
        Err(_) => return texto.to_string(),
    };
    nombres.sort();
    match nombres.len() {
        0 => texto.to_string(),
        1 => format!("{base}{}/", nombres[0]),
        _ => {
            let comun = prefijo_comun(&nombres);
            if comun.chars().count() > frag.chars().count() {
                format!("{base}{comun}")
            } else {
                texto.to_string()
            }
        }
    }
}

fn prefijo_comun(nombres: &[String]) -> String {
    let mut comun: Vec<char> = nombres[0].chars().collect();
    for n in &nombres[1..] {
        let k = comun.iter().zip(n.chars()).take_while(|(a, b)| *a == b).count();
        comun.truncate(k);
    }
    comun.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casa(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("galgo-pn-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Development/nexo")).unwrap();
        std::fs::create_dir_all(d.join("Development/inventia")).unwrap();
        std::fs::create_dir_all(d.join("Documentos")).unwrap();
        std::fs::write(d.join("Development/archivo.txt"), b"x").unwrap();
        d
    }

    #[test]
    fn tab_completa_un_candidato_y_el_prefijo_comun() {
        let h = casa("tab_completa_un_candidato_y_el_prefijo_comun");
        assert_eq!(completar("~/Dev", &h), "~/Development/", "un solo candidato con barra");
        assert_eq!(completar("~/Development/n", &h), "~/Development/nexo/", "completa el nombre entero");
        assert_eq!(completar("~/Development/", &h), "~/Development/", "varios: prefijo común vacío no cambia");
        assert_eq!(completar("~/Doc", &h), "~/Documentos/");
        assert_eq!(completar("~/zzz", &h), "~/zzz", "sin candidatos, nada");
        assert_eq!(completar("~/Development/archivo", &h), "~/Development/archivo", "los archivos no cuentan");
        std::fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn validar_acepta_directorios_y_rechaza_lo_demas() {
        let h = casa("validar_acepta_directorios_y_rechaza_lo_demas");
        assert_eq!(validar("~/Development/nexo", &h).unwrap(), h.join("Development/nexo").canonicalize().unwrap());
        assert!(validar("~/no-existe", &h).unwrap_err().contains("no existe la carpeta"));
        assert!(validar("~/Development/archivo.txt", &h).is_err(), "un archivo no es una carpeta");
        assert!(validar("   ", &h).unwrap_err().contains("escribe la carpeta"));
        std::fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn la_carpeta_personal_se_avisa_y_se_muestra_con_tilde() {
        let h = casa("la_carpeta_personal_se_avisa_y_se_muestra_con_tilde");
        assert!(es_personal(&h.canonicalize().unwrap(), &h));
        assert!(!es_personal(&h.join("Development/nexo"), &h));
        assert_eq!(mostrar(&h, &h), "~");
        assert_eq!(mostrar(&h.join("Development/nexo"), &h), "~/Development/nexo");
        assert_eq!(mostrar(Path::new("/opt/x"), &h), "/opt/x");
        std::fs::remove_dir_all(&h).ok();
    }
}
