// Draws NVRKey's logo and icons. Run `swift assets/make-icons.swift` from the repository root;
// it writes:
//   assets/icon-{16,32,48,64,128,256,512}.png   the app icon (Linux, the settings window)
//   assets/logo.png                              the logo with the name, for light and dark pages
//   assets/macos/AppIcon.icns                    the macOS app icon (needs `iconutil`)
//   assets/macos/status-{vi,en}{,@2x}.png        menu bar template images
//   assets/windows/nvrkey.ico                    the Windows exe icon
//
// The logo: a white "V" with a yellow acute accent on a red tile, for Vietnamese and its
// diacritics.
import AppKit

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

/// The red of the tile and of the name.
let red = NSColor(red: 0.84, green: 0.15, blue: 0.12, alpha: 1)

/// The app icon in the square `rect`.
func icon(_ c: CGContext, _ rect: CGRect) {
    let s = rect.width
    // the tile, inset like macOS app icons
    let tile = rect.insetBy(dx: s * 0.1, dy: s * 0.1)
    c.addPath(CGPath(roundedRect: tile, cornerWidth: s * 0.18, cornerHeight: s * 0.18, transform: nil))
    c.setFillColor(red.cgColor)
    c.fillPath()
    // V
    c.setLineCap(.round)
    c.setLineJoin(.round)
    c.setLineWidth(s * 0.095)
    c.setStrokeColor(NSColor.white.cgColor)
    let top = tile.midY + s * 0.10
    c.move(to: CGPoint(x: tile.midX - s * 0.185, y: top))
    c.addLine(to: CGPoint(x: tile.midX, y: tile.midY - s * 0.20))
    c.addLine(to: CGPoint(x: tile.midX + s * 0.185, y: top))
    c.strokePath()
    // the acute accent
    c.setLineWidth(s * 0.07)
    c.setStrokeColor(NSColor(red: 1, green: 0.82, blue: 0.25, alpha: 1).cgColor)
    c.move(to: CGPoint(x: tile.midX - s * 0.035, y: tile.midY + s * 0.215))
    c.addLine(to: CGPoint(x: tile.midX + s * 0.075, y: tile.midY + s * 0.295))
    c.strokePath()
}

func iconPNG(_ size: Int) -> Data {
    bitmap(size, size) { icon($0, CGRect(x: 0, y: 0, width: size, height: size)) }
}

/// The logo with the name. The name is in the tile's red, which shows on white and on dark
/// pages alike: one image, whatever the theme of the page.
func logo() -> Data {
    let height: CGFloat = 280
    return bitmap(820, Int(height)) { c in
        icon(c, CGRect(x: 0, y: 0, width: height, height: height))
        text("NVRKey", size: 128, weight: .heavy, color: red, x: height + 10, baseline: 94)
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
write(logo(), "assets/logo.png")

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
