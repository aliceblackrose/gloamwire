use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::UserId;

use super::{VoiceError, VoiceResult};

/// Discord Voice Gateway protocol version implemented by Gloamwire.
pub const VOICE_GATEWAY_VERSION: u8 = 8;

/// Voice transport-encryption mode negotiated through Select Protocol.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VoiceEncryptionMode(pub String);

impl VoiceEncryptionMode {
    pub const AEAD_AES256_GCM_RTPSIZE: &'static str = "aead_aes256_gcm_rtpsize";
    pub const AEAD_XCHACHA20_POLY1305_RTPSIZE: &'static str = "aead_xchacha20_poly1305_rtpsize";

    /// Selects Discord's preferred supported transport-encryption mode.
    ///
    /// AES-256-GCM is preferred when Discord advertises it. XChaCha20-Poly1305
    /// is required by Discord and is used as the portable fallback.
    pub fn preferred(modes: &[Self]) -> VoiceResult<Self> {
        if modes
            .iter()
            .any(|mode| mode.0 == Self::AEAD_AES256_GCM_RTPSIZE)
        {
            return Ok(Self(Self::AEAD_AES256_GCM_RTPSIZE.to_owned()));
        }
        if modes
            .iter()
            .any(|mode| mode.0 == Self::AEAD_XCHACHA20_POLY1305_RTPSIZE)
        {
            return Ok(Self(Self::AEAD_XCHACHA20_POLY1305_RTPSIZE.to_owned()));
        }

        Err(VoiceError::UnsupportedEncryptionMode)
    }
}

impl From<String> for VoiceEncryptionMode {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for VoiceEncryptionMode {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for VoiceEncryptionMode {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Voice Gateway opcode 2 Ready data.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VoiceReady {
    pub ssrc: u32,
    pub ip: String,
    pub port: u16,
    #[serde(default)]
    pub modes: Vec<VoiceEncryptionMode>,
}

impl VoiceReady {
    /// Chooses the best transport-encryption mode advertised by Discord.
    pub fn preferred_encryption_mode(&self) -> VoiceResult<VoiceEncryptionMode> {
        VoiceEncryptionMode::preferred(&self.modes)
    }
}

/// Voice Gateway opcode 4 Session Description data.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct VoiceSessionDescription {
    pub mode: VoiceEncryptionMode,
    pub secret_key: [u8; 32],
    #[serde(default)]
    pub dave_protocol_version: u16,
}

impl Drop for VoiceSessionDescription {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.secret_key);
    }
}

impl std::fmt::Debug for VoiceSessionDescription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceSessionDescription")
            .field("mode", &self.mode)
            .field("secret_key", &"[REDACTED]")
            .field("dave_protocol_version", &self.dave_protocol_version)
            .finish_non_exhaustive()
    }
}

/// Voice Gateway speaking bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VoiceSpeakingFlags(pub u32);

impl VoiceSpeakingFlags {
    pub const MICROPHONE: Self = Self(1 << 0);
    pub const SOUNDSHARE: Self = Self(1 << 1);
    pub const PRIORITY: Self = Self(1 << 2);

    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Voice Gateway opcode 5 data received from Discord.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VoiceSpeakingEvent {
    pub speaking: u32,
    pub ssrc: u32,
    #[serde(default)]
    pub user_id: Option<UserId>,
    #[serde(default)]
    pub delay: u32,
}

/// DAVE-related Voice Gateway event exposed to an external DAVE implementation.
#[derive(Clone, PartialEq)]
pub enum DaveGatewayEvent {
    /// JSON Voice Gateway DAVE opcode.
    Json {
        opcode: u8,
        sequence: Option<u16>,
        data: Value,
    },
    /// Binary Voice Gateway DAVE opcode. Server-sent binary messages include a
    /// big-endian sequence number before the opcode.
    Binary {
        opcode: u8,
        sequence: u16,
        payload: Vec<u8>,
    },
}

/// High-level Voice Gateway event after heartbeat/session lifecycle handling.
#[derive(Clone, PartialEq)]
pub enum VoiceGatewayEvent {
    SessionDescription(VoiceSessionDescription),
    Speaking(VoiceSpeakingEvent),
    Resumed,
    HeartbeatAck,
    ClientsConnect(Value),
    ClientDisconnect(Value),
    Dave(DaveGatewayEvent),
    Unknown {
        opcode: u8,
        sequence: Option<u16>,
        data: Value,
    },
}

impl std::fmt::Debug for DaveGatewayEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json {
                opcode, sequence, ..
            } => f
                .debug_struct("DaveGatewayEvent::Json")
                .field("opcode", opcode)
                .field("sequence", sequence)
                .finish_non_exhaustive(),
            Self::Binary {
                opcode, sequence, ..
            } => f
                .debug_struct("DaveGatewayEvent::Binary")
                .field("opcode", opcode)
                .field("sequence", sequence)
                .finish_non_exhaustive(),
        }
    }
}

impl std::fmt::Debug for VoiceGatewayEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SessionDescription(description) => f
                .debug_tuple("SessionDescription")
                .field(description)
                .finish(),
            Self::Speaking(event) => f.debug_tuple("Speaking").field(event).finish(),
            Self::Resumed => f.write_str("Resumed"),
            Self::HeartbeatAck => f.write_str("HeartbeatAck"),
            Self::ClientsConnect(_) => f.debug_struct("ClientsConnect").finish_non_exhaustive(),
            Self::ClientDisconnect(_) => f.debug_struct("ClientDisconnect").finish_non_exhaustive(),
            Self::Dave(event) => f.debug_tuple("Dave").field(event).finish(),
            Self::Unknown {
                opcode, sequence, ..
            } => f
                .debug_struct("Unknown")
                .field("opcode", opcode)
                .field("sequence", sequence)
                .finish_non_exhaustive(),
        }
    }
}

impl VoiceGatewayEvent {
    pub(crate) fn estimated_bytes(&self) -> usize {
        match self {
            Self::ClientsConnect(data)
            | Self::ClientDisconnect(data)
            | Self::Unknown { data, .. } => crate::queue_budget::json_bytes(data),
            Self::Dave(DaveGatewayEvent::Binary { payload, .. }) => {
                payload.capacity().saturating_add(128)
            }
            Self::Dave(DaveGatewayEvent::Json { data, .. }) => {
                crate::queue_budget::json_bytes(data)
            }
            Self::SessionDescription(description) => {
                256_usize.saturating_add(description.mode.0.capacity())
            }
            _ => 256,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{VoiceEncryptionMode, VoiceError};

    #[test]
    fn session_description_budget_counts_mode_allocation() {
        let mut mode = String::with_capacity(4096);
        mode.push_str("test");
        let expected = 256 + mode.capacity();
        let event = super::VoiceGatewayEvent::SessionDescription(super::VoiceSessionDescription {
            mode: VoiceEncryptionMode::from(mode),
            secret_key: [0; 32],
            dave_protocol_version: 0,
        });
        assert_eq!(event.estimated_bytes(), expected);
    }

    #[test]
    fn session_description_debug_redacts_transport_key() {
        let description = super::VoiceSessionDescription {
            mode: VoiceEncryptionMode::from("test"),
            secret_key: [123; 32],
            dave_protocol_version: 0,
        };
        let debug = format!("{description:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("123"));
    }

    #[test]
    fn prefers_aes_when_available() {
        let modes = vec![
            VoiceEncryptionMode::from(VoiceEncryptionMode::AEAD_XCHACHA20_POLY1305_RTPSIZE),
            VoiceEncryptionMode::from(VoiceEncryptionMode::AEAD_AES256_GCM_RTPSIZE),
        ];

        assert_eq!(
            VoiceEncryptionMode::preferred(&modes)
                .expect("mode")
                .as_ref(),
            VoiceEncryptionMode::AEAD_AES256_GCM_RTPSIZE
        );
    }

    #[test]
    fn rejects_only_deprecated_or_unknown_modes() {
        let modes = vec![VoiceEncryptionMode::from("xsalsa20_poly1305")];
        assert!(matches!(
            VoiceEncryptionMode::preferred(&modes),
            Err(VoiceError::UnsupportedEncryptionMode)
        ));
    }
}

#[cfg(test)]
mod redaction_tests {
    use super::*;

    #[test]
    fn unknown_voice_and_dave_payloads_are_not_logged() {
        let unknown = VoiceGatewayEvent::Unknown {
            opcode: 255,
            sequence: None,
            data: serde_json::json!({"token": "credential-sentinel"}),
        };
        let dave = VoiceGatewayEvent::Dave(DaveGatewayEvent::Json {
            opcode: 21,
            sequence: None,
            data: serde_json::json!({"secret": "credential-sentinel"}),
        });
        assert!(!format!("{unknown:?}").contains("credential-sentinel"));
        assert!(!format!("{dave:?}").contains("credential-sentinel"));
    }
}
