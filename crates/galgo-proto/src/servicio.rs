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

/// El PATH de la shell de inicio de la persona (`$SHELL -l -i`), tal como lo ve en una terminal. Quien instala puede
/// ser la app abierta desde el Finder (PATH mínimo de launchd) o una CLI con el entorno recortado: sin esto, el
/// servicio heredaría ese PATH pobre. None si la shell no responde en 5 s o no da un PATH.
pub fn path_de_login() -> Option<String> {
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/zsh".into());
    let mut hijo = Command::new(&shell)
        .args(["-l", "-i", "-c", r#"printf '\n__GALGO_PATH__%s__GALGO_PATH__\n' "$PATH""#])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < fin => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return None;
            }
        }
    }
    let mut salida = String::new();
    std::io::Read::read_to_string(hijo.stdout.as_mut()?, &mut salida).ok()?;
    path_en_salida(&salida)
}

fn path_en_salida(salida: &str) -> Option<String> {
    let valor = salida.split("__GALGO_PATH__").nth(1)?.trim();
    (!valor.is_empty() && valor.contains('/')).then(|| valor.to_string())
}

fn launchctl(args: &[&str]) -> bool {
    Command::new("launchctl").args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Qué hizo `instalar`.
#[derive(Debug, PartialEq, Eq)]
pub enum Instalado {
    /// El plist ya era ese y el servicio estaba cargado: nada cambió.
    SinCambios,
    /// Plist escrito y cargado (el daemon arranca ya si no corría otro).
    Cargado,
    /// Plist escrito, pero el daemon del servicio está en marcha: launchd no se recarga ahora (descargarlo mataría el
    /// daemon y sus paneles). El plist nuevo manda en el próximo arranque.
    AlProximoArranque,
}

/// Escribe el plist y lo carga en launchd. Idempotente, y nunca para un daemon en marcha: descargar (`bootout`) un
/// servicio que corre le manda SIGTERM, y con él caerían todos los paneles.
pub fn instalar(galgod: &Path, log: &Path, env: &[(String, String)]) -> Result<(PathBuf, Instalado), String> {
    if !cfg!(target_os = "macos") {
        return Err("el servicio de launchd solo existe en macOS (en Linux, usa systemd --user)".into());
    }
    let ruta = ruta_plist();
    std::fs::create_dir_all(dir_agentes()).map_err(|e| format!("no pude crear {}: {e}", dir_agentes().display()))?;
    let et = etiqueta();
    let dom = dominio();
    let nuevo = plist(&et, galgod, log, env);
    let _ = std::fs::remove_file(marca_descargar());
    let igual = std::fs::read_to_string(&ruta).is_ok_and(|v| v == nuevo);
    if igual && cargado() {
        return Ok((ruta, Instalado::SinCambios));
    }
    std::fs::write(&ruta, &nuevo).map_err(|e| format!("no pude escribir {}: {e}", ruta.display()))?;
    if pid_del_servicio().is_some() {
        return Ok((ruta, Instalado::AlProximoArranque));
    }
    // Cargado pero parado (p. ej. tras `galgo stop`): se descarga sin matar a nadie, para que mande el plist nuevo.
    let _ = launchctl(&["bootout", &format!("{dom}/{et}")]);
    if !launchctl(&["bootstrap", &dom, &ruta.to_string_lossy()]) {
        return Err(format!("launchctl no cargó {} (mira `launchctl print {dom}/{et}`)", ruta.display()));
    }
    Ok((ruta, Instalado::Cargado))
}

/// Borra el plist y descarga el servicio si su daemon no corre. Si corre, sigue cargado hasta que se pare (descargarlo
/// ahora lo mataría con sus paneles); `galgo stop` lo descarga después (ver `descargar_si_desinstalado`). Devuelve si
/// quedó cargado.
pub fn desinstalar() -> Result<bool, String> {
    match std::fs::remove_file(ruta_plist()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("no pude borrar {}: {e}", ruta_plist().display())),
    }
    if pid_del_servicio().is_some() {
        // La marca dice a `galgo stop` de esta persona (mismo HOME) que descargue el servicio al parar su daemon.
        let _ = std::fs::write(marca_descargar(), "");
        return Ok(true);
    }
    let _ = launchctl(&["bootout", &format!("{}/{}", dominio(), etiqueta())]);
    Ok(false)
}

fn marca_descargar() -> PathBuf {
    dir_agentes().join(format!(".{}.descargar", etiqueta()))
}

/// Tras parar el daemon: un servicio desinstalado que seguía cargado (su daemon corría al desinstalar) se descarga ya.
pub fn descargar_si_desinstalado() {
    // Solo con la marca de `desinstalar`: un `galgo stop` cualquiera (p. ej. de unas pruebas) no descarga el servicio.
    if cfg!(target_os = "macos") && marca_descargar().is_file() && !instalado() && pid_del_servicio().is_none() {
        let _ = launchctl(&["bootout", &format!("{}/{}", dominio(), etiqueta())]);
        let _ = std::fs::remove_file(marca_descargar());
    }
}

/// Arranca el daemon por launchd. Solo se llama cuando el socket no responde, así que el daemon del servicio no corre:
/// se recarga el plist (por si cambió) y se arranca.
pub fn arrancar() -> bool {
    let (dom, et) = (dominio(), etiqueta());
    if pid_del_servicio().is_none() {
        let _ = launchctl(&["bootout", &format!("{dom}/{et}")]);
        if launchctl(&["bootstrap", &dom, &ruta_plist().to_string_lossy()]) {
            // RunAtLoad: ya arranca; el kickstart solo asegura (falla sin daño si ya corre).
            let _ = launchctl(&["kickstart", &format!("{dom}/{et}")]);
            return true;
        }
    }
    launchctl(&["kickstart", &format!("{dom}/{et}")])
}

/// El servicio está cargado en launchd (aunque no corra en este momento).
pub fn cargado() -> bool {
    launchctl(&["print", &format!("{}/{}", dominio(), etiqueta())])
}

/// Pid del daemon del servicio, si corre (la línea `pid = N` de `launchctl print`).
pub fn pid_del_servicio() -> Option<u32> {
    let out = Command::new("launchctl").args(["print", &format!("{}/{}", dominio(), etiqueta())]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    pid_en_print(&String::from_utf8_lossy(&out.stdout))
}

fn pid_en_print(texto: &str) -> Option<u32> {
    texto.lines().map(str::trim).find_map(|l| l.strip_prefix("pid = ")).and_then(|v| v.trim().parse().ok())
}

/// Socket que sirve el daemon del servicio instalado: el `GALGO_SOCKET` de su plist. Sin él (un plist anterior), el
/// socket por defecto de esa persona.
pub fn socket_del_servicio() -> Option<PathBuf> {
    let texto = std::fs::read_to_string(ruta_plist()).ok()?;
    let tras = texto.split("<key>GALGO_SOCKET</key>").nth(1)?;
    let valor = tras.split("<string>").nth(1)?.split("</string>").next()?;
    Some(PathBuf::from(valor.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")))
}

/// El servicio instalado es el daemon de `socket`: solo entonces `connect` lo arranca (otro socket, p. ej. el de unas
/// pruebas con `GALGO_SOCKET`, arranca su propio daemon como siempre, sin despertar el de la persona).
pub fn sirve(socket: &Path) -> bool {
    instalado() && socket_del_servicio().is_some_and(|s| s == socket)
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

    /// El PATH sale entre las marcas aunque la shell interactiva imprima antes (p10k, avisos); sin marcas, nada.
    #[test]
    fn el_path_de_login_ignora_lo_que_imprime_la_shell() {
        let s = "\x1b[1mbienvenido\x1b[0m\n__GALGO_PATH__/opt/homebrew/bin:/usr/bin__GALGO_PATH__\n";
        assert_eq!(path_en_salida(s).as_deref(), Some("/opt/homebrew/bin:/usr/bin"));
        assert_eq!(path_en_salida("nada"), None);
        assert_eq!(path_en_salida("__GALGO_PATH____GALGO_PATH__"), None);
    }

    /// `launchctl print` de un servicio en marcha lleva `pid = N`; parado, no.
    #[test]
    fn el_pid_sale_de_launchctl_print() {
        assert_eq!(pid_en_print("gui/501/dev.galgo.daemon = {\n\tactive count = 1\n\tpid = 4321\n\tstate = running\n}"), Some(4321));
        assert_eq!(pid_en_print("gui/501/dev.galgo.daemon = {\n\tstate = not running\n}"), None);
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
