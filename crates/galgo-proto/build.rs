// Identificador de build de galgo: un hash del código fuente de galgo-proto (que comparten la CLI, el daemon y la GUI).
// Así dos binarios del mismo código tienen el mismo identificador, y uno de otro código, distinto. No depende del
// archivo ejecutable (que es distinto para cada binario aunque sea del mismo código).
use std::path::Path;

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= *b as u64;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=src");
    let mut archivos: Vec<_> = std::fs::read_dir("src").expect("src").filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file()).collect();
    archivos.sort();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in &archivos {
        fnv(&mut h, p.file_name().unwrap().to_string_lossy().as_bytes());
        fnv(&mut h, &std::fs::read(p).expect("leer fuente"));
    }
    let _ = Path::new("src");
    println!("cargo:rustc-env=GALGO_BUILD_ID={h:016x}");
}
