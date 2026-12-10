import UIKit
import AVFoundation
import MediaPlayer

/// То, что Rust-ядро получает как «хозяина»: звук, шрифты и декодер картинок.
final class PlayerHost {
    let audio = AudioHost()
    let glyphs = Glyphs()

    func decode(_ data: Data, _ out: UnsafeMutablePointer<UInt32>) -> Bool {
        let n = Int(mp_cover_size())
        guard let img = UIImage(data: data)?.cgImage else { return false }
        let info = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        guard let ctx = CGContext(data: out, width: n, height: n, bitsPerComponent: 8, bytesPerRow: n * 4,
                                  space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info) else { return false }
        ctx.interpolationQuality = .high
        let iw = CGFloat(img.width), ih = CGFloat(img.height), side = CGFloat(n)
        let s = max(side / iw, side / ih)
        ctx.draw(img, in: CGRect(x: (side - iw * s) / 2, y: (side - ih * s) / 2, width: iw * s, height: ih * s))
        return true
    }

    func makeHost() -> MpHost {
        MpHost(
            user: Unmanaged.passUnretained(self).toOpaque(),
            load: { u, path in hostOf(u).audio.load(String(cString: path!)) },
            play: { u in hostOf(u).audio.play() },
            pause: { u in hostOf(u).audio.pause() },
            seek: { u, ms, playing in hostOf(u).audio.seek(ms, playing: playing != 0) },
            position: { u in hostOf(u).audio.position() },
            finished: { u in hostOf(u).audio.takeFinished() ? 1 : 0 },
            volume: { u, v in hostOf(u).audio.setVolume(v) },
            level: { u in hostOf(u).audio.level },
            equalizer: { u, g in hostOf(u).audio.setEqualizer(g!) },
            prepare: { _, path in MediaLibrary.prepareArt(path: String(cString: path!)) },
            measure: { u, s, size, face in Int32(hostOf(u).glyphs.width(String(cString: s!), size: Int(size), face: Int(face))) },
            decode: { u, bytes, len, out in hostOf(u).decode(Data(bytes: bytes!, count: len), out!) ? 1 : 0 }
        )
    }
}

func hostOf(_ u: UnsafeMutableRawPointer?) -> PlayerHost {
    Unmanaged<PlayerHost>.fromOpaque(u!).takeUnretainedValue()
}

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

    func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        let w = UIWindow(frame: UIScreen.main.bounds)
        w.rootViewController = PlayerViewController()
        w.makeKeyAndVisible()
        window = w
        return true
    }
}

final class PlayerViewController: UIViewController {
    private let host = PlayerHost()
    private var player: OpaquePointer?
    private let canvas = CanvasView()
    private var link: CADisplayLink?
    private var background: Timer?
    private var lastTime = CACurrentMediaTime()
    private var frames = 0
    private var shownRevision: UInt32 = .max
    private var shownPlaying: Int32 = -1

    override var preferredStatusBarStyle: UIStatusBarStyle { .lightContent }

    private var documents: URL { FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0] }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        let fm = FileManager.default
        let support = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("MatrixPlayer")
        let music = documents.appendingPathComponent("Music")
        try? fm.createDirectory(at: music, withIntermediateDirectories: true)

        var h = host.makeHost()
        player = support.path.withCString { mp_create(&h, $0) }
        // всё, что лежит в папке Music (положи файлы через приложение «Файлы»), попадает в библиотеку
        music.path.withCString { mp_add(player, $0) }

        if let p = player {
            MediaLibrary.importAll(into: p) { mp_save(p) }
        }
        canvas.player = player
        canvas.glyphs = host.glyphs
        view.addSubview(canvas)

        let l = CADisplayLink(target: self, selector: #selector(step))
        l.add(to: .main, forMode: .common)
        link = l

        let nc = NotificationCenter.default
        nc.addObserver(self, selector: #selector(didEnterBackground), name: UIApplication.didEnterBackgroundNotification, object: nil)
        nc.addObserver(self, selector: #selector(didBecomeActive), name: UIApplication.didBecomeActiveNotification, object: nil)
        setupRemote()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        canvas.frame = view.bounds.inset(by: view.safeAreaInsets)
    }

    // MARK: время

    @objc private func step() {
        guard let p = player else { return }
        let now = CACurrentMediaTime()
        let dt = Float(now - lastTime)
        lastTime = now
        let ms = mp_tick(p, dt)
        link?.preferredFramesPerSecond = max(5, min(60, Int(1000 / max(ms, 1))))
        canvas.setNeedsDisplay()
        canvas.updateKeyboard()
        afterTick()
    }

    private func afterTick() {
        guard let p = player else { return }
        frames += 1
        if frames % 120 == 0 && mp_dirty(p) != 0 { mp_save(p) }
        syncNowPlaying()
    }

    /// В фоне экран не рисуется, но очередь должна идти дальше: следующий трек включает этот таймер.
    @objc private func didEnterBackground() {
        guard let p = player else { return }
        mp_save(p)
        link?.isPaused = true
        background?.invalidate()
        background = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            guard let self, let p = self.player else { return }
            _ = mp_tick(p, 0.5)
            self.afterTick()
        }
    }

    @objc private func didBecomeActive() {
        background?.invalidate()
        background = nil
        lastTime = CACurrentMediaTime()
        link?.isPaused = false
    }

    // MARK: экран блокировки и наушники

    private func setupRemote() {
        let rc = MPRemoteCommandCenter.shared()
        func bind(_ command: MPRemoteCommand, _ action: @escaping () -> Void) {
            command.isEnabled = true
            command.addTarget { _ in
                DispatchQueue.main.async { action() }
                return .success
            }
        }
        bind(rc.playCommand) { [weak self] in if let p = self?.player, mp_playing(p) == 0 { mp_remote(p, 0) } }
        bind(rc.pauseCommand) { [weak self] in if let p = self?.player, mp_playing(p) != 0 { mp_remote(p, 0) } }
        bind(rc.togglePlayPauseCommand) { [weak self] in if let p = self?.player { mp_remote(p, 0) } }
        bind(rc.nextTrackCommand) { [weak self] in if let p = self?.player { mp_remote(p, 2) } }
        bind(rc.previousTrackCommand) { [weak self] in if let p = self?.player { mp_remote(p, 1) } }
    }

    private func syncNowPlaying() {
        guard let p = player else { return }
        let rev = mp_revision(p), playing = mp_playing(p)
        if rev == shownRevision && playing == shownPlaying { return }
        shownRevision = rev
        shownPlaying = playing
        guard let t = mp_title(p), let title = String(validatingUTF8: t), !title.isEmpty else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: title,
            MPMediaItemPropertyPlaybackDuration: Double(mp_length(p)) / 1000,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(mp_position(p)) / 1000,
            MPNowPlayingInfoPropertyPlaybackRate: playing != 0 ? 1.0 : 0.0,
        ]
        if let a = mp_artist(p), let artist = String(validatingUTF8: a), !artist.isEmpty {
            info[MPMediaItemPropertyArtist] = artist
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }
}
