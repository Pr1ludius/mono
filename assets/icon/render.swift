// render.swift — the image half of make_icon.py (macOS only; build: swiftc -O render.swift).
//
//   render car <Assets.car> <icon name> <out dir> <size>…   the compiled icon (Icon Composer,
//        the system's own drawing: Liquid Glass on macOS 26+) in the light and the dark look,
//        <out dir>/light-<size>.png and dark-<size>.png
//   render svg <in.svg> <size> <out.png>                    any SVG, flat (macOS draws it)
//   render preview <out.png> <dir>                           docs/icon-preview.png from <dir>'s
//        light-/dark-1024, -128, -32, -16 renders
import AppKit

func bitmap(_ size: Int) -> NSBitmapImageRep {
    NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4,
                     hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
}

func save(_ rep: NSBitmapImageRep, _ path: String) {
    try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: path))
}

func draw(_ img: NSImage, _ size: Int, _ appearance: NSAppearance.Name? = nil) -> NSBitmapImageRep {
    let rep = bitmap(size)
    NSGraphicsContext.saveGraphicsState()
    let ctx = NSGraphicsContext(bitmapImageRep: rep)!
    ctx.imageInterpolation = .high
    NSGraphicsContext.current = ctx
    let rect = NSRect(x: 0, y: 0, width: size, height: size)
    if let a = appearance {
        NSAppearance(named: a)!.performAsCurrentDrawingAppearance { img.draw(in: rect) }
    } else {
        img.draw(in: rect)
    }
    NSGraphicsContext.restoreGraphicsState()
    return rep
}

let a = CommandLine.arguments
switch a.count > 1 ? a[1] : "" {
case "car":
    // An app icon in an asset catalog only loads from a bundle: make a throwaway one.
    let fm = FileManager.default
    let tmp = fm.temporaryDirectory.appendingPathComponent("mono-icon-\(getpid()).bundle")
    try? fm.removeItem(at: tmp)
    try! fm.createDirectory(at: tmp.appendingPathComponent("Contents/Resources"), withIntermediateDirectories: true)
    try! fm.copyItem(atPath: a[2], toPath: tmp.appendingPathComponent("Contents/Resources/Assets.car").path)
    let plist = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>app.mono.icon-render.\(getpid())</string></dict></plist>"
    try! plist.write(to: tmp.appendingPathComponent("Contents/Info.plist"), atomically: true, encoding: .utf8)
    defer { try? fm.removeItem(at: tmp) }
    guard let img = Bundle(path: tmp.path)!.image(forResource: NSImage.Name(a[3])) else {
        FileHandle.standardError.write("render: no icon \(a[3]) in \(a[2])\n".data(using: .utf8)!)
        exit(1)
    }
    for s in a[5...] {
        let size = Int(s)!
        save(draw(img, size, .aqua), "\(a[4])/light-\(size).png")
        save(draw(img, size, .darkAqua), "\(a[4])/dark-\(size).png")
    }
case "svg":
    guard let img = NSImage(contentsOfFile: a[2]) else {
        FileHandle.standardError.write("render: can't read \(a[2])\n".data(using: .utf8)!)
        exit(1)
    }
    save(draw(img, Int(a[3])!), a[4])
case "preview":
    // Each look at 1024 (shown at 512), 128, 32 and 16 at their size, and 32 / 16 magnified,
    // on a light and on a dark ground.
    let dir = a[3], W = 1320, H = 640
    let sheet = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: W * 2, pixelsHigh: H * 2, bitsPerSample: 8, samplesPerPixel: 4,
                                 hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    let ctx = NSGraphicsContext(bitmapImageRep: sheet)!
    NSGraphicsContext.current = ctx
    let grounds: [(NSColor, NSColor)] = [(NSColor(srgbRed: 0.95, green: 0.95, blue: 0.97, alpha: 1), NSColor(white: 0.23, alpha: 1)),
                                         (NSColor(srgbRed: 0.11, green: 0.11, blue: 0.12, alpha: 1), NSColor(white: 0.78, alpha: 1))]
    for (row, look) in ["light", "dark"].enumerated() {
        for (col, (ground, ink)) in grounds.enumerated() {
            let x0 = CGFloat(col * W), y0 = CGFloat((1 - row) * H)
            ground.setFill(); NSRect(x: x0, y: y0, width: CGFloat(W), height: CGFloat(H)).fill()
            func put(_ size: Int, _ x: CGFloat, _ y: CGFloat, _ shown: CGFloat, pixelated: Bool = false) {
                let img = NSImage(contentsOfFile: "\(dir)/\(look)-\(size).png")!
                ctx.imageInterpolation = pixelated ? .none : .high
                img.draw(in: NSRect(x: x0 + x, y: y0 + CGFloat(H) - y - shown, width: shown, height: shown))
            }
            func label(_ s: String, _ x: CGFloat, _ y: CGFloat) {
                NSAttributedString(string: s, attributes: [.font: NSFont.systemFont(ofSize: 22), .foregroundColor: ink])
                    .draw(at: NSPoint(x: x0 + x, y: y0 + CGFloat(H) - y - 26))
            }
            label(look == "light" ? "macOS light mode: 1024" : "macOS dark mode: 1024", 40, 30)
            put(1024, 40, 70, 512)
            label("128", 600, 70); put(128, 600, 104, 128)
            label("32", 760, 70); put(32, 760, 104, 32)
            label("16", 820, 70); put(16, 820, 104, 16)
            label("32 px, 8x", 600, 270); put(32, 600, 304, 256, pixelated: true)
            label("16 px, 16x", 900, 270); put(16, 900, 304, 256, pixelated: true)
        }
    }
    NSGraphicsContext.restoreGraphicsState()
    save(sheet, a[2])
default:
    FileHandle.standardError.write("usage: render car|svg|preview …\n".data(using: .utf8)!)
    exit(2)
}
