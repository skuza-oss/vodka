use anyhow::{Context, Result, ensure};
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};

use super::{ASSET_NAME, parse_checksum};

pub(super) const SIZE: u64 = 256;
const EXPONENT: &[u8] = &[1, 0, 1];
const HEADER: &str = "# VODKA update manifest v1: v";

fn decode_hex(input: &str) -> Result<[u8; SIZE as usize]> {
    let mut key = [0; SIZE as usize];
    ensure!(
        input.len() == key.len() * 2 && input.is_ascii(),
        "Invalid update public key"
    );
    for (out, pair) in key.iter_mut().zip(input.as_bytes().chunks_exact(2)) {
        *out = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
    }
    Ok(key)
}

pub(super) fn trusted_key() -> Result<[u8; SIZE as usize]> {
    // Keep the marker in the binary so the offline signer can check the pin in the ZIP.
    let stamp = std::hint::black_box(concat!(
        "VODKA-UPDATE-KEY:",
        env!("VODKA_UPDATE_PUBLIC_KEY"),
        ";"
    ));
    let key = &stamp["VODKA-UPDATE-KEY:".len()..stamp.len() - 1];
    ensure!(
        !key.is_empty(),
        "This launcher has no trusted update public key; install releases manually"
    );
    decode_hex(key)
}

pub(super) fn verify(
    key: &[u8; SIZE as usize],
    sums: &[u8],
    signature: &[u8],
    version: &str,
) -> Result<String> {
    RsaPublicKeyComponents {
        n: key.as_slice(),
        e: EXPONENT,
    }
    .verify(&RSA_PKCS1_2048_8192_SHA256, sums, signature)
    .map_err(|_| anyhow::anyhow!("Invalid release signature"))?;
    let manifest = std::str::from_utf8(sums).context("Invalid signed release manifest")?;
    ensure!(
        manifest
            .lines()
            .next()
            .and_then(|line| line.strip_prefix(HEADER))
            == Some(version),
        "Signed release manifest does not match v{version}"
    );
    parse_checksum(manifest, ASSET_NAME).with_context(|| {
        format!("Signed release manifest must contain exactly one SHA-256 entry for {ASSET_NAME}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_without_an_embedded_key_disable_updates() {
        let configured = env!("VODKA_UPDATE_PUBLIC_KEY");
        if configured.is_empty() {
            assert!(trusted_key().is_err());
        } else {
            assert_eq!(trusted_key().unwrap(), decode_hex(configured).unwrap());
        }
    }

    #[test]
    fn verifies_publisher_bytes_and_rejects_tampering_or_a_different_release() {
        // Generated with the Windows publisher's .NET RSA/SHA-256 implementation.
        let key = decode_hex(concat!(
            "f40373e436f289d419ec640feab90bef8183d27981bc8e440b2342c9f39b0bef815",
            "14de3a7ed6a12df5ff0dfcded945b93e2e14c483afb96d7a5560f067312192b51",
            "3c4c52b51cbf315e5fffdd3f86d637ab2f06bed7a0521b2926583e590d02b27c",
            "a87ae333d72c479a7dab3c797adeae9ec968b4c64cf1ab12cd2b10274f2c82cec",
            "18f82f051372e941032e8db383982a2c63e62d9492d7afd6a0b415c85275a9c860",
            "53a30d5a149b0b4f70a1ed14a02e1d3ac8473412ca161ddc97138bacdcab52cc0",
            "60c41b211015f368bb44046fcfe66b99aeda6c31425f0de135c2c124a7e97c365",
            "ad45ed6020f6e5a7f7e6d2ae0f9a0268147ea260e66f69d36bcbf4d",
        ))
        .unwrap();
        let sig = decode_hex(concat!(
            "b77be91b3782a4efcba8675d331bd9a7152fd379ac8e41de204c99d8f0b31a97b",
            "e52abd7c440a18b68db630b00b23528de135c13a4ecdca5bf46d78605bf3d766",
            "d43a870aaabaf16d821cd06fcf4b4fcd99788c084b2ce087243868fc2bb513b55",
            "b83cfb3e8dff2ca1876fbceecd8eb48f3aadfcb143e218a342d11ea7c0046f297",
            "976e61f08f39f8ed1598d5f8566e431b2820583472c27637d2fb06be995df719",
            "523cfe0ec9aed95c1357af99eb9532d3b342489a720fc47a88ace61b6d1577cc",
            "fed9e362a3f8d4503797d3fd8a4731412889cfa95e4f6ed011844e4cdc7d00f20",
            "d925cddc1f54758083fede030fd340a0976df1fd47ff072ad2422a87de80",
        ))
        .unwrap();
        let hash = "a".repeat(64);
        let manifest = format!("# VODKA update manifest v1: v1.2.3\r\n{hash}  vodka-win64.zip\r\n");
        assert_eq!(
            verify(&key, manifest.as_bytes(), &sig, "1.2.3").unwrap(),
            hash
        );
        assert!(verify(&key, manifest.as_bytes(), &sig, "1.2.4").is_err());
        assert!(verify(&key, manifest.as_bytes(), &[], "1.2.3").is_err());
        assert!(verify(&key, manifest.replace('a', "b").as_bytes(), &sig, "1.2.3").is_err());
        let mut other_key = key;
        other_key[10] ^= 1;
        assert!(verify(&other_key, manifest.as_bytes(), &sig, "1.2.3").is_err());
    }
}
