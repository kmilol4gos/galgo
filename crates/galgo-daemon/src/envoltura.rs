//! Envoltura de los agentes en los paneles de galgo: si escribes `claude`, `pi` u `opencode` en la shell de un panel, se
//! arrancan con la misma integración que «+ Agregar» (MCP de galgo, rol libre, hooks). No se edita ningún archivo del
//! usuario: el panel usa un directorio de arranque propio de galgo (`ZDOTDIR`), cuyo `.zshenv` y `.zshrc` cargan los del
//! usuario y luego definen las funciones envoltorio. Solo en paneles de galgo (`GALGO_PANE`), solo en zsh interactivo.
//! Se desactiva con `GALGO_ENVOLTURA=0` en el entorno del daemon, o por panel con `GALGO_CONECTAR=0` (en la shell).

use std::path::{Path, PathBuf};

/// Comando de zsh entrecomillado (comilla simple, escapada).
fn zsh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// `.zshenv` de galgo: lee el `.zshenv` del usuario. Zsh lo lee antes que el `.zshrc`.
pub fn zshenv() -> String {
    "# galgo: archivo generado al arrancar el panel; no editar (se regenera).\n\
     _galgo_usuario=\"${GALGO_ZDOTDIR_USUARIO:-$HOME}\"\n\
     [[ -r \"$_galgo_usuario/.zshenv\" ]] && source \"$_galgo_usuario/.zshenv\"\n\
     unset _galgo_usuario\n"
        .to_string()
}

/// `.zprofile` / `.zlogin` de galgo: cargan los del usuario. Son de login (el panel arranca como `zsh -l`): sin ellos no
/// corren `path_helper` de /etc/zprofile ni el `brew shellenv` de `~/.zprofile`, y el PATH sale distinto que en Terminal.
pub fn de_usuario(nombre: &str) -> String {
    format!(
        "# galgo: archivo generado al arrancar el panel; no editar (se regenera).\n\
         _galgo_usuario=\"${{GALGO_ZDOTDIR_USUARIO:-$HOME}}\"\n\
         [[ -r \"$_galgo_usuario/{nombre}\" ]] && source \"$_galgo_usuario/{nombre}\"\n\
         unset _galgo_usuario\n"
    )
}

/// `.zshrc` de galgo: carga el del usuario, devuelve `ZDOTDIR` a su valor y define los envoltorios de claude, pi y opencode.
pub fn zshrc(galgo: &str) -> String {
    let galgo = zsh_quote(galgo);
    format!(
        "# galgo: archivo generado al arrancar el panel; no editar (se regenera).\n\
         _galgo_usuario=\"${{GALGO_ZDOTDIR_USUARIO:-$HOME}}\"\n\
         [[ -r \"$_galgo_usuario/.zshrc\" ]] && source \"$_galgo_usuario/.zshrc\"\n\
         # Lo del usuario manda: si el usuario definió alias con estos nombres, se quitan para que el envoltorio los sustituya.\n\
         unalias claude pi opencode 2>/dev/null\n\
         # ZDOTDIR vuelve al del usuario: las shells anidadas cargan su configuración sin envoltorios.\n\
         if [[ -n \"$GALGO_ZDOTDIR_USUARIO\" ]]; then export ZDOTDIR=\"$GALGO_ZDOTDIR_USUARIO\"; else unset ZDOTDIR; fi\n\
         _galgo_bin={galgo}\n\
         _galgo_envolver() {{\n\
         \x20 local prog=$1; shift\n\
         \x20 # Sin panel de galgo, o desactivado, o con argumentos de galgo ya puestos (un -c de galgo), o un subcomando: tal cual.\n\
         \x20 if [[ -z \"$GALGO_PANE\" || \"${{GALGO_CONECTAR-1}}\" == 0 || -z \"$GALGO_PANE_NAME\" ]]; then command \"$prog\" \"$@\"; return $?; fi\n\
         \x20 case \"$1\" in\n\
         \x20   ''|--help|-h|--version|-v|mcp|update|doctor|install|config|setup-token|auth|login|logout|plugin|migrate-installer|completion|upgrade|help|agents|rewind|setup) command \"$prog\" \"$@\"; return $?;;\n\
         \x20 esac\n\
         \x20 if [[ \" $* \" == *' --mcp-config '* || \" $* \" == *' --settings '* ]]; then command \"$prog\" \"$@\"; return $?; fi\n\
         \x20 if [[ \"$prog\" == pi ]]; then\n\
         \x20   # PI se conecta por su extensión (instalada por el usuario con `galgo hooks install pi`): solo necesita el panel.\n\
         \x20   print -- \"conectado a galgo · GALGO_CONECTAR=0 lo desactiva\"\n\
         \x20   command pi \"$@\"; return $?\n\
         \x20 fi\n\
         \x20 local -a _galgo_argv\n\
         \x20 _galgo_argv=(\"${{(@f)$(\"$_galgo_bin\" envolver \"$prog\" -- \"$@\" 2>/dev/null)}}\")\n\
         \x20 if (( ${{#_galgo_argv}} == 0 )) || [[ -z \"${{_galgo_argv[1]}}\" ]]; then\n\
         \x20   print -u2 -- \"galgo: no pude conectar $prog; arranca sin galgo\"\n\
         \x20   command \"$prog\" \"$@\"; return $?\n\
         \x20 fi\n\
         \x20 print -- \"conectado a galgo (rol libre) · GALGO_CONECTAR=0 lo desactiva\"\n\
         \x20 \"$_galgo_bin\" panel-agente on >/dev/null 2>&1\n\
         \x20 \"${{_galgo_argv[@]}}\"\n\
         \x20 local _galgo_rc=$?\n\
         \x20 \"$_galgo_bin\" panel-agente off >/dev/null 2>&1\n\
         \x20 return $_galgo_rc\n\
         }}\n\
         claude() {{ _galgo_envolver claude \"$@\"; }}\n\
         pi() {{ _galgo_envolver pi \"$@\"; }}\n\
         opencode() {{ _galgo_envolver opencode \"$@\"; }}\n\
         unset _galgo_usuario\n"
    )
}

/// ¿Es una shell zsh? (la única que se envuelve; bash y fish arrancan sin envoltorios).
pub fn es_zsh(cmd0: &str) -> bool {
    Path::new(cmd0).file_name().is_some_and(|n| n == "zsh")
}

/// Escribe el directorio de arranque del panel `id` bajo `runtime` (`<socket>/zdot/<id>`) y devuelve su ruta.
pub fn escribir(runtime: &Path, id: u32, galgo: &str) -> std::io::Result<PathBuf> {
    let dir = runtime.join("zdot").join(id.to_string());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(".zshenv"), zshenv())?;
    std::fs::write(dir.join(".zprofile"), de_usuario(".zprofile"))?;
    std::fs::write(dir.join(".zlogin"), de_usuario(".zlogin"))?;
    std::fs::write(dir.join(".zshrc"), zshrc(galgo))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El .zshrc carga el del usuario antes de definir nada, devuelve ZDOTDIR y define los tres envoltorios.
    #[test]
    fn el_zshrc_carga_el_del_usuario_y_define_los_envoltorios() {
        let t = zshrc("/x/galgo");
        let carga = t.find("source \"$_galgo_usuario/.zshrc\"").unwrap();
        let envoltorio = t.find("claude() {").unwrap();
        assert!(carga < envoltorio, "primero lo del usuario, luego los envoltorios");
        assert!(t.contains("unalias claude pi opencode"));
        assert!(t.contains("_galgo_bin='/x/galgo'"));
        assert!(t.contains("pi() {") && t.contains("opencode() {"));
        assert!(t.contains("export ZDOTDIR=\"$GALGO_ZDOTDIR_USUARIO\""), "ZDOTDIR vuelve al del usuario");
    }

    /// Las rutas con comillas no rompen el zsh generado.
    #[test]
    fn la_ruta_de_galgo_se_escapa() {
        assert!(zshrc("/a b/g'x").contains("_galgo_bin='/a b/g'\\''x'"));
    }

    /// El envoltorio pasa sin tocar los subcomandos, --help y --version; PI no necesita argv; solo zsh se envuelve.
    #[test]
    fn subcomandos_y_otras_shells_pasan_sin_envolver() {
        let t = zshrc("/x/galgo");
        for s in ["--help", "--version", "mcp", "update", "doctor"] {
            assert!(t.contains(s), "{s}");
        }
        assert!(t.contains("if [[ \"$prog\" == pi ]]"));
        assert!(es_zsh("/bin/zsh") && !es_zsh("/bin/bash") && !es_zsh("/opt/fish/bin/fish"));
    }

    #[test]
    fn se_escribe_el_directorio_del_panel() {
        let base = std::env::temp_dir().join(format!("galgo-zdot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = escribir(&base, 7, "/g").unwrap();
        assert!(dir.ends_with("zdot/7"));
        assert!(std::fs::read_to_string(dir.join(".zshenv")).unwrap().contains("GALGO_ZDOTDIR_USUARIO"));
        assert!(std::fs::read_to_string(dir.join(".zprofile")).unwrap().contains("source \"$_galgo_usuario/.zprofile\""));
        assert!(std::fs::read_to_string(dir.join(".zlogin")).unwrap().contains("source \"$_galgo_usuario/.zlogin\""));
        let _ = std::fs::remove_dir_all(base);
    }

    /// Un shell de login de galgo carga el PATH que pone el `.zprofile` del usuario (como en Terminal), y el de
    /// `ZDOTDIR` del panel no lo pisa. Usa un HOME temporal: no toca el del usuario.
    #[test]
    fn el_zprofile_del_usuario_llega_al_shell_de_login() {
        if !std::path::Path::new("/bin/zsh").exists() { return; }
        let base = std::env::temp_dir().join(format!("galgo-zprof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join(".zprofile"), "export GALGO_PRUEBA_LOGIN=desde-zprofile\n").unwrap();
        let dir = escribir(&base.join("rt"), 9, "/g").unwrap();
        let out = std::process::Command::new("/bin/zsh")
            .args(["-l", "-i", "-c", "echo $GALGO_PRUEBA_LOGIN"])
            .env_clear()
            .env("HOME", &home)
            .env("ZDOTDIR", &dir)
            .env("GALGO_ZDOTDIR_USUARIO", "")
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let texto = String::from_utf8_lossy(&out.stdout);
        assert!(texto.contains("desde-zprofile"), "salida: {texto:?} / err: {:?}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(base);
    }
}

#[cfg(test)]
mod panel_agente_tests {
    use super::super::fallos_orquestacion_tests::{rt, vivo};
    use super::super::tests_fantasmas::daemon_con;
    use super::super::*;

    /// Un `claude` escrito a mano marca su panel como orquestado mientras corre, y lo quita al salir.
    #[test]
    fn el_panel_se_marca_orquestado_mientras_corre_el_agente() {
        let r = rt();
        let mut st = State { epoch: 0, ..State::default() };
        let _p = vivo(&mut st, 1, "sh", true, Status::Idle);
        let d = daemon_con(st);
        assert!(!d.state.lock().unwrap().panes[&1].orquestador);
        r.block_on(d.handle(Some(1), Request::PanelAgente { activo: true })).unwrap();
        assert!(d.state.lock().unwrap().panes[&1].orquestador);
        r.block_on(d.handle(Some(1), Request::PanelAgente { activo: false })).unwrap();
        assert!(!d.state.lock().unwrap().panes[&1].orquestador);
    }
}
