use crate::JcsError;
use serde::ser::{
    self, Serialize, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant,
};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Wrapper string key ordered by UTF-16 code units as required by RFC 8785 §3.2.3.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Utf16Key(String);

impl Ord for Utf16Key {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.encode_utf16().cmp(other.0.encode_utf16())
    }
}

impl PartialOrd for Utf16Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug)]
enum JcsValue {
    Null,
    Bool(bool),
    I64(i64),
    U64(u64),
    I128(i128),
    U128(u128),
    F64(f64),
    String(String),
    Array(Vec<JcsValue>),
    Object(BTreeMap<Utf16Key, JcsValue>),
}

impl JcsValue {
    fn write_canonical(&self, out: &mut String) -> Result<(), JcsError> {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(true) => out.push_str("true"),
            Self::Bool(false) => out.push_str("false"),
            Self::I64(v) => {
                let _ = write!(out, "{v}");
            }
            Self::U64(v) => {
                let _ = write!(out, "{v}");
            }
            Self::I128(v) => {
                let _ = write!(out, "{v}");
            }
            Self::U128(v) => {
                let _ = write!(out, "{v}");
            }
            Self::F64(v) => format_es6_f64_into(*v, out)?,
            Self::String(s) => write_jcs_string(out, s),
            Self::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_canonical(out)?;
                }
                out.push(']');
            }
            Self::Object(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_jcs_string(out, &k.0);
                    out.push(':');
                    v.write_canonical(out)?;
                }
                out.push('}');
            }
        }
        Ok(())
    }
}

pub(crate) fn canonical_string_from_serialize<T: Serialize + ?Sized>(
    value: &T,
) -> Result<String, JcsError> {
    let jcs_val = value.serialize(JcsValueSerializer)?;
    let mut out = String::new();
    jcs_val.write_canonical(&mut out)?;
    Ok(out)
}

pub(crate) fn canonicalize_serde_value(value: &serde_json::Value) -> Result<String, JcsError> {
    let mut out = String::new();
    write_serde_value(value, &mut out)?;
    Ok(out)
}

fn write_serde_value(value: &serde_json::Value, out: &mut String) -> Result<(), JcsError> {
    match value {
        serde_json::Value::Null => out.push_str("null"),
        serde_json::Value::Bool(true) => out.push_str("true"),
        serde_json::Value::Bool(false) => out.push_str("false"),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                let _ = write!(out, "{i}");
            } else if let Some(u) = n.as_u64() {
                let _ = write!(out, "{u}");
            } else if let Some(f) = n.as_f64() {
                format_es6_f64_into(f, out)?;
            } else {
                return Err(JcsError::NonFiniteFloat);
            }
        }
        serde_json::Value::String(s) => write_jcs_string(out, s),
        serde_json::Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_serde_value(item, out)?;
            }
            out.push(']');
        }
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(&String, &serde_json::Value)> = map.iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_jcs_string(out, k);
                out.push(':');
                write_serde_value(v, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// Escape string strictly according to RFC 8785 §3.2.2.2.
pub(crate) fn write_jcs_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\u{0008}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------------------
// Exact Dragon4 / ECMAScript Number::prototype.toString (RFC 8785 §3.2.2.3)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct BigUint {
    limbs: Vec<u32>,
}

impl BigUint {
    fn from_u64(v: u64) -> Self {
        if v == 0 {
            Self { limbs: Vec::new() }
        } else if v <= u32::MAX as u64 {
            Self {
                limbs: vec![v as u32],
            }
        } else {
            Self {
                limbs: vec![v as u32, (v >> 32) as u32],
            }
        }
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    fn add(&self, other: &Self) -> Self {
        let len = self.limbs.len().max(other.limbs.len());
        let mut out = Vec::with_capacity(len + 1);
        let mut carry = 0u64;
        for i in 0..len {
            let a = self.limbs.get(i).copied().unwrap_or(0) as u64;
            let b = other.limbs.get(i).copied().unwrap_or(0) as u64;
            let sum = a + b + carry;
            out.push(sum as u32);
            carry = sum >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        let mut res = Self { limbs: out };
        res.trim();
        res
    }

    fn sub(&self, other: &Self) -> Self {
        debug_assert!(self >= other);
        let mut out = Vec::with_capacity(self.limbs.len());
        let mut borrow = 0i64;
        for i in 0..self.limbs.len() {
            let a = self.limbs[i] as i64;
            let b = other.limbs.get(i).copied().unwrap_or(0) as i64;
            let mut diff = a - b - borrow;
            if diff < 0 {
                diff += 1i64 << 32;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u32);
        }
        debug_assert_eq!(borrow, 0);
        let mut res = Self { limbs: out };
        res.trim();
        res
    }

    fn mul_u32(&self, rhs: u32) -> Self {
        if self.limbs.is_empty() || rhs == 0 {
            return Self { limbs: Vec::new() };
        }
        let mut out = Vec::with_capacity(self.limbs.len() + 1);
        let mut carry = 0u64;
        let r = rhs as u64;
        for &limb in &self.limbs {
            let prod = (limb as u64) * r + carry;
            out.push(prod as u32);
            carry = prod >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        let mut res = Self { limbs: out };
        res.trim();
        res
    }

    fn mul_pow5(&self, mut exp: u32) -> Self {
        // 5^13 = 1_220_703_125 fits in u32.
        const FIVE_POW_13: u32 = 1_220_703_125;
        let mut acc = self.clone();
        while exp >= 13 {
            acc = acc.mul_u32(FIVE_POW_13);
            exp -= 13;
        }
        if exp > 0 {
            acc = acc.mul_u32(5u32.pow(exp));
        }
        acc
    }

    fn shl(&self, shift: u32) -> Self {
        if self.limbs.is_empty() || shift == 0 {
            return self.clone();
        }
        let word_shift = (shift / 32) as usize;
        let bit_shift = shift % 32;
        let mut out = vec![0u32; word_shift];
        if bit_shift == 0 {
            out.extend_from_slice(&self.limbs);
        } else {
            let mut carry = 0u32;
            for &limb in &self.limbs {
                out.push((limb << bit_shift) | carry);
                carry = limb >> (32 - bit_shift);
            }
            if carry > 0 {
                out.push(carry);
            }
        }
        let mut res = Self { limbs: out };
        res.trim();
        res
    }

    /// Computes `(self / divisor, self % divisor)` assuming `self < 10 * divisor`.
    fn div_rem_small(&self, divisor: &Self) -> (u8, Self) {
        let mut rem = self.clone();
        let mut q = 0u8;
        for bit in (0u8..4).rev() {
            let shifted = divisor.shl(bit as u32);
            if rem >= shifted {
                rem = rem.sub(&shifted);
                q |= 1 << bit;
            }
        }
        debug_assert!(q <= 9);
        (q, rem)
    }
}

impl Ord for BigUint {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.limbs.len().cmp(&other.limbs.len()) {
            Ordering::Equal => {
                for i in (0..self.limbs.len()).rev() {
                    match self.limbs[i].cmp(&other.limbs[i]) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }
}

impl PartialOrd for BigUint {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub(crate) fn format_es6_f64_into(value: f64, out: &mut String) -> Result<(), JcsError> {
    if !value.is_finite() {
        return Err(JcsError::NonFiniteFloat);
    }
    if value == 0.0 {
        out.push('0');
        return Ok(());
    }

    if value.is_sign_negative() {
        out.push('-');
    }
    let abs_val = value.abs();

    let bits = abs_val.to_bits();
    let biased_exp = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);

    let (mantissa, exponent, lower_closer) = if biased_exp == 0 {
        (frac, -1074i32, false)
    } else {
        ((1u64 << 52) | frac, biased_exp - 1075, frac == 0 && biased_exp > 1)
    };
    let accept_bounds = (mantissa & 1) == 0;
    let shift = if lower_closer { 2 } else { 1 };
    let e2 = exponent - shift;

    let mut n = (abs_val.log10().floor() as i32) + 1;

    let mut r = BigUint::from_u64(mantissa << shift);
    let mut dm = BigUint::from_u64(1);
    let mut dp = BigUint::from_u64(1u64 << (shift - 1));
    let mut s = BigUint::from_u64(1);

    if n >= 0 {
        s = s.mul_pow5(n as u32);
    } else {
        let p5 = (-n) as u32;
        r = r.mul_pow5(p5);
        dm = dm.mul_pow5(p5);
        dp = dp.mul_pow5(p5);
    }

    let net_pow2 = e2 - n;
    if net_pow2 >= 0 {
        let sh = net_pow2 as u32;
        r = r.shl(sh);
        dm = dm.shl(sh);
        dp = dp.shl(sh);
    } else {
        s = s.shl((-net_pow2) as u32);
    }

    loop {
        let r_plus_dp = r.add(&dp);
        let too_high = if accept_bounds {
            r_plus_dp >= s
        } else {
            r_plus_dp > s
        };
        if !too_high {
            break;
        }
        s = s.mul_u32(10);
        n += 1;
    }

    loop {
        let r_plus_dp_10 = r.add(&dp).mul_u32(10);
        let too_low = if accept_bounds {
            r_plus_dp_10 < s
        } else {
            r_plus_dp_10 <= s
        };
        if !too_low {
            break;
        }
        r = r.mul_u32(10);
        dm = dm.mul_u32(10);
        dp = dp.mul_u32(10);
        n -= 1;
    }

    let mut digits = Vec::with_capacity(18);
    loop {
        r = r.mul_u32(10);
        dm = dm.mul_u32(10);
        dp = dp.mul_u32(10);
        let (digit, rem) = r.div_rem_small(&s);
        r = rem;

        let low = if accept_bounds { r <= dm } else { r < dm };
        let r_plus_dp = r.add(&dp);
        let high = if accept_bounds {
            r_plus_dp >= s
        } else {
            r_plus_dp > s
        };

        match (low, high) {
            (false, false) => digits.push(b'0' + digit),
            (true, false) => {
                digits.push(b'0' + digit);
                break;
            }
            (false, true) => {
                digits.push(b'0' + digit + 1);
                break;
            }
            (true, true) => {
                let two_r = r.shl(1);
                let chosen = match two_r.cmp(&s) {
                    Ordering::Less => digit,
                    Ordering::Greater => digit + 1,
                    Ordering::Equal => {
                        if digit % 2 == 0 {
                            digit
                        } else {
                            digit + 1
                        }
                    }
                };
                digits.push(b'0' + chosen);
                break;
            }
        }
    }

    let k = digits.len() as i32;
    let digits_str = std::str::from_utf8(&digits).expect("ASCII decimal digits");
    if k <= n && n <= 21 {
        out.push_str(digits_str);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        out.push_str(&digits_str[..split]);
        out.push('.');
        out.push_str(&digits_str[split..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(digits_str);
    } else {
        out.push(digits[0] as char);
        if k > 1 {
            out.push('.');
            out.push_str(&digits_str[1..]);
        }
        out.push('e');
        let exp = n - 1;
        if exp > 0 {
            out.push('+');
        }
        let _ = write!(out, "{exp}");
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Direct Serde -> JcsValue Serializer (catches NaN/Infinity anywhere in T)
// ---------------------------------------------------------------------------

impl ser::Error for JcsError {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        JcsError::Json(ser::Error::custom(msg))
    }
}

struct JcsValueSerializer;

impl ser::Serializer for JcsValueSerializer {
    type Ok = JcsValue;
    type Error = JcsError;
    type SerializeSeq = JcsSeqSerializer;
    type SerializeTuple = JcsSeqSerializer;
    type SerializeTupleStruct = JcsSeqSerializer;
    type SerializeTupleVariant = JcsVariantSeqSerializer;
    type SerializeMap = JcsMapSerializer;
    type SerializeStruct = JcsMapSerializer;
    type SerializeStructVariant = JcsVariantMapSerializer;

    fn serialize_bool(self, v: bool) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Bool(v))
    }

    fn serialize_i8(self, v: i8) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::I64(v as i64))
    }

    fn serialize_i16(self, v: i16) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::I64(v as i64))
    }

    fn serialize_i32(self, v: i32) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::I64(v as i64))
    }

    fn serialize_i64(self, v: i64) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::I64(v))
    }

    fn serialize_i128(self, v: i128) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::I128(v))
    }

    fn serialize_u8(self, v: u8) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::U64(v as u64))
    }

    fn serialize_u16(self, v: u16) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::U64(v as u64))
    }

    fn serialize_u32(self, v: u32) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::U64(v as u64))
    }

    fn serialize_u64(self, v: u64) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::U64(v))
    }

    fn serialize_u128(self, v: u128) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::U128(v))
    }

    fn serialize_f32(self, v: f32) -> Result<JcsValue, JcsError> {
        if !v.is_finite() {
            Err(JcsError::NonFiniteFloat)
        } else {
            Ok(JcsValue::F64(f64::from(v)))
        }
    }

    fn serialize_f64(self, v: f64) -> Result<JcsValue, JcsError> {
        if !v.is_finite() {
            Err(JcsError::NonFiniteFloat)
        } else {
            Ok(JcsValue::F64(v))
        }
    }

    fn serialize_char(self, v: char) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::String(v.to_string()))
    }

    fn serialize_str(self, v: &str) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::String(v.to_owned()))
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Array(
            v.iter().map(|&b| JcsValue::U64(b as u64)).collect(),
        ))
    }

    fn serialize_none(self) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Null)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<JcsValue, JcsError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Null)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Null)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::String(variant.to_owned()))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<JcsValue, JcsError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<JcsValue, JcsError> {
        let mut map = BTreeMap::new();
        map.insert(Utf16Key(variant.to_owned()), value.serialize(self)?);
        Ok(JcsValue::Object(map))
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, JcsError> {
        Ok(JcsSeqSerializer {
            items: Vec::with_capacity(len.unwrap_or(0)),
        })
    }

    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, JcsError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, JcsError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, JcsError> {
        Ok(JcsVariantSeqSerializer {
            variant: variant.to_owned(),
            items: Vec::with_capacity(len),
        })
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, JcsError> {
        Ok(JcsMapSerializer {
            map: BTreeMap::new(),
            next_key: None,
        })
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, JcsError> {
        Ok(JcsMapSerializer {
            map: BTreeMap::new(),
            next_key: None,
        })
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, JcsError> {
        Ok(JcsVariantMapSerializer {
            variant: variant.to_owned(),
            map: BTreeMap::new(),
        })
    }
}

struct JcsSeqSerializer {
    items: Vec<JcsValue>,
}

impl SerializeSeq for JcsSeqSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), JcsError> {
        self.items.push(value.serialize(JcsValueSerializer)?);
        Ok(())
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Array(self.items))
    }
}

impl SerializeTuple for JcsSeqSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), JcsError> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        SerializeSeq::end(self)
    }
}

impl SerializeTupleStruct for JcsSeqSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), JcsError> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        SerializeSeq::end(self)
    }
}

struct JcsVariantSeqSerializer {
    variant: String,
    items: Vec<JcsValue>,
}

impl SerializeTupleVariant for JcsVariantSeqSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), JcsError> {
        self.items.push(value.serialize(JcsValueSerializer)?);
        Ok(())
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        let mut map = BTreeMap::new();
        map.insert(Utf16Key(self.variant), JcsValue::Array(self.items));
        Ok(JcsValue::Object(map))
    }
}

struct JcsMapSerializer {
    map: BTreeMap<Utf16Key, JcsValue>,
    next_key: Option<String>,
}

impl SerializeMap for JcsMapSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), JcsError> {
        self.next_key = Some(key.serialize(MapKeySerializer)?);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), JcsError> {
        let key = self
            .next_key
            .take()
            .ok_or_else(|| <JcsError as ser::Error>::custom("serialize_value called before serialize_key"))?;
        let val = value.serialize(JcsValueSerializer)?;
        self.map.insert(Utf16Key(key), val);
        Ok(())
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Object(self.map))
    }
}

impl SerializeStruct for JcsMapSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), JcsError> {
        let val = value.serialize(JcsValueSerializer)?;
        self.map.insert(Utf16Key(key.to_owned()), val);
        Ok(())
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        Ok(JcsValue::Object(self.map))
    }
}

struct JcsVariantMapSerializer {
    variant: String,
    map: BTreeMap<Utf16Key, JcsValue>,
}

impl SerializeStructVariant for JcsVariantMapSerializer {
    type Ok = JcsValue;
    type Error = JcsError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), JcsError> {
        let val = value.serialize(JcsValueSerializer)?;
        self.map.insert(Utf16Key(key.to_owned()), val);
        Ok(())
    }

    fn end(self) -> Result<JcsValue, JcsError> {
        let mut outer = BTreeMap::new();
        outer.insert(Utf16Key(self.variant), JcsValue::Object(self.map));
        Ok(JcsValue::Object(outer))
    }
}

struct MapKeySerializer;

impl ser::Serializer for MapKeySerializer {
    type Ok = String;
    type Error = JcsError;
    type SerializeSeq = ser::Impossible<String, JcsError>;
    type SerializeTuple = ser::Impossible<String, JcsError>;
    type SerializeTupleStruct = ser::Impossible<String, JcsError>;
    type SerializeTupleVariant = ser::Impossible<String, JcsError>;
    type SerializeMap = ser::Impossible<String, JcsError>;
    type SerializeStruct = ser::Impossible<String, JcsError>;
    type SerializeStructVariant = ser::Impossible<String, JcsError>;

    fn serialize_bool(self, _v: bool) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_i8(self, v: i8) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_i16(self, v: i16) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_i32(self, v: i32) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_i64(self, v: i64) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_i128(self, v: i128) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_u8(self, v: u8) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_u16(self, v: u16) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_u32(self, v: u32) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_u64(self, v: u64) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_u128(self, v: u128) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_f32(self, _v: f32) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_f64(self, _v: f64) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_char(self, v: char) -> Result<String, JcsError> {
        Ok(v.to_string())
    }
    fn serialize_str(self, v: &str) -> Result<String, JcsError> {
        Ok(v.to_owned())
    }
    fn serialize_bytes(self, _v: &[u8]) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_none(self) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<String, JcsError> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<String, JcsError> {
        Ok(variant.to_owned())
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<String, JcsError> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<String, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, JcsError> {
        Err(ser::Error::custom("map key must be a string"))
    }
}
