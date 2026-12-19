//! Checking GitHub Releases for a newer version of OmniGear.
//!
//! Releases are built and uploaded by `.github/workflows/release.yml` with
//! Velopack (see `docs/ARCHITECTURE.md`, "Updates"). The check is blocking
//! network I/O, so call [`check_for_updates`] off the UI thread.

use omnigear_i18n::Strings;
use velopack::sources::GithubSource;
use velopack::{UpdateCheck, UpdateManager};

/// Address of the GitHub repository whose Releases hold the installers and
/// updates.
///
/// The release workflow checks that it matches the repository it runs in.
pub const REPOSITORY_URL: &str = "https://github.com/infy1995/omnigear";

/// Outcome of an update check: the status, or why the check failed.
///
/// The reason is technical text from Velopack or the OS (in English); the
/// sentence around it is translated when it is shown, so a finished check
/// follows a later change of the language.
pub type UpdateResult = Result<UpdateStatus, String>;

/// Outcome of a successful update check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    /// The repository has no releases yet.
    NoReleases,
    /// The running version is the newest one.
    UpToDate,
    /// A newer version can be downloaded.
    Available {
        /// The newer version, e.g. "0.2.0".
        version: String,
    },
}

impl UpdateStatus {
    /// Converts the answer of Velopack into a status.
    #[must_use]
    pub fn from_check(check: &UpdateCheck) -> Self {
        match check {
            UpdateCheck::RemoteIsEmpty => Self::NoReleases,
            UpdateCheck::NoUpdateAvailable => Self::UpToDate,
            UpdateCheck::UpdateAvailable(info) => Self::Available {
                version: info.TargetFullRelease.Version.clone(),
            },
        }
    }

    /// Returns the sentence shown to the user, in the language of `strings`.
    #[must_use]
    pub fn message(&self, strings: &Strings) -> String {
        match self {
            Self::NoReleases => strings.update_no_releases.to_owned(),
            Self::UpToDate => strings.update_up_to_date.to_owned(),
            Self::Available { version } => (strings.update_available)(version),
        }
    }
}

/// Asks GitHub Releases whether a newer version of OmniGear exists.
///
/// Blocks until GitHub answers.
///
/// # Errors
///
/// Returns a [`velopack::Error`] if the app was not installed with the
/// Velopack installer (e.g. a build started with `cargo run`), or if the
/// releases cannot be downloaded or read.
pub fn check_for_updates() -> Result<UpdateStatus, velopack::Error> {
    let source = GithubSource::new(REPOSITORY_URL, None, false);
    let manager = UpdateManager::new(source, None, None)?;
    let check = manager.check_for_updates()?;
    Ok(UpdateStatus::from_check(&check))
}

/// Returns the sentence shown to the user for `result`, in the language of
/// `strings`.
#[must_use]
pub fn status_text(result: &UpdateResult, strings: &Strings) -> String {
    match result {
        Ok(status) => status.message(strings),
        Err(reason) => (strings.update_failed)(reason),
    }
}

#[cfg(test)]
mod tests {
    use omnigear_i18n::Language;

    use super::*;

    #[test]
    fn update_status_from_empty_remote_is_no_releases() {
        let status = UpdateStatus::from_check(&UpdateCheck::RemoteIsEmpty);

        assert_eq!(status, UpdateStatus::NoReleases);
    }

    #[test]
    fn update_status_from_no_update_is_up_to_date() {
        let status = UpdateStatus::from_check(&UpdateCheck::NoUpdateAvailable);

        assert_eq!(status, UpdateStatus::UpToDate);
    }

    #[test]
    fn update_status_available_message_names_version() {
        let status = UpdateStatus::Available {
            version: "0.2.0".to_owned(),
        };

        let message = status.message(Language::English.strings());

        assert_eq!(message, "OmniGear 0.2.0 is available.");
    }

    #[test]
    fn status_text_with_error_explains_failure() {
        let error = velopack::Error::NotInstalled("no manifest".to_owned());
        let result = Err(error.to_string());

        let text = status_text(&result, Language::English.strings());

        assert!(
            text.starts_with("Could not check for updates: "),
            "text: {text}"
        );
        assert!(text.contains("no manifest"), "text: {text}");
    }

    #[test]
    fn status_text_follows_language() {
        let result = Ok(UpdateStatus::UpToDate);

        let text = status_text(&result, Language::Polish.strings());

        assert_eq!(text, Language::Polish.strings().update_up_to_date);
    }

    #[test]
    fn repository_url_points_to_github() {
        assert!(REPOSITORY_URL.starts_with("https://github.com/"));
    }
}
