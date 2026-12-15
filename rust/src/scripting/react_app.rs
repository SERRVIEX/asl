/// A UI's start, as a React app's: its `App.asl` declares `function App(): Tag` (with whatever its top runs
/// first, as a module's top does when it is imported), and the host mounts `<App />` itself, as
/// `root.render(<App />)` does: on the screen layer, a screen of its own named by its file.
pub struct ReactApp;

impl ReactApp {
    /// The name of a UI's start file.
    pub const FILE_NAME: &'static str = "App.asl";

    /// Whether a file is a UI's start.
    pub fn is_app(file_name: &str) -> bool {
        // Path.GetFileName: what follows the last separator (either, as Windows takes both)
        file_name.rsplit(['/', '\\']).next() == Some(ReactApp::FILE_NAME)
    }

    /// The screen an app is mounted as: `"app"`, or with several (an app a folder) `"app:"` and its path.
    pub fn screen_name(file_name: &str) -> String {
        let path = file_name.replace('\\', "/").replace('"', "");
        if path == ReactApp::FILE_NAME {
            "app".to_string()
        } else {
            format!("app:{}", path)
        }
    }

    /// An App.asl's text with its mounting after it (the line numbers of what it says unchanged).
    pub fn with_mount(source: &str, file_name: &str) -> String {
        format!(
            "{}\nReact.Screens.present(\"{}\", <App />, {{ layer: \"screen\", transition: \"none\" }});\n",
            source,
            ReactApp::screen_name(file_name)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::ReactApp;

    #[test]
    fn apps_are_named_by_their_files() {
        assert!(ReactApp::is_app("ui/shop/App.asl"));
        assert!(!ReactApp::is_app("ui/shop/Shop.asl"));
        assert_eq!(ReactApp::screen_name("App.asl"), "app");
        assert_eq!(ReactApp::screen_name("shop\\App.asl"), "app:shop/App.asl");
        assert!(ReactApp::with_mount("x", "App.asl").ends_with("React.Screens.present(\"app\", <App />, { layer: \"screen\", transition: \"none\" });\n"));
    }
}
