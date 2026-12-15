//! Cliente del socket del daemon. Lo usan la CLI (`galgo`) y el servidor MCP (`galgo-mcp`).

use crate::{socket_path, Request, Response};
use anyhow::{bail, Context, Result};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::{fs::{OpenOptionsExt, PermissionsExt}, net::UnixStream, process::CommandExt},
    process::{Command, Stdio},
    time::Duration,
};

/// Conecta al daemon. Si no está corriendo, arranca `galgod` (hermano del ejecutable actual, ver `ruta_galgod`)
/// y espera a que acepte conexiones.
pub fn connect() -> Result<UnixStream> {
    let path = socket_path();
    if let Ok(s) = UnixStream::connect(&path) {
        return Ok(s);
    }
    // Con servicio de launchd instalado, el daemon es suyo (no de quien lo pide): así cerrar la app no lo mata.
    if crate::servicio::sirve(&path) && crate::servicio::arrancar() {
        for _ in 0..1000 {
            std::thread::sleep(Duration::from_millis(5));
            if let Ok(s) = UnixStream::connect(&path) {
                return Ok(s);
            }
        }
        bail!("el servicio de launchd no respondió en {}; mira ~/.galgo/galgod.log", path.display());
    }
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    let log_path = dir.join("galgod.log");
    let log = std::fs::OpenOptions::new().create(true).append(true).mode(0o600)
        .custom_flags(libc::O_NOFOLLOW).open(&log_path)
        .with_context(|| format!("no pude abrir {}", log_path.display()))?;
    log.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    let galgod = ruta_galgod(&std::env::current_exe()?);
    let mut cmd = Command::new(&galgod);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::from(log));
    // Sesión propia: un daemon arrancado desde un panel no debe morir con el `kill` de ese panel.
    // SAFETY: setsid es seguro entre fork y exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("no pude iniciar {}", galgod.display()))?;
    // El daemon responde en pocos ms: se sondea cada 5 ms (antes, 100 ms fijos), con el mismo límite de 5 s.
    for _ in 0..1000 {
        std::thread::sleep(Duration::from_millis(5));
        if let Ok(s) = UnixStream::connect(&path) {
            return Ok(s);
        }
        if child.try_wait()?.is_some() { break; }
    }
    let log = std::fs::read_to_string(&log_path).unwrap_or_default();
    let tail = log.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    bail!("el daemon no respondió en {}; log {}:\n{}", path.display(), log_path.display(), tail)
}

/// Hay un daemon que acepta conexiones en el socket de esta galgo.
pub fn conectable() -> bool {
    UnixStream::connect(socket_path()).is_ok()
}

/// El `galgod` que arranca un `galgo` o `galgo-mcp`: el hermano del ejecutable **resuelto**. Si `~/.galgo/bin/galgo` es un
/// enlace al bundle (`install.sh --enlazar-app`), el daemon sale del bundle, junto a su `galgo-gui`, y el daemon la
/// reconoce como la persona. Si no se puede resolver, el hermano de la ruta tal cual.
pub fn ruta_galgod(exe: &std::path::Path) -> std::path::PathBuf {
    exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf()).with_file_name("galgod")
}

/// Envía una solicitud y espera su respuesta (una línea JSON por sentido).
pub fn request(req: &Request) -> Result<Response> {
    let mut stream = connect()?;
    let mut line = serde_json::to_string(req)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    if reply.is_empty() {
        bail!("el daemon cerró la conexión sin responder");
    }
    Ok(serde_json::from_str(&reply)?)
}

/// Conexión reutilizada para muchas solicitudes seguidas en orden (las teclas de una ventana). Antes, cada tecla abría un
/// socket nuevo y esperaba su respuesta sin plazo. El daemon atiende varias líneas por conexión, así que esto vale también
/// con un daemon anterior.
///
/// Reglas: un fallo al escribir o un cierre antes de la primera respuesta reconecta y reintenta una vez (la solicitud no
/// llegó). Un plazo vencido no se reintenta (el daemon puede haberla procesado) y cierra la conexión: su respuesta
/// tardía no debe contestar a la solicitud siguiente.
pub struct Persistente {
    conn: Option<BufReader<UnixStream>>,
    plazo: Duration,
}

impl Persistente {
    pub fn nueva(plazo: Duration) -> Self {
        Persistente { conn: None, plazo }
    }

    pub fn request(&mut self, req: &Request) -> Result<Response> {
        let mut line = serde_json::to_string(req)?;
        line.push('\n');
        for intento in 0..2 {
            if self.conn.is_none() {
                let s = connect()?;
                s.set_read_timeout(Some(self.plazo))?;
                s.set_write_timeout(Some(self.plazo))?;
                self.conn = Some(BufReader::new(s));
            }
            let conn = self.conn.as_mut().expect("conexión recién abierta");
            if let Err(e) = conn.get_mut().write_all(line.as_bytes()) {
                self.conn = None;
                if intento == 0 {
                    continue;
                }
                bail!("no pude escribir en el daemon: {e}");
            }
            let mut reply = String::new();
            match conn.read_line(&mut reply) {
                Ok(0) => {
                    // El daemon cerró esta conexión (se reinició): la solicitud no tuvo respuesta, se reintenta una vez.
                    self.conn = None;
                    if intento == 0 {
                        continue;
                    }
                    bail!("el daemon cerró la conexión sin responder");
                }
                Ok(_) => return Ok(serde_json::from_str(&reply)?),
                Err(e) => {
                    self.conn = None;
                    bail!("el daemon no respondió en {} ms: {e}", self.plazo.as_millis());
                }
            }
        }
        bail!("el daemon no respondió")
    }
}

#[cfg(test)]
mod persistente_tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// Un servidor de juguete que contesta cada línea con `ok` y cuenta las conexiones abiertas. Las solicitudes van
    /// por la misma conexión: un cliente persistente no abre una por solicitud.
    fn servidor(ruta: std::path::PathBuf, conexiones: std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let l = UnixListener::bind(&ruta).unwrap();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                conexiones.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                std::thread::spawn(move || {
                    let mut w = s.try_clone().unwrap();
                    for _linea in BufReader::new(s).lines().map_while(Result::ok) {
                        let _ = w.write_all(b"{\"ok\":true,\"data\":null}\n");
                    }
                });
            }
        });
    }

    #[test]
    fn varias_solicitudes_usan_una_sola_conexion() {
        let dir = std::env::temp_dir().join(format!("galgo-persist-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("s.sock");
        let _ = std::fs::remove_file(&ruta);
        let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        servidor(ruta.clone(), std::sync::Arc::clone(&n));
        std::env::set_var("GALGO_SOCKET", &ruta);
        let mut c = Persistente::nueva(Duration::from_secs(2));
        for _ in 0..20 {
            assert!(c.request(&Request::Retirar).is_ok());
        }
        assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 1, "veinte solicitudes, una conexión");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod ruta_tests {
    use super::ruta_galgod;

    /// El daemon que se arranca es el hermano del ejecutable resuelto: un `galgo` enlazado al bundle arranca el
    /// `galgod` del bundle; uno copiado, el de su carpeta; uno que no existe, el hermano de la ruta dada.
    #[test]
    fn el_daemon_es_el_hermano_del_ejecutable_resuelto() {
        let base = std::env::temp_dir().join(format!("galgo-ruta-galgod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bundle = base.join("galgo.app/Contents/MacOS");
        let bin = base.join("home/.galgo/bin");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        for n in ["galgo", "galgod"] {
            std::fs::write(bundle.join(n), "x").unwrap();
        }
        let bundle = bundle.canonicalize().unwrap();
        // Enlace en ~/.galgo/bin → bundle: el daemon del bundle.
        std::os::unix::fs::symlink(bundle.join("galgo"), bin.join("galgo")).unwrap();
        assert_eq!(ruta_galgod(&bin.join("galgo")), bundle.join("galgod"), "enlazado al bundle");
        // Directo en el bundle.
        assert_eq!(ruta_galgod(&bundle.join("galgo")), bundle.join("galgod"), "dentro del bundle");
        // Copia (sin bundle): el de su propia carpeta.
        std::fs::write(bin.join("galgo-mcp"), "x").unwrap();
        assert_eq!(ruta_galgod(&bin.join("galgo-mcp")), bin.canonicalize().unwrap().join("galgod"), "instalación sin bundle");
        // Ruta que no existe: el hermano tal cual, sin fallar.
        assert_eq!(ruta_galgod(&base.join("no/galgo")), base.join("no/galgod"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
