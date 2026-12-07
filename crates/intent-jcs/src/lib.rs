//! RFC 8785 JSON Canonicalization Scheme (JCS) and SHA-256 content digests.
mod rfc8785;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::fmt;

#[derive(Debug, thiserror::Error)]
pub enum JcsError {
    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Non-finite floating point number cannot be canonicalized under RFC 8785")]
    NonFiniteFloat,
    #[error("Invalid SHA-256 hex digest: {0}")]
    InvalidDigest(String),
}

/// Validated 64-character lowercase hexadecimal SHA-256 digest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Digest(String);

impl Digest {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(hex::encode(Sha256::digest(bytes)))
    }

    pub fn parse(hex_str: impl Into<String>) -> Result<Self, JcsError> {
        let s = hex_str.into();
        if s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            Ok(Self(s))
        } else {
            Err(JcsError::InvalidDigest(s))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Digest {
    type Error = JcsError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl From<Digest> for String {
    fn from(value: Digest) -> Self {
        value.0
    }
}

pub fn canonical_string<T: Serialize + ?Sized>(value: &T) -> Result<String, JcsError> {
    rfc8785::canonical_string_from_serialize(value)
}

pub fn canonical_bytes<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, JcsError> {
    Ok(canonical_string(value)?.into_bytes())
}

pub fn digest_of<T: Serialize + ?Sized>(value: &T) -> Result<Digest, JcsError> {
    Ok(Digest::from_bytes(&canonical_bytes(value)?))
}

pub fn canonicalize_value(value: &serde_json::Value) -> Result<String, JcsError> {
    rfc8785::canonicalize_serde_value(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn rfc8785_utf16_key_sorting_vector() {
        // RFC 8785 §3.2.3 official key sorting order:
        // "\r" (0x000D) < "1" (0x0031) < "\u{0080}" (0x0080) < "\u{00f6}" (0x00F6)
        // < "\u{20ac}" (0x20AC) < "\u{1f600}" (0xD83D 0xDE00) < "\u{fb33}" (0xFB33)
        let val = json!({
            "\u{20ac}": "Euro Sign",
            "\r": "Carriage Return",
            "\u{fb33}": "Hebrew Letter Dalet With Dagesh",
            "1": "One",
            "\u{1f600}": "Emoji: Grinning Face",
            "\u{0080}": "Control",
            "\u{00f6}": "Latin Small Letter O With Diaeresis"
        });
        let expected = concat!(
            r#"{"\r":"Carriage Return","#,
            r#""1":"One","#,
            "\"\u{0080}\":\"Control\",",
            "\"\u{00f6}\":\"Latin Small Letter O With Diaeresis\",",
            "\"\u{20ac}\":\"Euro Sign\",",
            "\"\u{1f600}\":\"Emoji: Grinning Face\",",
            "\"\u{fb33}\":\"Hebrew Letter Dalet With Dagesh\"}",
        );
        assert_eq!(canonicalize_value(&val).unwrap(), expected);
        assert_eq!(canonical_string(&val).unwrap(), expected);
    }

    #[test]
    fn rfc8785_string_escaping() {
        let mut s = String::new();
        for b in 0u8..=0x1f {
            s.push(b as char);
        }
        s.push_str(r#""\/<>&'€😀"#);
        let actual = canonical_string(&s).unwrap();
        let expected = concat!(
            r#"""#,
            r#"\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007"#,
            r#"\b\t\n\u000b\f\r\u000e\u000f"#,
            r#"\u0010\u0011\u0012\u0013\u0014\u0015\u0016\u0017"#,
            r#"\u0018\u0019\u001a\u001b\u001c\u001d\u001e\u001f"#,
            r#"\"\\/<>&'€😀""#
        );
        assert_eq!(actual, expected);
    }

    #[test]
    fn rfc8785_number_formatting_vectors() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.0, "-1"),
            (10.0, "10"),
            (0.1, "0.1"),
            (0.000001, "0.000001"),
            (1e-6, "0.000001"),
            (1e-7, "1e-7"),
            (-1e-7, "-1e-7"),
            (1.23e-7, "1.23e-7"),
            (9.999999999999997e-7, "9.999999999999997e-7"),
            (1e20, "100000000000000000000"),
            (9.999999999999999e20, "999999999999999900000"),
            (1e21, "1e+21"),
            (-1e21, "-1e+21"),
            (1.23e21, "1.23e+21"),
            (1e23, "1e+23"),
            (3.3333333333333335, "3.3333333333333335"),
            (5e-324, "5e-324"),
            (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
            (f64::MAX, "1.7976931348623157e+308"),
            (9007199254740992.0, "9007199254740992"),
            (1e15, "1000000000000000"),
            (0.09999999999999999, "0.09999999999999999"),
        ];
        for &(num, expected) in cases {
            assert_eq!(
                canonical_string(&num).unwrap(),
                expected,
                "failed for f64 {:?}",
                num
            );
            let val = serde_json::Value::Number(serde_json::Number::from_f64(num).unwrap());
            assert_eq!(
                canonicalize_value(&val).unwrap(),
                expected,
                "canonicalize_value failed for f64 {:?}",
                num
            );
        }
    }

    #[test]
    fn rfc8785_exact_integers_and_non_finite_rejection() {
        assert_eq!(canonical_string(&0i64).unwrap(), "0");
        assert_eq!(canonical_string(&i64::MIN).unwrap(), "-9223372036854775808");
        assert_eq!(canonical_string(&u64::MAX).unwrap(), "18446744073709551615");

        assert!(matches!(canonical_string(&f64::NAN), Err(JcsError::NonFiniteFloat)));
        assert!(matches!(canonical_string(&f64::INFINITY), Err(JcsError::NonFiniteFloat)));
        assert!(matches!(
            canonical_string(&f64::NEG_INFINITY),
            Err(JcsError::NonFiniteFloat)
        ));
        assert!(matches!(
            canonical_string(&vec![1.0, f32::NAN as f64]),
            Err(JcsError::NonFiniteFloat)
        ));
        assert!(matches!(canonical_string(&f32::INFINITY), Err(JcsError::NonFiniteFloat)));
    }

    #[test]
    fn rfc8785_nested_structures_and_digest_validation() {
        #[derive(Serialize)]
        struct Nested {
            #[serde(rename = "\u{fb33}")]
            hebrew: f64,
            #[serde(rename = "\u{1f600}")]
            emoji: Vec<f64>,
            map: BTreeMap<String, i64>,
        }

        let mut map = BTreeMap::new();
        map.insert("\u{fb33}".to_string(), 2);
        map.insert("\u{1f600}".to_string(), 1);
        let n = Nested {
            hebrew: -0.0,
            emoji: vec![1.0, 1e21, 1e-7],
            map,
        };
        let canon = canonical_string(&n).unwrap();
        assert_eq!(
            canon,
            "{\"map\":{\"\u{1f600}\":1,\"\u{fb33}\":2},\"\u{1f600}\":[1,1e+21,1e-7],\"\u{fb33}\":0}"
        );

        let d = digest_of(&n).unwrap();
        assert_eq!(d, Digest::from_bytes(canon.as_bytes()));
        assert_eq!(d.as_str().len(), 64);

        // Digest validation
        assert!(Digest::parse("a".repeat(64)).is_ok());
        assert!(Digest::parse("0123456789abcdef".repeat(4)).is_ok());
        assert!(matches!(Digest::parse("A".repeat(64)), Err(JcsError::InvalidDigest(_))));
        assert!(matches!(Digest::parse("a".repeat(63)), Err(JcsError::InvalidDigest(_))));
        assert!(matches!(Digest::parse("g".repeat(64)), Err(JcsError::InvalidDigest(_))));
    }

    #[test]
    #[allow(clippy::excessive_precision)]
    fn rfc8785_appendix_b_sample_object() {
        // RFC 8785 §3.2.4 / Appendix B style combined structure
        let v = json!({
            "numbers": [333333333.33333329, 1e30, 4.50, 2e-3, 0.000000000000000000000000001],
            "string": "\u{20ac}$\u{000f}\u{000a}A'\u{0042}\u{0022}\u{005c}\\\"/\u{007f}",
            "literals": [null, true, false]
        });
        let expected = concat!(
            r#"{"literals":[null,true,false],"#,
            r#""numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],"#,
            "\"string\":\"€$\\u000f\\nA'B\\\"\\\\\\\\\\\"/\u{007f}\"}",
        );
        assert_eq!(canonicalize_value(&v).unwrap(), expected);
    }
}
