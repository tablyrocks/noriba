use super::*;

#[test]
fn parse_accepts_http_and_https_and_normalizes() {
    assert_eq!(
        WebUrl::parse("HTTPS://Example.COM./a").unwrap().as_str(),
        "https://example.com/a"
    );
    assert_eq!(
        WebUrl::parse("http://0x7f.1:3000/").unwrap().host(),
        "127.0.0.1"
    );
    assert_eq!(
        WebUrl::parse("http://localhost:3000").unwrap().as_str(),
        "http://localhost:3000/"
    );
    assert_eq!(
        WebUrl::parse("https://bücher.example/").unwrap().host(),
        "xn--bcher-kva.example"
    );
    assert_eq!(
        WebUrl::parse("http://[::1]:8080/x").unwrap().host(),
        "[::1]"
    );
}

#[test]
fn parse_refuses_everything_spec_section_4_lists() {
    use WebUrlError::*;
    let long = format!("https://a.example/{}", "a".repeat(2048));
    for (bad, why) in [
        ("", Empty),
        ("file:///etc/passwd", NotHttp),
        ("javascript:alert(1)", NotHttp),
        ("ftp://a.example/", NotHttp),
        ("about:blank", NotHttp),
        ("data:text/html,x", NotHttp),
        ("https://user:pw@a.example/", UserInfo),
        ("https://@a.example/", UserInfo),
        ("https://a.example/\u{202E}gpj.exe", HiddenCharacter),
        ("https://a\u{200B}.example/", HiddenCharacter),
        ("https://a.example/\u{7}", HiddenCharacter),
        (long.as_str(), TooLong),
        ("https://", Invalid),
    ] {
        assert_eq!(WebUrl::parse(bad), Err(why), "{bad:?}");
    }
}

#[test]
fn persisted_and_redacted_drop_query_and_fragment() {
    let u = WebUrl::parse(
        "https://docs.google.com:8443/d/abc/edit?usp=sharing&token=s3cret#heading=h.1",
    )
    .unwrap();
    assert_eq!(u.persisted(), "https://docs.google.com:8443/d/abc/edit");
    assert_eq!(u.redacted(), "https://docs.google.com");
    let dbg = format!("{u:?}");
    assert!(!dbg.contains("s3cret") && !dbg.contains("heading"), "{dbg}");
}

#[test]
fn display_never_elides_the_registrable_domain() {
    let d = WebUrl::parse("https://accounts.google.com.verify-session.example.net/verify/x?q=1")
        .unwrap()
        .display();
    assert_eq!(
        (d.subdomain.as_str(), d.registrable.as_str()),
        ("accounts.google.com.verify-session.", "example.net")
    );
    assert_eq!(d.rest, "/verify/x?q=1");
    for (url, whole) in [
        ("https://x.github.io/", "x.github.io"),
        ("http://192.168.0.5:8080/", "192.168.0.5"),
        ("http://localhost:3000/", "localhost"),
        ("http://devbox/", "devbox"),
        ("http://[::1]/", "[::1]"),
        ("https://github.io/", "github.io"),
    ] {
        let d = WebUrl::parse(url).unwrap().display();
        assert_eq!(
            (d.subdomain.as_str(), d.registrable.as_str()),
            ("", whole),
            "{url}"
        );
    }
}

#[test]
fn display_shows_idn_hosts_as_punycode() {
    let d = WebUrl::parse("https://аpple.com/").unwrap().display(); // Cyrillic a
    assert_eq!(d.registrable, "xn--pple-43d.com");
}

#[test]
fn clean_title_strips_controls_and_caps_length() {
    assert_eq!(clean_title("a\nb\t\u{202E}c\u{0}  d "), "a b c d");
    assert_eq!(
        clean_title(&"x".repeat(10_000)).chars().count(),
        MAX_TITLE_CHARS
    );
}
