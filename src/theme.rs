/// The colours of the page, as GitHub shows it (dark).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Theme {
    pub background: String,
    pub text: &'static str,
    pub muted: &'static str,
    pub link: &'static str,
    pub border: &'static str,
    pub code_background: &'static str,
    pub rule: &'static str,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: "#0d1117".into(),
            text: "#f0f6fc",
            muted: "#9198a1",
            link: "#4493f8",
            border: "#3d444d",
            code_background: "#151b23",
            rule: "#3d444d",
        }
    }
}
