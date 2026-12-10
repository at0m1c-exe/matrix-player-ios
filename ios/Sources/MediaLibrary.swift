import UIKit
import MediaPlayer

/// Скачанная музыка из приложения «Музыка» (в том числе купленная в iTunes Store).
/// В плеере такой трек хранится как «ipod:<номер>», сам файл остаётся у системы.
enum MediaLibrary {
    static let prefix = "ipod:"

    static func id(ofPath path: String) -> String? {
        guard path.hasPrefix(prefix) else { return nil }
        return path.dropFirst(prefix.count).split(separator: "\u{1f}", omittingEmptySubsequences: false).first.map(String.init)
    }

    static func item(id: String) -> MPMediaItem? {
        guard let n = UInt64(id) else { return nil }
        let q = MPMediaQuery.songs()
        q.addFilterPredicate(MPMediaPropertyPredicate(value: NSNumber(value: n), forProperty: MPMediaItemPropertyPersistentID))
        return q.items?.first
    }

    /// Адрес файла для проигрывания; nil, если трек защищён (Apple Music по подписке) или не скачан.
    static func assetURL(path: String) -> URL? {
        guard let id = id(ofPath: path), let item = item(id: id), !item.hasProtectedAsset else { return nil }
        return item.assetURL
    }

    static var artDirectory: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        return base.appendingPathComponent("MatrixPlayer").appendingPathComponent("Art")
    }

    static func artFile(id: String) -> URL { artDirectory.appendingPathComponent(id + ".jpg") }

    /// Сохраняет обложку трека в файл (один раз), чтобы ядро прочитало её как обычную картинку.
    static func prepareArt(path: String) {
        guard let id = id(ofPath: path) else { return }
        let file = artFile(id: id)
        if FileManager.default.fileExists(atPath: file.path) { return }
        guard let image = item(id: id)?.artwork?.image(at: CGSize(width: 600, height: 600)),
              let data = image.jpegData(compressionQuality: 0.9) else { return }
        try? FileManager.default.createDirectory(at: artDirectory, withIntermediateDirectories: true)
        try? data.write(to: file)
    }

    /// Спрашивает доступ к медиатеке и добавляет в плеер все скачанные треки.
    static func importAll(into player: OpaquePointer, done: @escaping () -> Void) {
        MPMediaLibrary.requestAuthorization { status in
            DispatchQueue.main.async {
                guard status == .authorized else { return }
                for item in MPMediaQuery.songs().items ?? [] {
                    if item.isCloudItem || item.hasProtectedAsset || item.assetURL == nil { continue }
                    let id = String(item.persistentID)
                    mp_add_library(player, id, item.title ?? "", item.artist ?? "", artFile(id: id).path)
                }
                done()
            }
        }
    }
}
