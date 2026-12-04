//! Rama de git de la carpeta de un proyecto y si tiene cambios sin commit. Se lee fuera del hilo de la interfaz
//! (`leer` se llama desde un hilo de trabajo) y la barra muestra lo último leído.

use std::path::Path;
use std::process::Command;

/// Lo que la barra muestra de una carpeta: su rama y si hay cambios sin commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estado {
    pub rama: String,
    pub sucio: bool,
}

/// Lee la rama y el estado de `cwd` con git. None si no es un repositorio o git no responde.
pub fn leer(cwd: &Path) -> Option<Estado> {
    let rama = salida(cwd, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let rama = rama.trim().to_string();
    if rama.is_empty() {
        return None;
    }
    let sucio = salida(cwd, &["status", "--porcelain"]).is_some_and(|s| !s.trim().is_empty());
    Some(Estado { rama, sucio })
}

fn salida(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(cwd).args(args).stderr(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Texto corto para la fila del proyecto: «⎇ main» y «●» si hay cambios sin commit.
pub fn etiqueta(e: &Estado) -> String {
    if e.sucio {
        format!("⎇ {} ●", e.rama)
    } else {
        format!("⎇ {}", e.rama)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captura del estado de un repo real: rama, sucio tras editar, limpio tras commit; una carpeta sin git no tiene estado.
    #[test]
    fn lee_la_rama_y_los_cambios_de_un_repo_real() {
        let dir = std::env::temp_dir().join(format!("galgo-git-estado-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let g = |args: &[&str]| Command::new("git").arg("-C").arg(&dir).args(args).output().unwrap();
        g(&["init", "-q", "-b", "trabajo"]);
        g(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "ini"]);
        assert_eq!(leer(&dir), Some(Estado { rama: "trabajo".into(), sucio: false }));
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        assert_eq!(leer(&dir).map(|e| e.sucio), Some(true), "un archivo sin commit");
        assert_eq!(etiqueta(&leer(&dir).unwrap()), "⎇ trabajo ●");
        let sin_git = std::env::temp_dir().join(format!("galgo-sin-git-{}", std::process::id()));
        std::fs::create_dir_all(&sin_git).unwrap();
        assert_eq!(leer(&sin_git), None, "una carpeta sin git no tiene estado");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&sin_git).ok();
    }
}
