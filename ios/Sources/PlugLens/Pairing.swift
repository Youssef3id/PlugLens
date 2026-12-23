import CryptoKit
import Foundation
import Network
import Security

/// What the QR code on the PC says: where the PC is, and how both sides prove who they are.
/// Keep in step with `crates/cli/src/wifi.rs`.
struct Pairing: Codable, Equatable {
    var host: String
    var port: UInt16
    /// Shown to the user.
    var name: String
    /// Proves to the PC that this phone scanned its code.
    var token: Data
    /// SHA-256 of the PC's certificate, so nobody else on the network can pose as it.
    var fingerprint: Data

    init?(code: String) {
        guard let parts = URLComponents(string: code), parts.scheme == "pluglens", parts.host == "pair" else { return nil }
        let items = Dictionary((parts.queryItems ?? []).map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { a, _ in a })
        guard let host = items["h"], !host.isEmpty, let port = items["p"].flatMap(UInt16.init), port > 0,
              let token = items["t"].flatMap(Self.decode), token.count == 32,
              let fingerprint = items["f"].flatMap(Self.decode), fingerprint.count == 32 else { return nil }
        self.host = host
        self.port = port
        self.token = token
        self.fingerprint = fingerprint
        name = items["n"].flatMap { $0.isEmpty ? nil : $0 } ?? host
    }

    private static func decode(_ text: String) -> Data? {
        let plain = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        return Data(base64Encoded: plain + String(repeating: "=", count: (4 - plain.count % 4) % 4))
    }

    /// An encrypted connection that only succeeds with the PC that made the code.
    func connection(on queue: DispatchQueue) -> NWConnection {
        let tls = NWProtocolTLS.Options()
        sec_protocol_options_set_min_tls_protocol_version(tls.securityProtocolOptions, .TLSv13)
        let expected = fingerprint
        sec_protocol_options_set_verify_block(tls.securityProtocolOptions, { _, trust, complete in
            let chain = SecTrustCopyCertificateChain(sec_trust_copy_ref(trust).takeRetainedValue()) as? [SecCertificate]
            guard let certificate = chain?.first else { return complete(false) }
            complete(Data(SHA256.hash(data: SecCertificateCopyData(certificate) as Data)) == expected)
        }, queue)
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        tcp.connectionTimeout = 5
        let parameters = NWParameters(tls: tls, tcp: tcp)
        parameters.serviceClass = .interactiveVideo
        parameters.prohibitedInterfaceTypes = [.cellular]
        return NWConnection(host: .init(host), port: .init(rawValue: port)!, using: parameters)
    }

    // MARK: Storage. The token is a secret, so it lives in the keychain.

    private static let query: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword, kSecAttrService: "pluglens.pairing", kSecAttrAccount: "pc",
    ]

    /// Lets `ScreenShare` read what the app saved.
    private static let shared = query.merging([kSecAttrAccessGroup: AppGroup.name]) { a, _ in a }

    static func load() -> Pairing? {
        // The second place is where older versions saved it.
        for place in [shared, query] {
            var result: CFTypeRef?
            let wanted = place.merging([kSecReturnData: true]) { a, _ in a }
            if SecItemCopyMatching(wanted as CFDictionary, &result) == errSecSuccess, let data = result as? Data {
                return try? JSONDecoder().decode(Pairing.self, from: data)
            }
        }
        return nil
    }

    func save() {
        guard let data = try? JSONEncoder().encode(self) else { return }
        Self.forget()
        for place in [Self.shared, Self.query] {
            let item = place.merging([
                kSecValueData: data, kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            ]) { a, _ in a }
            if SecItemAdd(item as CFDictionary, nil) == errSecSuccess { return }
        }
    }

    static func forget() { SecItemDelete(query as CFDictionary) }
}
