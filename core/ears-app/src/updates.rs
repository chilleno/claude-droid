//! Whether a newer version is out.


// ---- updates ----

/// What the update feed said.
#[derive(uniffi::Enum)]
pub enum UpdateVerdict {
    /// Nothing newer than what runs.
    Current,
    Newer { version: String, url: String, notes: String },
    /// What came back is not a feed.
    Unreadable,
}

/// Where the update feed is fetched from: the `update_feed` setting, else the address built
/// into the app. Empty: nowhere to ask.
#[uniffi::export]
pub fn update_feed_address(setting: Option<String>, built_in: String) -> String {
    update_check::feed_address(setting.as_deref(), &built_in)
}

/// Is it time for an automatic check? `automatic` and `last` are the `updates` and
/// `update_last` settings, `now` seconds since 1970.
#[uniffi::export]
pub fn update_due(automatic: Option<String>, feed: String, last: Option<String>, now: f64) -> bool {
    update_check::due(automatic.as_deref(), &feed, last.as_deref(), now)
}

/// What a fetched feed means for the version that runs.
#[uniffi::export]
pub fn update_judge(current: String, feed: String) -> UpdateVerdict {
    match update_check::judge(&current, &feed) {
        update_check::Verdict::Current => UpdateVerdict::Current,
        update_check::Verdict::Unreadable => UpdateVerdict::Unreadable,
        update_check::Verdict::Newer(o) => UpdateVerdict::Newer { version: o.version, url: o.url, notes: o.notes },
    }
}
