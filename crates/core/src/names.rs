//! What people call the programs that Windows knows by their file names.

/// The name of an app in a sentence for the user, who has to know which one is
/// meant before they say yes. Rules never compare this one.
pub(crate) fn of_app<'a>(app: &'a str, window: &'a str) -> &'a str {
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
            assert_eq!(of_app(app, window), name, "{app} {window}");
        }
    }
}
