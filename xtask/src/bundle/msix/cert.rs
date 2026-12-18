//! Signing certificate for the MSIX package (#399).
//!
//! The certificate lives in `CurrentUser\My` (NonExportable, code-signing EKU
//! only); only its public `.cer` is ever exported. xtask never writes to
//! `LocalMachine`: it only prints the administrator command that trusts the
//! `.cer` there.

use std::path::Path;
#[cfg(any(windows, test))]
use std::time::Duration;

#[cfg(any(windows, test))]
use crate::exec::Cmd;
#[cfg(windows)]
use crate::exec::run;

/// Environment variable naming the certificate thumbprint to sign with.
pub const CERT_ENV: &str = "NORIBA_MSIX_CERT";
/// Friendly name of the certificate this tool creates and later finds again.
pub const FRIENDLY_NAME: &str = "noriba MSIX signing";
/// Subject of the certificate; it must equal the manifest Publisher.
pub const SUBJECT: &str = "CN=noriba self-signed";

/// OID of the code-signing extended key usage.
#[cfg(any(windows, test))]
const CODE_SIGNING_EKU: &str = "1.3.6.1.5.5.7.3.3";

/// Where the signing certificate comes from.
#[derive(Debug, PartialEq, Eq)]
pub enum CertSource {
    Thumbprint(String),
    FriendlyName,
    Create,
}

/// A certificate in `CurrentUser\My`, as reported by PowerShell.
#[derive(Debug, serde::Deserialize, PartialEq, Eq)]
pub struct Cert {
    pub thumbprint: String,
    pub subject: String,
}

fn non_blank(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|s| !s.is_empty())
}

/// Choose the source: the `--sign` flag, then the environment variable, then
/// an existing certificate with the friendly name, else create one. Blank
/// values count as absent.
pub fn cert_source(flag: Option<&str>, env: Option<&str>, found_by_name: bool) -> CertSource {
    if let Some(tp) = non_blank(flag).or_else(|| non_blank(env)) {
        return CertSource::Thumbprint(tp.to_string());
    }
    if found_by_name {
        CertSource::FriendlyName
    } else {
        CertSource::Create
    }
}

/// Trim and upper-case a thumbprint and accept it only when it is 40 hex
/// digits (a SHA-1 thumbprint), so it can go into a PowerShell `-Command` text
/// without any injection.
pub fn normalize_thumbprint(raw: &str) -> Result<String, String> {
    let tp = raw.trim().to_ascii_uppercase();
    if tp.len() != 40 || !tp.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "not a certificate thumbprint (40 hex digits, SHA-1): {raw:?}"
        ));
    }
    Ok(tp)
}

fn last_json_line(text: &str) -> Option<&str> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with('{'))
}

/// Read the certificate from the last output line that starts with `{`
/// (PowerShell may print warnings before it).
pub fn parse_cert_json(text: &str) -> Result<Cert, String> {
    let line = last_json_line(text)
        .ok_or_else(|| format!("no certificate JSON in the output: {}", text.trim()))?;
    serde_json::from_str(line).map_err(|e| format!("bad certificate JSON ({e}): {line}"))
}

/// Like [`parse_cert_json`], but output with no `{` line means "no certificate
/// found" (`None`); a `{` line that does not parse is still an error, so a
/// garbled answer never leads to creating another certificate.
pub fn parse_optional_cert_json(text: &str) -> Result<Option<Cert>, String> {
    match last_json_line(text) {
        None => Ok(None),
        Some(_) => parse_cert_json(text).map(Some),
    }
}

/// Read a PowerShell boolean from the last non-empty output line, so warnings
/// or progress records before it do not change the answer.
pub fn parse_bool_output(text: &str) -> Result<bool, String> {
    let line = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .ok_or_else(|| "empty PowerShell output".to_string())?;
    if line.eq_ignore_ascii_case("true") {
        Ok(true)
    } else if line.eq_ignore_ascii_case("false") {
        Ok(false)
    } else {
        Err(format!("expected True or False, got: {line}"))
    }
}

/// Single-quote a value for PowerShell, doubling every single-quote character
/// PowerShell accepts as a delimiter: `'` and the typographic U+2018, U+2019,
/// U+201A and U+201B (each is doubled with itself, as PowerShell does).
pub(super) fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// The administrator command that trusts the `.cer` for sideloading. xtask
/// prints it and never runs it.
pub fn trust_command(cer: &Path) -> String {
    format!(
        "Import-Certificate -FilePath {} -CertStoreLocation Cert:\\LocalMachine\\TrustedPeople",
        ps_quote(&cer.display().to_string())
    )
}

/// Wrap a script body in the shared frame every certificate script runs in.
/// It stops on errors, silences progress records and fails loudly when the
/// `Cert:` drive is missing (instead of answering `False`). Output is UTF-8
/// (Windows PowerShell 5.1 would write the console code page), but only for the
/// script's lifetime: the child shares the caller's console, so the saved
/// encoding is restored in `finally`, after a caught error was written in
/// UTF-8, and the exit code stays 1 for a failure.
#[cfg(any(windows, test))]
pub(super) fn wrap(body: &str) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; $code = 0; $enc = [Console]::OutputEncoding; \
         [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
         try {{ $ProgressPreference = 'SilentlyContinue'; $null = Get-PSDrive -Name Cert; {body} }} \
         catch {{ [Console]::Error.WriteLine($_.ToString()); $code = 1 }} \
         finally {{ [Console]::OutputEncoding = $enc }}; exit $code"
    )
}

#[cfg(any(windows, test))]
const TO_JSON: &str = "[pscustomobject]@{ thumbprint = $c.Thumbprint; subject = $c.Subject } | ConvertTo-Json -Compress";

#[cfg(any(windows, test))]
fn script_by_thumbprint(tp: &str) -> Result<String, String> {
    let tp = normalize_thumbprint(tp)?;
    Ok(wrap(&format!(
        "$c = Get-Item -LiteralPath 'Cert:\\CurrentUser\\My\\{tp}'; \
         if (-not $c.HasPrivateKey) {{ throw 'the certificate has no private key' }}; \
         if ($c.EnhancedKeyUsageList.ObjectId -notcontains '{CODE_SIGNING_EKU}') {{ \
         throw 'the certificate is not a code-signing certificate' }}; \
         {TO_JSON}"
    )))
}

#[cfg(any(windows, test))]
fn script_by_friendly_name() -> String {
    wrap(&format!(
        "$c = Get-ChildItem Cert:\\CurrentUser\\My | Where-Object {{ \
         $_.FriendlyName -eq {name} -and $_.NotAfter -gt (Get-Date) -and $_.HasPrivateKey -and \
         $_.EnhancedKeyUsageList.ObjectId -contains '{CODE_SIGNING_EKU}' }} | \
         Sort-Object NotAfter -Descending | Select-Object -First 1; \
         if ($c) {{ {TO_JSON} }}",
        name = ps_quote(FRIENDLY_NAME)
    ))
}

#[cfg(any(windows, test))]
fn script_create() -> String {
    wrap(&format!(
        "$c = New-SelfSignedCertificate -Type Custom -Subject {subject} \
         -FriendlyName {name} -KeyUsage DigitalSignature -KeyExportPolicy NonExportable \
         -NotAfter (Get-Date).AddYears(5) -CertStoreLocation 'Cert:\\CurrentUser\\My' \
         -TextExtension @('2.5.29.37={{text}}{CODE_SIGNING_EKU}', '2.5.29.19={{text}}'); \
         {TO_JSON}",
        subject = ps_quote(SUBJECT),
        name = ps_quote(FRIENDLY_NAME)
    ))
}

#[cfg(any(windows, test))]
fn script_export(tp: &str, cer: &Path) -> Result<String, String> {
    let tp = normalize_thumbprint(tp)?;
    Ok(wrap(&format!(
        "Export-Certificate -Cert 'Cert:\\CurrentUser\\My\\{tp}' -FilePath {} -Type CERT | Out-Null",
        ps_quote(&cer.display().to_string())
    )))
}

#[cfg(any(windows, test))]
fn script_is_trusted(tp: &str) -> Result<String, String> {
    let tp = normalize_thumbprint(tp)?;
    Ok(wrap(&format!(
        "(Test-Path 'Cert:\\LocalMachine\\TrustedPeople\\{tp}') -or \
         (Test-Path 'Cert:\\LocalMachine\\Root\\{tp}')"
    )))
}

/// The command that runs `script` in Windows PowerShell 5.1 (it provides the
/// PKI module). The child gets a Windows-only `PSModulePath`: one inherited from
/// a PowerShell 7 parent makes 5.1 lose its `Cert:` drive.
#[cfg(any(windows, test))]
fn powershell_cmd(script: &str, system_root: Option<&str>, program_files: Option<&str>) -> Cmd {
    let root = system_root.unwrap_or(r"C:\Windows");
    let pf = program_files.unwrap_or(r"C:\Program Files");
    // By absolute path: a `powershell.exe` earlier on the PATH is never run.
    Cmd::new(format!(
        r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"
    ))
    .args(["-NoProfile", "-NonInteractive", "-Command", script])
    .env(
        "PSModulePath",
        format!(r"{root}\system32\WindowsPowerShell\v1.0\Modules;{pf}\WindowsPowerShell\Modules"),
    )
    .timeout(Duration::from_secs(120))
}

/// Run a script in Windows PowerShell 5.1.
#[cfg(windows)]
pub(super) fn powershell(script: &str) -> Result<String, String> {
    let root = std::env::var("SystemRoot").ok();
    let pf = std::env::var("ProgramFiles").ok();
    let cmd = powershell_cmd(script, root.as_deref(), pf.as_deref());
    let out = run(&cmd).map_err(|e| format!("cannot run powershell.exe: {e}"))?;
    if out.exit.success() {
        Ok(out.text)
    } else {
        Err(format!(
            "powershell.exe failed ({:?}): {}",
            out.exit,
            out.text.trim()
        ))
    }
}

/// Pick the signing certificate: `flag`, then `NORIBA_MSIX_CERT`, then the
/// newest valid one with the friendly name, else create one.
#[cfg(windows)]
pub fn resolve(flag: Option<&str>) -> Result<Cert, String> {
    let env = std::env::var(CERT_ENV).ok();
    // Look by friendly name only when no thumbprint was given.
    let named = match cert_source(flag, env.as_deref(), false) {
        CertSource::Thumbprint(_) => None,
        _ => parse_optional_cert_json(&powershell(&script_by_friendly_name())?)?,
    };
    match cert_source(flag, env.as_deref(), named.is_some()) {
        CertSource::Thumbprint(tp) => parse_cert_json(&powershell(&script_by_thumbprint(&tp)?)?),
        CertSource::FriendlyName => named.ok_or_else(|| "certificate lookup failed".to_string()),
        CertSource::Create => {
            let cert = parse_cert_json(&powershell(&script_create())?)?;
            println!(
                "created signing certificate {} ({SUBJECT})",
                cert.thumbprint
            );
            Ok(cert)
        }
    }
}

/// Export only the public certificate to `cer`; the key never leaves the store.
#[cfg(windows)]
pub fn export_cer(cert: &Cert, cer: &Path) -> Result<(), String> {
    powershell(&script_export(&cert.thumbprint, cer)?).map(|_| ())
}

/// Whether the certificate is already trusted for sideloading on this PC.
#[cfg(windows)]
pub fn is_trusted(cert: &Cert) -> Result<bool, String> {
    let text = powershell(&script_is_trusted(&cert.thumbprint)?)?;
    parse_bool_output(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TP: &str = "AB12CD34EF56AB12CD34EF56AB12CD34EF56AB12";

    #[test]
    fn flag_then_env_then_friendly_name_then_create() {
        assert_eq!(
            cert_source(Some("AB"), Some("CD"), true),
            CertSource::Thumbprint("AB".into())
        );
        assert_eq!(
            cert_source(None, Some("CD"), true),
            CertSource::Thumbprint("CD".into())
        );
        assert_eq!(cert_source(None, None, true), CertSource::FriendlyName);
        assert_eq!(cert_source(None, None, false), CertSource::Create);
    }

    #[test]
    fn blank_values_count_as_absent() {
        assert_eq!(cert_source(Some("  "), Some(""), false), CertSource::Create);
    }

    #[test]
    fn json_is_read_from_the_last_object_line() {
        let out =
            "WARNING: noise\n{\"thumbprint\":\"A1B2\",\"subject\":\"CN=noriba self-signed\"}\n";
        assert_eq!(
            parse_cert_json(out).unwrap(),
            Cert {
                thumbprint: "A1B2".into(),
                subject: "CN=noriba self-signed".into()
            }
        );
        assert!(parse_cert_json("no json").is_err());
    }

    #[test]
    fn trust_command_targets_local_machine_trusted_people() {
        let cmd = trust_command(Path::new(r"C:\r\target\bundle\noriba-msix-signing.cer"));
        assert!(
            cmd.contains(
                r"Import-Certificate -FilePath 'C:\r\target\bundle\noriba-msix-signing.cer'"
            ),
            "{cmd}"
        );
        assert!(
            cmd.contains(r"-CertStoreLocation Cert:\LocalMachine\TrustedPeople"),
            "{cmd}"
        );
    }

    #[test]
    fn thumbprints_are_trimmed_uppercased_and_hex_only() {
        assert_eq!(
            normalize_thumbprint(&format!("  {} ", TP.to_lowercase())).unwrap(),
            TP.to_string()
        );
        for bad in [
            "AB12", "AB; rm", "", "  ", "AB'CD", "AB CD", "ZZ", "$(x)", "AB\nCD",
        ] {
            assert!(normalize_thumbprint(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn scripts_refuse_a_thumbprint_that_is_not_hex() {
        assert!(script_by_thumbprint("AB; rm").is_err());
        assert!(script_export("AB; rm", Path::new("x.cer")).is_err());
        assert!(script_is_trusted("AB; rm").is_err());
    }

    #[test]
    fn create_script_has_exactly_the_spec_properties() {
        let s = script_create();
        for want in [
            "-Type Custom",
            "-KeyUsage DigitalSignature",
            "'2.5.29.37={text}1.3.6.1.5.5.7.3.3'",
            "'2.5.29.19={text}'",
            "-Subject 'CN=noriba self-signed'",
            "-FriendlyName 'noriba MSIX signing'",
            "-KeyExportPolicy NonExportable",
            r"-CertStoreLocation 'Cert:\CurrentUser\My'",
            "-NotAfter (Get-Date).AddYears(5)",
        ] {
            assert!(s.contains(want), "missing {want}: {s}");
        }
        let lower = s.to_ascii_lowercase();
        assert!(
            !lower.contains("ca=true") && !lower.contains("pathlength"),
            "{s}"
        );
        assert!(!s.contains("LocalMachine"), "{s}");
    }

    #[test]
    fn scripts_check_the_code_signing_eku_and_never_write_local_machine() {
        let by_tp = script_by_thumbprint(&TP.to_lowercase()).unwrap();
        assert!(
            by_tp.contains(&format!(r"Cert:\CurrentUser\My\{TP}")),
            "{by_tp}"
        );
        assert!(by_tp.contains("1.3.6.1.5.5.7.3.3"), "{by_tp}");
        let trusted = script_is_trusted(TP).unwrap();
        assert!(!trusted.contains("Import-") && !trusted.contains("Remove-"));
    }

    #[test]
    fn paths_are_single_quoted_with_quotes_doubled() {
        let s = script_export(TP, Path::new("C:\\it's\\n.cer")).unwrap();
        assert!(s.contains("-FilePath 'C:\\it''s\\n.cer'"), "{s}");
        assert!(s.contains("-Type CERT"), "{s}");
    }

    #[test]
    fn friendly_name_lookup_wants_a_valid_certificate_with_a_private_key() {
        let s = script_by_friendly_name();
        for want in [
            "$_.FriendlyName -eq 'noriba MSIX signing'",
            "$_.NotAfter -gt (Get-Date)",
            "$_.HasPrivateKey",
            "$_.EnhancedKeyUsageList.ObjectId -contains '1.3.6.1.5.5.7.3.3'",
            "Sort-Object NotAfter -Descending",
        ] {
            assert!(s.contains(want), "missing {want}: {s}");
        }
    }

    #[test]
    fn bool_output_is_read_from_the_last_non_empty_line() {
        assert_eq!(parse_bool_output("WARNING: x\nTrue\n"), Ok(true));
        assert_eq!(parse_bool_output("False"), Ok(false));
        assert_eq!(
            parse_bool_output(
                "#< CLIXML\n<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><Obj S=\"progress\" RefId=\"0\"><TN RefId=\"0\"><T>System.Management.Automation.PSCustomObject</T></TN></Obj></Objs>\nfalse\n\n"
            ),
            Ok(false)
        );
        assert!(parse_bool_output("").is_err());
        assert!(parse_bool_output("maybe").is_err());
    }

    #[test]
    fn no_json_line_is_not_found_but_a_bad_one_is_an_error() {
        assert_eq!(parse_optional_cert_json(""), Ok(None));
        assert_eq!(parse_optional_cert_json("WARNING: noise\n"), Ok(None));
        let ok = "{\"thumbprint\":\"A1\",\"subject\":\"CN=x\"}";
        assert_eq!(
            parse_optional_cert_json(ok),
            Ok(Some(Cert {
                thumbprint: "A1".into(),
                subject: "CN=x".into()
            }))
        );
        assert!(parse_optional_cert_json("{not json").is_err());
    }

    #[test]
    fn typographic_single_quotes_are_doubled_too() {
        let s = script_export(TP, Path::new("C:\\O\u{2019}Brien\\n.cer")).unwrap();
        assert!(
            s.contains("-FilePath 'C:\\O\u{2019}\u{2019}Brien\\n.cer'"),
            "{s}"
        );
        let t = trust_command(Path::new("C:\\a\u{2018}b\u{201A}c\u{201B}d\\n.cer"));
        assert!(
            t.contains("'C:\\a\u{2018}\u{2018}b\u{201A}\u{201A}c\u{201B}\u{201B}d\\n.cer'"),
            "{t}"
        );
        assert_eq!(ps_quote("it's"), "'it''s'");
    }

    #[test]
    fn every_script_runs_in_the_shared_frame() {
        let scripts = [
            script_by_thumbprint(TP).unwrap(),
            script_by_friendly_name(),
            script_create(),
            script_export(TP, Path::new("x.cer")).unwrap(),
            script_is_trusted(TP).unwrap(),
        ];
        let at = |s: &str, needle: &str| {
            s.find(needle)
                .unwrap_or_else(|| panic!("missing {needle}: {s}"))
        };
        for s in &scripts {
            assert!(
                s.starts_with("$ErrorActionPreference = 'Stop'; $code = 0; "),
                "{s}"
            );
            // The encoding is saved before it is set, and set before the try.
            let save = at(s, "$enc = [Console]::OutputEncoding");
            let set = at(
                s,
                "[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)",
            );
            let try_ = at(s, "try {");
            let progress = at(s, "$ProgressPreference = 'SilentlyContinue'");
            let guard = at(s, "$null = Get-PSDrive -Name Cert");
            let catch = at(
                s,
                "catch { [Console]::Error.WriteLine($_.ToString()); $code = 1 }",
            );
            let finally = at(s, "finally { [Console]::OutputEncoding = $enc }");
            assert!(
                save < set && set < try_ && try_ < progress && progress < guard,
                "{s}"
            );
            assert!(guard < catch && catch < finally, "{s}");
            assert!(s.ends_with("exit $code"), "{s}");
        }
        // The body sits between the guard and the catch.
        let s = script_is_trusted(TP).unwrap();
        assert!(
            at(&s, "Test-Path") > at(&s, "Get-PSDrive") && at(&s, "Test-Path") < at(&s, "catch")
        );
    }

    #[test]
    fn powershell_runs_with_a_windows_only_module_path() {
        let cmd = powershell_cmd("Test-Path x", Some(r"D:\Win"), Some(r"D:\PF"));
        // By absolute path, so a `powershell.exe` earlier on the PATH is never run.
        assert_eq!(
            cmd.program,
            std::path::PathBuf::from(r"D:\Win\System32\WindowsPowerShell\v1.0\powershell.exe")
        );
        assert_eq!(
            cmd.args,
            ["-NoProfile", "-NonInteractive", "-Command", "Test-Path x"]
        );
        assert_eq!(cmd.timeout, Duration::from_secs(120));
        assert_eq!(
            cmd.env,
            [(
                "PSModulePath".to_string(),
                r"D:\Win\system32\WindowsPowerShell\v1.0\Modules;D:\PF\WindowsPowerShell\Modules"
                    .to_string()
            )]
        );
        let d = powershell_cmd("x", None, None);
        assert_eq!(
            d.program,
            std::path::PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        );
        assert!(
            d.env[0].1.starts_with(r"C:\Windows\system32\"),
            "{:?}",
            d.env
        );
        assert!(
            d.env[0]
                .1
                .ends_with(r"C:\Program Files\WindowsPowerShell\Modules")
        );
    }

    #[test]
    fn thumbprint_script_refuses_a_key_less_certificate() {
        let s = script_by_thumbprint(TP).unwrap();
        assert!(s.contains("if (-not $c.HasPrivateKey)"), "{s}");
        for s in [script_by_thumbprint(TP).unwrap(), script_by_friendly_name()] {
            assert!(!s.contains("LocalMachine") && !s.contains("Import-"), "{s}");
        }
    }
}
