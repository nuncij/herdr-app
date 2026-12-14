//! Which herdr-core session this app talks to. `hc` reads `HC_SESSION`, so the
//! choice goes into this process's environment once at start: the core
//! connection, mods' `hc` calls, WSL (wsl.rs forwards it) and an app restarted
//! as a child of this one inherit it, so a restart keeps the window's session.
//! One window per home still holds: a session gets its own home.

use std::sync::OnceLock;

static NAME: OnceLock<Option<String>> = OnceLock::new();

/// Takes `--session <name>` off the arguments, leaving a bare launch. The other
/// commands talk to the window of a home, whatever its session.
pub fn take_flag(args: &mut Vec<String>) -> Result<Option<String>, String> {
    if args.get(1).is_none_or(|arg| arg != "--session") {
        return Ok(None);
    }
    let name = args.get(2).map(|name| name.trim().to_owned()).filter(|name| !name.is_empty() && !name.starts_with('-'));
    let name = name.ok_or("--session needs a name")?;
    if args.len() > 3 {
        return Err("--session only opens the window; nothing follows its name".into());
    }
    args.truncate(1);
    Ok(Some(name))
}

/// The flag wins, then `HC_SESSION`, then settings.json's `session`.
fn choose(flag: Option<String>, env: Option<String>, setting: impl FnOnce() -> Option<String>) -> Option<String> {
    let named = |name: Option<String>| name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
    flag.or_else(|| named(env)).or_else(|| named(setting()))
}

/// Settles the session for this process. Call once at start, before any thread reads the environment.
pub fn init(flag: Option<String>) {
    let env = std::env::var("HC_SESSION").ok();
    let name = choose(flag, env.clone(), crate::settings::session_setting);
    if let Some(name) = &name
        && env.as_deref().map(str::trim) != Some(name.as_str())
    {
        // SAFETY: set once at start, before other threads read the environment.
        unsafe { std::env::set_var("HC_SESSION", name) };
    }
    let _ = NAME.set(name);
}

/// The session that was named, or None when none was (the core's default one).
pub fn name() -> Option<&'static str> {
    NAME.get().and_then(|name| name.as_deref())
}

/// The window's own title: a named session shows in it, so windows on different sessions can be told apart.
pub fn window_title() -> String {
    title_for(name())
}

fn title_for(session: Option<&str>) -> String {
    match session {
        Some(session) => format!("Herdr ({session})"),
        None => "Herdr".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn a_leading_session_flag_is_taken_off_the_arguments() {
        let mut bare = args(&["herdr-app", "--session", " work "]);
        assert_eq!(take_flag(&mut bare), Ok(Some("work".into())));
        assert_eq!(bare, args(&["herdr-app"]));

        let mut other = args(&["herdr-app", "status"]);
        assert_eq!(take_flag(&mut other), Ok(None));
        assert_eq!(other, args(&["herdr-app", "status"]));

        for wrong in [&["herdr-app", "--session"][..], &["herdr-app", "--session", ""], &["herdr-app", "--session", "--help"], &["herdr-app", "--session", "work", "status"]] {
            assert!(take_flag(&mut args(wrong)).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_flag_wins_over_the_environment_and_the_environment_over_settings() {
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(choose(some("flag"), some("env"), || some("setting")), some("flag"));
        assert_eq!(choose(None, some(" env "), || some("setting")), some("env"));
        assert_eq!(choose(None, some(" "), || some(" setting ")), some("setting"));
        assert_eq!(choose(None, None, || some("")), None);
    }

    /// In a child process: `init` changes the environment for good.
    #[test]
    fn a_chosen_session_reaches_the_programs_the_app_starts() {
        const CHILD: &str = "HERDR_TEST_SESSION_INIT";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "session::tests::a_chosen_session_reaches_the_programs_the_app_starts", "--nocapture"])
                .env(CHILD, "1").env("HC_SESSION", "inherited").output().unwrap();
            assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            return;
        }
        init(Some("work".into()));
        assert_eq!((name(), window_title().as_str()), (Some("work"), "Herdr (work)"));
        let (shell, echo) = if cfg!(windows) { ("cmd", ["/c", "echo %HC_SESSION%"]) } else { ("sh", ["-c", "echo \"$HC_SESSION\""]) };
        let output = crate::spawn::command(shell).args(echo).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "work");
    }

    #[test]
    fn only_a_named_session_shows_in_the_window_title() {
        assert_eq!(title_for(None), "Herdr");
        assert_eq!(title_for(Some("work")), "Herdr (work)");
    }
}
