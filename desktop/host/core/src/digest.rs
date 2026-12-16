// بصمة SHA-256 بصيغة سداسية صغيرة، كما يعرّفها العقد `Sha256Hex`.

use sha2::{Digest, Sha256};

pub fn sha256_hex(bytes: &[u8]) -> String {
    lower_hex(&Sha256::digest(bytes))
}

/// تمثيل سداسي صغير لبايتات خلاصة: sha2 0.11 لم يعد يعرّف LowerHex على ناتج الخلاصة،
/// فتمرّ كل الخلاصات بهذه الدالة الواحدة.
pub fn lower_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vector() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
