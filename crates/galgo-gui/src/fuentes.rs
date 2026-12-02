//! Familias monoespaciadas instaladas, para el selector de fuente de Ajustes.
//!
//! Usa `fontdb` (ya compilado dentro de iced/cosmic-text; sin dependencias nuevas): lee las tablas de nombre de
//! cada archivo con memoria mapeada, sin cargar las fuentes enteras. Una familia es monoespaciada si alguna de sus
//! caras marca ancho fijo (`post.isFixedPitch`) o, si no lo marca, si «i», «M», «W» y el espacio miden lo mismo.
//! La lista del sistema se calcula una vez y queda en caché en memoria.

use std::path::PathBuf;
use std::sync::OnceLock;

/// Familias preferidas, en este orden, delante del resto (que va en orden alfabético).
pub const PREFERIDAS: [&str; 6] = ["OpenMono Nerd", "JetBrains Mono", "SF Mono", "Menlo", "Monaco", "Courier New"];

/// Carpetas de fuentes de macOS: del usuario, del equipo y del sistema.
pub fn carpetas_sistema() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(h) = std::env::var_os("HOME") {
        v.push(PathBuf::from(h).join("Library/Fonts"));
    }
    v.push(PathBuf::from("/Library/Fonts"));
    v.push(PathBuf::from("/System/Library/Fonts"));
    // SF Mono vive dentro de Terminal.app y no está registrada en las carpetas anteriores.
    v.push(PathBuf::from("/System/Applications/Utilities/Terminal.app/Contents/Resources/Fonts"));
    v
}

/// Familias monoespaciadas de las fuentes en `carpetas` (recorridas en profundidad), sin repetir, preferidas primero.
pub fn escanear(carpetas: &[PathBuf]) -> Vec<String> {
    let mut db = fontdb::Database::new();
    for c in carpetas {
        if c.is_dir() {
            db.load_fonts_dir(c);
        } else if c.is_file() {
            let _ = db.load_font_file(c);
        }
    }
    familias_mono(&db)
}

fn familias_mono(db: &fontdb::Database) -> Vec<String> {
    use std::collections::BTreeMap;
    // familia → ¿es monoespaciada?
    let mut familias: BTreeMap<String, bool> = BTreeMap::new();
    for cara in db.faces() {
        let Some((familia, _)) = cara.families.first() else { continue };
        if familia.starts_with('.') {
            continue; // fuentes internas de macOS (.SF NS Mono…): no se pueden pedir por nombre
        }
        let ya = familias.get(familia).copied().unwrap_or(false);
        if ya {
            continue;
        }
        let mono = cara.monospaced || db.with_face_data(cara.id, |datos, indice| avances_iguales(datos, indice)).unwrap_or(false);
        familias.insert(familia.clone(), mono);
    }
    ordenar(familias.into_iter().filter(|(_, m)| *m).map(|(f, _)| f).collect())
}

/// Para fuentes que no marcan `isFixedPitch`: «i», «M», «W» y el espacio tienen el mismo avance.
fn avances_iguales(datos: &[u8], indice: u32) -> bool {
    let Ok(cara) = ttf_parser::Face::parse(datos, indice) else { return false };
    let mut avances = ['i', 'M', 'W', ' '].into_iter().map(|c| cara.glyph_index(c).and_then(|g| cara.glyph_hor_advance(g)));
    match avances.next().flatten() {
        Some(a) if a > 0 => avances.all(|b| b == Some(a)),
        _ => false,
    }
}

/// Preferidas primero (en el orden de `PREFERIDAS`), luego el resto alfabético sin distinguir mayúsculas.
pub fn ordenar(mut familias: Vec<String>) -> Vec<String> {
    let rango = |f: &str| PREFERIDAS.iter().position(|p| p.eq_ignore_ascii_case(f)).unwrap_or(PREFERIDAS.len());
    familias.sort_by(|a, b| rango(a).cmp(&rango(b)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())));
    familias.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    familias
}

static INSTALADAS: OnceLock<Vec<String>> = OnceLock::new();

/// Familias monoespaciadas instaladas en el sistema, preferidas primero. La primera llamada escanea (decenas de
/// milisegundos); las siguientes devuelven la caché.
pub fn instaladas() -> &'static [String] {
    INSTALADAS.get_or_init(|| escanear(&carpetas_sistema()))
}

/// Si `familia` está en `lista`, sin distinguir mayúsculas ni espacios de los extremos.
pub fn existe_en(lista: &[String], familia: &str) -> bool {
    let f = familia.trim();
    !f.is_empty() && lista.iter().any(|x| x.eq_ignore_ascii_case(f))
}

/// Si la familia monoespaciada `familia` está instalada.
pub fn existe(familia: &str) -> bool {
    existe_en(instaladas(), familia)
}

/// La fuente a usar: `pedida` si existe en `lista`; si no, la primera preferida instalada; si no, Menlo.
pub fn resolver<'a>(lista: &'a [String], pedida: &str) -> &'a str {
    lista
        .iter()
        .find(|x| x.eq_ignore_ascii_case(pedida.trim()))
        .or_else(|| lista.iter().find(|x| PREFERIDAS.iter().any(|p| p.eq_ignore_ascii_case(x))))
        .map(String::as_str)
        .unwrap_or("Menlo")
}

/// Ruta de una carpeta de pruebas con copias de fuentes del sistema (solo para tests).
#[cfg(test)]
fn copiar(destino: &std::path::Path, origenes: &[&str]) -> usize {
    std::fs::create_dir_all(destino).unwrap();
    origenes
        .iter()
        .filter(|o| std::path::Path::new(o).is_file())
        .map(|o| std::fs::copy(o, destino.join(std::path::Path::new(o).file_name().unwrap())).unwrap())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn carpeta() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("galgo-fuentes-mono-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn orden_preferidas_primero_y_sin_duplicados() {
        let v = ordenar(vec!["Zed Mono".into(), "menlo".into(), "Courier New".into(), "Andale Mono".into(), "OpenMono Nerd".into(), "Menlo".into()]);
        assert_eq!(v, ["OpenMono Nerd", "menlo", "Courier New", "Andale Mono", "Zed Mono"]);
    }

    #[test]
    fn existe_y_resolver() {
        let l: Vec<String> = vec!["Menlo".into(), "Andale Mono".into()];
        assert!(existe_en(&l, " menlo "));
        assert!(!existe_en(&l, "Mono"));
        assert!(!existe_en(&l, ""));
        assert_eq!(resolver(&l, "andale mono"), "Andale Mono");
        assert_eq!(resolver(&l, "No Existe"), "Menlo");
        assert_eq!(resolver(&[], "No Existe"), "Menlo");
    }

    #[test]
    fn carpeta_vacia_o_inexistente_no_falla() {
        let d = carpeta();
        assert!(escanear(&[d.clone()]).is_empty());
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("falsa.ttf"), b"no es una fuente").unwrap();
        assert!(escanear(&[d]).is_empty());
    }

    #[test]
    fn distingue_mono_de_proporcional_en_carpeta_temporal() {
        let d = carpeta();
        let n = copiar(&d.join("sub"), &["/System/Library/Fonts/Menlo.ttc", "/System/Library/Fonts/Geneva.ttf", "/System/Library/Fonts/Monaco.ttf"]);
        if n < 3 {
            eprintln!("faltan fuentes del sistema; prueba omitida");
            return;
        }
        let v = escanear(&[d]);
        assert_eq!(v, ["Menlo", "Monaco"], "Geneva es proporcional; la subcarpeta se recorre");
    }

    #[test]
    fn la_fuente_incluida_en_galgo_es_mono() {
        let ruta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/SymbolsNerdFontMono-Regular.ttf");
        let v = escanear(&[ruta]);
        assert_eq!(v.len(), 1, "{v:?}");
    }

    #[test]
    fn sistema_tiene_menlo_y_cache_es_estable() {
        if !Path::new("/System/Library/Fonts/Menlo.ttc").exists() {
            return;
        }
        let a = instaladas();
        assert!(existe("Menlo"), "{a:?}");
        assert!(!existe("Helvetica"));
        assert!(std::ptr::eq(a, instaladas()), "la segunda llamada usa la caché");
        // Las preferidas instaladas van delante de cualquier otra.
        let primera_otra = a.iter().position(|f| !PREFERIDAS.iter().any(|p| p.eq_ignore_ascii_case(f))).unwrap_or(a.len());
        assert!(a[primera_otra..].iter().all(|f| !PREFERIDAS.iter().any(|p| p.eq_ignore_ascii_case(f))));
    }
}
