// Strict encoding schema library, implementing validation and parsing of strict encoded data
// against a schema.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2022-2025 Dr Maxim Orlovsky.
// All rights under the above copyrights are reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except
// in compliance with the License. You may obtain a copy of the License at
//
//        http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software distributed under the License
// is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express
// or implied. See the License for the specific language governing permissions and limitations under
// the License.

//! Converts strict values from/to non-STON value serialization formats (JSON, YAML, TOML etc).

use crate::StrictVal;
use crate::value::FiniteF64;
#[cfg(any(feature = "yaml", feature = "toml"))]
use crate::value::NonFiniteFloatError;

#[cfg(feature = "json")]
impl From<serde_json::Value> for StrictVal {
    fn from(json: serde_json::Value) -> Self {
        use serde_json::Value;

        match json {
            Value::Null => StrictVal::Unit,
            Value::Bool(v) => StrictVal::bool(v),
            Value::Number(no) if no.is_u64() => StrictVal::num(no.as_u64().unwrap()),
            Value::Number(no) if no.is_i64() => StrictVal::num(no.as_i64().unwrap()),
            Value::Number(no) => {
                // RFC 8259 JSON numbers are always finite.
                let f = no.as_f64().expect("finite JSON number");
                StrictVal::num(FiniteF64::try_new(f).expect("JSON numbers are finite"))
            }
            Value::String(s) => StrictVal::String(s),
            Value::Array(vec) => StrictVal::list(vec.into_iter().map(StrictVal::from)),
            Value::Object(map) => {
                StrictVal::map(map.into_iter().map(|(k, v)| (k, StrictVal::from(v))))
            }
        }
    }
}

#[cfg(feature = "yaml")]
impl TryFrom<serde_yaml::Value> for StrictVal {
    type Error = NonFiniteFloatError;

    fn try_from(yaml: serde_yaml::Value) -> Result<Self, Self::Error> {
        use alloc::vec::Vec;

        use serde_yaml::Value;

        Ok(match yaml {
            Value::Null => StrictVal::Unit,
            Value::Bool(v) => StrictVal::bool(v),
            Value::Number(no) if no.is_u64() => StrictVal::num(no.as_u64().unwrap()),
            Value::Number(no) if no.is_i64() => StrictVal::num(no.as_i64().unwrap()),
            Value::Number(no) => {
                let f = no.as_f64().unwrap_or(f64::NAN);
                StrictVal::num(FiniteF64::try_new(f)?)
            }
            Value::String(s) => StrictVal::String(s),
            Value::Sequence(vec) => StrictVal::List(
                vec.into_iter()
                    .map(StrictVal::try_from)
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Value::Mapping(map) => StrictVal::Map(
                map.into_iter()
                    .map(|(k, v)| Ok((StrictVal::try_from(k)?, StrictVal::try_from(v)?)))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Value::Tagged(tagged) => StrictVal::try_from(tagged.value)?,
        })
    }
}

#[cfg(feature = "toml")]
impl TryFrom<toml::Value> for StrictVal {
    type Error = NonFiniteFloatError;

    fn try_from(toml: toml::Value) -> Result<Self, Self::Error> {
        use alloc::string::ToString as _;
        use alloc::vec::Vec;

        use toml::Value;

        Ok(match toml {
            Value::Integer(no) => StrictVal::num(no),
            Value::Float(f) => StrictVal::num(FiniteF64::try_new(f)?),
            Value::Boolean(v) => StrictVal::bool(v),
            Value::String(s) => StrictVal::String(s),
            Value::Array(vec) => StrictVal::List(
                vec.into_iter()
                    .map(StrictVal::try_from)
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Value::Table(map) => StrictVal::Map(
                map.into_iter()
                    .map(|(k, v)| Ok((StrictVal::String(k), StrictVal::try_from(v)?)))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Value::Datetime(dt) => StrictVal::String(dt.to_string()),
        })
    }
}

#[cfg(all(test, feature = "json", feature = "yaml", feature = "toml"))]
mod test {
    use super::*;

    #[test]
    fn json_yaml_toml_floats_and_datetimes_convert_without_panics() {
        let j: serde_json::Value = serde_json::from_str(r#"{"pi": 3.25, "n": 42}"#).unwrap();
        let sv = StrictVal::from(j);
        assert_eq!(sv.unwrap_key("n"), &sv!(42u64));
        assert_eq!(
            sv.unwrap_key("pi"),
            &StrictVal::num(FiniteF64::try_new(3.25).unwrap())
        );

        let y_ok: serde_yaml::Value = serde_yaml::from_str("rate: 1.5\n").unwrap();
        assert!(StrictVal::try_from(y_ok).is_ok());
        let y_nan: serde_yaml::Value = serde_yaml::from_str("bad: .nan\n").unwrap();
        assert!(StrictVal::try_from(y_nan).is_err());

        let t_ok: toml::Value = toml::from_str("ratio = 2.5\nts = 2026-12-23T17:24:00Z\n").unwrap();
        let sv_t = StrictVal::try_from(t_ok).unwrap();
        assert_eq!(sv_t.unwrap_key("ts"), &sv!("2026-12-23T17:24:00Z"));
        let t_inf: toml::Value = toml::from_str("bad = inf\n").unwrap();
        assert!(StrictVal::try_from(t_inf).is_err());
    }
}
