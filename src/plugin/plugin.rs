use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use serde_json::Value;
use crate::protocol::Version;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PluginId(pub String);

impl PluginId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

impl From<&str> for PluginId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

impl From<String> for PluginId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<&PluginId> for PluginId {
    fn from(id: &PluginId) -> Self {
        id.clone()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Plugin {
    pub id: PluginId,
    pub name: String,
    pub version: Version,
    pub handles_types: BTreeSet<String>,
}

impl Plugin {
    pub fn new(
        id: impl Into<PluginId>,
        name: impl Into<String>,
        version: impl Into<Version>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            handles_types: BTreeSet::new(),
        }
    }

    pub fn with_handled_type(mut self, msg_type: impl Into<String>) -> Self {
        self.handles_types.insert(msg_type.into());
        self
    }

    pub fn can_handle(&self, msg_type: &str) -> bool {
        self.handles_types.contains(msg_type)
    }
}


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMessage {
    pub plugin_id: PluginId,
    pub msg_type: String,
    #[serde(default)]
    pub payload: Value,
}

impl PluginMessage {
    // Builds a PluginsMessage from a Serialize Struct
    pub fn from_payload<T: Serialize>(
        plugin_id: impl Into<PluginId>,
        msg_type: impl Into<String>,
        payload: &T,
    ) -> Result<Self, serde_json::Error> {
        Ok(Self {
            plugin_id: plugin_id.into(),
            msg_type: msg_type.into(),
            payload: serde_json::to_value(payload)?,
        })
    }

    /// Transforms the Plain JSON Value to the Payload Type of the Plugin
    pub fn decode_payload<'a, T: Deserialize<'a>>(&'a self) -> Result<T, serde_json::Error> {
        T::deserialize(&self.payload)
    }
}