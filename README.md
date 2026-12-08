# Continuity / Android-Desktop-Tool – Architektur- & Protokoll-Festlegungen (v0.1)

## 1. Ziel & Scope
- Eigenes Protokoll & Tool für **Android + Desktop** mit Fokus auf iOS-/Continuity-artige Workflows (z. B. Clipboard-Sync, Share, Notifications, Geräte-Presence).
- **Kein** Zwang zur offiziellen KDE-Connect-Kompatibilität in v0.1, damit Nachrichten und Zustände direkt auf die Ziel-Workflows zugeschnitten werden können.
- **Start ohne Android-App:** Entwicklung und Tests laufen zuerst lokal auf dem Rechner (zwei Instanzen mit unterschiedlichen Ports/IDs, CLI/`nc` und Integrationstests).

## 2. Grundprinzipien in Rust
- **Keine Klassen / kein PSR-4-Autoloading:** Module (`mod`) bilden Namespaces und Sichtbarkeitsgrenzen (`pub`), Typen bestehen aus `struct` + `impl` und Verträge aus `trait`s.
- **Kein Magic-DI-Container:** Abhängigkeiten und State werden explizit aufgebaut und über Handles/Channels weitergereicht.
- **Offline-/Sleep-Resilienz einplanen:** Android- und Desktop-Verbindungen können abrechen oder pausieren -> Reconnects, Timeouts und Session-Neuaufbau von Beginn an berücksichtigen.

## 3. Projektstruktur (Start als einzelnes Package)
```text
continuity_rs/
├── Cargo.toml              # Dependencies: tokio, serde, serde_json
├── Cargo.lock
├── android/                # Später: Android-App (Kotlin/Compose) + JNI-Bridge
└── src/
    ├── lib.rs              # Öffentliche Schnittstelle & Kern-Module
    ├── main.rs             # Einstiegspunkt / Daemon (startet Runtime & verdrahtet Komponenten)
    ├── bin/
    │   └── kctrl.rs        # CLI-Client zum Testen & Steuern
    ├── protocol.rs         # Nachrichten-Enums, Typen & Encode/Decode (ohne Socket-Code)
    ├── discovery.rs        # UDP-„Hallo ich bin da“ & Peer-Tracking / Auto-Reconnect-Trigger
    ├── transport.rs        # TCP-Listener/Connect, Framing, Sessions & Channel-I/O
    ├── router.rs           # Routing eingehender Messages & Pairing-/Session-Prüfung
    └── plugins/            # Feature-Module (z. B. ping.rs, clipboard.rs, share.rs)
        └── mod.rs