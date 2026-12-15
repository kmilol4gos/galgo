//! Quién está al otro lado del socket. El remitente de `delegate`, `task done` y los hooks no se declara en la
//! solicitud: se deduce del proceso que conectó. Ese proceso pertenece a un panel si su sesión (`getsid`) es el pid
//! del líder del pty del panel: todo lo que el agente lanza (su shell, la CLI, el MCP) hereda la sesión.

/// El par de este socket corre como el mismo usuario (getpeereid, macOS y Linux). Si no se puede saber, no se acepta.
pub fn mismo_usuario(fd: std::os::unix::io::RawFd) -> bool {
    let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
    // SAFETY: getpeereid escribe en uid/gid, que son variables locales válidas.
    let r = unsafe { libc::getpeereid(fd, &mut uid, &mut gid) };
    r == 0 && uid == unsafe { libc::getuid() }
}

/// Pid del proceso que está al otro extremo de un socket Unix (macOS: `LOCAL_PEERPID`; Linux: `SO_PEERCRED`).
#[cfg(target_os = "macos")]
pub fn pid_del_par(fd: std::os::unix::io::RawFd) -> Option<i32> {
    const SOL_LOCAL: libc::c_int = 0;
    const LOCAL_PEERPID: libc::c_int = 0x002;
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let r = unsafe { libc::getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &mut pid as *mut _ as *mut libc::c_void, &mut len) };
    (r == 0 && pid > 0).then_some(pid)
}

#[cfg(not(target_os = "macos"))]
pub fn pid_del_par(fd: std::os::unix::io::RawFd) -> Option<i32> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut len) };
    (r == 0 && cred.pid > 0).then_some(cred.pid)
}

/// Padre (ppid) de un proceso. macOS: `proc_pidinfo(PROC_PIDTBSDINFO)`; Linux: `/proc/<pid>/stat`.
#[cfg(target_os = "macos")]
pub fn ppid_de(pid: i32) -> Option<i32> {
    use std::os::raw::{c_int, c_void};
    extern "C" {
        fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buffer: *mut c_void, buffersize: c_int) -> c_int;
    }
    // struct proc_bsdinfo: pbi_flags, pbi_status, pbi_xstatus, pbi_pid, pbi_ppid (uint32 cada uno).
    const PROC_PIDTBSDINFO: c_int = 3;
    const TAMANO: usize = 136;
    let mut buf = [0u8; TAMANO];
    let n = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, buf.as_mut_ptr() as *mut c_void, TAMANO as c_int) };
    if n < TAMANO as c_int {
        return None;
    }
    let ppid = u32::from_ne_bytes([buf[16], buf[17], buf[18], buf[19]]) as i32;
    (ppid > 0).then_some(ppid)
}

#[cfg(not(target_os = "macos"))]
pub fn ppid_de(pid: i32) -> Option<i32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // El nombre va entre paréntesis y puede tener espacios: el ppid es el cuarto campo tras el último ')'.
    let tras = &stat[stat.rfind(')')? + 2..];
    tras.split_whitespace().nth(1)?.parse::<i32>().ok().filter(|p| *p > 0)
}

/// Los pids de la cadena de ancestros de `pid`, desde el propio proceso hacia arriba (sin el init).
pub fn ascendencia(pid: i32) -> Vec<i32> {
    let mut cadena = vec![pid];
    let mut actual = pid;
    while cadena.len() < 64 {
        match ppid_de(actual) {
            Some(p) if p > 1 && !cadena.contains(&p) => {
                cadena.push(p);
                actual = p;
            }
            _ => break,
        }
    }
    cadena
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_par_de_un_socket_es_este_proceso() {
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        use std::os::unix::io::AsRawFd;
        assert_eq!(pid_del_par(a.as_raw_fd()), Some(std::process::id() as i32));
    }

    #[test]
    fn el_padre_de_este_proceso_es_el_que_lo_lanzo() {
        let padre = unsafe { libc::getppid() };
        assert_eq!(ppid_de(std::process::id() as i32), Some(padre));
        assert!(ascendencia(std::process::id() as i32).contains(&padre));
    }
}

/// Ruta del ejecutable de un proceso (macOS: `proc_pidpath`; Linux: /proc/<pid>/exe).
#[cfg(target_os = "macos")]
pub fn ruta_ejecutable(pid: i32) -> Option<String> {
    use std::os::raw::{c_int, c_void};
    extern "C" {
        fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
    }
    let mut buf = vec![0u8; 4096];
    let n = unsafe { proc_pidpath(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

#[cfg(not(target_os = "macos"))]
pub fn ruta_ejecutable(pid: i32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok().map(|p| p.to_string_lossy().into_owned())
}

/// Quien conecta es la interfaz de galgo: un ejecutable llamado exactamente `galgo-gui` que está en una de las carpetas de
/// instalación conocidas (ver `es_gui_en`). En la build de pruebas, cualquier `galgo-gui`.
pub fn es_la_gui(pid: i32, dir_del_daemon: Option<&std::path::Path>) -> bool {
    let Some(ruta) = ruta_ejecutable(pid) else { return false };
    if cfg!(feature = "pruebas") {
        return std::path::Path::new(&ruta).file_name().is_some_and(|n| n == "galgo-gui");
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    es_gui_en(std::path::Path::new(&ruta), dir_del_daemon, home.as_deref())
}

/// La decisión de `es_la_gui`, sin procesos: el ejecutable (resuelto) se llama `galgo-gui` y está en la carpeta del daemon,
/// en `~/.galgo/bin` o en `/Applications/galgo.app/Contents/MacOS`. Las rutas se comparan resueltas (macOS: /var es
/// /private/var; un enlace se sigue hasta su destino). Nada más: ni el PATH ni /tmp.
///
/// Reconoce a la GUI; **no es una frontera de seguridad**: esas carpetas son del usuario, y un agente que corre como él
/// puede dejar ahí un ejecutable propio llamado `galgo-gui`.
pub fn es_gui_en(exe: &std::path::Path, dir_del_daemon: Option<&std::path::Path>, home: Option<&std::path::Path>) -> bool {
    let Ok(real) = exe.canonicalize() else { return false };
    if real.file_name().is_none_or(|n| n != "galgo-gui") {
        return false;
    }
    let Some(padre) = real.parent() else { return false };
    let mut permitidas: Vec<std::path::PathBuf> = Vec::new();
    permitidas.extend(dir_del_daemon.map(std::path::Path::to_path_buf));
    if let Some(h) = home {
        permitidas.push(h.join(".galgo").join("bin"));
    }
    permitidas.push(std::path::PathBuf::from("/Applications/galgo.app/Contents/MacOS"));
    let normal = |p: &std::path::Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let padre = normal(padre);
    permitidas.iter().any(|d| normal(d) == padre)
}

#[cfg(test)]
mod gui_ubicacion_tests {
    use super::*;

    /// Un galgo-gui en cada ubicación permitida es la persona; en el resto, no.
    #[test]
    fn la_gui_se_reconoce_en_sus_carpetas_de_instalacion_y_nada_mas() {
        let base = std::env::temp_dir().join(format!("galgo-gui-ubic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let daemon = base.join("daemon");
        let ajena = base.join("ajena");
        for d in [home.join(".galgo/bin"), home.join("Applications/galgo.app/Contents/MacOS"), daemon.clone(), ajena.clone()] {
            std::fs::create_dir_all(&d).unwrap();
        }
        let exe = |d: &std::path::Path, n: &str| {
            let p = d.join(n);
            std::fs::write(&p, "x").unwrap();
            p
        };
        // Permitidas.
        assert!(es_gui_en(&exe(&daemon, "galgo-gui"), Some(&daemon), Some(&home)), "junto al daemon");
        assert!(es_gui_en(&exe(&home.join(".galgo/bin"), "galgo-gui"), Some(&daemon), Some(&home)), "~/.galgo/bin");
        // Rechazadas.
        assert!(!es_gui_en(&exe(&home.join("Applications/galgo.app/Contents/MacOS"), "galgo-gui"), Some(&daemon), Some(&home)), "~/Applications/galgo.app ya no");
        assert!(!es_gui_en(&exe(&ajena, "galgo-gui"), Some(&daemon), Some(&home)), "carpeta ajena");
        assert!(!es_gui_en(&exe(&home.join(".galgo/bin"), "galgo-gui2"), Some(&daemon), Some(&home)), "nombre parecido");
        assert!(!es_gui_en(&exe(&home.join(".galgo/bin"), "galgo_gui"), Some(&daemon), Some(&home)), "nombre parecido (guion bajo)");
        assert!(!es_gui_en(&exe(&ajena, "nc"), Some(&daemon), Some(&home)), "otro programa");
        // Un enlace dentro de una carpeta permitida que apunta fuera: se sigue hasta su destino, que es ajeno.
        let destino = exe(&ajena, "galgo-gui-real");
        let enlace = home.join(".galgo/bin/galgo-gui");
        std::fs::remove_file(&enlace).ok();
        std::os::unix::fs::symlink(&destino, &enlace).unwrap();
        assert!(!es_gui_en(&enlace, Some(&daemon), Some(&home)), "enlace que apunta fuera");
        // Sin HOME solo cuenta la carpeta del daemon.
        assert!(!es_gui_en(&exe(&home.join(".galgo/bin"), "galgo-gui-2"), Some(&daemon), None));
        assert!(es_gui_en(&exe(&daemon, "galgo-gui"), Some(&daemon), None));
        std::fs::remove_dir_all(&base).ok();
    }
}

#[cfg(all(test, target_os = "macos"))]
mod persona_tests {
    use super::*;
    use std::time::Duration;

    /// Una copia firmada de un binario del sistema con otro nombre: un proceso real con ese ejecutable.
    fn copia(dir: &std::path::Path, nombre: &str) -> std::path::PathBuf {
        let p = dir.join(nombre);
        std::fs::copy("/bin/sleep", &p).unwrap();
        let _ = std::process::Command::new("codesign").args(["-f", "-s", "-"]).arg(&p).status();
        p
    }

    /// Solo un galgo-gui junto al daemon es la persona: otra carpeta o otro nombre (un `nc` desligado) no lo son.
    #[test]
    fn solo_un_galgo_gui_junto_al_daemon_es_la_persona() {
        let dir = std::env::temp_dir().join(format!("galgo-peer-{}", std::process::id()));
        let otro = dir.join("otro");
        std::fs::create_dir_all(&otro).unwrap();
        let mut gui = std::process::Command::new(copia(&dir, "galgo-gui")).arg("5").spawn().unwrap();
        let mut nc = std::process::Command::new(copia(&dir, "nc")).arg("5").spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(es_la_gui(gui.id() as i32, Some(&dir)), "galgo-gui junto al daemon");
        assert!(!es_la_gui(gui.id() as i32, Some(&otro)), "otra carpeta: no es el daemon de esta instalación");
        assert!(!es_la_gui(nc.id() as i32, Some(&dir)), "un proceso con otro nombre no es la persona");
        let _ = gui.kill();
        let _ = nc.kill();
        let _ = gui.wait();
        let _ = nc.wait();
        std::fs::remove_dir_all(&dir).ok();
    }
}
