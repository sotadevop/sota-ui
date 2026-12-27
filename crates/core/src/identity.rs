//! Which app a window belongs to, and whether that is the app behind an icon on the bar.

/// Windows knows apps by an "app user model id" (AUMID) or, for most desktop programs, just by
/// the path of their exe. Both are stored in lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Identity {
    pub aumid: Option<String>,
    pub exe: Option<String>,
}

impl Identity {
    pub fn new(aumid: Option<&str>, exe: Option<&str>) -> Self {
        let clean = |s: Option<&str>| s.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
        Self { aumid: clean(aumid), exe: clean(exe) }
    }

    /// The id decides when both sides have one: web apps installed from a browser share the
    /// browser's exe but have an id of their own. Otherwise the exe decides.
    pub fn matches(&self, other: &Self) -> bool {
        match (&self.aumid, &other.aumid) {
            (Some(a), Some(b)) => a == b,
            _ => self.exe.is_some() && self.exe == other.exe,
        }
    }
}

/// Store apps have ids like `Family_abc123!App`; those can be started through the apps folder.
pub fn is_packaged(aumid: &str) -> bool {
    aumid.contains('!')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching() {
        let chrome = Identity::new(Some("Chrome"), Some("C:\\Chrome.exe"));
        let window = Identity::new(None, Some("c:\\chrome.EXE"));
        let web_app = Identity::new(Some("Chrome._crx_x"), Some("C:\\chrome.exe"));
        assert!(chrome.matches(&window));
        assert!(!chrome.matches(&web_app));
        assert!(!Identity::default().matches(&Identity::default()));
        assert!(!Identity::new(Some(" "), None).matches(&Identity::new(Some(""), None)));
    }

    #[test]
    fn packaged() {
        assert!(is_packaged("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"));
        assert!(!is_packaged("Chrome"));
    }
}
