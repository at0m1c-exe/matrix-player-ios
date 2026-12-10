import AVFoundation

/// Звук: AVAudioEngine с десятиполосным эквалайзером. Все методы вызываются с главного потока.
final class AudioHost {
    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    private let eq = AVAudioUnitEQ(numberOfBands: 10)
    private var file: AVAudioFile?
    private var startFrame: AVAudioFramePosition = 0
    private var generation = 0
    private var wantPlaying = false
    private var pausedMs: UInt32 = 0
    private var lastMs: UInt32 = 0
    private(set) var finishedFlag = false
    private var levelValue: Float = 0
    private var volumeValue: Float = 0.8
    private var tapInstalled = false
    static let freqs: [Float] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]

    init() {
        engine.attach(player)
        engine.attach(eq)
        for (i, band) in eq.bands.enumerated() {
            band.filterType = .parametric
            band.frequency = Self.freqs[i]
            band.bandwidth = 1.0
            band.gain = 0
            band.bypass = false
        }
        // сначала звуковая сессия, иначе у движка нет верного формата вывода и он вылетает
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default)
        try? session.setActive(true)
        NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
            self?.recover()
        }
        NotificationCenter.default.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
            guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  AVAudioSession.InterruptionType(rawValue: raw) == .ended else { return }
            try? AVAudioSession.sharedInstance().setActive(true)
            self?.recover()
        }
    }

    /// Открывает файл; возвращает длину в мс или -1.
    func load(_ path: String) -> Int64 {
        let url: URL
        if path.hasPrefix(MediaLibrary.prefix) {
            guard let u = MediaLibrary.assetURL(path: path) else { return -1 }
            url = u
        } else {
            url = URL(fileURLWithPath: path)
        }
        guard let f = try? AVAudioFile(forReading: url) else { return -1 }
        generation += 1
        player.stop()
        file = f
        startFrame = 0
        pausedMs = 0
        lastMs = 0
        wantPlaying = false
        finishedFlag = false
        let format = f.processingFormat
        if engine.isRunning { engine.stop() }
        engine.connect(player, to: eq, format: format)
        engine.connect(eq, to: engine.mainMixerNode, format: format)
        engine.prepare()
        do { try engine.start() } catch { return -1 }
        engine.mainMixerNode.outputVolume = volumeValue
        installTapOnce()
        return Int64(Double(f.length) / format.sampleRate * 1000)
    }

    /// Измеритель громкости для анимации; ставится, когда движок уже запущен.
    private func installTapOnce() {
        if tapInstalled { return }
        tapInstalled = true
        engine.mainMixerNode.installTap(onBus: 0, bufferSize: 1024, format: nil) { [weak self] buffer, _ in
            guard let ch = buffer.floatChannelData?[0] else { return }
            let n = Int(buffer.frameLength)
            var sum: Float = 0
            for i in 0..<n { sum += ch[i] * ch[i] }
            let rms = n > 0 ? (sum / Float(n)).squareRoot() : 0
            self?.levelValue = min(1, rms * 4)
        }
    }

    private func frame(forMs ms: UInt32) -> AVAudioFramePosition {
        guard let f = file else { return 0 }
        return AVAudioFramePosition(Double(ms) / 1000 * f.processingFormat.sampleRate)
    }

    private func schedule(fromMs ms: UInt32) {
        guard let f = file else { return }
        let gen = generation
        let start = max(0, min(frame(forMs: ms), f.length))
        startFrame = start
        let count = AVAudioFrameCount(max(0, f.length - start))
        if count == 0 {
            finishedFlag = true
            return
        }
        player.scheduleSegment(f, startingFrame: start, frameCount: count, at: nil, completionCallbackType: .dataPlayedBack) { [weak self] _ in
            DispatchQueue.main.async {
                guard let self, self.generation == gen else { return }
                self.finishedFlag = true
            }
        }
    }

    func play() {
        guard file != nil, !wantPlaying else { return }
        if !engine.isRunning { try? engine.start() }
        wantPlaying = true
        generation += 1
        schedule(fromMs: pausedMs)
        player.play()
    }

    func pause() {
        guard wantPlaying else { return }
        pausedMs = position()
        wantPlaying = false
        generation += 1
        player.stop()
    }

    func seek(_ ms: UInt32, playing: Bool) {
        generation += 1
        player.stop()
        pausedMs = ms
        lastMs = ms
        finishedFlag = false
        wantPlaying = false
        if playing { play() }
    }

    func position() -> UInt32 {
        guard let f = file else { return 0 }
        if !wantPlaying { return pausedMs }
        let rate = f.processingFormat.sampleRate
        if let node = player.lastRenderTime, let t = player.playerTime(forNodeTime: node), t.sampleTime >= 0 {
            lastMs = UInt32(max(0, Double(startFrame + t.sampleTime) / rate * 1000))
        }
        return lastMs
    }

    func takeFinished() -> Bool {
        let v = finishedFlag
        finishedFlag = false
        if v { wantPlaying = false }
        return v
    }

    func setVolume(_ v: UInt32) {
        volumeValue = Float(min(v, 100)) / 100
        if engine.isRunning { engine.mainMixerNode.outputVolume = volumeValue }
    }
    var level: Float { levelValue }

    func setEqualizer(_ gains: UnsafePointer<Int8>) {
        for i in 0..<10 { eq.bands[i].gain = Float(gains[i]) }
    }

    /// После смены наушников или звонка движок надо запустить заново.
    private func recover() {
        let resume = wantPlaying
        let at = position()
        generation += 1
        player.stop()
        wantPlaying = false
        pausedMs = at
        if !engine.isRunning { try? engine.start() }
        if resume { play() }
    }
}
