import UIKit
import CoreText

/// Экран плеера: рисует кадр из Rust и передаёт ему касания.
final class CanvasView: UIView, UIKeyInput {
    var player: OpaquePointer?
    var glyphs = Glyphs()

    private var start = CGPoint.zero
    private var last = CGPoint.zero
    private var pending = false     // кнопка сработает при отпускании, если палец не уехал
    private var scrolling = false
    private var accum: CGFloat = 0
    private let space = CGColorSpaceCreateDeviceRGB()

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .black
        isOpaque = true
        contentMode = .redraw
        isMultipleTouchEnabled = false
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private func pt(_ t: UITouch) -> (Int32, Int32) {
        let p = t.location(in: self)
        return (Int32(p.x.rounded()), Int32(p.y.rounded()))
    }

    // MARK: касания

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let p = player, let t = touches.first else { return }
        let (x, y) = pt(t)
        start = t.location(in: self)
        last = start
        accum = 0
        scrolling = false
        if mp_slider_at(p, x, y) != 0 {
            // ползунок тянется сразу
            pending = false
            mp_touch_down(p, x, y)
        } else {
            // кнопка срабатывает при отпускании: так список можно прокручивать, не нажимая строки
            pending = true
            mp_touch_move(p, x, y)
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let p = player, let t = touches.first else { return }
        let now = t.location(in: self)
        let (x, y) = pt(t)
        if pending {
            if !scrolling && hypot(now.x - start.x, now.y - start.y) > 12 { scrolling = true }
            if scrolling {
                accum += now.y - last.y
                while accum <= -90 { mp_wheel(p, 1); accum += 90 }
                while accum >= 90 { mp_wheel(p, 0); accum -= 90 }
            }
        } else {
            mp_touch_move(p, x, y)
        }
        last = now
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let p = player, let t = touches.first else { return }
        let (x, y) = pt(t)
        if pending && !scrolling {
            mp_touch_down(p, x, y)
        }
        mp_touch_up(p)
        pending = false
        scrolling = false
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let p = player { mp_touch_up(p) }
        pending = false
        scrolling = false
    }

    // MARK: клавиатура (название альбома)

    override var canBecomeFirstResponder: Bool { true }
    var hasText: Bool { true }
    var autocorrectionType: UITextAutocorrectionType = .no
    var autocapitalizationType: UITextAutocapitalizationType = .none
    var spellCheckingType: UITextSpellCheckingType = .no

    func insertText(_ text: String) {
        guard let p = player else { return }
        for scalar in text.unicodeScalars {
            mp_type(p, scalar == "\n" ? 13 : scalar.value)
        }
    }

    func deleteBackward() {
        if let p = player { mp_type(p, 8) }
    }

    func updateKeyboard() {
        guard let p = player else { return }
        let want = mp_typing(p) != 0
        if want && !isFirstResponder { _ = becomeFirstResponder() }
        if !want && isFirstResponder { _ = resignFirstResponder() }
    }

    // MARK: рисование

    private func color(_ c: UInt32) -> CGColor {
        CGColor(red: CGFloat((c >> 16) & 255) / 255, green: CGFloat((c >> 8) & 255) / 255, blue: CGFloat(c & 255) / 255, alpha: 1)
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext(), let p = player else { return }
        let n = mp_frame(p, Int32(bounds.width), Int32(bounds.height))
        guard n >= 8, let base = mp_frame_data(p) else { return }
        let raw = UnsafeRawPointer(base)
        var o = 0
        func u32() -> UInt32 { let v = raw.loadUnaligned(fromByteOffset: o, as: UInt32.self); o += 4; return UInt32(littleEndian: v) }
        func i32() -> Int32 { Int32(bitPattern: u32()) }
        func u8() -> UInt8 { let v = raw.load(fromByteOffset: o, as: UInt8.self); o += 1; return v }
        let count = Int(u32())
        let face = Int(u32())

        var batch: [CGRect] = []
        var batchColor: UInt32 = 0
        func flush() {
            if batch.isEmpty { return }
            ctx.setFillColor(color(batchColor))
            ctx.fill(batch)
            batch.removeAll(keepingCapacity: true)
        }

        ctx.setShouldAntialias(false)
        for _ in 0..<count {
            let kind = u8()
            switch kind {
            case 1:
                let x = i32(), y = i32(), w = i32(), h = i32(), c = u32()
                if w <= 0 || h <= 0 { continue }
                if c != batchColor { flush(); batchColor = c }
                batch.append(CGRect(x: Int(x), y: Int(y), width: Int(w), height: Int(h)))
            case 2:
                flush()
                let x = i32(), y = i32(), size = i32(), c = u32(), rain = u8() != 0, len = Int(u32())
                let text = String(decoding: UnsafeBufferPointer(start: base + o, count: len), as: UTF8.self)
                o += len
                let (line, _) = glyphs.line(text, size: Int(size), rain: rain, face: face)
                let ascent = CTFontGetAscent(glyphs.font(Int(size), rain: rain, face: face))
                ctx.setShouldAntialias(true)
                ctx.setFillColor(color(c))
                ctx.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
                ctx.textPosition = CGPoint(x: CGFloat(x), y: CGFloat(y) + ascent)
                CTLineDraw(line, ctx)
                ctx.setShouldAntialias(false)
            case 3:
                flush()
                let x = CGFloat(i32()), y = CGFloat(i32()), size = Int(i32())
                let bytes = size * size * 4
                let data = Data(bytes: base + o, count: bytes)
                o += bytes
                guard let provider = CGDataProvider(data: data as CFData) else { continue }
                let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
                guard let img = CGImage(width: size, height: size, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: size * 4,
                                        space: space, bitmapInfo: info, provider: provider, decode: nil,
                                        shouldInterpolate: true, intent: .defaultIntent) else { continue }
                ctx.saveGState()
                ctx.setShouldAntialias(true)
                ctx.interpolationQuality = .medium
                // у UIKit начало координат сверху, а CGContext.draw рисует картинку снизу вверх
                ctx.translateBy(x: x, y: y + CGFloat(size))
                ctx.scaleBy(x: 1, y: -1)
                ctx.draw(img, in: CGRect(x: 0, y: 0, width: size, height: size))
                ctx.restoreGState()
            default:
                return
            }
        }
        flush()
    }
}
