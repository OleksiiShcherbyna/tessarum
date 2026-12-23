//! Turns the list of machines a cloud's own command line tool prints into profiles. The tool is
//! the one the user has set up and signed in; no keys of the cloud pass through here.

use serde_json::Value;

use crate::import::blank;
use crate::import_other::{add, server};
use crate::{Error, Imported, Result};

/// Where machines can be listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cloud {
    /// Amazon EC2, reached over the network.
    Aws,
    /// Amazon EC2, reached through Session Manager (no open port needed).
    AwsSession,
    /// Azure virtual machines.
    Azure,
    /// Google Compute Engine.
    Google,
    /// The machines of a Tailscale network.
    Tailscale,
}

impl Cloud {
    /// All of them, in the order they are offered.
    pub const ALL: [Cloud; 5] = [
        Cloud::Aws,
        Cloud::AwsSession,
        Cloud::Azure,
        Cloud::Google,
        Cloud::Tailscale,
    ];

    /// The name shown.
    pub fn name(self) -> &'static str {
        match self {
            Cloud::Aws => "AWS",
            Cloud::AwsSession => "AWS (Session Manager)",
            Cloud::Azure => "Azure",
            Cloud::Google => "Google Cloud",
            Cloud::Tailscale => "Tailscale",
        }
    }

    /// The tool and what to ask it.
    pub fn command(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Cloud::Aws | Cloud::AwsSession => {
                ("aws", &["ec2", "describe-instances", "--output", "json"])
            }
            Cloud::Azure => ("az", &["vm", "list", "-d", "--output", "json"]),
            Cloud::Google => ("gcloud", &["compute", "instances", "list", "--format=json"]),
            Cloud::Tailscale => ("tailscale", &["status", "--json"]),
        }
    }
}

fn str_at<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(v: &'a Value, path: &str) -> impl Iterator<Item = &'a Value> {
    v.pointer(path)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// The last part of `.../zones/europe-west1-b`.
fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Reads what [`Cloud::command`] printed. `tool` is the full path of the program and `path` the
/// `PATH` it needs; Session Manager profiles run it.
pub fn from_cloud(cloud: Cloud, json: &str, tool: &str, path: &str) -> Result<Imported> {
    let doc: Value = serde_json::from_str(json)
        .map_err(|e| Error::Parse(format!("{}: {e}", cloud.command().0)))?;
    let mut out = Imported::default();
    let mut windows = 0;
    match cloud {
        Cloud::Aws | Cloud::AwsSession => {
            for machine in list(&doc, "/Reservations").flat_map(|r| list(r, "/Instances")) {
                let id = str_at(machine, "/InstanceId");
                if id.is_empty() || str_at(machine, "/State/Name") == "terminated" {
                    continue;
                }
                if str_at(machine, "/Platform").eq_ignore_ascii_case("windows") {
                    windows += 1;
                    continue;
                }
                let name = list(machine, "/Tags")
                    .find(|t| str_at(t, "/Key") == "Name")
                    .map(|t| str_at(t, "/Value"))
                    .filter(|n| !n.is_empty())
                    .unwrap_or(id);
                let zone = str_at(machine, "/Placement/AvailabilityZone");
                let region = zone.trim_end_matches(|c: char| c.is_ascii_lowercase());
                let mut profile = if cloud == Cloud::AwsSession {
                    let mut p = blank();
                    p.program = Some(tool.to_string());
                    p.args = ["ssm", "start-session", "--target", id, "--region", region]
                        .map(String::from)
                        .to_vec();
                    // The session needs Amazon's plugin, which sits beside the other tools.
                    p.env.insert("PATH".into(), path.to_string());
                    p
                } else {
                    let address = [
                        str_at(machine, "/PublicIpAddress"),
                        str_at(machine, "/PrivateIpAddress"),
                    ]
                    .into_iter()
                    .find(|a| !a.is_empty());
                    let Some(address) = address else { continue };
                    server(address, "", None)
                };
                profile.group = Some(format!("AWS {region}").trim_end().to_string());
                add(&mut out, name, profile);
            }
        }
        Cloud::Azure => {
            for machine in list(&doc, "") {
                let name = str_at(machine, "/name");
                if str_at(machine, "/storageProfile/osDisk/osType") == "Windows" {
                    windows += 1;
                    continue;
                }
                let first = |key| str_at(machine, key).split(',').next().unwrap_or_default();
                let address = [first("/publicIps"), first("/privateIps")]
                    .into_iter()
                    .find(|a| !a.is_empty());
                let (false, Some(address)) = (name.is_empty(), address) else {
                    continue;
                };
                let mut p = server(address, str_at(machine, "/osProfile/adminUsername"), None);
                p.group = Some(format!("Azure {}", str_at(machine, "/resourceGroup")));
                add(&mut out, name, p);
            }
        }
        Cloud::Google => {
            for machine in list(&doc, "") {
                let name = str_at(machine, "/name");
                let on_windows = list(machine, "/disks")
                    .flat_map(|d| list(d, "/licenses"))
                    .any(|l| l.as_str().is_some_and(|l| l.contains("windows")));
                if on_windows {
                    windows += 1;
                    continue;
                }
                let outside = list(machine, "/networkInterfaces")
                    .flat_map(|n| list(n, "/accessConfigs"))
                    .map(|a| str_at(a, "/natIP"))
                    .find(|a| !a.is_empty());
                let inside = list(machine, "/networkInterfaces")
                    .map(|n| str_at(n, "/networkIP"))
                    .find(|a| !a.is_empty());
                let (false, Some(address)) = (name.is_empty(), outside.or(inside)) else {
                    continue;
                };
                let mut p = server(address, "", None);
                p.group = Some(format!("Google {}", last(str_at(machine, "/zone"))));
                add(&mut out, name, p);
            }
        }
        Cloud::Tailscale => {
            let peers = doc.get("Peer").and_then(Value::as_object);
            for machine in peers.into_iter().flat_map(|p| p.values()) {
                let system = str_at(machine, "/OS");
                if system == "windows" {
                    windows += 1;
                    continue;
                }
                // Telephones and televisions take no SSH.
                if matches!(system, "iOS" | "android" | "tvOS") {
                    continue;
                }
                let full = str_at(machine, "/DNSName").trim_end_matches('.');
                let address = [full, str_at(machine, "/TailscaleIPs/0")]
                    .into_iter()
                    .find(|a| !a.is_empty());
                let name = full.split('.').next().unwrap_or_default();
                let name = if name.is_empty() {
                    str_at(machine, "/HostName")
                } else {
                    name
                };
                let (false, Some(address)) = (name.is_empty(), address) else {
                    continue;
                };
                let mut p = server(address, "", None);
                p.group = Some("Tailscale".into());
                add(&mut out, name, p);
            }
        }
    }
    if windows > 0 {
        out.notes
            .push(format!("Windows machines were left out: {windows}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AWS: &str = r#"{"Reservations":[{"Instances":[
        {"InstanceId":"i-1","State":{"Name":"running"},"PublicIpAddress":"3.3.3.3",
         "PrivateIpAddress":"10.0.0.1","Placement":{"AvailabilityZone":"eu-central-1a"},
         "Tags":[{"Key":"Name","Value":"web"}]},
        {"InstanceId":"i-2","State":{"Name":"running"},"PrivateIpAddress":"10.0.0.2",
         "Placement":{"AvailabilityZone":"eu-central-1b"}},
        {"InstanceId":"i-3","State":{"Name":"terminated"}},
        {"InstanceId":"i-4","State":{"Name":"running"},"Platform":"windows"}]}]}"#;

    #[test]
    fn aws_machines_by_address_and_through_session_manager() {
        let got = from_cloud(Cloud::Aws, AWS, "aws", "/bin").expect("read");
        assert_eq!(got.profiles.len(), 2);
        assert_eq!(got.profiles["web"].host.as_deref(), Some("3.3.3.3"));
        assert_eq!(
            got.profiles["web"].group.as_deref(),
            Some("AWS eu-central-1")
        );
        assert_eq!(got.profiles["i-2"].host.as_deref(), Some("10.0.0.2"));
        assert_eq!(got.notes.len(), 1);

        let got = from_cloud(Cloud::AwsSession, AWS, "/usr/local/bin/aws", "/x").expect("read");
        let web = &got.profiles["web"];
        assert_eq!(web.kind, "local");
        assert_eq!(web.program.as_deref(), Some("/usr/local/bin/aws"));
        assert_eq!(
            web.args,
            [
                "ssm",
                "start-session",
                "--target",
                "i-1",
                "--region",
                "eu-central-1"
            ]
        );
        assert_eq!(web.env["PATH"], "/x");
    }

    #[test]
    fn tailscale_machines_by_their_names() {
        let json = r#"{"Self":{"DNSName":"me.tail.ts.net."},"Peer":{
            "a":{"DNSName":"web.tail.ts.net.","OS":"linux","TailscaleIPs":["100.1.1.1"]},
            "b":{"HostName":"nas","OS":"linux","TailscaleIPs":["100.1.1.2"]},
            "c":{"DNSName":"phone.tail.ts.net.","OS":"iOS"}}}"#;
        let got = from_cloud(Cloud::Tailscale, json, "tailscale", "").expect("read");
        assert_eq!(got.profiles.len(), 2);
        assert_eq!(got.profiles["web"].host.as_deref(), Some("web.tail.ts.net"));
        assert_eq!(got.profiles["nas"].host.as_deref(), Some("100.1.1.2"));
    }

    #[test]
    fn azure_and_google_machines() {
        let azure = r#"[{"name":"db","publicIps":"","privateIps":"10.1.0.4,10.1.0.5",
            "resourceGroup":"prod","osProfile":{"adminUsername":"azureuser"}}]"#;
        let got = from_cloud(Cloud::Azure, azure, "az", "").expect("read");
        let db = &got.profiles["db"];
        assert_eq!(db.host.as_deref(), Some("10.1.0.4"));
        assert_eq!(db.user.as_deref(), Some("azureuser"));
        assert_eq!(db.group.as_deref(), Some("Azure prod"));

        let google = r#"[{"name":"vm","zone":"https://x/zones/europe-west1-b",
            "networkInterfaces":[{"networkIP":"10.2.0.2","accessConfigs":[{"natIP":"34.1.1.1"}]}]}]"#;
        let got = from_cloud(Cloud::Google, google, "gcloud", "").expect("read");
        assert_eq!(got.profiles["vm"].host.as_deref(), Some("34.1.1.1"));
        assert_eq!(
            got.profiles["vm"].group.as_deref(),
            Some("Google europe-west1-b")
        );
        assert!(from_cloud(Cloud::Google, "ERROR: sign in", "gcloud", "").is_err());
    }
}
