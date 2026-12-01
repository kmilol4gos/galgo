//! Preparación de OpenCode en modo orquestador, sin escribir en su configuración del usuario.
//!
//! Lo verificado con OpenCode 2.2.7 (sin modelo, en servidores aislados):
//! - El plugin de TUI solo se carga desde `cli.json` del directorio de configuración. La configuración en línea no lo carga.
//! - `OPENCODE_CONFIG_DIR` **reemplaza** el directorio: sin enlaces, se pierden `opencode.json` (MCP, modelo) y `tui.jsonc`.
//! - Con un directorio de configuración que contiene **enlaces simbólicos** a cada entrada del usuario, se conservan sus
//!   MCP (gsc, openseo, notion, n8n, kapso), y el plugin de galgo carga junto a los suyos.
//!
//! Por eso el lanzador crea un directorio efímero de galgo: enlaces a lo del usuario (sin copiar su contenido, así no
//! se copian credenciales) y un `cli.json` que suma los plugins del usuario y el de galgo. La configuración del usuario
//! no se modifica. El MCP de galgo y las instrucciones de rol van en `OPENCODE_CONFIG_CONTENT`, que se suma a la del usuario.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Plugin de TUI de galgo (ver `opencode-tui.js`): informa estados y entrega por la cola de la sesión.
pub const TUI_JS: &str = include_str!("opencode-tui.js");

/// Entradas del directorio del usuario que no se enlazan: `cli.json` lo genera galgo; `service.json` es del servicio
/// compartido de OpenCode, que el modo standalone no usa.
const NO_ENLAZAR: [&str; 2] = ["cli.json", "service.json"];

/// Lo que se prepara para un panel OpenCode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preparado {
    /// Directorio de configuración efímero (va en `OPENCODE_CONFIG_DIR`).
    pub config_dir: PathBuf,
    /// Archivo de instrucciones de rol (va en la clave `instructions` de la configuración en línea).
    pub instrucciones: PathBuf,
}

/// Directorio de configuración del usuario: `$XDG_CONFIG_HOME/opencode` o `~/.config/opencode`.
pub fn config_del_usuario() -> Option<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(x).join("opencode"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("opencode"))
}

/// Los plugins del usuario (de su `cli.json`) más el de galgo. Las rutas relativas (`./x`, `../x`) se resuelven contra su
/// directorio, porque el directorio efímero está en otro sitio. Si su `cli.json` no se puede leer, no se lanza: un
/// plugin perdido en silencio es peor que un error.
pub fn plugins_compuestos(cli_del_usuario: Option<&str>, config_del_usuario: &Path, plugin_galgo: &Path) -> Result<Vec<Value>, String> {
    let mut plugins: Vec<Value> = Vec::new();
    if let Some(texto) = cli_del_usuario {
        let cli: Value = serde_json::from_str(texto).map_err(|e| format!("no pude leer cli.json de OpenCode ({e}); no lo cambio, y sin él no se compone el plugin de galgo"))?;
        for p in cli.get("plugins").and_then(Value::as_array).cloned().unwrap_or_default() {
            plugins.push(match p.as_str() {
                Some(s) if s.starts_with("./") => json!(config_del_usuario.join(s.trim_start_matches("./")).to_string_lossy()),
                Some(s) if s.starts_with("../") => json!(config_del_usuario.join(s).to_string_lossy()),
                _ => p,
            });
        }
    }
    plugins.push(json!(plugin_galgo.to_string_lossy()));
    Ok(plugins)
}

/// Configuración en línea de OpenCode para un panel: su MCP de galgo y sus instrucciones de rol. Se suma a la del usuario.
pub fn config_en_linea(nombre: &str, mcp: &str, sock: &str, instrucciones: &Path) -> String {
    json!({
        "mcp": { "servers": { "galgo": {
            "type": "local",
            "command": [mcp, "--orquestador"],
            "environment": { "GALGO_PANE": nombre, "GALGO_SOCKET": sock },
            // Sin «codemode», OpenCode ofrece las herramientas de un MCP solo dentro de su `execute`: el modelo no las vería
            // como herramientas. Con `false`, galgo_ask, galgo_task_done… son herramientas normales.
            "codemode": false,
            "disabled": false
        } } },
        "instructions": [instrucciones.to_string_lossy()]
    })
    .to_string()
}

/// Escribe `contenido` en `ruta` solo si cambia, con un archivo temporal y renombrado (no deja un archivo a medias).
fn escribir_si_cambia(ruta: &Path, contenido: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(ruta).ok().as_deref() == Some(contenido) {
        return Ok(());
    }
    std::fs::create_dir_all(ruta.parent().unwrap_or(Path::new(".")))?;
    let tmp = ruta.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, contenido)?;
    std::fs::rename(&tmp, ruta)
}

/// Prepara el directorio efímero de `nombre` bajo `runtime` (el de galgo para OpenCode). `user_config` es el directorio de
/// configuración del usuario, que no se modifica. Se rehace en cada lanzamiento, así que refleja sus cambios.
pub fn preparar(runtime: &Path, nombre: &str, user_config: &Path, instrucciones: &str) -> std::io::Result<Preparado> {
    let plugin_dir = runtime.join("plugin-galgo");
    escribir_si_cambia(&plugin_dir.join("tui.js"), TUI_JS)?;

    let base = runtime.join(nombre);
    let config_dir = base.join("config");
    match std::fs::symlink_metadata(&config_dir) {
        Ok(_) => std::fs::remove_dir_all(&config_dir)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    std::fs::create_dir_all(&config_dir)?;
    if let Ok(entradas) = std::fs::read_dir(user_config) {
        for entrada in entradas.flatten() {
            let nombre_entrada = entrada.file_name();
            if NO_ENLAZAR.iter().any(|n| nombre_entrada == *n) {
                continue;
            }
            std::os::unix::fs::symlink(entrada.path(), config_dir.join(&nombre_entrada))?;
        }
    }

    let cli_texto = std::fs::read_to_string(user_config.join("cli.json")).ok();
    let plugins = plugins_compuestos(cli_texto.as_deref(), user_config, &plugin_dir)
        .map_err(std::io::Error::other)?;
    std::fs::write(config_dir.join("cli.json"), json!({ "plugins": plugins }).to_string())?;

    let ruta_instrucciones = base.join("instrucciones.md");
    escribir_si_cambia(&ruta_instrucciones, instrucciones)?;
    Ok(Preparado { config_dir, instrucciones: ruta_instrucciones })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("galgo-oc-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn los_plugins_del_usuario_se_conservan_y_las_rutas_relativas_se_resuelven() {
        let usuario = Path::new("/home/u/.config/opencode");
        let cli = r#"{"plugins":["./herdr-opencode","paquete-npm"]}"#;
        let out = plugins_compuestos(Some(cli), usuario, Path::new("/rt/plugin-galgo")).unwrap();
        let textos: Vec<&str> = out.iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(textos, vec!["/home/u/.config/opencode/herdr-opencode", "paquete-npm", "/rt/plugin-galgo"]);
    }

    #[test]
    fn sin_cli_del_usuario_solo_va_el_de_galgo_y_un_cli_roto_no_se_lanza() {
        assert_eq!(plugins_compuestos(None, Path::new("/x"), Path::new("/g")).unwrap(), vec![json!("/g")]);
        assert!(plugins_compuestos(Some("{no es json"), Path::new("/x"), Path::new("/g")).is_err(), "sin leer el cli no se compone");
    }

    #[test]
    fn la_configuracion_en_linea_lleva_el_mcp_y_las_instrucciones() {
        let v: Value = serde_json::from_str(&config_en_linea("oc-1", "/b/galgo-mcp", "/s.sock", Path::new("/rt/oc-1/instrucciones.md"))).unwrap();
        assert_eq!(v["mcp"]["servers"]["galgo"]["command"], json!(["/b/galgo-mcp", "--orquestador"]));
        assert_eq!(v["mcp"]["servers"]["galgo"]["environment"]["GALGO_PANE"], "oc-1");
        assert_eq!(v["mcp"]["servers"]["galgo"]["codemode"], false, "las herramientas de galgo son herramientas normales, no código");
        assert_eq!(v["instructions"], json!(["/rt/oc-1/instrucciones.md"]));
    }

    /// Los enlaces apuntan a lo del usuario (no se copia nada), no se enlazan `cli.json` ni `service.json`, y el `cli.json`
    /// del directorio efímero suma el plugin de galgo a los del usuario. El directorio del usuario no cambia.
    #[test]
    fn el_directorio_efimero_enlaza_lo_del_usuario_sin_copiarlo() {
        let base = tmp("prep");
        let usuario = base.join("usuario");
        std::fs::create_dir_all(usuario.join("herdr-opencode")).unwrap();
        std::fs::write(usuario.join("opencode.json"), r#"{"mcp":{"servers":{}}}"#).unwrap();
        std::fs::write(usuario.join("cli.json"), r#"{"plugins":["./herdr-opencode"]}"#).unwrap();
        std::fs::write(usuario.join("service.json"), "secreto").unwrap();
        let antes = std::fs::read_to_string(usuario.join("cli.json")).unwrap();
        let runtime = base.join("runtime");
        let p = preparar(&runtime, "oc-1", &usuario, "instrucciones").unwrap();
        assert!(std::fs::symlink_metadata(p.config_dir.join("opencode.json")).unwrap().file_type().is_symlink(), "enlace, no copia");
        assert!(p.config_dir.join("herdr-opencode").exists());
        assert!(!p.config_dir.join("service.json").exists(), "service.json no se enlaza");
        let cli: Value = serde_json::from_str(&std::fs::read_to_string(p.config_dir.join("cli.json")).unwrap()).unwrap();
        let plugins = cli["plugins"].as_array().unwrap();
        assert_eq!(plugins.len(), 2);
        assert!(plugins[1].as_str().unwrap().ends_with("plugin-galgo"));
        assert_eq!(std::fs::read_to_string(usuario.join("cli.json")).unwrap(), antes, "la configuración del usuario no cambia");
        assert!(runtime.join("plugin-galgo/tui.js").is_file());
        assert_eq!(std::fs::read_to_string(&p.instrucciones).unwrap(), "instrucciones");
        // Se rehace limpio en el siguiente lanzamiento.
        std::fs::write(usuario.join("nuevo.md"), "x").unwrap();
        let p2 = preparar(&runtime, "oc-1", &usuario, "otra").unwrap();
        assert!(p2.config_dir.join("nuevo.md").exists(), "refleja lo nuevo del usuario");
        assert_eq!(std::fs::read_to_string(&p2.instrucciones).unwrap(), "otra");
        let _ = std::fs::remove_dir_all(base);
    }

    /// El plugin de galgo es el archivo que se publica en el directorio efímero, y sigue siendo JS con el contrato del
    /// plugin de TUI (un `export default` con `id` y `setup`).
    #[test]
    fn el_plugin_tiene_el_contrato_de_tui() {
        assert!(TUI_JS.contains("export default") && TUI_JS.contains("setup(api)"));
        assert!(TUI_JS.contains("delivery: \"queue\""), "la entrega va por la cola de la sesión");
        assert!(!TUI_JS.contains("setText") && !TUI_JS.contains("setPrompt") && !TUI_JS.contains("prompt.set"), "nunca escribe en el borrador de la persona");
    }
}
