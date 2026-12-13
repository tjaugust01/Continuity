# Protocol & Plugin Architecture Reference

This document specifies the wire protocol format, the discovery packet, message dispatch lifecycle, error handling, and the plugin extension model.

Current protocol version: `1.0.0` (`PROTOCOL_VERSION` in `src/protocol.rs`).

## Wire Format & Serialization

All session-level communication uses **Newline-Delimited JSON (NDJSON)**. Each logical frame consists of a single UTF-8 encoded JSON object terminated by a newline delimiter (`\n`), deserializing directly into an `Envelope` (`src/protocol.rs`).

### Wire Representation

```json
{
  "id": "msg-001",
  "timestamp_ms": 1735000000000,
  "type": "plugin",
  "data": {
    "plugin_id": "clipboard",
    "msg_type": "set_text",
    "payload": {
      "text": "https://rust-lang.org",
      "mime_type": "text/plain"
    }
  }
}
```

`Envelope` flattens `Message` (`#[serde(flatten)]`) while `Message` uses adjacent tagging (`#[serde(tag = "type", content = "data")]`), keeping message metadata (`id`, `timestamp_ms`, `reply_to`) at the root level alongside the discriminated payload. `reply_to` is omitted from the JSON when it has no value.

### Framing

Use `Envelope::to_wire_line()` and `Envelope::from_wire_line(...)` to convert between `Envelope` instances and NDJSON frames:

```rust
// Sending: one JSON object followed by exactly one '\n'
let line: String = envelope.to_wire_line()?;
// write `line` to the TCP stream

// Receiving: pass one line read from the stream
let envelope = Envelope::from_wire_line(&line)?;
```

`from_wire_line` accepts a line with or without a trailing `\n` / `\r\n`. The serialized JSON never contains a raw newline (newlines inside strings are escaped), so splitting the stream at `\n` is safe.

### Message Types

| `type`   | `data`                              | Purpose                                  |
|----------|-------------------------------------|------------------------------------------|
| `ping`   | `{ "nonce": u64 }`                  | Liveness check                           |
| `pong`   | `{ "nonce": u64 }`                  | Answer to `ping`, same nonce             |
| `plugin` | `PluginMessage`                     | Plugin specific message (see below)      |
| `error`  | `{ "code": ErrorCode, "message": String }` | Reports a failed request          |

## Discovery Packet

Devices announce themselves via UDP with a `DiscoveryPacket` (`src/protocol.rs`):

```json
{
  "protocol_version": { "major": 1, "minor": 0, "patch": 0 },
  "device_id": "android-01",
  "platform": "android",
  "name": "Phone",
  "role": "mobile",
  "tcp_port": 47102,
  "fingerprint": "sha256:abc",
  "capabilities": []
}
```

- `role` is `"desktop"` or `"mobile"`.
- `platform` is one of `linux`, `windows`, `macos`, `android`, `unknown`.
- `fingerprint` is optional. It is omitted from the JSON when absent (it is never sent as `null`).
- `capabilities` lists the plugins available on the device. It defaults to an empty list when omitted.
- Each plugin `id` must appear at most once in `capabilities`. A receiver should reject a packet that lists the same `id` twice. Note that the underlying `BTreeSet` only removes entries that are identical in all fields, so two entries with the same `id` but different versions are both kept.

### Version Compatibility

Two versions are compatible when their major versions are equal (`Version::is_compatible_with`). A device that receives a packet or message from an incompatible peer should answer with `ErrorCode::UnsupportedVersion`.

## Message Dispatch Lifecycle

Once an `Envelope` is decoded into memory, the router or message handler inspects `envelope.payload` (`Message` in `src/protocol.rs`) and dispatches it according to message category:

```rust
match envelope.payload {
    Message::Ping { nonce } => {
        // Construct a response Envelope with Message::Pong { nonce }
        // and set reply_to: Some(envelope.id)
    }
    Message::Pong { nonce } => {
        // Update peer liveness state and round-trip latency metrics
    }
    Message::Plugin(plugin_msg) => {
        // Resolve and invoke the target plugin registered under `plugin_msg.plugin_id`
    }
    Message::Error { code, message } => {
        // The peer rejected an earlier message. `envelope.reply_to` names that message.
        // Log `code` and `message`, and notify the caller if one is waiting.
    }
}
```

### Plugin Dispatch Contract

1. **Registry Lookup:** Resolve the target plugin instance by `plugin_msg.plugin_id` (`PluginId` in `src/plugin/plugin.rs`). If no matching plugin is registered locally, log the event and answer with an `Error` message carrying `ErrorCode::CapabilityNotSupported`.
2. **Message-Type Validation:** Verify `plugin.can_handle(&plugin_msg.msg_type)` against the plugin's declared `handles_types: BTreeSet<String>` capability set before attempting payload deserialization. If the type is not handled, answer with `ErrorCode::CapabilityNotSupported`.
3. **Handler Invocation:** Forward the `PluginMessage` alongside peer session context (`DeviceId`) and an outbound reply handle to the plugin's execution handler. If the payload cannot be decoded, answer with `ErrorCode::InvalidPayload`.

## Error Handling

Errors are sent as `Message::Error` inside a normal `Envelope`. Set `reply_to` to the `id` of the message that caused the error, so the sender can match them:

```rust
let error = Envelope {
    id: MessageId("msg-002".into()),
    timestamp_ms: 1_735_000_000_010,
    reply_to: Some(MessageId("msg-001".into())),
    payload: Message::Error {
        code: ErrorCode::CapabilityNotSupported,
        message: "unknown plugin: clipboard".into(),
    },
};
let line = error.to_wire_line()?;
```

Wire representation:

```json
{
  "id": "msg-002",
  "timestamp_ms": 1735000000010,
  "reply_to": "msg-001",
  "type": "error",
  "data": {
    "code": "capability_not_supported",
    "message": "unknown plugin: clipboard"
  }
}
```

| `ErrorCode` (wire value)      | Use when                                                  |
|-------------------------------|-----------------------------------------------------------|
| `unsupported_version`         | Protocol major versions differ                            |
| `not_paired`                  | The peer is not paired with this device                   |
| `invalid_payload`             | A payload could not be decoded into the expected type     |
| `capability_not_supported`    | Unknown plugin id or message type                         |
| `unauthorized`                | The peer is not allowed to perform the request            |
| `internal_error`              | Unexpected failure on the receiving side                  |

`message` is free text meant for logs. Receivers must not parse it.

## Extending the Protocol via Plugins

Core protocol types in `src/protocol.rs` remain decoupled from feature-specific schemas. Plugins define their own domain payloads and tunnel them through the opaque `PluginMessage.payload` (`serde_json::Value`) boundary.

### Reference Implementation Pattern

```rust
use crate::plugin::plugin::{Plugin, PluginId, PluginMessage};
use crate::protocol::Version;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardSetPayload {
    pub text: String,
    pub mime_type: String,
}

pub struct ClipboardPlugin {
    pub meta: Plugin,
}

impl ClipboardPlugin {
    pub fn new() -> Self {
        let meta = Plugin::new(
            PluginId::new("clipboard"),
            "Clipboard Sync",
            Version::new(0, 1, 0),
        )
        .with_handled_type("set_text");

        Self { meta }
    }

    /// Serializes a strongly typed payload into a protocol-level `PluginMessage`.
    pub fn build_set_text(&self, text: impl Into<String>) -> Result<PluginMessage, serde_json::Error> {
        let payload = ClipboardSetPayload {
            text: text.into(),
            mime_type: "text/plain".to_string(),
        };

        PluginMessage::from_payload(&self.meta.id, "set_text", &payload)
    }

    /// Validates message routing metadata and deserializes the typed payload.
    pub fn handle(&self, msg: &PluginMessage) -> Result<(), String> {
        if !self.meta.can_handle(&msg.msg_type) {
            return Err(format!("Unsupported message type: {}", msg.msg_type));
        }

        match msg.msg_type.as_str() {
            "set_text" => {
                let data: ClipboardSetPayload = msg
                    .decode_payload()
                    .map_err(|e| format!("Payload deserialization failed: {e}"))?;
                // Apply clipboard mutation using `data.text` and `data.mime_type`
                let _ = data;
                Ok(())
            }
            _ => unreachable!(),
        }
    }
}
```

`PluginMessage::from_payload` accepts `&PluginId` as well as `PluginId`, `&str` and `String`, so `&self.meta.id` can be passed directly.

### Integration Steps for New Plugins

1. **Schema Definition:** Create a dedicated module under `src/plugin/` containing the plugin's `Serialize`/`Deserialize` payload structs.
2. **Capability Declaration:** Instantiate a `Plugin` descriptor (`src/plugin/plugin.rs`) with a unique `PluginId`, semantic `Version`, and all supported message types registered via `.with_handled_type(...)`. The `PluginId` must be unique on the device.
3. **Outbound Encoding:** Use `PluginMessage::from_payload(...)` to marshal domain structs into a `PluginMessage`, then wrap it in `Message::Plugin(...)` and an `Envelope`, and send it with `Envelope::to_wire_line()`.
4. **Inbound Decoding:** Guard handler execution with `meta.can_handle(&msg.msg_type)`, unpack the payload via `plugin_msg.decode_payload::<T>()`, and execute the domain logic. Answer failures with `Message::Error` (see Error Handling).
5. **Router Registration:** Register the plugin descriptor and handler with the router/registry so incoming `Message::Plugin` envelopes and UDP `DiscoveryPacket` capabilities advertise and route to it automatically.