// Draws NVRKey's logo and icons. Run `swift assets/make-icons.swift` from the repository root;
// it writes:
//   assets/icon-{16,32,48,64,128,256,512}.png   the app icon (Linux, the settings window)
//   assets/logo-light.png, assets/logo-dark.png  the logo with the name, for light/dark pages
//   assets/macos/AppIcon.icns                    the macOS app icon (needs `iconutil`)
//   assets/macos/status-{vi,en}{,@2x}.png        menu bar template images
//   assets/windows/nvrkey.ico                    the Windows exe icon
//
// The logo: a white key cap on a red-orange tile, with an "N" carrying an acute accent, for
// NVRKey and for Vietnamese diacritics.
import AppKit

let red = NSColor(red: 0.80, green: 0.11, blue: 0.18, alpha: 1)

func bitmap(_ width: Int, _ height: Int, _ draw: (CGContext) -> Void) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
                               bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    draw(context.cgContext)
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

func write(_ data: Data, _ path: String) {
    try! data.write(to: URL(fileURLWithPath: path))
}

/// Draw `text` centered on `center`, by its capital height rather than its line box.
func text(_ text: String, size: CGFloat, weight: NSFont.Weight, color: NSColor, center: CGPoint) {
    let font = NSFont.systemFont(ofSize: size, weight: weight)
    let string = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
    string.draw(at: CGPoint(x: center.x - string.size().width / 2,
                            y: center.y - font.capHeight / 2 + font.descender))
}

/// Draw `text` with its left edge at `x` and its baseline at `baseline`.
func text(_ text: String, size: CGFloat, weight: NSFont.Weight, color: NSColor, x: CGFloat, baseline: CGFloat) {
    let font = NSFont.systemFont(ofSize: size, weight: weight)
    let string = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
    string.draw(at: CGPoint(x: x, y: baseline + font.descender))
}

/// The app icon in the square `rect`.
func icon(_ c: CGContext, _ rect: CGRect) {
    let s = rect.width
    // the tile, inset like macOS app icons
    let tile = rect.insetBy(dx: s * 0.1, dy: s * 0.1)
    c.saveGState()
    c.addPath(CGPath(roundedRect: tile, cornerWidth: s * 0.18, cornerHeight: s * 0.18, transform: nil))
    c.clip()
    let colors = [NSColor(red: 0.85, green: 0.13, blue: 0.20, alpha: 1).cgColor,
                  NSColor(red: 0.97, green: 0.45, blue: 0.20, alpha: 1).cgColor] as CFArray
    let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colors, locations: [0, 1])!
    c.drawLinearGradient(gradient, start: CGPoint(x: tile.minX, y: tile.maxY),
                         end: CGPoint(x: tile.maxX, y: tile.minY), options: [])
    c.restoreGState()
    // the key cap
    let cap = tile.insetBy(dx: s * 0.12, dy: s * 0.12).offsetBy(dx: 0, dy: s * 0.012)
    c.saveGState()
    c.setShadow(offset: CGSize(width: 0, height: -s * 0.025), blur: s * 0.05,
                color: NSColor(white: 0, alpha: 0.35).cgColor)
    c.addPath(CGPath(roundedRect: cap, cornerWidth: s * 0.1, cornerHeight: s * 0.1, transform: nil))
    c.setFillColor(NSColor(white: 0.985, alpha: 1).cgColor)
    c.fillPath()
    c.restoreGState()
    // Ń
    text("N", size: s * 0.36, weight: .heavy, color: red,
         center: CGPoint(x: cap.midX, y: cap.midY - s * 0.035))
    c.setLineCap(.round)
    c.setLineWidth(s * 0.045)
    c.setStrokeColor(red.cgColor)
    c.move(to: CGPoint(x: cap.midX - s * 0.015, y: cap.midY + s * 0.125))
    c.addLine(to: CGPoint(x: cap.midX + s * 0.07, y: cap.midY + s * 0.175))
    c.strokePath()
}

func iconPNG(_ size: Int) -> Data {
    bitmap(size, size) { icon($0, CGRect(x: 0, y: 0, width: size, height: size)) }
}

/// The logo with the name, `textColor` for the page it goes on.
func logo(textColor: NSColor, subtitleColor: NSColor) -> Data {
    let height: CGFloat = 280
    return bitmap(1040, Int(height)) { c in
        icon(c, CGRect(x: 0, y: 0, width: height, height: height))
        text("NVRKey", size: 128, weight: .heavy, color: textColor, x: height + 10, baseline: 128)
        text("NVIAI Vietnamese Rust Key", size: 46, weight: .medium, color: subtitleColor,
             x: height + 16, baseline: 52)
    }
}

/// Menu bar: a filled rounded square with the letter cut out (a template image).
func statusIcon(_ letter: String, _ size: Int) -> Data {
    bitmap(size, size) { c in
        let s = CGFloat(size)
        let box = CGRect(x: s * 0.06, y: s * 0.06, width: s * 0.88, height: s * 0.88)
        c.addPath(CGPath(roundedRect: box, cornerWidth: s * 0.2, cornerHeight: s * 0.2, transform: nil))
        c.setFillColor(NSColor.black.cgColor)
        c.fillPath()
        c.setBlendMode(.clear)
        text(letter, size: s * 0.68, weight: .heavy, color: .black, center: CGPoint(x: box.midX, y: box.midY))
    }
}

/// An .ico file holding PNG images (supported since Windows Vista).
func ico(_ sizes: [Int]) -> Data {
    let images = sizes.map(iconPNG)
    var data = Data()
    func u16(_ v: Int) { data.append(contentsOf: [UInt8(v & 0xFF), UInt8(v >> 8 & 0xFF)]) }
    func u32(_ v: Int) { u16(v & 0xFFFF); u16(v >> 16 & 0xFFFF) }
    u16(0); u16(1); u16(sizes.count)
    var offset = 6 + 16 * sizes.count
    for (size, image) in zip(sizes, images) {
        data.append(UInt8(size >= 256 ? 0 : size)) // 0 means 256
        data.append(UInt8(size >= 256 ? 0 : size))
        data.append(0); data.append(0)              // no palette, reserved
        u16(1); u16(32)                             // planes, bits per pixel
        u32(image.count); u32(offset)
        offset += image.count
    }
    images.forEach { data.append($0) }
    return data
}

let fm = FileManager.default
for dir in ["assets/macos", "assets/windows"] {
    try! fm.createDirectory(atPath: dir, withIntermediateDirectories: true)
}

for size in [16, 32, 48, 64, 128, 256, 512] {
    write(iconPNG(size), "assets/icon-\(size).png")
}
write(logo(textColor: NSColor(white: 0.12, alpha: 1), subtitleColor: NSColor(white: 0.42, alpha: 1)),
      "assets/logo-light.png")
write(logo(textColor: NSColor(white: 0.96, alpha: 1), subtitleColor: NSColor(white: 0.70, alpha: 1)),
      "assets/logo-dark.png")

let iconset = NSTemporaryDirectory() + "AppIcon.iconset"
try? fm.removeItem(atPath: iconset)
try! fm.createDirectory(atPath: iconset, withIntermediateDirectories: true)
for (name, size) in [("16x16", 16), ("16x16@2x", 32), ("32x32", 32), ("32x32@2x", 64),
                     ("128x128", 128), ("128x128@2x", 256), ("256x256", 256),
                     ("256x256@2x", 512), ("512x512", 512), ("512x512@2x", 1024)] {
    write(iconPNG(size), "\(iconset)/icon_\(name).png")
}
let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["-c", "icns", iconset, "-o", "assets/macos/AppIcon.icns"]
try! iconutil.run()
iconutil.waitUntilExit()
try? fm.removeItem(atPath: iconset)

for (name, letter) in [("vi", "V"), ("en", "E")] {
    write(statusIcon(letter, 18), "assets/macos/status-\(name).png")
    write(statusIcon(letter, 36), "assets/macos/status-\(name)@2x.png")
}

write(ico([16, 24, 32, 48, 64, 128, 256]), "assets/windows/nvrkey.ico")
