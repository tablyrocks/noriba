//! Signing certificate for the MSIX package (#399).
//!
//! The certificate lives in `CurrentUser\My` (NonExportable, code-signing EKU
//! only); only its public `.cer` is ever exported. xtask never writes to
//! `LocalMachine`: it only prints the administrator command that trusts the
//! `.cer` there.

use std::path::Path;
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use crate::exec::{Cmd, run};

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

/// Trim and upper-case a thumbprint and accept it only when it is hex, so it
/// can go into a PowerShell `-Command` text without any injection.
pub fn normalize_thumbprint(raw: &str) -> Result<String, String> {
    let tp = raw.trim().to_ascii_uppercase();
    if tp.is_empty() || tp.len() > 64 || !tp.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("not a certificate thumbprint (hex only): {raw:?}"));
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

/// Single-quote a value for PowerShell, doubling every `'`.
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The administrator command that trusts the `.cer` for sideloading. xtask
/// prints it and never runs it.
pub fn trust_command(cer: &Path) -> String {
    format!(
        "Import-Certificate -FilePath {} -CertStoreLocation Cert:\\LocalMachine\\TrustedPeople",
        ps_quote(&cer.display().to_string())
    )
}

#[cfg(any(windows, test))]
const TO_JSON: &str = "[pscustomobject]@{ thumbprint = $c.Thumbprint; subject = $c.Subject } | ConvertTo-Json -Compress";

#[cfg(any(windows, test))]
fn script_by_thumbprint(tp: &str) -> Result<String, String> {
    let tp = normalize_thumbprint(tp)?;
    Ok(format!(
        "$ErrorActionPreference = 'Stop'; \
         $c = Get-Item -LiteralPath 'Cert:\\CurrentUser\\My\\{tp}'; \
         if (-not $c.HasPrivateKey) {{ throw 'the certificate has no private key' }}; \
         if ($c.EnhancedKeyUsageList.ObjectId -notcontains '{CODE_SIGNING_EKU}') {{ \
         throw 'the certificate is not a code-signing certificate' }}; \
         {TO_JSON}"
    ))
}

#[cfg(any(windows, test))]
fn script_by_friendly_name() -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; \
         $c = Get-ChildItem Cert:\\CurrentUser\\My | Where-Object {{ \
         $_.FriendlyName -eq {name} -and $_.NotAfter -gt (Get-Date) -and $_.HasPrivateKey -and \
         $_.EnhancedKeyUsageList.ObjectId -contains '{CODE_SIGNING_EKU}' }} | \
         Sort-Object NotAfter -Descending | Select-Object -First 1; \
         if ($c) {{ {TO_JSON} }}",
        name = ps_quote(FRIENDLY_NAME)
    )
}

#[cfg(any(windows, test))]
fn script_create() -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; \
         $c = New-SelfSignedCertificate -Type Custom -Subject {subject} \
         -FriendlyName {name} -KeyUsage DigitalSignature -KeyExportPolicy NonExportable \
         -NotAfter (Get-Date).AddYears(5) -CertStoreLocation 'Cert:\\CurrentUser\\My' \
         -TextExtension @('2.5.29.37={{text}}{CODE_SIGNING_EKU}', '2.5.29.19={{text}}'); \
         {TO_JSON}",
        subject = ps_quote(SUBJECT),
        name = ps_quote(FRIENDLY_NAME)
    )
}

#[cfg(any(windows, test))]
fn script_export(tp: &str, cer: &Path) -> Result<String, String> {
    let tp = normalize_thumbprint(tp)?;
    Ok(format!(
        "$ErrorActionPreference = 'Stop'; \
         Export-Certificate -Cert 'Cert:\\CurrentUser\\My\\{tp}' -FilePath {} -Type CERT | Out-Null",
        ps_quote(&cer.display().to_string())
    ))
}

#[cfg(any(windows, test))]
fn script_is_trusted(tp: &str) -> Result<String, String> {
    let tp = normalize_thumbprint(tp)?;
    Ok(format!(
        "(Test-Path 'Cert:\\LocalMachine\\TrustedPeople\\{tp}') -or \
         (Test-Path 'Cert:\\LocalMachine\\Root\\{tp}')"
    ))
}

/// Run a script in Windows PowerShell 5.1 (it provides the PKI module).
#[cfg(windows)]
fn powershell(script: &str) -> Result<String, String> {
    let cmd = Cmd::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .timeout(Duration::from_secs(120));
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
    let named = if non_blank(flag)
        .or_else(|| non_blank(env.as_deref()))
        .is_some()
    {
        None
    } else {
        parse_optional_cert_json(&powershell(&script_by_friendly_name())?)?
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
            normalize_thumbprint("  ab12cd34 ").unwrap(),
            "AB12CD34".to_string()
        );
        for bad in ["AB; rm", "", "  ", "AB'CD", "AB CD", "ZZ", "$(x)", "AB\nCD"] {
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
        let by_tp = script_by_thumbprint("ab12").unwrap();
        assert!(by_tp.contains(r"Cert:\CurrentUser\My\AB12"), "{by_tp}");
        assert!(by_tp.contains("1.3.6.1.5.5.7.3.3"), "{by_tp}");
        let trusted = script_is_trusted("AB12").unwrap();
        assert!(!trusted.contains("Import-") && !trusted.contains("Remove-"));
    }

    #[test]
    fn paths_are_single_quoted_with_quotes_doubled() {
        let s = script_export("AB12", Path::new("C:\\it's\\n.cer")).unwrap();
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
        assert_eq!(parse_bool_output("#< CLIXML\nfalse\n\n"), Ok(false));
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
}
