//! El daemon como servicio de launchd (macOS): vive fuera de la app.
//!
//! Lanzado como hijo de la app, macOS lo termina cuando se cierra la app (loginwindow manda SIGTERM al árbol de la
//! app) y con él todos los paneles. Como agente de launchd (`~/Library/LaunchAgents/<etiqueta>.plist`) el daemon es
//! hijo de launchd: cerrar la app no lo toca. `KeepAlive` con `SuccessfulExit = false` lo revive si se cae, pero no
//! tras un `galgo stop` (sale con código 0), así que parar sigue siendo parar.
//!
//! El plist lo escribe `galgo servicio instalar`; la GUI y la CLI no lo instalan solas. Sin plist, `connect` arranca el
//! daemon como antes. Las pruebas usan otra etiqueta y otra carpeta (`GALGO_SERVICIO_ETIQUETA`,
//! `GALGO_LAUNCHAGENTS_DIR`) para no tocar el servicio de la persona.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const ETIQUETA: &str = "dev.galgo.daemon";

/// Etiqueta del servicio: la por defecto, o la de `GALGO_SERVICIO_ETIQUETA` (pruebas).
pub fn etiqueta() -> String {
    std::env::var("GALGO_SERVICIO_ETIQUETA").ok().filter(|e| !e.trim().is_empty()).unwrap_or_else(|| ETIQUETA.into())
}

/// Carpeta de los agentes de usuario: `~/Library/LaunchAgents`, o `GALGO_LAUNCHAGENTS_DIR` (pruebas).
pub fn dir_agentes() -> PathBuf {
    if let Some(d) = std::env::var_os("GALGO_LAUNCHAGENTS_DIR") {
        return d.into();
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join("Library").join("LaunchAgents")
}

pub fn ruta_plist() -> PathBuf {
    dir_agentes().join(format!("{}.plist", etiqueta()))
}

/// Hay un servicio instalado: el plist existe. Sin él, el daemon arranca como siempre (hijo de quien lo pida).
pub fn instalado() -> bool {
    ruta_plist().is_file()
}

/// Dominio de launchd de la sesión gráfica de la persona: `gui/<uid>`.
pub fn dominio() -> String {
    // SAFETY: getuid no tiene efectos ni condiciones.
    format!("gui/{}", unsafe { libc::getuid() })
}

fn escapar(texto: &str) -> String {
    texto.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// El plist del servicio. `env` son las variables que el daemon hereda (PATH, HOME…): launchd no le da el entorno de la
/// shell, y sin el PATH de la persona los agentes no encontrarían `claude`, `pi` ni `opencode`.
pub fn plist(etiqueta: &str, galgod: &Path, log: &Path, env: &[(String, String)]) -> String {
    let mut vars = String::new();
    for (k, v) in env {
        vars.push_str(&format!("        <key>{}</key>\n        <string>{}</string>\n", escapar(k), escapar(v)));
    }
    let log = escapar(&log.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{etiqueta}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{galgod}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <dict>
        <key>SuccessfulExit</key>
        <false/>
    </dict>
    <key>ThrottleInterval</key>
    <integer>5</integer>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>EnvironmentVariables</key>
    <dict>
{vars}    </dict>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#,
        etiqueta = escapar(etiqueta),
        galgod = escapar(&galgod.to_string_lossy()),
    )
}

fn launchctl(args: &[&str]) -> bool {
    Command::new("launchctl").args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Escribe el plist y lo carga en launchd (sustituyendo el anterior). `galgod` es el binario del daemon.
pub fn instalar(galgod: &Path, log: &Path, env: &[(String, String)]) -> Result<PathBuf, String> {
    if !cfg!(target_os = "macos") {
        return Err("el servicio de launchd solo existe en macOS (en Linux, usa systemd --user)".into());
    }
    let ruta = ruta_plist();
    std::fs::create_dir_all(dir_agentes()).map_err(|e| format!("no pude crear {}: {e}", dir_agentes().display()))?;
    let et = etiqueta();
    // Cargado de antes: se descarga para que el plist nuevo sea el que manda.
    let dom = dominio();
    let _ = launchctl(&["bootout", &format!("{dom}/{et}")]);
    std::fs::write(&ruta, plist(&et, galgod, log, env)).map_err(|e| format!("no pude escribir {}: {e}", ruta.display()))?;
    if !launchctl(&["bootstrap", &dom, &ruta.to_string_lossy()]) {
        return Err(format!("launchctl no cargó {} (mira `launchctl print {dom}/{et}`)", ruta.display()));
    }
    Ok(ruta)
}

/// Descarga el servicio y borra su plist. Los paneles del daemon siguen si el daemon sigue (sin servicio no vuelve solo).
pub fn desinstalar() -> Result<(), String> {
    let _ = launchctl(&["bootout", &format!("{}/{}", dominio(), etiqueta())]);
    match std::fs::remove_file(ruta_plist()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("no pude borrar {}: {e}", ruta_plist().display())),
    }
}

/// Arranca el daemon por launchd si no corre. Si el servicio no está cargado, lo carga primero.
pub fn arrancar() -> bool {
    let (dom, et) = (dominio(), etiqueta());
    if launchctl(&["kickstart", &format!("{dom}/{et}")]) {
        return true;
    }
    launchctl(&["bootstrap", &dom, &ruta_plist().to_string_lossy()]) && launchctl(&["kickstart", &format!("{dom}/{et}")])
}

/// El servicio está cargado en launchd (aunque no corra en este momento).
pub fn cargado() -> bool {
    launchctl(&["print", &format!("{}/{}", dominio(), etiqueta())])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El plist lleva la etiqueta, el binario, el arranque al cargar, el reinicio solo ante fallo y el entorno escapado.
    #[test]
    fn el_plist_arranca_y_revive_sin_revivir_tras_parar() {
        let env = vec![("PATH".to_string(), "/opt/homebrew/bin:/usr/bin".to_string()), ("NOTA".to_string(), "a<b & \"c\"".to_string())];
        let x = plist("dev.galgo.daemon.pruebas", Path::new("/x/galgod"), Path::new("/x/galgod.log"), &env);
        assert!(x.contains("<string>dev.galgo.daemon.pruebas</string>"));
        assert!(x.contains("<string>/x/galgod</string>"));
        assert!(x.contains("<key>RunAtLoad</key>\n    <true/>"), "arranca al cargarse (y al iniciar sesión)");
        assert!(x.contains("<key>SuccessfulExit</key>\n        <false/>"), "revive tras un fallo, no tras galgo stop (salida 0)");
        assert!(x.contains("<key>PATH</key>\n        <string>/opt/homebrew/bin:/usr/bin</string>"));
        assert!(x.contains("a&lt;b &amp; &quot;c&quot;"), "los valores se escapan");
    }

    /// Las rutas de prueba salen de las variables de entorno; por defecto, ~/Library/LaunchAgents y la etiqueta de galgo.
    #[test]
    fn las_rutas_respetan_las_variables_de_prueba() {
        std::env::set_var("GALGO_LAUNCHAGENTS_DIR", "/tmp/agentes-prueba");
        std::env::set_var("GALGO_SERVICIO_ETIQUETA", "dev.galgo.daemon.pruebas");
        assert_eq!(ruta_plist(), PathBuf::from("/tmp/agentes-prueba/dev.galgo.daemon.pruebas.plist"));
        std::env::remove_var("GALGO_LAUNCHAGENTS_DIR");
        std::env::remove_var("GALGO_SERVICIO_ETIQUETA");
        assert_eq!(etiqueta(), ETIQUETA);
        assert!(dir_agentes().ends_with("Library/LaunchAgents"));
    }
}
