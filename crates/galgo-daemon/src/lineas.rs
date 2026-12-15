//! Lector de líneas de una conexión del socket, con tope de tamaño. `tokio::io::Lines` crece sin límite: una línea de
//! gigabytes (un cliente roto o ajeno al usuario) habría llenado la memoria del daemon. Aquí una línea mayor de
//! `MAX_LINEA` es un error y la conexión se cierra. Misma forma de uso que `Lines::next_line`.

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

/// Tamaño máximo de una línea de solicitud (sin el salto). Las solicitudes legítimas (un pegado grande) quedan muy por debajo.
pub const MAX_LINEA: usize = 1 << 20;

pub struct Lineas<R> {
    r: BufReader<R>,
}

impl<R: AsyncRead + Unpin> Lineas<R> {
    pub fn new(r: R) -> Self {
        Lineas { r: BufReader::new(r) }
    }

    /// Siguiente línea sin su salto (`\n` o `\r\n`); `None` al cerrarse la conexión.
    pub async fn next_line(&mut self) -> std::io::Result<Option<String>> {
        let mut linea: Vec<u8> = Vec::new();
        loop {
            let disponible = self.r.fill_buf().await?;
            if disponible.is_empty() {
                return if linea.is_empty() { Ok(None) } else { acabar(linea).map(Some) };
            }
            match disponible.iter().position(|&b| b == b'\n') {
                Some(i) => {
                    linea.extend_from_slice(&disponible[..i]);
                    self.r.consume(i + 1);
                    return acabar(linea).map(Some);
                }
                None => {
                    let n = disponible.len();
                    linea.extend_from_slice(disponible);
                    self.r.consume(n);
                }
            }
            if linea.len() > MAX_LINEA {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "línea de solicitud demasiado larga"));
            }
        }
    }
}

fn acabar(mut linea: Vec<u8>) -> std::io::Result<String> {
    if linea.last() == Some(&b'\r') {
        linea.pop();
    }
    String::from_utf8(linea).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn lineas_de(texto: &[u8]) -> Lineas<&[u8]> {
        Lineas::new(texto)
    }

    #[tokio::test]
    async fn parte_por_saltos_y_quita_el_retorno() {
        let mut l = lineas_de(b"uno\r\ndos\n\ntres").await;
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("uno"));
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("dos"));
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some(""));
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("tres"), "sin salto final también es línea");
        assert_eq!(l.next_line().await.unwrap(), None);
    }

    #[tokio::test]
    async fn una_linea_demasiado_larga_se_rechaza() {
        let grande = vec![b'x'; MAX_LINEA + 10];
        let mut l = lineas_de(&grande).await;
        let e = l.next_line().await.unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    }
}
