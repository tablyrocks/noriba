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

#[test]
fn parse_refuses_userinfo_in_every_whatwg_authority_form() {
    for bad in [
        "https:@a.example/",
        r"https:\\@a.example/",
        r"https:/\@a.example/",
    ] {
        assert_eq!(WebUrl::parse(bad), Err(WebUrlError::UserInfo), "{bad:?}");
    }
    for ok in ["https://a.example?q=a@b", "https://a.example/#a@b"] {
        assert!(WebUrl::parse(ok).is_ok(), "{ok:?}");
    }
}

#[test]
fn parse_refuses_a_host_made_only_of_dots() {
    assert_eq!(WebUrl::parse("http://./"), Err(WebUrlError::Invalid));
}

#[test]
fn parse_trims_c0_controls_and_space_like_the_parser() {
    assert_eq!(
        WebUrl::parse("  https://a.example/  ").unwrap().as_str(),
        "https://a.example/"
    );
    assert_eq!(
        WebUrl::parse(" https:@a.example/ "),
        Err(WebUrlError::UserInfo)
    );
}

#[test]
fn max_url_chars_boundary() {
    let prefix = "https://a.example/";
    let exact = format!("{prefix}{}", "a".repeat(MAX_URL_CHARS - prefix.len()));
    assert_eq!(exact.chars().count(), MAX_URL_CHARS);
    assert!(WebUrl::parse(&exact).is_ok());
    assert_eq!(
        WebUrl::parse(&format!("{exact}a")),
        Err(WebUrlError::TooLong)
    );
}

#[test]
fn origin_drops_an_explicit_default_port() {
    assert_eq!(
        WebUrl::parse("https://a.example:443/").unwrap().origin(),
        "https://a.example"
    );
    assert_eq!(
        WebUrl::parse("http://a.example:80/").unwrap().origin(),
        "http://a.example"
    );
    assert_eq!(
        WebUrl::parse("https://a.example:8443/").unwrap().origin(),
        "https://a.example:8443"
    );
}

#[test]
fn debug_marks_empty_query_and_fragment_without_printing_them() {
    let dbg = format!("{:?}", WebUrl::parse("https://a.example/?#").unwrap());
    assert!(dbg.contains("?…#…"), "{dbg}");
    assert!(!dbg.contains("?#"), "{dbg}");
}

#[test]
fn hidden_format_characters_are_refused_and_stripped() {
    for c in [
        '\u{061C}',
        '\u{E0041}',
        '\u{E0000}',
        '\u{E007F}',
        '\u{180E}',
        '\u{FFF9}',
        '\u{FFFB}',
    ] {
        assert_eq!(clean_title(&format!("a{c}b")), "ab", "{c:?}");
        assert_eq!(
            WebUrl::parse(&format!("https://a.example/{c}")),
            Err(WebUrlError::HiddenCharacter),
            "{c:?}"
        );
    }
}

#[test]
fn has_idn_host_detects_any_xn_label() {
    for idn in [
        "https://аpple.com/",
        "https://bücher.example/",
        "https://xn--bcher-kva.example.com/",
        "https://sub.xn--bcher-kva.example/",
        "https://XN--BCHER-KVA.example/",
    ] {
        assert!(WebUrl::parse(idn).unwrap().has_idn_host(), "{idn}");
    }
    for plain in [
        "https://example.com/xn--path",
        "https://a.example/?q=xn--x",
        "http://127.0.0.1:8080/",
        "http://localhost:3000/",
        "http://[::1]/",
        "https://my-xn--host.example/",
    ] {
        assert!(!WebUrl::parse(plain).unwrap().has_idn_host(), "{plain}");
    }
}

#[test]
fn parse_reporting_strips_userinfo_and_has_no_length_cap() {
    let u = WebUrl::parse_reporting("https://docs.google.com@evil.example/login").unwrap();
    assert_eq!(u.host(), "evil.example");
    assert_eq!(u.as_str(), "https://evil.example/login");
    let long = format!("https://evil.example/{}", "x".repeat(3000));
    assert_eq!(WebUrl::parse(&long), Err(WebUrlError::TooLong));
    assert_eq!(
        WebUrl::parse_reporting(&long).unwrap().host(),
        "evil.example"
    );
    assert_eq!(
        WebUrl::parse_reporting("about:blank"),
        Err(WebUrlError::NotHttp)
    );
    assert_eq!(
        WebUrl::parse_reporting("javascript:alert(1)"),
        Err(WebUrlError::NotHttp)
    );
    assert_eq!(WebUrl::parse_reporting(""), Err(WebUrlError::Empty));
}

#[test]
fn parse_serialized_accepts_what_parse_serialized_even_past_the_cap() {
    let typed = format!("https://a.example/{}", "あ".repeat(2000));
    let first = WebUrl::parse(&typed).unwrap();
    assert!(first.as_str().chars().count() > MAX_URL_CHARS);
    assert_eq!(WebUrl::parse(first.as_str()), Err(WebUrlError::TooLong));
    let again = WebUrl::parse_serialized(first.as_str()).unwrap();
    assert_eq!(again, first);
    // Everything else is still refused.
    assert_eq!(
        WebUrl::parse_serialized("https://x@evil.example/"),
        Err(WebUrlError::UserInfo)
    );
    assert_eq!(
        WebUrl::parse_serialized("https://a.example/\u{202E}"),
        Err(WebUrlError::HiddenCharacter)
    );
}

#[test]
fn registrable_domain_and_clean_host() {
    assert_eq!(registrable_domain("a.b.example.co.uk"), "example.co.uk");
    assert_eq!(registrable_domain("foo.blogspot.com"), "foo.blogspot.com");
    assert_eq!(registrable_domain("127.0.0.1"), "127.0.0.1");
    assert_eq!(registrable_domain("localhost"), "localhost");
    assert_eq!(registrable_domain(""), "");
    let long = format!("accounts.google.com.{}.evil.example", "a".repeat(180));
    assert_eq!(clean_host(&long), long, "no length cap");
    assert_eq!(clean_host("a\u{202E}b .c"), "ab.c");
}

#[test]
fn clean_file_name_keeps_head_and_the_extension_of_a_long_name() {
    let long = format!("{}.exe", "a".repeat(300));
    let c = clean_file_name(&long);
    assert!(c.chars().count() <= MAX_TITLE_CHARS);
    assert!(c.ends_with(".exe") && c.contains('…') && c.starts_with("aaaa"));
    assert_eq!(clean_file_name("a\u{202E}b.txt"), "ab.txt");
    assert_eq!(clean_file_name("short.pdf"), "short.pdf");
}
