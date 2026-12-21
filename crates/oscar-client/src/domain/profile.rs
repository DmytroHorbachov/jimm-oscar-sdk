pub use oscar_proto::messages::icq::{
    BasicInfo, MoreInfo, SearchHit, ShortInfo, WhitePagesQuery, WorkInfo,
};

use super::Uin;

/// Every section of a user's profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FullProfile {
    /// Names, e-mail, home address.
    pub basic: BasicInfo,
    /// Age, gender, birthday, homepage, languages.
    pub more: MoreInfo,
    /// Employer and work address.
    pub work: WorkInfo,
    /// "About me".
    pub notes: String,
}

/// How to search the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchQuery {
    /// Exact UIN.
    Uin(Uin),
    /// Exact e-mail.
    Email(String),
    /// Names; empty fields are ignored, at least one must be set.
    Name {
        /// First name.
        first_name: String,
        /// Last name.
        last_name: String,
        /// Nickname.
        nickname: String,
    },
    /// Several criteria at once (names, e-mail, city, keyword, online
    /// only, everyone), as jimmapp searches; at least one must be set.
    WhitePages(WhitePagesQuery),
}
