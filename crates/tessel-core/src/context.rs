use crate::config::ContextRule;

/// Profile for the foreground exe: case-insensitive match on `app`, first rule wins.
pub fn match_context<'a>(rules: &'a [ContextRule], exe: &str) -> Option<&'a str> {
    rules.iter().find(|r| r.app.eq_ignore_ascii_case(exe)).map(|r| r.profile.as_str())
}
