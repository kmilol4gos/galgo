//! Preferencias de la GUI, en `gui-prefs.json` junto al socket. Cada clave se lee y se escribe por separado: guardar
//! una no pisa las demás. Escritura atómica con permisos 0600, como el resto del estado local.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Mapa de preferencias tal como está en disco. Un archivo ausente, ilegible o demasiado grande cuenta como vacío.
fn read(path: &Path) -> serde_json::Map<String, serde_json::Value> {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Default::default() };
    if !meta.file_type().is_file() || meta.len() > 262_144 {
        return Default::default();
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Valor de una clave, si existe. Un valor guardado que el escritor aún no llevó al disco ya cuenta.
pub fn get(path: &Path, key: &str) -> Option<serde_json::Value> {
    if let Some(p) = pendientes().lock().unwrap().get(&(path.to_path_buf(), key.to_string())) {
        return (!p.valor.is_null()).then(|| p.valor.clone());
    }
    read(path).remove(key)
}

/// Escrituras encargadas al hilo escritor y aún no hechas: por archivo y clave, solo el último valor (con su número,
/// para no borrar uno más nuevo que llegó mientras se escribía el anterior).
struct Pendiente {
    valor: serde_json::Value,
    n: u64,
}

type Pendientes = std::sync::Mutex<std::collections::HashMap<(std::path::PathBuf, String), Pendiente>>;

fn pendientes() -> &'static Pendientes {
    static P: std::sync::OnceLock<Pendientes> = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

enum Orden {
    Escribir,
    Vaciar(std::sync::mpsc::Sender<()>),
}

fn escritor() -> &'static std::sync::Mutex<std::sync::mpsc::Sender<Orden>> {
    static E: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<Orden>>> = std::sync::OnceLock::new();
    E.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Orden>();
        std::thread::Builder::new()
            .name("escritor-prefs".into())
            .spawn(move || {
                while let Ok(orden) = rx.recv() {
                    escribir_pendientes();
                    if let Orden::Vaciar(ack) = orden {
                        let _ = ack.send(());
                    }
                }
            })
            .expect("hilo escritor de preferencias");
        std::sync::Mutex::new(tx)
    })
}

/// Lleva al disco lo pendiente, sin tener el candado mientras escribe.
fn escribir_pendientes() {
    let lote: Vec<((std::path::PathBuf, String), serde_json::Value, u64)> =
        pendientes().lock().unwrap().iter().map(|(k, p)| (k.clone(), p.valor.clone(), p.n)).collect();
    for ((path, key), valor, n) in lote {
        if let Err(e) = set(&path, &key, valor) {
            eprintln!("galgo-gui: no pude guardar la preferencia {key}: {e}");
        }
        let mut p = pendientes().lock().unwrap();
        if p.get(&(path.clone(), key.clone())).is_some_and(|x| x.n == n) {
            p.remove(&(path, key));
        }
    }
}

/// Como `set`, pero fuera del hilo de la interfaz: escribir con fsync cada cambio de foco la frenaba. `get` ve el
/// valor desde ya; al salir, `vaciar` espera a que esté en disco. En los tests escribe en el acto.
pub fn guardar(path: &Path, key: &str, value: serde_json::Value) {
    if cfg!(test) {
        if let Err(e) = set(path, key, value) {
            eprintln!("galgo-gui: no pude guardar la preferencia {key}: {e}");
        }
        return;
    }
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    pendientes().lock().unwrap().insert((path.to_path_buf(), key.to_string()), Pendiente { valor: value, n });
    let _ = escritor().lock().unwrap().send(Orden::Escribir);
}

/// Espera (como mucho `espera`) a que lo guardado con `guardar` esté en disco.
pub fn vaciar(espera: std::time::Duration) {
    if pendientes().lock().unwrap().is_empty() {
        return;
    }
    let (ack, recibido) = std::sync::mpsc::channel::<()>();
    if escritor().lock().unwrap().send(Orden::Vaciar(ack)).is_ok() {
        let _ = recibido.recv_timeout(espera);
    }
}

/// Guarda una clave dejando las demás intactas. `null` borra el valor (vuelve al predeterminado).
pub fn set(path: &Path, key: &str, value: serde_json::Value) -> std::io::Result<()> {
    let mut map = read(path);
    if value.is_null() {
        map.remove(key);
    } else {
        map.insert(key.to_string(), value);
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let body = serde_json::Value::Object(map).to_string();
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(body.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guardar una clave no borra las demás; `null` la quita.
    #[test]
    fn cada_clave_se_guarda_sin_pisar_las_demas() {
        let dir = std::env::temp_dir().join(format!("galgo-prefs-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&path);
        set(&path, "terminal_font", serde_json::json!("Menlo")).unwrap();
        set(&path, "sidebar", serde_json::json!(true)).unwrap();
        assert_eq!(get(&path, "terminal_font"), Some(serde_json::json!("Menlo")));
        assert_eq!(get(&path, "sidebar"), Some(serde_json::json!(true)));
        set(&path, "terminal_font", serde_json::Value::Null).unwrap();
        assert_eq!(get(&path, "terminal_font"), None);
        assert_eq!(get(&path, "sidebar"), Some(serde_json::json!(true)), "la otra clave sigue");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
