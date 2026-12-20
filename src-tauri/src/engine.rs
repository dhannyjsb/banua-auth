use data_encoding::{BASE32, BASE32_NOPAD};
use hmac::{Hmac, Mac};
use zeroize::Zeroizing;

#[derive(Clone, Copy)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}
#[derive(Clone, Copy)]
pub enum Digits {
    Six,
    Eight,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Invalid Base32 key")]
    Key,
    #[error("Period must be positive")]
    Period,
}

pub struct Totp {
    key: Zeroizing<Vec<u8>>,
    algorithm: Algorithm,
    digits: Digits,
    period: u32,
}

pub struct Token {
    pub code: String,
    pub remaining: u32,
    pub period: u32,
}

impl Totp {
    pub fn new(
        encoded: &str,
        algorithm: Algorithm,
        digits: Digits,
        period: Option<u32>,
    ) -> Result<Self, Error> {
        let period = period.unwrap_or(30);
        if period == 0 {
            return Err(Error::Period);
        }
        if encoded.is_empty() || encoded.len() > 4096 {
            return Err(Error::Key);
        }
        let upper = Zeroizing::new(encoded.to_ascii_uppercase());
        let encoding = if upper.ends_with('=') {
            &BASE32
        } else {
            &BASE32_NOPAD
        };
        let key = Zeroizing::new(encoding.decode(upper.as_bytes()).map_err(|_| Error::Key)?);
        if key.is_empty() {
            return Err(Error::Key);
        }
        Ok(Self {
            key,
            algorithm,
            digits,
            period,
        })
    }

    pub fn at(&self, unix_seconds: u64) -> Token {
        let period = u64::from(self.period);
        Token {
            code: self.hotp(unix_seconds / period),
            remaining: self.period - (unix_seconds % period) as u32,
            period: self.period,
        }
    }

    pub(crate) fn hotp(&self, counter: u64) -> String {
        macro_rules! sign {
            ($digest:ty) => {{
                let mut mac = Hmac::<$digest>::new_from_slice(&self.key)
                    .expect("HMAC accepts any key length");
                mac.update(&counter.to_be_bytes());
                Zeroizing::new(mac.finalize().into_bytes().to_vec())
            }};
        }
        let digest = match self.algorithm {
            Algorithm::Sha1 => sign!(sha1::Sha1),
            Algorithm::Sha256 => sign!(sha2::Sha256),
            Algorithm::Sha512 => sign!(sha2::Sha512),
        };
        let offset = usize::from(digest[digest.len() - 1] & 15);
        let value = u32::from_be_bytes(
            digest[offset..offset + 4]
                .try_into()
                .expect("four digest bytes"),
        ) & 0x7fff_ffff;
        match self.digits {
            Digits::Six => format!("{:06}", value % 1_000_000),
            Digits::Eight => format!("{:08}", value % 100_000_000),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Algorithm::*;

    fn sample(algorithm: Algorithm, len: usize, digits: Digits) -> Totp {
        let key = "1234567890".repeat(7);
        Totp::new(
            &BASE32_NOPAD.encode(&key.as_bytes()[..len]),
            algorithm,
            digits,
            None,
        )
        .unwrap()
    }

    #[test]
    fn rfc6238_appendix_b() {
        let times = [
            59,
            1111111109,
            1111111111,
            1234567890,
            2000000000,
            20000000000,
        ];
        for (algo, len, codes) in [
            (
                Sha1,
                20,
                [
                    "94287082", "07081804", "14050471", "89005924", "69279037", "65353130",
                ],
            ),
            (
                Sha256,
                32,
                [
                    "46119246", "68084774", "67062674", "91819424", "90698825", "77737706",
                ],
            ),
            (
                Sha512,
                64,
                [
                    "90693936", "25091201", "99943326", "93441116", "38618901", "47863826",
                ],
            ),
        ] {
            let otp = sample(algo, len, Digits::Eight);
            for (time, code) in times.into_iter().zip(codes) {
                assert_eq!(otp.at(time).code, code);
            }
        }
    }
    #[test]
    fn rfc4226_appendix_d() {
        let otp = sample(Sha1, 20, Digits::Six);
        for (i, code) in [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(otp.hotp(i as u64), *code);
        }
    }
    #[test]
    fn base32_and_period() {
        let make = |s: &str, p| Totp::new(s, Sha1, Digits::Six, Some(p));
        for bad in ["", "A", "AB", "AA=", "========", "M0", "M Y", "MY!"] {
            assert!(make(bad, 30).is_err());
        }
        assert!(make("MY", 0).is_err());
        let otp = make("my======", 45).unwrap();
        assert_eq!(otp.at(44).remaining, 1);
        assert_eq!(otp.at(45).remaining, 45);
        assert_eq!(otp.at(45).code, make("MY", 45).unwrap().hotp(1));
    }
}
