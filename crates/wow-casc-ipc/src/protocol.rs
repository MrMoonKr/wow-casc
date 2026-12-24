use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};

pub const PROTOCOL_VERSION: u16 = 2;
const MAGIC: &str = "WOWCASC-IPC";

// Preserve an explicitly present JSON null while rejecting a missing field.
fn present_value<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

// Keep the exact JSON text of a present payload, including an explicit null.
fn present_raw<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Box<RawValue>>, D::Error> {
    Box::<RawValue>::deserialize(deserializer).map(Some)
}

fn validate_response_header(magic: &str, version: u16) -> Result<(), crate::IpcError> {
    if magic != MAGIC {
        return Err(crate::IpcError::Protocol("bad response magic".into()));
    }
    if version != PROTOCOL_VERSION {
        return Err(crate::IpcError::Protocol(
            "unsupported response version".into(),
        ));
    }
    Ok(())
}

fn response_payload<T>(
    ok: bool,
    result: Option<T>,
    error: Option<RemoteError>,
) -> Result<T, crate::IpcError> {
    if ok {
        result.ok_or_else(|| crate::IpcError::Protocol("success response omitted result".into()))
    } else {
        let error = error
            .ok_or_else(|| crate::IpcError::Protocol("error response omitted error".into()))?;
        Err(crate::IpcError::Remote {
            code: error.code,
            message: error.message,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RequestEnvelope {
    magic: String,
    version: u16,
    kind: String,
    #[serde(default, deserialize_with = "present_value")]
    request: Option<Value>,
    #[serde(default)]
    control: Option<String>,
}

impl RequestEnvelope {
    pub fn request(request: Value) -> Self {
        Self {
            magic: MAGIC.into(),
            version: PROTOCOL_VERSION,
            kind: "request".into(),
            request: Some(request),
            control: None,
        }
    }

    pub fn control(control: ControlRequest) -> Self {
        Self {
            magic: MAGIC.into(),
            version: PROTOCOL_VERSION,
            kind: "control".into(),
            request: None,
            control: Some(
                match control {
                    ControlRequest::Status => "status",
                    ControlRequest::Stop => "stop",
                }
                .into(),
            ),
        }
    }

    pub fn validate(self) -> Result<Incoming, ProtocolError> {
        if self.magic != MAGIC {
            return Err(ProtocolError::new(
                "bad_magic",
                "request magic did not match",
            ));
        }
        if self.version != PROTOCOL_VERSION {
            return Err(ProtocolError::new(
                "version_mismatch",
                "unsupported protocol version",
            ));
        }
        match self.kind.as_str() {
            "request" => self
                .request
                .map(Incoming::Request)
                .ok_or_else(|| ProtocolError::new("bad_request", "request value is missing")),
            "control" => match self.control.as_deref() {
                Some("status") => Ok(Incoming::Status),
                Some("stop") => Ok(Incoming::Stop),
                _ => Err(ProtocolError::new(
                    "bad_control",
                    "unknown control operation",
                )),
            },
            _ => Err(ProtocolError::new("bad_kind", "unknown envelope kind")),
        }
    }
}

pub enum Incoming {
    Request(Value),
    Status,
    Stop,
}

pub enum ControlRequest {
    Status,
    Stop,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResponseEnvelope {
    magic: String,
    version: u16,
    ok: bool,
    #[serde(default, deserialize_with = "present_value")]
    result: Option<Value>,
    #[serde(default)]
    error: Option<RemoteError>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RemoteError {
    pub code: String,
    pub message: String,
}

#[derive(Debug)]
pub struct ProtocolError {
    pub code: String,
    pub message: String,
}

impl ProtocolError {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl ResponseEnvelope {
    pub fn success(result: Value) -> Self {
        Self {
            magic: MAGIC.into(),
            version: PROTOCOL_VERSION,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            magic: MAGIC.into(),
            version: PROTOCOL_VERSION,
            ok: false,
            result: None,
            error: Some(RemoteError {
                code: code.into(),
                message: message.into(),
            }),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serializing an IPC response envelope cannot fail")
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, crate::IpcError> {
        let response: Self = serde_json::from_slice(bytes)
            .map_err(|e| crate::IpcError::Protocol(format!("invalid response JSON: {e}")))?;
        validate_response_header(&response.magic, response.version)?;
        Ok(response)
    }

    pub fn into_result(self) -> Result<Value, crate::IpcError> {
        response_payload(self.ok, self.result, self.error)
    }
}

/// Response envelope that retains the exact result JSON instead of parsing it
/// into a `Value`. It performs the same validation as `ResponseEnvelope`.
#[derive(Debug, Deserialize)]
pub struct RawResponseEnvelope {
    magic: String,
    version: u16,
    ok: bool,
    #[serde(default, deserialize_with = "present_raw")]
    result: Option<Box<RawValue>>,
    #[serde(default)]
    error: Option<RemoteError>,
}

impl RawResponseEnvelope {
    pub fn decode(bytes: &[u8]) -> Result<Self, crate::IpcError> {
        let response: Self = serde_json::from_slice(bytes)
            .map_err(|e| crate::IpcError::Protocol(format!("invalid response JSON: {e}")))?;
        validate_response_header(&response.magic, response.version)?;
        Ok(response)
    }

    pub fn into_result(self) -> Result<Box<RawValue>, crate::IpcError> {
        response_payload(self.ok, self.result, self.error)
    }
}
