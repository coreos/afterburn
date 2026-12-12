// Copyright 2026 CoreOS, Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Helpers for YAML parsing with serde-saphyr.
//!
//! serde-saphyr defaults differ from the older serde_yaml stack in a few ways
//! that matter for cloud-init / netplan documents. These helpers restore the
//! previous behavior.

use serde::{Deserialize, Deserializer};

/// Options that keep serde-saphyr closer to historical serde_yaml inference.
///
/// - `strict_booleans`: only `true`/`false` become booleans (so values like
///   `on` / `off` stay strings for interface names and netplan fields).
/// - `leading_zero_numbers_as_strings`: keep scalars such as `0123456789` as
///   strings instead of numbers (important for Wi-Fi passwords in netplan).
/// - `underscored_numbers_as_strings`: keep scalars such as `1_000` as strings
///   (important for untyped / untagged network-config interface names).
pub(crate) fn compat_options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        strict_booleans: true,
        leading_zero_numbers_as_strings: true,
        underscored_numbers_as_strings: true,
    }
}

/// Deserialize `null` (or a missing value via `#[serde(default)]`) as `T::default()`.
///
/// Cloud-config often uses empty keys such as `ssh_authorized_keys:` which YAML
/// represents as null. serde_yaml accepted that for `Vec<T>`; serde-saphyr does
/// not without this helper.
pub(crate) fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    let value = Option::deserialize(deserializer)?;
    Ok(value.unwrap_or_default())
}
