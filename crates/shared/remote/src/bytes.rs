//! Byte helpers: strict base64url and big-endian integers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

// Why: RFC 4648 section 5 without padding, the form every DynWork peer writes.
pub fn to_base64url(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let word = group.iter().enumerate().fold(0u32, |acc, (index, byte)| {
            acc | (u32::from(*byte) << (16 - 8 * index))
        });
        for shift in [18u32, 12, 6, 0].iter().take(group.len() + 1) {
            text.push(char::from(ALPHABET[((word >> shift) & 63) as usize]));
        }
    }
    text
}

fn value_of(byte: u8) -> Option<u32> {
    ALPHABET
        .iter()
        .position(|candidate| *candidate == byte)
        .map(|index| index as u32)
}

// Why: strict, so one value has exactly one text form; anything else is
// refused.
pub fn from_base64url(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }
    let values = text.bytes().map(value_of).collect::<Option<Vec<u32>>>()?;
    let mut bytes = Vec::with_capacity(text.len() * 6 / 8);
    for group in values.chunks(4) {
        let word = (0..4).fold(0u32, |acc, index| {
            (acc << 6) | group.get(index).copied().unwrap_or(0)
        });
        for shift in [16u32, 8, 0].iter().take(group.len() - 1) {
            bytes.push(((word >> shift) & 0xff) as u8);
        }
    }
    (to_base64url(&bytes) == text).then_some(bytes)
}

pub fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at + 4)?;
    let mut word = [0u8; 4];
    word.copy_from_slice(slice);
    Some(u32::from_be_bytes(word))
}

pub fn write_u32(bytes: &mut [u8], at: usize, value: u32) {
    if let Some(slice) = bytes.get_mut(at..at + 4) {
        slice.copy_from_slice(&value.to_be_bytes());
    }
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            text.push(char::from(HEX[usize::from(byte >> 4)]));
            text.push(char::from(HEX[usize::from(byte & 15)]));
            text
        })
}

const HEX: &[u8; 16] = b"0123456789abcdef";
