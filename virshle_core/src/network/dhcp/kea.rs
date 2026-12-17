// TODO: Refactor this fucking mess:
// factorize methods!!

use super::Dhcp;

use serde::{Deserialize, Serialize};
use bon::bon;
use std::str::FromStr;
use std::collections::HashMap;

// IP
use macaddr::MacAddr6;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

// Http REST
use core::time::Duration;
use reqwest::{
    Url,
    Client,
    header::{HeaderMap, HeaderValue},
};

use crate::config::Config;
use crate::network::{
    self,
    dhcp::{self, Lease},
};
use crate::hypervisor::vm::{self, Vm};

// Error handling
use miette::Result;
use virshle_error::VirshleError;
use tracing::trace;

// Kea dhcp.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct KeaDhcp {
    pub url: Option<String>,
    pub suffix: Option<String>,
}
impl Default for KeaDhcp {
    fn default() -> Self {
        Self {
            url: Some("http://localhost:5547".to_owned()),
            suffix: Some("vm".to_owned()),
        }
    }
}
impl KeaDhcp {
    pub fn api(&self) -> Result<KeaMethods, VirshleError> {
        let mut headers = HeaderMap::new();
        headers.insert("server", HeaderValue::from_static("Virshle"));
        let client = Client::builder()
            .default_headers(headers)
            .brotli(true)
            .connect_timeout(Duration::from_millis(1000))
            .pool_idle_timeout(Duration::from_millis(1000))
            .build()?;
        trace!("created reqwest client for kea_dhcp.");
        Ok(KeaMethods {
            client,
        })
    }
}
pub struct KeaMethods {
    client: Client,
}

impl KeaMethods {
    pub fn ip(&self) -> IpMethods<'_> {
        IpMethods { 
            api: &self,
            client: &self.client 
        }
    }
}

pub struct IpMethods<'a> {
    api: &'a KeaMethods,
    client: &'a Client,
}
impl IpMethods<'_> {
    pub fn get(&self) -> IpGetterMethods<'_> {
        IpGetterMethods {
            api: &self.api,
            client: &self.client 
        }
    }
}
pub struct IpGetterMethods<'a> {
    api: &'a KeaMethods,
    client: &'a Client,
}
#[bon]
impl IpGetterMethods<'_> {
    #[builder(
        finish_fn = exec, 
        on(String,into),
        on(Option<String>,into)
    )]
    pub async fn many(
        &mut self,
        inet6: bool, 
        inet4: bool,
        vm: Option<Vm>,
    ) -> Result<Vec<IpAddr>, VirshleError> {
        let leases = self.api.lease().get().many().maybe_vm(vm).inet6(inet6).inet4(inet4).exec().await?;
        let res: Vec<IpAddr> = leases.into_iter().map(|e| e.address).collect();
        Ok(res)
    }
}

impl KeaMethods {
    pub fn lease(&self) -> LeaseMethods<'_> {
        LeaseMethods { 
            api: &self,
            client: &self.client
        }
    }
    // UTILS
    //
    // Can't get leases by hostname without suffuring because of inconsistency in hostname storage between kea dhcp6 and kea dhcp4 servers.
    // (ipv6 -> with a dot "." AND ipv4 -> without dot)
    //
    // So we use the hardware address (MAC address) 
    // computed based on VM uuid..
    pub fn vm_to_args(&self, vm: &vm::display::VmTable) -> Vec<(String, String)> {
        let hwaddr = network::utils::uuid_to_mac(&vm.uuid).to_string();
        let args: Vec<(String, String)> = vec![
            ("hw-address".to_owned(), hwaddr)
            // ("hostname".to_owned(), hostname)
        ];
        args
    }
}

pub struct LeaseMethods<'a> {
    api: &'a KeaMethods,
    client: &'a Client,
}
#[bon]
impl LeaseMethods<'_> {
    /// Clean all leases.
    /// Remove lease if associated vm doesn't exist (in virshle database).
    #[builder(
        finish_fn = exec, 
        on(String,into),
        on(Option<String>,into)
    )]
    pub async fn clean(
        &mut self,
        inet6: bool, 
        inet4: bool,
    ) -> Result<(), VirshleError> {

        // Get vms
        let vms: Vec<String> = Vm::database()
            .await?
            .many()
            .get()
            .await?
            .iter()
            .map(|e| e.name.clone())
            .collect();

        // Get leases
        let mut leases = self.get().many().inet6(true).inet4(true).exec().await?;

        // Remove leases if no corresponding vm name
        leases = leases
            .into_iter()
            .filter(|e|
                !vms.contains(
                    &e.vm_name().suffix("vm").extract().unwrap()
                )
            )
            .map(|e| e.to_owned())
            .collect();

        self.delete()
            .many()
            .leases(leases)
            .inet6(inet6)
            .inet4(inet4)
            .exec()
            .await?;

        Ok(())
    }
}

impl LeaseMethods<'_> {
    pub fn get(&self) -> LeaseGetterMethods<'_> {
        LeaseGetterMethods { 
            api: self.api, 
            client: self.client 
        }
    }
}
pub struct LeaseGetterMethods<'a> {
    api: &'a KeaMethods,
    client: &'a Client,
}
#[bon]
impl LeaseGetterMethods<'_> {

    /// Default behavior: get all ipv6 leases.
    #[builder(
        finish_fn = exec, 
        on(String,into),
        on(Option<String>,into)
    )]
    pub async fn many(
        &mut self,
        inet6: bool, 
        inet4: bool,
        vm: Option<Vm>,
    ) -> Result<Vec<Lease>, VirshleError> {
        // Default command: get all ipv6 leases.
        let default_cmd = KeaCommand {
            command: "lease6-get-all".to_owned(),
            service: vec!["dhcp6".to_owned()],
            arguments: None,
        };

        let mut cmds: Vec<KeaCommand> = vec![];
        if inet4 {
            let mut cmd = KeaCommand {
                command: "lease4-get-all".to_owned(),
                service: vec!["dhcp4".to_owned()],
                ..default_cmd.clone()
            };
            // Get leases for a specified Vm.
            if let Some(ref vm) = vm {

                // DEV WARNING: 
                // Inconsistency in hostname storage between kea dhcp6 and dhcp4 :
                // ipv6 -> with a trailing dot "vm.random." 
                // ipv4 -> without trailing dot "vm.random"
                // let hostname = vm.name.clone();
                // let args: HashMap<String, String> = HashMap::from([
                //     ("hostname".to_owned(), hostname)
                // ]);
                // cmd = KeaCommand {
                //     command: cmd.command.replace("all", "by-hostname"),
                //     arguments: Some(args),
                //     ..cmd.clone()
                // };
                
                // Alternative:
                let hwaddr = network::utils::uuid_to_mac(&vm.uuid).to_string();
                let args: HashMap<String, String> = HashMap::from([
                    ("hw-address".to_owned(), hwaddr)
                ]);
                cmd = KeaCommand {
                    command: cmd.command.replace("all", "by-hw-address"),
                    arguments: Some(args),
                    ..cmd.clone()
                };
            }
            cmds.push(cmd)
        }
        if inet6 {
            let mut cmd = KeaCommand {
                command: "lease6-get-all".to_owned(),
                service: vec!["dhcp6".to_owned()],
                ..default_cmd.clone()
            };
            // Get leases for a specified Vm.
            if let Some(ref vm) = vm {

                // DEV WARNING: 
                // Inconsistency in hostname storage between kea dhcp6 and dhcp4 :
                // ipv6 -> with a trailing dot "vm.random." 
                // ipv4 -> without trailing dot "vm.random"
                // let hostname = vm.name.clone() + ".";
                // let args: HashMap<String, String> = HashMap::from([
                //     ("hostname".to_owned(), hostname)
                // ]);
                // cmd = KeaCommand {
                //     command: cmd.command.replace("all", "by-hostname"),
                //     arguments: Some(args),
                //     ..cmd.clone()
                // };

                // Alternative:
                let duid = network::utils::uuid_to_duid(&vm.uuid);
                let args: HashMap<String, String> = HashMap::from([
                    ("duid".to_owned(), duid)
                ]);
                cmd = KeaCommand {
                    command: cmd.command.replace("all", "by-duid"),
                    arguments: Some(args),
                    ..cmd.clone()
                };
            }
            cmds.push(cmd)
        }

        let mut leases: Vec<Lease> = vec![];
        for cmd in cmds {
            let response: Vec<RestResponse> = self.client
                .post("http://localhost:5547")
                .json(&Some(cmd.clone()))
                .send()
                .await?
                .json()
                .await?;
            // println!("{:#?}", response);
            leases.extend(RestResponse::to_leases(response)?);
        }
        Ok(leases)
    }

}


impl LeaseMethods<'_> {
    pub fn delete(&self) -> LeaseDeleteMethods<'_> {
        LeaseDeleteMethods { 
            api: self.api,
            client: self.client,
        }
    }
}
pub struct LeaseDeleteMethods<'a> {
    api: &'a KeaMethods,
    client: &'a Client,
}
#[bon]
impl LeaseDeleteMethods<'_> {
    #[builder(
        finish_fn = exec, 
        on(String,into),
        on(Option<String>,into)
    )]
    pub async fn one(
        &mut self,
        lease: Lease,
    ) -> Result<(), VirshleError> {
        let args: HashMap<String, String> = HashMap::from([
            ("ip-address".to_owned(), lease.address.to_string()),
            // subnet_id is optional.
            // ("subnet-id".to_owned(), lease.subnet_id.to_string()),
        ]);
        let cmd = KeaCommand {
            command: "lease4-del".to_owned(),
            service: vec!["dhcp4".to_owned()],
            arguments: Some(args),
        };
        let response = self.client
            .post("http://localhost:5547")
            .json(&Some(cmd.clone()))
            .send()
            .await?;
        Ok(())
    }
    #[builder(
        finish_fn = exec, 
        on(String,into),
        on(Option<String>,into)
    )]
    pub async fn many(
        &mut self,
        inet6: bool, 
        inet4: bool,
        leases: Vec<Lease>,
    ) -> Result<(), VirshleError> {
        for e in leases {
            self.one().lease(e).exec().await?;
        }
        Ok(())
    }
}


// Kea REST API types
//
#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct RestResponse {
    arguments: Option<RestLeasesResponse>,
    result: u64,
}
impl RestResponse {
    pub fn to_leases(response: Vec<RestResponse>) -> Result<Vec<Lease>, VirshleError> {
        let mut leases: Vec<Lease> = vec![];
        if let Some(inside) = response.first() {
            if let Some(arguments) = &inside.arguments {
                leases = arguments
                    .leases
                    .clone()
                    .into_iter()
                    .map(|e| e.into())
                    .collect();
            }
        }
        Ok(leases)
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct RestLeasesResponse {
    leases: Vec<RawLease>,
}
#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum RawLease {
    V6(Raw6Lease),
    V4(Raw4Lease),
}
impl Into<Lease> for RawLease {
    fn into(self) -> Lease {
        (&self).into()
    }
}
impl Into<Lease> for &RawLease {
    fn into(self) -> Lease {
        match self {
            RawLease::V6(v) => v.into(),
            RawLease::V4(v) => v.into(),
        }
    }
}
#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct Raw4Lease {
    #[serde(rename = "ip-address")]
    address: Ipv4Addr,
    #[serde(default, rename = "hw-address")]
    hwaddr: Option<String>, // MacAddr
    #[serde(rename = "valid-lft")]
    valid_lifetime: u64,
    #[serde(default)]
    hostname: Option<String>,
    state: u64,
    #[serde(rename = "subnet-id")]
    subnet_id: u64,
    #[serde(flatten)]
    other: serde_json::Value,
}
#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct Raw6Lease {
    #[serde(rename = "ip-address")]
    address: Ipv6Addr,
    #[serde(default, rename = "hw-address")]
    hwaddr: Option<String>, // MacAddr
    #[serde(rename = "valid-lft")]
    valid_lifetime: u64,
    #[serde(rename = "type")]
    _type: String,
    #[serde(default)]
    hostname: Option<String>,
    state: u64,
    #[serde(rename = "subnet-id")]
    subnet_id: u64,
    #[serde(flatten)]
    other: serde_json::Value,
}

impl Into<Lease> for Raw6Lease {
    fn into(self) -> Lease {
        (&self).into()
    }
}
impl Into<Lease> for &Raw6Lease {
    fn into(self) -> Lease {
        let mut hostname: String = "default".to_owned();
        if let Some(val) = &self.hostname {
            if let Some(val) = val.strip_suffix(".") {
                hostname = val.to_owned();
            }
            hostname = hostname.to_owned();
        }
        let macaddr: String = if let Some(hwaddr) = &self.hwaddr {
            hwaddr.to_owned()
        } else {
            MacAddr6::nil().to_string()
        };
        Lease {
            address: IpAddr::V6(self.address),
            hostname,
            mac: MacAddr6::from_str(&macaddr).unwrap(),
        }
    }
}
impl Into<Lease> for Raw4Lease {
    fn into(self) -> Lease {
        (&self).into()
    }
}
impl Into<Lease> for &Raw4Lease {
    fn into(self) -> Lease {
        let mut hostname: String = "default".to_owned();
        if let Some(val) = &self.hostname {
            if let Some(val) = val.strip_suffix(".") {
                hostname = val.to_owned();
            }
            hostname = hostname.to_owned();
        }
        let mut macaddr: String = MacAddr6::nil().to_string();
        if let Some(hwaddr) = &self.hwaddr {
            if !hwaddr.is_empty() {
                macaddr = hwaddr.to_owned();
            }
        }
        Lease {
            address: IpAddr::V4(self.address),
            hostname,
            mac: MacAddr6::from_str(&macaddr).unwrap(),
        }
    }
}

#[serde_with::skip_serializing_none]
#[derive(Default, Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct KeaCommand {
    command: String,
    service: Vec<String>,
    arguments: Option<HashMap<String, String>>,
}
#[serde_with::skip_serializing_none]
#[derive(Default, Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct KeaBulkCommand {
    command: String,
    service: Vec<String>,
    arguments: Option<HashMap<String, Vec<HashMap<String, String>>>>,
}

#[cfg(test)]
mod kea_dhcp_test {
    use super::*;
    use crate::config::Config;
    use crate::utils::testing;
    use pretty_assertions::assert_eq;

    #[tokio::test]
    async fn default_dhcp_cli() -> Result<()> {
        let api = KeaDhcp::default().api()?;
        Ok(())
    }

    #[tokio::test]
    async fn read_leases6() -> Result<()> {
        testing::tracer()
            .verbosity(tracing::Level::DEBUG)
            .db(false)
            .set()?;

        // let config = Config::get()?;
        // let mut cli = KeaDhcp::new().config(config).build().await?;
        let api = KeaDhcp::default().api()?;
        let res = api.lease().get().many().inet4(true).inet6(true).exec().await?;
        println!("{:#?}", res);

        Ok(())
    }
}
