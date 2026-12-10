import UIKit
import CoreText

/// Шрифты и строки CoreText с кэшем: ими рисуется текст и измеряется его ширина.
final class Glyphs {
    private var fonts: [Int: CTFont] = [:]
    private var lines: [String: (CTLine, CGFloat)] = [:]
    // порядок как в FONTS на стороне Rust: Command Prompt, Lucida Console, Courier New, Segoe UI
    private static let faces = ["Menlo-Regular", "Courier", "CourierNewPSMT", ""]

    func font(_ size: Int, rain: Bool, face: Int) -> CTFont {
        let key = size * 32 + (rain ? 16 : 0) + min(max(face, 0), 3)
        if let f = fonts[key] { return f }
        let s = CGFloat(size)
        let f: CTFont
        if rain {
            f = CTFontCreateWithName("HiraginoSans-W6" as CFString, s, nil)
        } else if Self.faces[min(max(face, 0), 3)].isEmpty {
            f = CTFontCreateUIFontForLanguage(.system, s, nil) ?? CTFontCreateWithName("Helvetica" as CFString, s, nil)
        } else {
            f = CTFontCreateWithName(Self.faces[min(max(face, 0), 3)] as CFString, s, nil)
        }
        fonts[key] = f
        return f
    }

    func line(_ text: String, size: Int, rain: Bool, face: Int) -> (CTLine, CGFloat) {
        let key = "\(size)|\(rain ? 1 : 0)|\(face)|\(text)"
        if let hit = lines[key] { return hit }
        if lines.count > 1500 { lines.removeAll(keepingCapacity: true) }
        let attrs: [NSAttributedString.Key: Any] = [
            NSAttributedString.Key(kCTFontAttributeName as String): font(size, rain: rain, face: face),
            NSAttributedString.Key(kCTForegroundColorFromContextAttributeName as String): true,
        ]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attrs))
        let width = CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))
        lines[key] = (line, width)
        return (line, width)
    }

    func width(_ text: String, size: Int, face: Int) -> Int {
        Int(line(text, size: size, rain: false, face: face).1.rounded(.up))
    }
}
