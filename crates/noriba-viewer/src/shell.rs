//! The page shell (spec §2, §7.1): embedded files served from memory by the
//! platform's resource handler, with a CSP that allows nothing but the
//! shell's own origin and `data:` images.

pub const WINDOWS_ORIGIN: &str = "https://noriba.viewer/";
pub const MACOS_ORIGIN: &str = "noriba-viewer://app/";

const INDEX: &str = include_str!("../assets/index.html");
const CSS: &[u8] = include_bytes!("../assets/viewer.css");
const JS: &[u8] = include_bytes!("../assets/viewer.js");
const HLJS: &[u8] = include_bytes!("../assets/highlight.min.js");

pub fn csp(origin: &str) -> String {
    format!(
        "default-src 'none'; script-src {origin}; style-src {origin} 'unsafe-inline'; img-src {origin} data:"
    )
}

pub fn shell_asset(path: &str, origin: &str) -> Option<(Vec<u8>, &'static str)> {
    match path {
        "index.html" => Some((
            INDEX.replace("{{CSP}}", &csp(origin)).into_bytes(),
            "text/html; charset=utf-8",
        )),
        "viewer.css" => Some((CSS.to_vec(), "text/css; charset=utf-8")),
        "viewer.js" => Some((JS.to_vec(), "text/javascript; charset=utf-8")),
        "highlight.min.js" => Some((HLJS.to_vec(), "text/javascript; charset=utf-8")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_carries_a_csp_for_the_origin() {
        let (bytes, mime) = shell_asset("index.html", WINDOWS_ORIGIN).unwrap();
        let html = String::from_utf8(bytes).unwrap();
        assert_eq!(mime, "text/html; charset=utf-8");
        assert!(html.contains("default-src 'none'"), "{html}");
        assert!(html.contains("script-src https://noriba.viewer/"), "{html}");
        assert!(
            html.contains("img-src https://noriba.viewer/ data:"),
            "{html}"
        );
        assert!(!html.contains("{{CSP}}"));
    }

    #[test]
    fn csp_allows_no_network_connections() {
        let c = csp(MACOS_ORIGIN);
        assert!(!c.contains("connect-src"), "{c}");
        assert!(
            c.contains("style-src noriba-viewer://app/ 'unsafe-inline'"),
            "{c}"
        );
    }

    #[test]
    fn known_assets_are_served_and_others_are_not() {
        assert_eq!(
            shell_asset("viewer.js", WINDOWS_ORIGIN).unwrap().1,
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            shell_asset("viewer.css", WINDOWS_ORIGIN).unwrap().1,
            "text/css; charset=utf-8"
        );
        assert!(shell_asset("highlight.min.js", WINDOWS_ORIGIN).is_some());
        assert!(shell_asset("../Cargo.toml", WINDOWS_ORIGIN).is_none());
        assert!(shell_asset("LICENSE-highlightjs", WINDOWS_ORIGIN).is_none());
    }
}
