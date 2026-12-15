use crate::term::BufWrite as _;
use alloc::string::String;

/// Represents a foreground or background color for cells.
#[derive(Eq, PartialEq, Debug, Copy, Clone, Default)]
pub enum Color {
    /// The default terminal color.
    #[default]
    Default,

    /// An indexed terminal color.
    Idx(u8),

    /// An RGB terminal color. The parameters are (red, green, blue).
    Rgb(u8, u8, u8),
}

const TEXT_MODE_INTENSITY: u8 = 0b0000_0011;
const TEXT_MODE_BOLD: u8 = 0b0000_0001;
const TEXT_MODE_DIM: u8 = 0b0000_0010;
const TEXT_MODE_ITALIC: u8 = 0b0000_0100;
const TEXT_MODE_UNDERLINE: u8 = 0b0000_1000;
const TEXT_MODE_INVERSE: u8 = 0b0001_0000;
// galgo: tachado (SGR 9) y parpadeo (SGR 5); vt100 0.18 los descartaba.
const TEXT_MODE_STRIKE: u8 = 0b0010_0000;
const TEXT_MODE_BLINK: u8 = 0b0100_0000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Attrs {
    pub fgcolor: Color,
    pub bgcolor: Color,
    pub mode: u8,
    /// galgo: color del subrayado (SGR 58/59); `Default` = el del texto.
    pub ul_color: Color,
    /// galgo: estilo del subrayado en los bits `EXTRA_UL` (0 sin subrayado, 1 simple, 2 doble, 3 ondulado,
    /// 4 punteado, 5 discontinuo) y sobrerrayado (SGR 53/55) en `EXTRA_OVERLINE`.
    pub extra: u8,
}

const EXTRA_UL: u8 = 0b0000_0111;
const EXTRA_OVERLINE: u8 = 0b0000_1000;

/// Estilo de subrayado (SGR 4:x, 21). Añadido por galgo.
pub const SUBRAYADO_SIMPLE: u8 = 1;
pub const SUBRAYADO_DOBLE: u8 = 2;
#[allow(dead_code)] // lo pinta la GUI (Raya::Ondulada); aquí solo se guarda
pub const SUBRAYADO_ONDULADO: u8 = 3;
pub const SUBRAYADO_PUNTEADO: u8 = 4;
pub const SUBRAYADO_DISCONTINUO: u8 = 5;

impl Default for Attrs {
    fn default() -> Self {
        Self::new()
    }
}

impl Attrs {
    pub const fn new() -> Self {
        Self {
            fgcolor: Color::Default,
            bgcolor: Color::Default,
            mode: 0,
            ul_color: Color::Default,
            extra: 0,
        }
    }

    pub fn bold(&self) -> bool {
        self.mode & TEXT_MODE_BOLD != 0
    }

    pub fn dim(&self) -> bool {
        self.mode & TEXT_MODE_DIM != 0
    }

    fn intensity(&self) -> u8 {
        self.mode & TEXT_MODE_INTENSITY
    }

    pub fn set_bold(&mut self) {
        self.mode &= !TEXT_MODE_INTENSITY;
        self.mode |= TEXT_MODE_BOLD;
    }

    pub fn set_dim(&mut self) {
        self.mode &= !TEXT_MODE_INTENSITY;
        self.mode |= TEXT_MODE_DIM;
    }

    pub fn set_normal_intensity(&mut self) {
        self.mode &= !TEXT_MODE_INTENSITY;
    }

    pub fn italic(&self) -> bool {
        self.mode & TEXT_MODE_ITALIC != 0
    }

    pub fn set_italic(&mut self, italic: bool) {
        if italic {
            self.mode |= TEXT_MODE_ITALIC;
        } else {
            self.mode &= !TEXT_MODE_ITALIC;
        }
    }

    pub fn underline(&self) -> bool {
        self.mode & TEXT_MODE_UNDERLINE != 0
    }

    pub fn set_underline(&mut self, underline: bool) {
        self.set_subrayado(if underline { SUBRAYADO_SIMPLE } else { 0 });
    }

    /// galgo: estilo del subrayado (0 = sin subrayado; ver `SUBRAYADO_*`).
    pub fn subrayado(&self) -> u8 {
        self.extra & EXTRA_UL
    }

    pub fn set_subrayado(&mut self, estilo: u8) {
        let estilo = estilo.min(SUBRAYADO_DISCONTINUO);
        self.extra = (self.extra & !EXTRA_UL) | estilo;
        if estilo == 0 {
            self.mode &= !TEXT_MODE_UNDERLINE;
        } else {
            self.mode |= TEXT_MODE_UNDERLINE;
        }
    }

    pub fn overline(&self) -> bool {
        self.extra & EXTRA_OVERLINE != 0
    }

    pub fn set_overline(&mut self, overline: bool) {
        if overline {
            self.extra |= EXTRA_OVERLINE;
        } else {
            self.extra &= !EXTRA_OVERLINE;
        }
    }

    pub fn inverse(&self) -> bool {
        self.mode & TEXT_MODE_INVERSE != 0
    }

    pub fn strikethrough(&self) -> bool {
        self.mode & TEXT_MODE_STRIKE != 0
    }

    pub fn set_strikethrough(&mut self, strike: bool) {
        if strike {
            self.mode |= TEXT_MODE_STRIKE;
        } else {
            self.mode &= !TEXT_MODE_STRIKE;
        }
    }

    pub fn blink(&self) -> bool {
        self.mode & TEXT_MODE_BLINK != 0
    }

    pub fn set_blink(&mut self, blink: bool) {
        if blink {
            self.mode |= TEXT_MODE_BLINK;
        } else {
            self.mode &= !TEXT_MODE_BLINK;
        }
    }

    pub fn set_inverse(&mut self, inverse: bool) {
        if inverse {
            self.mode |= TEXT_MODE_INVERSE;
        } else {
            self.mode &= !TEXT_MODE_INVERSE;
        }
    }

    pub fn write_escape_code_diff(
        &self,
        contents: &mut String,
        other: &Self,
    ) {
        self.write_escape_code_diff_fmt(contents, other)
            .expect("writing to a String cannot fail");
    }

    pub fn write_escape_code_diff_fmt(
        &self,
        writer: &mut impl alloc::fmt::Write,
        other: &Self,
    ) -> alloc::fmt::Result {
        if self != other && self == &Self::default() {
            return crate::term::ClearAttrs.write_fmt(writer);
        }

        let attrs = crate::term::Attrs::default();

        let attrs = if self.fgcolor == other.fgcolor {
            attrs
        } else {
            attrs.fgcolor(self.fgcolor)
        };
        let attrs = if self.bgcolor == other.bgcolor {
            attrs
        } else {
            attrs.bgcolor(self.bgcolor)
        };
        let attrs = if self.intensity() == other.intensity() {
            attrs
        } else {
            attrs.intensity(match self.intensity() {
                0 => crate::term::Intensity::Normal,
                TEXT_MODE_BOLD => crate::term::Intensity::Bold,
                TEXT_MODE_DIM => crate::term::Intensity::Dim,
                _ => unreachable!(),
            })
        };
        let attrs = if self.italic() == other.italic() {
            attrs
        } else {
            attrs.italic(self.italic())
        };
        let attrs = if self.underline() == other.underline() {
            attrs
        } else {
            attrs.underline(self.underline())
        };
        // galgo: estilo (si no es el simple), color de subrayado y sobrerrayado.
        let attrs = if self.subrayado() == other.subrayado() || self.subrayado() <= SUBRAYADO_SIMPLE {
            attrs
        } else {
            attrs.subrayado(self.subrayado())
        };
        let attrs = if self.ul_color == other.ul_color {
            attrs
        } else {
            attrs.ul_color(self.ul_color)
        };
        let attrs = if self.overline() == other.overline() {
            attrs
        } else {
            attrs.overline(self.overline())
        };
        let attrs = if self.inverse() == other.inverse() {
            attrs
        } else {
            attrs.inverse(self.inverse())
        };
        let attrs = if self.strikethrough() == other.strikethrough() {
            attrs
        } else {
            attrs.strikethrough(self.strikethrough())
        };
        let attrs = if self.blink() == other.blink() {
            attrs
        } else {
            attrs.blink(self.blink())
        };

        attrs.write_fmt(writer)
    }
}
