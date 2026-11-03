// Copyright 2026 The Android Open Source Project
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

//! 3GPP TS 23.040 § 9.2.3.24 TP-User-Data framing and text message segmentation.

use crate::pdu::{
    DeliverPdu,
    charset::{
        Alphabet, DataCodingScheme, encode_gsm7_septets, encode_ucs2_bytes, pack_septets_with_fill,
    },
};

/// Encoded user data payload of an SMS TPDU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EncodedUserData {
    dcs: DataCodingScheme,
    udl: u8,
    payload: Vec<u8>,
}

impl EncodedUserData {
    /// Encodes unsegmented plain text into a TP-User-Data field, selecting GSM 7-bit
    /// if representable, or UCS-2 otherwise.
    pub(super) fn encode_unsegmented(text: &str) -> Self {
        if let Some(septets) = encode_gsm7_septets(text) {
            let udl = septets.len() as u8;
            let payload = pack_septets_with_fill(&septets, 0);
            Self { dcs: Alphabet::Gsm7.dcs(), udl, payload }
        } else {
            let payload = encode_ucs2_bytes(text);
            let udl = payload.len() as u8;
            Self { dcs: Alphabet::Ucs2.dcs(), udl, payload }
        }
    }

    pub(super) fn dcs(&self) -> DataCodingScheme {
        self.dcs
    }

    pub(super) fn udl(&self) -> u8 {
        self.udl
    }

    pub(super) fn payload(&self) -> &[u8] {
        &self.payload
    }
}

/// A high-level plain-text SMS message prior to PDU encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMessage<'a> {
    text: &'a str,
}

impl<'a> TextMessage<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text }
    }

    /// Validates that this message fits in a single unsegmented SMS (160 GSM-7
    /// septets or 70 UCS-2 code units).
    pub fn validate_single_part(self) -> Result<(), super::EncodeError> {
        let alphabet = Alphabet::classify(self.text);
        if alphabet.measure(self.text) > alphabet.max_unsegmented_capacity() {
            Err(super::EncodeError::InvalidFormat)
        } else {
            Ok(())
        }
    }

    /// Encodes this single-part message into an SMS-DELIVER PDU.
    pub(super) fn to_deliver_pdu(self, sender: &str, scts_bcd: [u8; 7]) -> DeliverPdu {
        let user_data = EncodedUserData::encode_unsegmented(self.text);
        DeliverPdu::new(sender.to_string(), scts_bcd, user_data)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::EncodeError, *};

    #[test]
    fn test_encode_unsegmented_gsm7() {
        let user_data = EncodedUserData::encode_unsegmented("hello");
        assert_eq!(user_data.dcs(), DataCodingScheme::GSM_7BIT_DEFAULT);
        assert_eq!(user_data.udl(), 5);
        assert_eq!(hex::encode_upper(user_data.payload()), "E8329BFD06");
    }

    #[test]
    fn test_encode_unsegmented_ucs2() {
        let user_data = EncodedUserData::encode_unsegmented("👋");
        assert_eq!(user_data.dcs(), DataCodingScheme::UCS2);
        assert_eq!(user_data.udl(), 4);
        assert_eq!(hex::encode_upper(user_data.payload()), "D83DDC4B");
    }

    #[test]
    fn test_text_message_validate_single_part_gsm7() {
        let exact_160 = "A".repeat(160);
        let msg_ok = TextMessage::new(&exact_160);
        assert!(msg_ok.validate_single_part().is_ok());

        let exceed_161 = "A".repeat(161);
        let msg_err = TextMessage::new(&exceed_161);
        assert_eq!(msg_err.validate_single_part(), Err(EncodeError::InvalidFormat));

        // 80 extension chars = 160 septets
        let ext_80 = "{".repeat(80);
        assert!(TextMessage::new(&ext_80).validate_single_part().is_ok());
        let ext_81 = "{".repeat(81);
        assert_eq!(
            TextMessage::new(&ext_81).validate_single_part(),
            Err(EncodeError::InvalidFormat)
        );
    }

    #[test]
    fn test_text_message_validate_single_part_ucs2() {
        // 70 code units: 35 surrogate pairs (each pair = 2 code units)
        let exact_35_emoji = "🚀".repeat(35);
        assert_eq!(exact_35_emoji.encode_utf16().count(), 70);
        assert!(TextMessage::new(&exact_35_emoji).validate_single_part().is_ok());

        let exceed_36_emoji = "🚀".repeat(36);
        assert_eq!(exceed_36_emoji.encode_utf16().count(), 72);
        assert_eq!(
            TextMessage::new(&exceed_36_emoji).validate_single_part(),
            Err(EncodeError::InvalidFormat)
        );
    }
}
