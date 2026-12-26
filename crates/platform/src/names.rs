//! What people call the programs that Windows knows by their file names.

/// The name of an app in a sentence for the user, who has to know which one is
/// meant before they say yes. Rules never compare this one.
#[must_use]
pub fn app_in_words<'a>(app: &'a str, window: &'a str) -> &'a str {
    match app.to_lowercase().as_str() {
        // The host of Windows' own modern apps. Their windows have their names.
        "applicationframehost" if !window.is_empty() => window,
        // It draws the taskbar and the desktop as well.
        "explorer" => match window {
            "Program Manager" => "the desktop",
            "" | "Taskbar" => "the taskbar",
            _ => "File Explorer",
        },
        "searchhost" | "searchapp" | "searchui" | "startmenuexperiencehost" => "the Start menu",
        "calculatorapp" => "Calculator",
        "chrome" => "Chrome",
        "cmd" => "Command Prompt",
        "code" => "Visual Studio Code",
        "excel" => "Excel",
        "firefox" => "Firefox",
        "msedge" => "Edge",
        "mspaint" => "Paint",
        "ms-teams" | "msteams" => "Teams",
        "olk" | "outlook" => "Outlook",
        "powerpnt" => "PowerPoint",
        "sechealthui" => "Windows Security",
        "systemsettings" => "Settings",
        "taskmgr" => "Task Manager",
        "time" => "Clock",
        "windowscamera" => "Camera",
        "windowsterminal" => "Terminal",
        "winstore.app" => "Microsoft Store",
        "winword" => "Word",
        _ => app,
    }
}

/// What people call an app that the system knows by this name, whatever window it
/// has open. Two programs with one name, such as the old and the new Outlook, are
/// one app to them.
#[must_use]
pub fn app_name(app: &str) -> &str {
    match app_in_words(app, "x") {
        "x" => app,
        name => name,
    }
}

/// The name that Windows has for an app, by the one that a person has typed. On a
/// Mac they are the same.
#[must_use]
pub fn app_known_as(name: &str) -> Option<&'static str> {
    const PROGRAMS: &[&str] = &[
        "CalculatorApp",
        "chrome",
        "cmd",
        "Code",
        "EXCEL",
        "explorer",
        "firefox",
        "msedge",
        "mspaint",
        "ms-teams",
        "olk",
        "POWERPNT",
        "SystemSettings",
        "Taskmgr",
        "WindowsCamera",
        "WindowsTerminal",
        "WINWORD",
    ];
    let name = name.trim().to_lowercase();
    let known = ["microsoft ", "google ", "mozilla ", "windows "]
        .iter()
        .find_map(|maker| name.strip_prefix(maker))
        .unwrap_or(&name);
    let is_it = |app: &&&str| app_name(app).to_lowercase() == known;
    PROGRAMS
        .iter()
        .find(is_it)
        .copied()
        .filter(|_| cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_have_the_names_that_people_know() {
        for (app, window, name) in [
            ("WINWORD", "Report - Word", "Word"),
            ("ApplicationFrameHost", "Calculator", "Calculator"),
            ("ApplicationFrameHost", "", "ApplicationFrameHost"),
            ("explorer", "Documents - File Explorer", "File Explorer"),
            ("explorer", "Program Manager", "the desktop"),
            ("SearchHost", "Search", "the Start menu"),
            // A Mac knows them by these already.
            ("TextEdit", "Shopping", "TextEdit"),
            ("", "", ""),
        ] {
            assert_eq!(app_in_words(app, window), name, "{app} {window}");
        }
    }

    #[test]
    fn an_app_is_found_by_what_people_call_it() {
        assert_eq!(app_name("WINWORD"), "Word");
        assert_eq!(app_name("explorer"), "File Explorer");
        assert_eq!(app_name("olk"), app_name("OUTLOOK"));
        assert_eq!(app_name("ApplicationFrameHost"), "ApplicationFrameHost");
        for (typed, app) in [
            ("Microsoft Edge", "msedge"),
            ("edge", "msedge"),
            (" Google Chrome ", "chrome"),
            ("word", "WINWORD"),
        ] {
            let known = cfg!(windows).then_some(app);
            assert_eq!(app_known_as(typed), known, "{typed}");
        }
        assert_eq!(app_known_as("WhatsApp"), None);
    }
}
