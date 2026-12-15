//! Ajustes de galgo: modelo, carga y guardado en `~/.galgo/ajustes.toml`.
//!
//! Lógica pura salvo `cargar`/`guardar`, que reciben la ruta (los tests usan carpetas temporales). Reglas:
//! - Si el archivo falta o está roto: valores por defecto y un `Aviso`; nunca un pánico.
//! - Un valor fuera de rango se limita al rango; uno de tipo incorrecto vuelve al valor por defecto. Ambos avisan.
//! - Las claves desconocidas se ignoran en silencio (archivos de versiones futuras siguen abriéndose).
//! - La escritura es atómica: archivo temporal en la misma carpeta y `rename`.
//! - Solo toca `~/.galgo`; nunca la configuración de los agentes (`~/.claude`, `~/.codex`).

use std::fmt;
use std::path::{Path, PathBuf};

/// Algo que el usuario debería saber al cargar (archivo ausente, roto o con valores corregidos). No es un error:
/// la carga siempre devuelve ajustes utilizables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aviso {
    /// Archivo al que se refiere, si hay uno.
    pub archivo: Option<PathBuf>,
    pub mensaje: String,
}

impl Aviso {
    pub fn nuevo(archivo: Option<&Path>, mensaje: impl Into<String>) -> Self {
        Aviso { archivo: archivo.map(Path::to_path_buf), mensaje: mensaje.into() }
    }
}

impl fmt::Display for Aviso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.archivo {
            Some(a) => write!(f, "{}: {}", a.display(), self.mensaje),
            None => f.write_str(&self.mensaje),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorEstilo {
    Bloque,
    Barra,
    Subrayado,
}

impl CursorEstilo {
    pub const TODOS: [CursorEstilo; 3] = [CursorEstilo::Bloque, CursorEstilo::Barra, CursorEstilo::Subrayado];
    pub fn clave(self) -> &'static str {
        match self {
            CursorEstilo::Bloque => "bloque",
            CursorEstilo::Barra => "barra",
            CursorEstilo::Subrayado => "subrayado",
        }
    }
    pub fn desde_clave(s: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|c| c.clave() == s)
    }
}

/// Qué tecla Option actúa como Meta (manda ESC y la tecla) en vez de componer caracteres de macOS. Por defecto
/// ninguna, como Terminal.app: Option+2 en teclado español sigue siendo «@».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionMeta {
    #[default]
    Ninguna,
    Izquierda,
    Derecha,
    Ambas,
}

impl OptionMeta {
    pub const TODAS: [OptionMeta; 4] = [OptionMeta::Ninguna, OptionMeta::Izquierda, OptionMeta::Derecha, OptionMeta::Ambas];
    pub fn clave(self) -> &'static str {
        match self {
            OptionMeta::Ninguna => "ninguna",
            OptionMeta::Izquierda => "izquierda",
            OptionMeta::Derecha => "derecha",
            OptionMeta::Ambas => "ambas",
        }
    }
    pub fn desde_clave(s: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|c| c.clave() == s)
    }
    /// ¿La Option pulsada (`derecha`: la de la derecha; `None` si no se sabe cuál) actúa como Meta?
    pub fn activa(self, derecha: Option<bool>) -> bool {
        match (self, derecha) {
            (OptionMeta::Ninguna, _) => false,
            (OptionMeta::Ambas, _) => true,
            (OptionMeta::Izquierda, d) => d != Some(true),
            (OptionMeta::Derecha, d) => d == Some(true),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Densidad {
    Comoda,
    Compacta,
}

impl Densidad {
    pub fn clave(self) -> &'static str {
        match self {
            Densidad::Comoda => "comoda",
            Densidad::Compacta => "compacta",
        }
    }
    pub fn desde_clave(s: &str) -> Option<Self> {
        match s {
            "comoda" | "cómoda" => Some(Densidad::Comoda),
            "compacta" => Some(Densidad::Compacta),
            _ => None,
        }
    }
}

/// Tamaño de letra del terminal, en puntos.
pub const TAMANO_MIN: f32 = 8.0;
pub const TAMANO_MAX: f32 = 32.0;
/// Altura de línea como múltiplo del tamaño de letra.
pub const ALTURA_MIN: f32 = 1.0;
pub const ALTURA_MAX: f32 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Terminal {
    pub fuente: String,
    pub tamano: f32,
    pub altura_linea: f32,
    pub ligaduras: bool,
    pub cursor_estilo: CursorEstilo,
    pub cursor_parpadeo: bool,
    pub option_meta: OptionMeta,
}

impl Default for Terminal {
    fn default() -> Self {
        Terminal {
            fuente: "OpenMono Nerd".into(),
            tamano: 14.0,
            altura_linea: 1.3,
            ligaduras: false,
            cursor_estilo: CursorEstilo::Bloque,
            cursor_parpadeo: true,
            option_meta: OptionMeta::Ninguna,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemaElegido {
    /// Identificador del tema (`calido-ambar`, `grafito`, … o el nombre de archivo de un tema del usuario).
    pub nombre: String,
    /// Acento elegido; `None` = el del propio tema.
    pub acento: Option<String>,
}

impl Default for TemaElegido {
    fn default() -> Self {
        TemaElegido { nombre: "calido-ambar".into(), acento: None }
    }
}

/// Cómo se ve la barra lateral cuando está abierta: el riel de proyectos (por defecto) o la barra completa.
/// «Oculta» no es un modo: es la barra cerrada (`sidebar` en las preferencias, ⌘B).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarraModo {
    #[default]
    Riel,
    Completa,
}

impl BarraModo {
    pub fn clave(self) -> &'static str {
        match self {
            BarraModo::Riel => "riel",
            BarraModo::Completa => "completa",
        }
    }
    pub fn desde_clave(s: &str) -> Option<Self> {
        match s {
            "riel" => Some(BarraModo::Riel),
            "completa" => Some(BarraModo::Completa),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interfaz {
    pub densidad: Densidad,
    pub barra_abierta: bool,
    pub barra_modo: BarraModo,
    pub reducir_movimiento: bool,
    /// Copiar al portapapeles lo que se selecciona con el ratón, al soltar el botón (sin ⌘C).
    pub copiar_al_seleccionar: bool,
    /// Sonido cuando un agente termina, te necesita o falla (si no es el panel que estás mirando).
    pub sonidos: bool,
}

impl Default for Interfaz {
    fn default() -> Self {
        Interfaz { densidad: Densidad::Comoda, barra_abierta: true, barra_modo: BarraModo::Completa, reducir_movimiento: false, copiar_al_seleccionar: true, sonidos: true }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ajustes {
    pub terminal: Terminal,
    pub tema: TemaElegido,
    pub interfaz: Interfaz,
}

/// `~/.galgo/ajustes.toml`. `None` si no hay `HOME`.
pub fn ruta_por_defecto() -> Option<PathBuf> {
    ruta_con(std::env::var_os("GALGO_AJUSTES"), std::env::var_os("HOME"))
}

/// La lógica de `ruta_por_defecto` con sus entradas explícitas (para probarla sin depender del entorno).
/// `GALGO_AJUSTES` aparta el archivo de ajustes (pruebas y capturas): así nada escribe en el HOME real.
fn ruta_con(ajustes_env: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(ruta) = ajustes_env {
        return Some(PathBuf::from(ruta));
    }
    home.map(|h| PathBuf::from(h).join(".galgo").join("ajustes.toml"))
}

/// Lee los ajustes de `ruta`. Nunca falla: ante cualquier problema devuelve valores por defecto (o los corregidos)
/// junto con los avisos.
pub fn cargar(ruta: &Path) -> (Ajustes, Vec<Aviso>) {
    let texto = match std::fs::read_to_string(ruta) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Ajustes::default(), vec![Aviso::nuevo(Some(ruta), "no existe; se usan los valores por defecto")]);
        }
        Err(e) => return (Ajustes::default(), vec![Aviso::nuevo(Some(ruta), format!("no se pudo leer ({e}); se usan los valores por defecto"))]),
    };
    desde_texto(&texto, Some(ruta))
}

/// ¿Está escrita la clave `seccion.clave` en el archivo? Un archivo ausente o dañado no la tiene.
pub fn tiene_clave(ruta: &Path, seccion: &str, clave: &str) -> bool {
    std::fs::read_to_string(ruta)
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|raiz| raiz.get(seccion).and_then(|v| v.as_table()).map(|t| t.contains_key(clave)))
        .unwrap_or(false)
}

/// Migra la fuente de la GUI vieja (`gui-prefs.json`, `terminal_font`) a `ajustes.toml`, una vez: solo si el archivo
/// de ajustes no tiene `terminal.fuente` escrita. Devuelve `true` si cambió la fuente.
pub fn migrar_fuente(ajustes: &mut Ajustes, legado: Option<String>, escrita_en_ajustes: bool) -> bool {
    match legado {
        Some(f) if !escrita_en_ajustes && ajustes.terminal.fuente != f => {
            ajustes.terminal.fuente = f;
            true
        }
        _ => false,
    }
}

/// Archivo de copia de un `ajustes.toml` dañado (`ajustes.toml.roto`).
pub fn ruta_roto(ruta: &Path) -> PathBuf {
    let mut n = ruta.as_os_str().to_os_string();
    n.push(".roto");
    PathBuf::from(n)
}

/// Si el archivo de ajustes está dañado, guarda una copia (`.roto`) antes de que nada lo sobrescriba. Devuelve la
/// ruta de la copia, o `None` si no hay nada que copiar o la copia falla.
pub fn guardar_copia_si_roto(ruta: &Path, avisos: &[Aviso]) -> Option<PathBuf> {
    if !avisos.iter().any(|a| a.mensaje.contains("dañado")) {
        return None;
    }
    let destino = ruta_roto(ruta);
    std::fs::copy(ruta, &destino).ok().map(|_| destino)
}

/// Interpreta el contenido de un `ajustes.toml`. Separado de `cargar` para poder probarlo sin archivos.
pub fn desde_texto(texto: &str, ruta: Option<&Path>) -> (Ajustes, Vec<Aviso>) {
    let raiz: toml::Table = match texto.parse() {
        Ok(t) => t,
        Err(e) => {
            let primera = e.to_string().lines().next().unwrap_or_default().to_string();
            return (Ajustes::default(), vec![Aviso::nuevo(ruta, format!("archivo dañado ({primera}); se usan los valores por defecto"))]);
        }
    };
    let mut l = Lector { ruta, avisos: Vec::new() };
    let mut a = Ajustes::default();

    if let Some(t) = l.seccion(&raiz, "terminal") {
        if let Some(v) = l.texto(t, "terminal.fuente") {
            let v = v.trim();
            if v.is_empty() {
                l.aviso("terminal.fuente vacía; se usa la de por defecto");
            } else {
                a.terminal.fuente = v.to_string();
            }
        }
        if let Some(v) = l.numero(t, "terminal.tamano", &["tamano", "tamaño"]) {
            a.terminal.tamano = l.limitar("terminal.tamano", v, TAMANO_MIN, TAMANO_MAX);
        }
        if let Some(v) = l.numero(t, "terminal.altura_linea", &["altura_linea"]) {
            a.terminal.altura_linea = l.limitar("terminal.altura_linea", v, ALTURA_MIN, ALTURA_MAX);
        }
        if let Some(v) = l.booleano(t, "terminal.ligaduras") {
            a.terminal.ligaduras = v;
        }
        if let Some(v) = l.texto(t, "terminal.cursor_estilo") {
            match CursorEstilo::desde_clave(v.trim()) {
                Some(c) => a.terminal.cursor_estilo = c,
                None => l.aviso(format!("terminal.cursor_estilo «{v}» no existe (bloque, barra, subrayado); se usa bloque")),
            }
        }
        if let Some(v) = l.booleano(t, "terminal.cursor_parpadeo") {
            a.terminal.cursor_parpadeo = v;
        }
        if let Some(v) = l.texto(t, "terminal.option_meta") {
            match OptionMeta::desde_clave(v.trim()) {
                Some(o) => a.terminal.option_meta = o,
                None => l.aviso(format!("terminal.option_meta «{v}» no existe (ninguna, izquierda, derecha, ambas); se usa ninguna")),
            }
        }
    }
    if let Some(t) = l.seccion(&raiz, "tema") {
        if let Some(v) = l.texto(t, "tema.nombre") {
            if !v.trim().is_empty() {
                a.tema.nombre = v.trim().to_string();
            }
        }
        if let Some(v) = l.texto(t, "tema.acento") {
            let v = v.trim();
            a.tema.acento = if v.is_empty() { None } else { Some(v.to_string()) };
        }
    }
    if let Some(t) = l.seccion(&raiz, "interfaz") {
        if let Some(v) = l.texto(t, "interfaz.densidad") {
            match Densidad::desde_clave(v.trim()) {
                Some(d) => a.interfaz.densidad = d,
                None => l.aviso(format!("interfaz.densidad «{v}» no existe (comoda, compacta); se usa comoda")),
            }
        }
        if let Some(v) = l.booleano(t, "interfaz.barra_abierta") {
            a.interfaz.barra_abierta = v;
        }
        if let Some(v) = l.texto(t, "interfaz.barra_modo") {
            match BarraModo::desde_clave(v.trim()) {
                Some(m) => a.interfaz.barra_modo = m,
                None => l.aviso(format!("interfaz.barra_modo «{v}» no existe (riel, completa); se usa riel")),
            }
        }
        if let Some(v) = l.booleano(t, "interfaz.reducir_movimiento") {
            a.interfaz.reducir_movimiento = v;
        }
        if let Some(v) = l.booleano(t, "interfaz.copiar_al_seleccionar") {
            a.interfaz.copiar_al_seleccionar = v;
        }
        if let Some(v) = l.booleano(t, "interfaz.sonidos") {
            a.interfaz.sonidos = v;
        }
    }
    (a, l.avisos)
}

/// Texto TOML de los ajustes (lo que `guardar` escribe).
pub fn a_texto(a: &Ajustes) -> String {
    let mut terminal = toml::Table::new();
    terminal.insert("fuente".into(), a.terminal.fuente.clone().into());
    terminal.insert("tamano".into(), redondear(a.terminal.tamano).into());
    terminal.insert("altura_linea".into(), redondear(a.terminal.altura_linea).into());
    terminal.insert("ligaduras".into(), a.terminal.ligaduras.into());
    terminal.insert("cursor_estilo".into(), a.terminal.cursor_estilo.clave().into());
    terminal.insert("cursor_parpadeo".into(), a.terminal.cursor_parpadeo.into());
    terminal.insert("option_meta".into(), a.terminal.option_meta.clave().into());
    let mut tema = toml::Table::new();
    tema.insert("nombre".into(), a.tema.nombre.clone().into());
    if let Some(ac) = &a.tema.acento {
        tema.insert("acento".into(), ac.clone().into());
    }
    let mut interfaz = toml::Table::new();
    interfaz.insert("densidad".into(), a.interfaz.densidad.clave().into());
    interfaz.insert("barra_abierta".into(), a.interfaz.barra_abierta.into());
    interfaz.insert("barra_modo".into(), a.interfaz.barra_modo.clave().into());
    interfaz.insert("reducir_movimiento".into(), a.interfaz.reducir_movimiento.into());
    interfaz.insert("copiar_al_seleccionar".into(), a.interfaz.copiar_al_seleccionar.into());
    interfaz.insert("sonidos".into(), a.interfaz.sonidos.into());
    let mut raiz = toml::Table::new();
    raiz.insert("terminal".into(), terminal.into());
    raiz.insert("tema".into(), tema.into());
    raiz.insert("interfaz".into(), interfaz.into());
    format!("# Ajustes de galgo. Se reescribe desde la ventana de Ajustes (Cmd+,).\n\n{}", toml::to_string(&raiz).unwrap_or_default())
}

/// Guarda de forma atómica: escribe `ajustes.toml.tmp-<pid>` en la misma carpeta, lo sincroniza y lo renombra
/// encima del original. Crea la carpeta si falta. Permisos 0600.
pub fn guardar(ruta: &Path, a: &Ajustes) -> std::io::Result<()> {
    use std::io::Write;
    let carpeta = ruta.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(carpeta)?;
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "ajustes.toml".into());
    let tmp = carpeta.join(format!(".{nombre}.tmp-{}", std::process::id()));
    let resultado = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        f.write_all(a_texto(a).as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, ruta)
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    resultado
}

fn redondear(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}

struct Lector<'a> {
    ruta: Option<&'a Path>,
    avisos: Vec<Aviso>,
}

impl<'a> Lector<'a> {
    fn aviso(&mut self, m: impl Into<String>) {
        self.avisos.push(Aviso::nuevo(self.ruta, m));
    }
    fn seccion<'t>(&mut self, raiz: &'t toml::Table, nombre: &str) -> Option<&'t toml::Table> {
        match raiz.get(nombre)? {
            toml::Value::Table(t) => Some(t),
            _ => {
                self.aviso(format!("[{nombre}] no es una sección; se usan sus valores por defecto"));
                None
            }
        }
    }
    fn clave<'s>(ruta_clave: &'s str) -> &'s str {
        ruta_clave.rsplit('.').next().unwrap_or(ruta_clave)
    }
    fn texto<'t>(&mut self, t: &'t toml::Table, ruta_clave: &str) -> Option<&'t str> {
        match t.get(Self::clave(ruta_clave))? {
            toml::Value::String(s) => Some(s),
            _ => {
                self.aviso(format!("{ruta_clave} debe ser texto; se usa el valor por defecto"));
                None
            }
        }
    }
    fn booleano(&mut self, t: &toml::Table, ruta_clave: &str) -> Option<bool> {
        match t.get(Self::clave(ruta_clave))? {
            toml::Value::Boolean(b) => Some(*b),
            _ => {
                self.aviso(format!("{ruta_clave} debe ser true o false; se usa el valor por defecto"));
                None
            }
        }
    }
    /// Número entero o decimal, buscado con cualquiera de sus nombres. `tamano` va sin eñe porque TOML no admite
    /// claves sin comillas fuera de ASCII; también se acepta `"tamaño"` entre comillas.
    fn numero(&mut self, t: &toml::Table, ruta_clave: &str, nombres: &[&str]) -> Option<f32> {
        let v = nombres.iter().find_map(|n| t.get(*n))?;
        let n = match v {
            toml::Value::Integer(i) => *i as f64,
            toml::Value::Float(f) => *f,
            _ => {
                self.aviso(format!("{ruta_clave} debe ser un número; se usa el valor por defecto"));
                return None;
            }
        };
        if !n.is_finite() {
            self.aviso(format!("{ruta_clave} no es un número válido; se usa el valor por defecto"));
            return None;
        }
        Some(n as f32)
    }
    fn limitar(&mut self, ruta_clave: &str, v: f32, min: f32, max: f32) -> f32 {
        let c = v.clamp(min, max);
        if c != v {
            self.aviso(format!("{ruta_clave} = {v} está fuera de {min}–{max}; se usa {c}"));
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carpeta() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("galgo-ajustes-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Un ajustes.toml dañado se copia a `.roto` antes del primer guardado; uno sano no se copia.
    #[test]
    fn el_archivo_roto_se_copia_antes_de_sobrescribirlo() {
        let dir = std::env::temp_dir().join(format!("galgo-roto-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("ajustes.toml");
        std::fs::write(&ruta, "[terminal
fuente = \"x\"").unwrap();
        let (_, avisos) = cargar(&ruta);
        let copia = guardar_copia_si_roto(&ruta, &avisos).expect("hay copia");
        assert_eq!(copia, ruta_roto(&ruta));
        assert_eq!(std::fs::read_to_string(&copia).unwrap(), "[terminal\nfuente = \"x\"", "la copia es el original");
        std::fs::write(&ruta, "[terminal]\nfuente = \"Menlo\"\n").unwrap();
        let (_, sanos) = cargar(&ruta);
        assert!(guardar_copia_si_roto(&ruta, &sanos).is_none(), "un archivo sano no se copia");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Hallazgo 7 (revisión 2): la fuente vieja de gui-prefs se migra una vez; si ajustes.toml ya la tiene, manda ella.
    #[test]
    fn la_fuente_vieja_se_migra_y_la_de_ajustes_manda() {
        let mut a = Ajustes::default();
        assert!(migrar_fuente(&mut a, Some("Monaco".into()), false));
        assert_eq!(a.terminal.fuente, "Monaco", "sin fuente en ajustes.toml, se toma la vieja");
        let mut b = Ajustes::default();
        b.terminal.fuente = "Menlo".into();
        assert!(!migrar_fuente(&mut b, Some("Monaco".into()), true), "con fuente escrita en ajustes.toml, la vieja no pisa");
        assert_eq!(b.terminal.fuente, "Menlo");
    }

    /// Hallazgo 9 (revisión 2): la ruta por defecto no depende del entorno del proceso (GALGO_AJUSTES, HOME).
    #[test]
    fn ruta_por_defecto_va_en_galgo() {
        let casa = std::ffi::OsString::from("/casa");
        assert_eq!(ruta_con(None, Some(casa.clone())), Some(PathBuf::from("/casa/.galgo/ajustes.toml")));
        assert_eq!(ruta_con(Some("/x/a.toml".into()), Some(casa)), Some(PathBuf::from("/x/a.toml")), "GALGO_AJUSTES manda");
        assert_eq!(ruta_con(None, None), None, "sin HOME, no hay ruta");
    }

    #[test]
    fn archivo_ausente_da_defecto_y_aviso() {
        let r = carpeta().join("ajustes.toml");
        let (a, avisos) = cargar(&r);
        assert_eq!(a, Ajustes::default());
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].mensaje.contains("no existe"));
        assert!(!r.exists(), "cargar no debe crear el archivo");
    }

    #[test]
    fn archivo_dañado_da_defecto_y_aviso() {
        for basura in ["[terminal\nfuente = ", "\u{0}\u{1}\u{2}", "tamano = = 3", "[terminal]\ntamaño = 14\n", "[tema]\nnombre = \"a\"\n[tema]\n"] {
            let (a, avisos) = desde_texto(basura, None);
            assert_eq!(a, Ajustes::default(), "{basura:?}");
            assert_eq!(avisos.len(), 1, "{basura:?}");
            assert!(avisos[0].mensaje.contains("dañado"), "{:?}", avisos[0]);
        }
        // Bytes que no son UTF-8: también por defecto, sin pánico.
        let r = carpeta().join("ajustes.toml");
        std::fs::write(&r, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        let (a, avisos) = cargar(&r);
        assert_eq!(a, Ajustes::default());
        assert_eq!(avisos.len(), 1);
    }

    #[test]
    fn ida_y_vuelta() {
        let r = carpeta().join("sub").join("ajustes.toml");
        let a = Ajustes {
            terminal: Terminal {
                fuente: "JetBrains Mono".into(),
                tamano: 15.5,
                altura_linea: 1.45,
                ligaduras: true,
                cursor_estilo: CursorEstilo::Barra,
                cursor_parpadeo: false,
                option_meta: OptionMeta::Izquierda,
            },
            tema: TemaElegido { nombre: "grafito".into(), acento: Some("salvia".into()) },
            interfaz: Interfaz { densidad: Densidad::Compacta, barra_abierta: false, barra_modo: BarraModo::Riel, reducir_movimiento: true, copiar_al_seleccionar: true, sonidos: false },
        };
        guardar(&r, &a).unwrap();
        let (b, avisos) = cargar(&r);
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!(a, b);
        let texto = std::fs::read_to_string(&r).unwrap();
        assert!(texto.contains("\ntamano = 15.5\n"), "{texto}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&r).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn guardado_atomico_no_deja_temporales_y_reemplaza() {
        let d = carpeta();
        let r = d.join("ajustes.toml");
        std::fs::write(&r, "basura vieja").unwrap();
        let mut a = Ajustes::default();
        a.terminal.tamano = 20.0;
        guardar(&r, &a).unwrap();
        assert_eq!(cargar(&r).0.terminal.tamano, 20.0);
        let resto: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(resto, vec![std::ffi::OsString::from("ajustes.toml")]);
    }

    #[test]
    fn guardar_en_ruta_imposible_falla_sin_tocar_nada() {
        let d = carpeta();
        let bloqueo = d.join("archivo");
        std::fs::write(&bloqueo, "x").unwrap();
        // La «carpeta» es un archivo: create_dir_all falla, sin pánico.
        assert!(guardar(&bloqueo.join("ajustes.toml"), &Ajustes::default()).is_err());
        assert_eq!(std::fs::read_to_string(&bloqueo).unwrap(), "x");
    }

    #[test]
    fn fuera_de_rango_se_limita_con_aviso() {
        let (a, avisos) = desde_texto("[terminal]\ntamano = 400\naltura_linea = 0.2\n", None);
        assert_eq!(a.terminal.tamano, TAMANO_MAX);
        assert_eq!(a.terminal.altura_linea, ALTURA_MIN);
        assert_eq!(avisos.len(), 2, "{avisos:?}");
        let (a, _) = desde_texto("[terminal]\n\"tamaño\" = -3\n", None);
        assert_eq!(a.terminal.tamano, TAMANO_MIN);
        let (a, avisos) = desde_texto("[terminal]\ntamano = 13\n", None);
        assert_eq!(a.terminal.tamano, 13.0);
        assert!(avisos.is_empty());
        let (a, avisos) = desde_texto("[terminal]\ntamano = nan\n", None);
        assert_eq!(a.terminal.tamano, Terminal::default().tamano);
        assert_eq!(avisos.len(), 1);
    }

    #[test]
    fn desconocidos_se_ignoran_y_tipos_malos_vuelven_al_defecto() {
        let texto = r#"
            version_futura = 9
            [terminal]
            fuente = "SF Mono"
            ligaduras = "sí"
            cursor_estilo = "triangulo"
            otra_cosa = [1, 2]
            [interfaz]
            densidad = "compacta"
            barra_abierta = 1
            [plugins]
            x = 1
        "#;
        let (a, avisos) = desde_texto(texto, None);
        assert_eq!(a.terminal.fuente, "SF Mono");
        assert!(!a.terminal.ligaduras);
        assert_eq!(a.terminal.cursor_estilo, CursorEstilo::Bloque);
        assert_eq!(a.interfaz.densidad, Densidad::Compacta);
        assert!(a.interfaz.barra_abierta);
        // ligaduras, cursor_estilo y barra_abierta avisan; las claves desconocidas no.
        assert_eq!(avisos.len(), 3, "{avisos:?}");
    }

    #[test]
    fn seccion_que_no_es_tabla_avisa() {
        let (a, avisos) = desde_texto("terminal = 3\ntema = \"grafito\"\n", None);
        assert_eq!(a, Ajustes::default());
        assert_eq!(avisos.len(), 2);
    }

    #[test]
    fn archivo_parcial_completa_con_defecto() {
        let (a, avisos) = desde_texto("[tema]\nnombre = \"medianoche\"\n", None);
        assert!(avisos.is_empty());
        assert_eq!(a.tema.nombre, "medianoche");
        assert_eq!(a.tema.acento, None);
        assert_eq!(a.terminal, Terminal::default());
        assert_eq!(a.interfaz, Interfaz::default());
    }

    #[test]
    fn aviso_muestra_el_archivo() {
        let a = Aviso::nuevo(Some(Path::new("/x/ajustes.toml")), "roto");
        assert_eq!(a.to_string(), "/x/ajustes.toml: roto");
    }

    #[test]
    fn option_meta_por_lado() {
        use OptionMeta::*;
        assert!(!Ninguna.activa(Some(false)) && !Ninguna.activa(Some(true)));
        assert!(Ambas.activa(Some(false)) && Ambas.activa(Some(true)) && Ambas.activa(None));
        assert!(Izquierda.activa(Some(false)) && !Izquierda.activa(Some(true)));
        assert!(Derecha.activa(Some(true)) && !Derecha.activa(Some(false)));
        let (a, avisos) = desde_texto("[terminal]\noption_meta = \"derecha\"\n", None);
        assert_eq!((a.terminal.option_meta, avisos.len()), (Derecha, 0));
        let (a, avisos) = desde_texto("[terminal]\noption_meta = \"arriba\"\n", None);
        assert_eq!((a.terminal.option_meta, avisos.len()), (Ninguna, 1));
        assert_eq!(Terminal::default().option_meta, Ninguna, "como Terminal.app");
    }
}
