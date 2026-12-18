//! `AppxManifest.xml` for the MSIX package (#399, spec 5.2).

use super::super::plist::bundle_version;

/// The package identity name; the family name derives from it and the publisher.
pub const IDENTITY_NAME: &str = "TablyRocks.noriba";

pub struct ManifestInput<'a> {
    /// Four-part MSIX version from `msix_version`.
    pub version: &'a str,
    /// The signing certificate's subject; must equal it byte for byte.
    pub publisher: &'a str,
}

/// MSIX wants `A.B.C.D` with every part a `u16`; the fourth part is kept 0 so
/// vA.B.C maps to A.B.C.0 (a semver pre-release or build suffix is dropped).
pub fn msix_version(cargo_version: &str) -> Result<String, String> {
    let core = bundle_version(cargo_version);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.parse::<u16>().is_err()) {
        return Err(format!(
            "version `{cargo_version}` is not A.B.C with every part below 65536"
        ));
    }
    Ok(format!("{core}.0"))
}

/// Escapes text for use inside a double-quoted XML attribute.
/// (plist.rs's `xml_escape` serves element text and leaves `"` alone.)
fn xml_attr_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The CLSID of noriba's COM toast activator. The same string is
/// `TOAST_ACTIVATOR_CLSID` in `crates/noriba-gui/src/platform/identity.rs`
/// (a test below reads that file and compares).
pub const TOAST_ACTIVATOR_CLSID: &str = "5BE4FBAB-4319-4E28-81E6-EE20C3FA2429";

/// The whole manifest. Firewall rules sit under the package-level
/// `<Extensions>` and name `noriba.exe` only, inbound only.
pub fn appx_manifest(input: &ManifestInput) -> String {
    let name = IDENTITY_NAME;
    let publisher = xml_attr_escape(input.publisher);
    let version = xml_attr_escape(input.version);
    let clsid = TOAST_ACTIVATOR_CLSID;
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
         xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10"
         xmlns:desktop2="http://schemas.microsoft.com/appx/manifest/desktop/windows10/2"
         xmlns:desktop6="http://schemas.microsoft.com/appx/manifest/desktop/windows10/6"
         xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap uap3 desktop desktop2 desktop6 com rescap">
  <Identity Name="{name}" Publisher="{publisher}" Version="{version}" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>noriba</DisplayName>
    <PublisherDisplayName>tablyrocks</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
    <desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization>
    <desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19045.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="noriba" Executable="noriba.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="noriba" Description="noriba" BackgroundColor="transparent"
                          Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" />
      <Extensions>
        <uap3:Extension Category="windows.appExecutionAlias" Executable="noriba.exe" EntryPoint="Windows.FullTrustApplication">
          <uap3:AppExecutionAlias><desktop:ExecutionAlias Alias="noriba.exe" /></uap3:AppExecutionAlias>
        </uap3:Extension>
        <desktop:Extension Category="windows.toastNotificationActivation">
          <desktop:ToastNotificationActivation ToastActivatorCLSID="{clsid}" />
        </desktop:Extension>
        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:ExeServer Executable="noriba.exe" Arguments="-ToastActivated" DisplayName="noriba toast activator">
              <com:Class Id="{clsid}" DisplayName="noriba toast activator" />
            </com:ExeServer>
          </com:ComServer>
        </com:Extension>
      </Extensions>
    </Application>
    <Application Id="cli" Executable="noriba-cli.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="noriba-cli" Description="noriba-cli" BackgroundColor="transparent" AppListEntry="none"
                          Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" />
      <Extensions>
        <uap3:Extension Category="windows.appExecutionAlias" Executable="noriba-cli.exe" EntryPoint="Windows.FullTrustApplication">
          <uap3:AppExecutionAlias><desktop:ExecutionAlias Alias="noriba-cli.exe" /></uap3:AppExecutionAlias>
        </uap3:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Extensions>
    <desktop2:Extension Category="windows.firewallRules">
      <desktop2:FirewallRules Executable="noriba.exe">
        <desktop2:Rule Direction="in" IPProtocol="TCP" Profile="all" />
        <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" />
      </desktop2:FirewallRules>
    </desktop2:Extension>
  </Extensions>
  <Capabilities>
    <Capability Name="internetClientServer" />
    <Capability Name="privateNetworkClientServer" />
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
  </Capabilities>
</Package>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> String {
        appx_manifest(&ManifestInput {
            version: "0.14.0.0",
            publisher: "CN=noriba self-signed",
        })
    }

    #[test]
    fn version_maps_semver_to_four_parts() {
        assert_eq!(msix_version("0.14.0").unwrap(), "0.14.0.0");
        assert_eq!(msix_version("0.14.0-rc.1").unwrap(), "0.14.0.0");
        assert_eq!(msix_version("1.2.3+build").unwrap(), "1.2.3.0");
    }

    #[test]
    fn version_rejects_what_msix_cannot_hold() {
        for bad in ["1.2", "a.b.c", "65536.0.0", "1.2.3.4", ""] {
            assert!(msix_version(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn identity_and_properties() {
        let m = m();
        assert!(m.contains(r#"<Identity Name="TablyRocks.noriba" Publisher="CN=noriba self-signed" Version="0.14.0.0" ProcessorArchitecture="x64" />"#), "{m}");
        assert!(m.contains("<DisplayName>noriba</DisplayName>"));
        assert!(m.contains("<PublisherDisplayName>tablyrocks</PublisherDisplayName>"));
        assert!(m.contains(r"<Logo>Assets\StoreLogo.png</Logo>"));
        assert!(m.contains(r#"<Resource Language="en-us" />"#));
        assert!(m.contains(r#"<TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19045.0" MaxVersionTested="10.0.26100.0" />"#));
    }

    #[test]
    fn write_virtualization_is_off_for_files_and_registry() {
        let m = m();
        assert!(m.contains(
            "<desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization>"
        ));
        assert!(m.contains("<desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>"));
        assert!(m.contains(r#"<rescap:Capability Name="unvirtualizedResources" />"#));
        assert!(m.contains(r#"<rescap:Capability Name="runFullTrust" />"#));
        assert!(m.contains(r#"<Capability Name="internetClientServer" />"#));
        assert!(m.contains(r#"<Capability Name="privateNetworkClientServer" />"#));
        assert!(
            m.contains(r#"IgnorableNamespaces="uap uap3 desktop desktop2 desktop6 com rescap""#)
        );
    }

    #[test]
    fn two_applications_each_with_one_alias() {
        let m = m();
        assert_eq!(m.matches("<Application ").count(), 2);
        assert_eq!(m.matches("windows.appExecutionAlias").count(), 2);
        // The GUI's Application Id must equal PACKAGE_APP_ID in
        // crates/noriba-gui/src/platform/identity.rs (pinned there too).
        assert!(m.contains(r#"<Application Id="noriba" Executable="noriba.exe" EntryPoint="Windows.FullTrustApplication">"#));
        assert!(m.contains(r#"<Application Id="cli" Executable="noriba-cli.exe" EntryPoint="Windows.FullTrustApplication">"#));
        assert!(m.contains(r#"<desktop:ExecutionAlias Alias="noriba.exe" />"#));
        assert!(m.contains(r#"<desktop:ExecutionAlias Alias="noriba-cli.exe" />"#));
        assert_eq!(
            m.matches(r#"AppListEntry="none""#).count(),
            1,
            "only the CLI is hidden from Start"
        );
    }

    #[test]
    fn firewall_rules_sit_under_package_extensions_for_noriba_exe_only() {
        let m = m();
        let apps_end = m.find("</Applications>").unwrap();
        let fw = m.find("windows.firewallRules").unwrap();
        assert!(
            fw > apps_end,
            "makeappx rejects firewallRules inside <Application>"
        );
        assert!(m.contains(r#"<desktop2:FirewallRules Executable="noriba.exe">"#));
        assert!(m.contains(r#"<desktop2:Rule Direction="in" IPProtocol="TCP" Profile="all" />"#));
        assert!(m.contains(r#"<desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" />"#));
        assert_eq!(m.matches("<desktop2:Rule ").count(), 2);
        assert_eq!(m.matches("<desktop2:FirewallRules ").count(), 1);
        assert!(!m.contains(r#"FirewallRules Executable="noriba-cli.exe""#));
    }

    /// #399: a packaged toast click is delivered by a COM activator that the
    /// GUI Application declares (and noriba registers at run time), not by a
    /// relaunch with the identifier as an argument.
    #[test]
    fn the_gui_application_declares_the_toast_activator_com_server() {
        let m = m();
        let app_end = m.find(r#"<Application Id="cli""#).unwrap();
        let gui = &m[..app_end];
        assert!(
            m.contains(r#"xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10""#)
        );
        assert!(
            gui.contains(r#"<desktop:Extension Category="windows.toastNotificationActivation">"#)
        );
        assert!(gui.contains(&format!(
            r#"<desktop:ToastNotificationActivation ToastActivatorCLSID="{TOAST_ACTIVATOR_CLSID}" />"#
        )));
        assert!(gui.contains(r#"<com:Extension Category="windows.comServer">"#));
        assert!(gui.contains(
            r#"<com:ExeServer Executable="noriba.exe" Arguments="-ToastActivated" DisplayName="noriba toast activator">"#
        ));
        assert!(gui.contains(&format!(
            r#"<com:Class Id="{TOAST_ACTIVATOR_CLSID}" DisplayName="noriba toast activator" />"#
        )));
        // The schema pattern is a bare GUID: no braces around it.
        assert!(!m.contains(&format!("{{{TOAST_ACTIVATOR_CLSID}")));
        assert!(!m.contains(&format!("{TOAST_ACTIVATOR_CLSID}}}")));
        assert_eq!(m.matches("windows.comServer").count(), 1);
        assert_eq!(m.matches("windows.toastNotificationActivation").count(), 1);
    }

    /// The same CLSID is written in the GUI (`platform/identity.rs`); the two
    /// copies must not drift.
    #[test]
    fn the_clsid_matches_the_one_in_the_gui_identity_module() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../crates/noriba-gui/src/platform/identity.rs");
        let src = std::fs::read_to_string(&path).unwrap();
        assert!(
            src.contains(&format!(
                r#"TOAST_ACTIVATOR_CLSID: &str = "{TOAST_ACTIVATOR_CLSID}""#
            )),
            "{} must define TOAST_ACTIVATOR_CLSID as {TOAST_ACTIVATOR_CLSID}",
            path.display()
        );
    }

    #[test]
    fn publisher_is_escaped() {
        let m = appx_manifest(&ManifestInput {
            version: "1.0.0.0",
            publisher: r#"CN="a & b", O=<x>"#,
        });
        assert!(
            m.contains(r#"Publisher="CN=&quot;a &amp; b&quot;, O=&lt;x&gt;""#),
            "{m}"
        );
    }

    #[test]
    fn manifest_tags_balance() {
        // Every non-self-closing open tag has its close tag, in order.
        let m = m();
        let mut stack: Vec<String> = Vec::new();
        for raw in m.split('<').skip(1) {
            let tag = raw.split('>').next().unwrap();
            if tag.starts_with('?') || tag.starts_with('!') || tag.ends_with('/') {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                assert_eq!(stack.pop().as_deref(), Some(name.trim()), "{m}");
            } else {
                stack.push(tag.split_whitespace().next().unwrap().to_string());
            }
        }
        assert!(stack.is_empty(), "{stack:?}");
    }
}
