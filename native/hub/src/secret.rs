use serde::{Deserialize, Serialize};

use nadeko_core::redacted;

/// A secret string that serialises exactly like [`std::string::String`] but
/// never prints its contents through [`std::fmt::Debug`].
///
/// The type is deliberately named `String` and must always be written
/// qualified, for example `secret::String`. `rinf gen` derives the Dart type of
/// a field from the last segment of its path, so a type spelled `String` keeps
/// the generated Dart bindings as plain `String` instead of introducing a new
/// wrapper class.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct String(std::string::String);

impl String {
    pub fn new(value: impl Into<std::string::String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> std::string::String {
        self.0
    }
}

impl From<std::string::String> for String {
    fn from(value: std::string::String) -> Self {
        Self(value)
    }
}

impl From<&str> for String {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<redacted::Redacted<std::string::String>> for String {
    fn from(value: redacted::Redacted<std::string::String>) -> Self {
        Self(value.into_inner())
    }
}

impl From<String> for redacted::Redacted<std::string::String> {
    fn from(value: String) -> Self {
        Self::new(value.into_inner())
    }
}

impl std::fmt::Debug for String {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Redacted(<redacted>)")
    }
}

impl rinf::SignalPiece for String {}

#[cfg(test)]
mod tests {
    use super::String as Secret;

    #[test]
    fn debug_redacts_the_value() {
        let secret = Secret::new("s3cret");
        let debug = format!("{secret:?}");

        assert_eq!(debug, "Redacted(<redacted>)");
        assert!(!debug.contains("s3cret"));
    }

    #[test]
    fn serialisation_matches_a_plain_string() {
        let secret = Secret::new("s3cret");
        let plain = std::string::String::from("s3cret");

        assert_eq!(
            serde_json::to_string(&secret).ok(),
            serde_json::to_string(&plain).ok()
        );
    }

    #[test]
    fn deserialisation_matches_a_plain_string() {
        let secret = serde_json::from_str::<Secret>("\"s3cret\"");

        assert!(matches!(secret, Ok(value) if value.as_str() == "s3cret"));
    }
}
