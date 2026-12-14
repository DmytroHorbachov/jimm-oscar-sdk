use core::fmt;
use core::str::FromStr;

/// An ICQ number. Always non-zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uin(u32);

impl Uin {
    /// Creates a UIN; `None` for 0.
    pub const fn new(value: u32) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
    }

    /// The number.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Uin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Error returned when text is not a valid UIN.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a valid UIN")]
pub struct InvalidUin(pub String);

impl FromStr for Uin {
    type Err = InvalidUin;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        trimmed
            .parse::<u32>()
            .ok()
            .and_then(Self::new)
            .ok_or_else(|| InvalidUin(s.to_owned()))
    }
}

impl TryFrom<u32> for Uin {
    type Error = InvalidUin;

    fn try_from(v: u32) -> Result<Self, Self::Error> {
        Self::new(v).ok_or_else(|| InvalidUin(v.to_string()))
    }
}

impl From<Uin> for u32 {
    fn from(uin: Uin) -> Self {
        uin.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbers_only() {
        assert_eq!("123456".parse::<Uin>().unwrap().get(), 123_456);
        assert!("0".parse::<Uin>().is_err());
        assert!("abc".parse::<Uin>().is_err());
    }
}
