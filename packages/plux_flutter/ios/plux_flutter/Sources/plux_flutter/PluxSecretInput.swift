// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import CryptoKit
import Flutter
import Security
import UIKit

/// Seals a secret that was typed into `PluxSecretInput` (SEC-112, ADR-0152): HPKE base mode of
/// RFC 9180 with DHKEM(P-256, HKDF-SHA256), HKDF-SHA256 and AES-256-GCM.
enum PluxSecretSeal {
  /// The size of the sealed content, so that it shows nothing about the secret.
  static let plainSize = 512

  private static let kem = Data("KEM".utf8) + Data([0, 0x10])
  private static let suite = Data("HPKE".utf8) + Data([0, 0x10, 0, 1, 0, 2])
  private static let version = Data("HPKE-v1".utf8)

  /// What is sealed beside the secret.
  struct Content {
    let purpose: String
    let hash: Data
    let party: String
    let device: String
    let nonce: Data
    let time: String
  }

  enum Fault: Error { case content }

  /// Seals `digits` with `content` to `receiver`, an uncompressed P-256 point.
  static func seal(
    receiver: Data, info: Data, bound: Data, digits: [UInt8], content: Content,
    ephemeral: P256.KeyAgreement.PrivateKey = .init()
  ) throws -> (enc: Data, ct: Data) {
    var plain = try self.plain(digits, content)
    defer { wipe(&plain) }
    // CryptoKit refuses a point that is not on the curve.
    let peer = try P256.KeyAgreement.PublicKey(x963Representation: receiver)
    let enc = ephemeral.publicKey.x963Representation
    let dh = try ephemeral.sharedSecretFromKeyAgreement(with: peer).withUnsafeBytes { Data($0) }
    let shared = expand(kem, extract(kem, Data(), "eae_prk", dh), "shared_secret", enc + receiver, 32)
    let context =
      Data([0]) + extract(suite, Data(), "psk_id_hash", Data()) + extract(suite, Data(), "info_hash", info)
    let secret = extract(suite, shared, "secret", Data())
    let key = SymmetricKey(data: expand(suite, secret, "key", context, 32))
    let nonce = try AES.GCM.Nonce(data: expand(suite, secret, "base_nonce", context, 12))
    let box = try plain.withUnsafeBytes { try AES.GCM.seal($0, using: key, nonce: nonce, authenticating: bound) }
    return (enc, box.ciphertext + box.tag)
  }

  /// Deterministic CBOR (RFC 8949 section 4.2) after its length in two bytes, filled to
  /// `plainSize` bytes. The names are in the order of their encoded bytes.
  static func plain(_ digits: [UInt8], _ c: Content) throws -> [UInt8] {
    var out = [UInt8](repeating: 0, count: plainSize)
    var at = 2
    func head(_ major: UInt8, _ n: Int) throws {
      guard n < 256, at + n + 2 <= plainSize else { throw Fault.content }
      if n < 24 {
        out[at] = major << 5 | UInt8(n)
        at += 1
      } else {
        out[at] = major << 5 | 24
        out[at + 1] = UInt8(n)
        at += 2
      }
    }
    func put<S: Collection>(_ major: UInt8, _ value: S) throws where S.Element == UInt8 {
      try head(major, value.count)
      for b in value {
        out[at] = b
        at += 1
      }
    }
    try head(5, 7)
    try put(3, "sh".utf8)
    try put(2, c.hash)
    try put(3, "pin".utf8)
    try put(3, digits)
    try put(3, "time".utf8)
    try put(3, c.time.utf8)
    try put(3, "nonce".utf8)
    try put(2, c.nonce)
    try put(3, "party".utf8)
    try put(3, c.party.utf8)
    try put(3, "device".utf8)
    try put(3, c.device.utf8)
    try put(3, "purpose".utf8)
    try put(3, c.purpose.utf8)
    let n = at - 2
    out[0] = UInt8(n >> 8)
    out[1] = UInt8(n & 0xff)
    return out
  }

  /// Overwrites `bytes` in place; `memset_s` is never left out by the compiler.
  static func wipe(_ bytes: inout [UInt8]) {
    bytes.withUnsafeMutableBytes { p in
      if let base = p.baseAddress { _ = memset_s(base, p.count, 0, p.count) }
    }
  }

  private static func mac(_ key: Data, _ parts: [Data]) -> Data {
    var h = HMAC<SHA256>(key: SymmetricKey(data: key))
    for p in parts { h.update(data: p) }
    return Data(h.finalize())
  }

  private static func extract(_ id: Data, _ salt: Data, _ label: String, _ ikm: Data) -> Data {
    mac(salt, [version, id, Data(label.utf8), ikm])
  }

  private static func expand(_ id: Data, _ prk: Data, _ label: String, _ info: Data, _ n: Int) -> Data {
    let size = Data([UInt8(n >> 8), UInt8(n & 0xff)])
    return mac(prk, [size, version, id, Data(label.utf8), info, Data([1])]).prefix(n)
  }
}

/// Makes the keypads of secrets (SEC-112).
final class PluxSecretInputFactory: NSObject, FlutterPlatformViewFactory {
  private let messenger: FlutterBinaryMessenger

  init(messenger: FlutterBinaryMessenger) { self.messenger = messenger }

  func createArgsCodec() -> FlutterMessageCodec & NSObjectProtocol { FlutterStandardMessageCodec.sharedInstance() }

  func create(withFrame frame: CGRect, viewIdentifier id: Int64, arguments args: Any?) -> FlutterPlatformView {
    PluxSecretInput(messenger: messenger, id: id, args: args as? [String: Any] ?? [:])
  }
}

/// The keypad of a secret (SEC-112, ADR-0152). The digits live in one array of this view, are
/// sealed here and overwritten; Dart gets how many there are and, at the end, the envelope.
/// There is no text field, so no foreign keyboard, autofill or clipboard takes part. iOS cannot
/// prevent a picture of the screen: no key shows that it was touched, and while the screen is
/// recorded the keypad is hidden and takes nothing.
final class PluxSecretInput: NSObject, FlutterPlatformView {
  private static let most = 12

  private let channel: FlutterMethodChannel
  private let least: Int
  private let limit: Int
  private let root = UIStackView()
  private var digits = [UInt8](repeating: 0, count: PluxSecretInput.most)
  private var count = 0
  private var enabled = true
  private var captured: NSObjectProtocol?

  init(messenger: FlutterBinaryMessenger, id: Int64, args: [String: Any]) {
    channel = FlutterMethodChannel(name: "dev.plux/secret_input/\(id)", binaryMessenger: messenger)
    least = min(max(args["min"] as? Int ?? 4, 1), Self.most)
    limit = min(max(args["max"] as? Int ?? 6, least), Self.most)
    super.init()
    build(args)
    channel.setMethodCallHandler { [weak self] call, result in
      guard let self else { return result(FlutterError(code: "PLUX_SECRET", message: "gone", details: nil)) }
      self.handle(call, result)
    }
    captured = NotificationCenter.default.addObserver(
      forName: UIScreen.capturedDidChangeNotification, object: nil, queue: .main
    ) { [weak self] _ in self?.guardCapture() }
    guardCapture()
  }

  deinit {
    if let captured { NotificationCenter.default.removeObserver(captured) }
    PluxSecretSeal.wipe(&digits)
    channel.setMethodCallHandler(nil)
  }

  func view() -> UIView { root }

  private func guardCapture() {
    let on = UIScreen.main.isCaptured
    root.isHidden = on
    if on {
      wipe()
      changed()
    }
    channel.invokeMethod("captured", arguments: on)
  }

  private func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    switch call.method {
    case "clear":
      wipe()
      changed()
      result(nil)
    case "enable":
      enabled = call.arguments as? Bool ?? false
      root.alpha = enabled ? 1 : 0.4
      result(nil)
    case "seal":
      seal(call.arguments as? [String: Any] ?? [:], result)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  /// Seals what was typed and forgets it, whether or not it worked.
  private func seal(_ args: [String: Any], _ result: @escaping FlutterResult) {
    var typed = Array(digits[0..<count])
    defer { PluxSecretSeal.wipe(&typed) }
    wipe()
    changed()
    func bytes(_ name: String) -> Data? { (args[name] as? FlutterStandardTypedData)?.data }
    guard typed.count >= least else {
      return result(FlutterError(code: "PLUX_SECRET", message: "short", details: nil))
    }
    guard let receiver = bytes("receiver"), let info = bytes("info"), let bound = bytes("bound"),
      let hash = bytes("hash"), let nonce = bytes("nonce"), let purpose = args["purpose"] as? String,
      let party = args["party"] as? String, let alias = args["alias"] as? String,
      let device = PluxKeys.thumbprint(alias),
      let time = args["time"] as? String
    else { return result(FlutterError(code: "PLUX_SECRET", message: "arguments", details: nil)) }
    do {
      let sealed = try PluxSecretSeal.seal(
        receiver: receiver, info: info, bound: bound, digits: typed,
        content: .init(purpose: purpose, hash: hash, party: party, device: device, nonce: nonce, time: time))
      result(["enc": FlutterStandardTypedData(bytes: sealed.enc), "ct": FlutterStandardTypedData(bytes: sealed.ct)])
    } catch {
      result(FlutterError(code: "PLUX_SECRET", message: "\(type(of: error))", details: nil))
    }
  }

  private func wipe() {
    PluxSecretSeal.wipe(&digits)
    count = 0
  }

  private func changed() { channel.invokeMethod("count", arguments: count) }

  private func press(_ digit: Int) {
    guard enabled, count < limit else { return }
    digits[count] = UInt8(48 + digit)
    count += 1
    changed()
    if count == limit { channel.invokeMethod("done", arguments: nil) }
  }

  private func done() {
    if enabled, count >= least { channel.invokeMethod("done", arguments: nil) }
  }

  private func back() {
    guard enabled, count > 0 else { return }
    count -= 1
    digits[count] = 0
    changed()
  }

  private func build(_ args: [String: Any]) {
    var order = [1, 2, 3, 4, 5, 6, 7, 8, 9, 0]
    if args["mixed"] as? Bool == true {
      var random = SystemRandomNumberGenerator()
      order.shuffle(using: &random)
    }
    let text = Self.color(args["textColor"], .label)
    let size = CGFloat((args["textSize"] as? NSNumber)?.doubleValue ?? 24)
    let font = UIFontMetrics.default.scaledFont(for: .systemFont(ofSize: size))
    func make(_ label: String, _ spoken: String, _ tap: @escaping () -> Void) -> UIView {
      let b = UIButton(type: .custom, primaryAction: UIAction { _ in tap() })
      b.setTitle(label, for: .normal)
      b.setTitleColor(text, for: .normal)
      b.titleLabel?.font = font
      b.accessibilityLabel = spoken
      b.adjustsImageWhenHighlighted = false
      b.isExclusiveTouch = true
      return b
    }
    root.axis = .vertical
    root.distribution = .fillEqually
    root.semanticContentAttribute = .forceLeftToRight
    for row in 0..<4 {
      let line = UIStackView()
      line.axis = .horizontal
      line.distribution = .fillEqually
      line.semanticContentAttribute = .forceLeftToRight
      for column in 0..<3 {
        let at = row * 3 + column
        switch at {
        case 0..<9, 10:
          let value = order[at == 10 ? 9 : at]
          line.addArrangedSubview(make("\(value)", "\(value)") { [weak self] in self?.press(value) })
        case 9 where least < limit:
          line.addArrangedSubview(
            make("\u{2713}", args["confirmLabel"] as? String ?? "") { [weak self] in self?.done() })
        case 11:
          line.addArrangedSubview(
            make("\u{232B}", args["backLabel"] as? String ?? "") { [weak self] in self?.back() })
        default:
          line.addArrangedSubview(UIView())
        }
      }
      root.addArrangedSubview(line)
    }
  }

  private static func color(_ value: Any?, _ fallback: UIColor) -> UIColor {
    guard let n = (value as? NSNumber)?.uint32Value else { return fallback }
    return UIColor(
      red: CGFloat(n >> 16 & 0xff) / 255, green: CGFloat(n >> 8 & 0xff) / 255,
      blue: CGFloat(n & 0xff) / 255, alpha: CGFloat(n >> 24 & 0xff) / 255)
  }
}
