// Genera el icono de galgo (PNG 1024×1024) a partir de assets/logo.png, en la rejilla de iconos de macOS
// (cuadro de 824 con 100 de margen). El original trae restos sueltos alrededor del cuadro: se recorta.
// Uso: swift scripts/make-icon.swift SALIDA.png [LOGO.png]
import AppKit

let args = CommandLine.arguments
let out = args.count > 1 ? args[1] : "icon-1024.png"
let logo = args.count > 2 ? args[2] : URL(fileURLWithPath: args[0]).deletingLastPathComponent().appendingPathComponent("../assets/logo.png").path
guard let origen = NSImage(contentsOfFile: logo)?.cgImage(forProposedRect: nil, context: nil, hints: nil),
      let ctx = CGContext(data: nil, width: 1024, height: 1024, bitsPerComponent: 8, bytesPerRow: 0,
                          space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
else { fputs("no se pudo leer \(logo)\n", stderr); exit(1) }
ctx.interpolationQuality = .high

let cuadro = CGRect(x: 100, y: 100, width: 824, height: 824)
// Dónde está el cuadro dentro del original (1254×1254, medido desde abajo a la izquierda).
let enOrigen = CGRect(x: 95, y: 96, width: 1055, height: 1058)
let sx = cuadro.width / enOrigen.width, sy = cuadro.height / enOrigen.height

// Fondo crema del propio logo, y encima el dibujo recortado un poco por dentro de su borde.
ctx.addPath(CGPath(roundedRect: cuadro, cornerWidth: 186, cornerHeight: 186, transform: nil))
ctx.clip()
ctx.setFillColor(CGColor(srgbRed: 0.976, green: 0.953, blue: 0.929, alpha: 1))
ctx.fill(cuadro)
ctx.addPath(CGPath(roundedRect: cuadro.insetBy(dx: 7, dy: 7), cornerWidth: 205, cornerHeight: 205, transform: nil))
ctx.clip()
ctx.draw(origen, in: CGRect(x: cuadro.minX - enOrigen.minX * sx, y: cuadro.minY - enOrigen.minY * sy,
                            width: CGFloat(origen.width) * sx, height: CGFloat(origen.height) * sy))

guard let img = ctx.makeImage(), let png = NSBitmapImageRep(cgImage: img).representation(using: .png, properties: [:]) else {
    fputs("no se pudo generar el PNG\n", stderr); exit(1)
}
try png.write(to: URL(fileURLWithPath: out))
