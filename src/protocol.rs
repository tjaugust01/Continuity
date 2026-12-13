use std::collections::BTreeSet;
use std::fmt;
use serde::{Deserialize, Serialize};
use crate::plugin::plugin::{Plugin, PluginMessage};

// Current Version of the Protocol (change accordingly)
pub const PROTOCOL_VERSION: Version = Version::new(1, 0, 0);
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Version {
    major: u8,
    minor: u8,
    patch: u8,
}

impl Version {
    pub const fn new(major: u8, minor: u8, patch: u8) -> Self {
        Self { major, minor, patch }
    }
    pub const fn major(&self) -> u8 {
        self.major
    }
    pub const fn minor(&self) -> u8 {
        self.minor
    }
    pub const fn patch(&self) -> u8 {
        self.patch
    }

    pub const fn is_compatible_with(&self, other: &Version) -> bool {
        self.major == other.major
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MessageId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Desktop,
    Mobile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Linux,
    Windows,
    Macos,
    Android,
    Unknown,
}

impl Default for Platform {
    fn default() -> Self {
        Self::Unknown
    }
}

// UDP Packet used for Discovery-Annoucment
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryPacket{
    pub protocol_version: Version,
    pub device_id: DeviceId,
    pub platform: Platform,
    pub name: String,
    pub role: Role,
    pub tcp_port: u16,

    //Fingerprint similar to SSH Fingerprint
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,

    //List of all available Plugins on the Device
    #[serde(default)]
    pub capabilities: BTreeSet<Plugin>,
}

// Envelopes all TCP Messages
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: MessageId,
    pub timestamp_ms: u64,
    // Optional Relation to the last message if needed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<MessageId>,
    #[serde(flatten)]
    pub payload: Message,
}

impl Envelope {
    // Serializes the Envelope as a NDJSON-Row with `\n`.
    pub fn to_wire_line(&self) -> Result<String, serde_json::Error> {
        let mut line = serde_json::to_string(self)?;
        line.push('\n');
        Ok(line)
    }

    // Parsing a NDJSON-Row
    pub fn from_wire_line(line: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(line.trim_end_matches(['\r', '\n']))
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Message {
    Ping { nonce: u64 },
    Pong { nonce: u64 },
    Plugin(PluginMessage),
    Error { code: ErrorCode, message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    UnsupportedVersion,
    NotPaired,
    InvalidPayload,
    CapabilityNotSupported,
    Unauthorized,
    InternalError,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct ClipboardPayload {
        text: String,
        mime_type: String,
    }

    fn sample_plugin() -> Plugin {
        Plugin::new("clipboard", "Clipboard Sync", Version::new(0, 1, 0))
            .with_handled_type("set_text")
    }

    #[test]
    fn version_display_and_ordering() {
        let v1 = Version::new(1, 0, 0);
        let v2 = Version::new(1, 2, 0);
        let v3 = Version::new(2, 0, 0);

        assert_eq!(v1.to_string(), "1.0.0");
        assert!(v1 < v2);
        assert!(v2 < v3);
    }

    #[test]
    fn version_compatibility_uses_major() {
        assert!(Version::new(1, 0, 0).is_compatible_with(&Version::new(1, 5, 2)));
        assert!(!Version::new(1, 0, 0).is_compatible_with(&Version::new(2, 0, 0)));
    }

    #[test]
    fn ping_and_pong_envelope_roundtrip() {
        let ping_env = Envelope {
            id: MessageId("m-10".into()),
            timestamp_ms: 1_735_000_000_001,
            reply_to: None,
            payload: Message::Ping { nonce: 42 },
        };

        let ping_json = serde_json::to_string(&ping_env).unwrap();
        let ping_back: Envelope = serde_json::from_str(&ping_json).unwrap();
        assert_eq!(ping_env, ping_back);

        let pong_env = Envelope {
            id: MessageId("m-11".into()),
            timestamp_ms: 1_735_000_000_050,
            reply_to: Some(MessageId("m-10".into())),
            payload: Message::Pong { nonce: 42 },
        };

        let pong_json = serde_json::to_string(&pong_env).unwrap();
        let pong_back: Envelope = serde_json::from_str(&pong_json).unwrap();
        assert_eq!(pong_env, pong_back);
    }

    #[test]
    fn wire_line_ends_with_single_newline() {
        let env = Envelope {
            id: MessageId("m-1".into()),
            timestamp_ms: 1,
            reply_to: None,
            payload: Message::Ping { nonce: 1 },
        };
        let line = env.to_wire_line().unwrap();
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
    }

    #[test]
    fn reply_to_is_omitted_when_none() {
        let env = Envelope {
            id: MessageId("m-2".into()),
            timestamp_ms: 2,
            reply_to: None,
            payload: Message::Ping { nonce: 2 },
        };
        assert!(!env.to_wire_line().unwrap().contains("reply_to"));
    }

    #[test]
    fn error_message_roundtrip() {
        let env = Envelope {
            id: MessageId("m-3".into()),
            timestamp_ms: 3,
            reply_to: Some(MessageId("m-20".into())),
            payload: Message::Error {
                code: ErrorCode::CapabilityNotSupported,
                message: "unknown plugin: foo".into(),
            },
        };
        let line = env.to_wire_line().unwrap();
        assert!(line.contains(r#""type":"error""#));
        assert!(line.contains(r#""code":"capability_not_supported""#));
        assert_eq!(Envelope::from_wire_line(&line).unwrap(), env);
    }

    #[test]
    fn plugin_message_typed_encode_and_decode() {
        let plugin = sample_plugin();
        let original = ClipboardPayload {
            text: "https://example.org".into(),
            mime_type: "text/plain".into(),
        };

        let pmsg = PluginMessage::from_payload(&plugin.id, "set_text", &original).unwrap();
        assert!(plugin.can_handle(&pmsg.msg_type));

        let env = Envelope {
            id: MessageId("m-20".into()),
            timestamp_ms: 1_735_000_001_000,
            reply_to: None,
            payload: Message::Plugin(pmsg),
        };

        let mut line = serde_json::to_string(&env).unwrap();
        line.push('\n');

        let parsed_env: Envelope = serde_json::from_str(line.trim()).unwrap();
        match parsed_env.payload {
            Message::Plugin(received) => {
                assert_eq!(received.plugin_id, plugin.id);
                let decoded: ClipboardPayload = received.decode_payload().unwrap();
                assert_eq!(decoded, original);
            }
            other => panic!("Erwartete Message::Plugin, bekam {:?}", other),
        }
    }

    #[test]
    fn plugin_payload_mismatch_returns_err() {
        let pmsg = PluginMessage::from_payload(
            "clipboard",
            "set_text",
            &serde_json::json!({ "wrong_field": 123 }),
        )
            .unwrap();

        let result = pmsg.decode_payload::<ClipboardPayload>();
        assert!(result.is_err());
    }

    #[test]
    fn discovery_packet_defaults_capabilities_when_omitted() {
        let raw_json = r#"{
            "protocol_version": { "major": 1, "minor": 0, "patch": 0 },
            "device_id": "android-01",
            "platform": "android",
            "name": "Phone",
            "role": "mobile",
            "tcp_port": 47102
        }"#;

        let pkt: DiscoveryPacket = serde_json::from_str(raw_json).unwrap();
        assert_eq!(pkt.platform, Platform::Android);
        assert_eq!(pkt.role, Role::Mobile);
        assert!(pkt.capabilities.is_empty());
        assert!(pkt.fingerprint.is_none());
    }

    #[test]
    fn error_codes_serialize_in_snake_case() {
        let encoded = serde_json::to_string(&ErrorCode::CapabilityNotSupported).unwrap();
        assert_eq!(encoded, r#""capability_not_supported""#);
    }
}