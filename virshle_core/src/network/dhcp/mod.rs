pub mod kea;

// Reexports
pub use kea::KeaDhcp;

use bon::bon;
use rand::prelude::*;
use serde::{Deserialize, Serialize};

use ipnet::{IpAddrRange, IpNet, Ipv4AddrRange, Ipv6AddrRange};
use macaddr::MacAddr6;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

use crate::config::Config;

//Database
use crate::database;
use crate::database::connect_db;
use sea_orm::ColumnTrait;
use sea_orm::{prelude::*, query::*};

// Error handling
use miette::Result;
use virshle_error::{LibError, VirshleError};

/// A trait that every dhcp provider must implement for compatiblity with virshle.
pub trait DhcpMethods {
    fn delete_leases() -> Result<Vec<Lease>, VirshleError>;
    fn get_leases() -> Result<(), VirshleError>;
    /// Clean all leases.
    /// Remove lease if associated vm doesn't exist (in virshle database).
    fn clean_leases() -> Result<(), VirshleError>;
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dhcp {
    Mock(MockDhcp),
    Kea(KeaDhcp),
}

#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
pub struct Lease {
    pub address: IpAddr,
    pub hostname: String,
    pub mac: MacAddr6,
}
#[bon]
impl Lease {
    /// Extract the original vm name,
    /// from kea (unconsistent) hostnames in dhcp records
    #[builder(
        finish_fn = extract,
        on(String,into),
        on(Option<String>,into)
    )]
    pub fn vm_name(&self, suffix: Option<String>) -> Result<String, VirshleError> {
        let vm_name = match self.address {
            IpAddr::V4(_) | IpAddr::V6(_) => {
                let mut name = self.hostname.clone();
                if let Some(suffix) = suffix {
                    if let Some(val) = name.strip_suffix(&suffix) {
                        name = val.to_owned()
                    }
                }
                name = name.trim_end_matches('.').to_owned();
                name
            }
        };
        Ok(vm_name)
    }
    /// Extract the associated full domain name (ex: test.vm),
    /// from the kea dhcp records.
    #[builder(
        finish_fn = extract,
        on(String,into),
        on(Option<String>,into)
    )]
    pub fn domain_name(
        &self,
        suffix: Option<String>,
        vm_name: &str,
    ) -> Result<String, VirshleError> {
        let mut domain = vm_name.to_owned();
        if let Some(suffix) = &suffix {
            domain += ".";
            domain += suffix;
        }
        match self.address {
            IpAddr::V4(_) => {}
            IpAddr::V6(_) => {
                domain += ".";
            }
        };
        Ok(domain)
    }
}

/// I don't even what this struct is for.
#[derive(Default, Debug, Clone, Deserialize, Serialize)]
pub struct MockDhcp {
    pub pool: HashMap<String, IpPool>,
}
#[bon]
impl MockDhcp {
    #[builder(
        start_fn = new,
        finish_fn = build
    )]
    pub fn _new(config: &Config) -> Result<MockDhcp, VirshleError> {
        let mut res = MockDhcp::default();
        if let Some(config) = &config.dhcp {
            match config {
                Dhcp::Kea(_) => {}
                Dhcp::Mock(e) => {}
                // Dhcp::Mock(e) => res = e.into(),
            };
        }
        Ok(res)
    }
}
impl MockDhcp {
    pub async fn delete_leases(vm_id: i32) -> Result<(), VirshleError> {
        let db = connect_db().await?;
        database::prelude::Lease::delete_many()
            .filter(database::entity::lease::Column::VmId.eq(vm_id))
            .exec(&db)
            .await?;
        Ok(())
    }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IpPool {
    subnet: IpNet,
    range: [IpAddr; 2],
}
impl IpPool {
    pub fn get_mask(&self) -> Result<IpAddr, VirshleError> {
        let default_mask = IpAddr::V6(Ipv6Addr::from_str("ffff:ffff:ffff:ffff::").unwrap());
        Ok(default_mask)
    }
    pub async fn is_ip_already_leased(ip_addr: &IpAddr) -> Result<bool, VirshleError> {
        let db = connect_db().await?;
        let lease = database::lease::Entity::find()
            .filter(database::entity::lease::Column::Ip.eq(ip_addr.to_string()))
            .one(&db)
            .await?;
        Ok(lease.is_some())
    }
    /*
     * Get a random an unused ip.
     */
    pub async fn get_random_unleased_ip(&self) -> Result<IpAddr, VirshleError> {
        // Parse range from configuration
        let range: IpAddrRange;
        match self.subnet {
            IpNet::V6(subnet) => {
                match self.range {
                    [IpAddr::V6(start), IpAddr::V6(end)] => {
                        range = IpAddrRange::from(Ipv6AddrRange::new(start, end));
                    }
                    _ => {
                        return Err(LibError::builder()
                            .msg("Bad pool configuration.")
                            .help("")
                            .build()
                            .into());
                    }
                };
            }
            IpNet::V4(subnet) => {
                match self.range {
                    [IpAddr::V4(start), IpAddr::V4(end)] => {
                        range = IpAddrRange::from(Ipv4AddrRange::new(start, end));
                    }
                    _ => {
                        return Err(LibError::builder()
                            .msg("Bad pool configuration.")
                            .help("")
                            .build()
                            .into());
                    }
                };
            }
        };

        // Get random ip from range
        match range.choose(&mut rand::rng()) {
            Some(i) => {
                if futures::executor::block_on(Self::is_ip_already_leased(&i))? {
                    return Err(LibError::builder()
                        .msg("Thir random ip has already been leased.")
                        .help("You are cursed. Rerun the command to have more luck.")
                        .build()
                        .into());
                } else {
                    return Ok(i);
                }
            }
            None => {
                return Err(LibError::builder()
                    .msg("Couldn't get a random ip.")
                    .help("shit!")
                    .build()
                    .into());
            }
        }
    }
}
pub struct MockDhcpLease {
    id: u64,
    vm_id: u64,
}
pub struct LeaseList {
    vm_id: u64,
    ip: Vec<IpNet>,
}

#[cfg(test)]
mod mock_dhcp_tests {
    use super::*;
    use ipnet::Ipv6Net;
    use miette::IntoDiagnostic;

    #[tokio::test]
    async fn get_dhcp_cli() -> Result<()> {
        let config = Config::get()?;
        let cli = MockDhcp::new().config(&config).build()?;
        Ok(())
    }

    #[tokio::test]
    async fn test_get_random_ip() -> Result<()> {
        let pool = IpPool {
            subnet: IpNet::V6(Ipv6Net::from_str("2001:db8::/64").into_diagnostic()?),
            range: [
                IpAddr::V6(Ipv6Addr::from_str("2001:db8::1ff").into_diagnostic()?),
                IpAddr::V6(Ipv6Addr::from_str("2001:db8::ffff").into_diagnostic()?),
            ],
        };
        let ip = pool.get_random_unleased_ip().await?;
        println!("{:#?}", ip);
        Ok(())
    }
}
#[cfg(test)]
mod kea_dhcp_tests {
    use super::*;
    use miette::IntoDiagnostic;
    use pretty_assertions::assert_eq;

    #[tokio::test]
    async fn extract_hostname_from_lease() -> Result<()> {
        let ipv4_lease = Lease {
            address: "172.10.0.1".parse().into_diagnostic()?,
            hostname: "default.vm".to_owned(),
            mac: "6e:47:a2:fb:06:78".parse().into_diagnostic()?,
        };
        let hostname_4 = ipv4_lease.vm_name().extract()?;

        let ipv6_lease = Lease {
            address: "2001:db8::1".parse().into_diagnostic()?,
            hostname: "default.vm.".to_owned(),
            mac: "6e:47:a2:fb:06:78".parse().into_diagnostic()?,
        };
        let hostname_6 = ipv6_lease.vm_name().extract()?;

        println!("{:#?}", hostname_6);
        assert_eq!(hostname_4, hostname_6);
        Ok(())
    }
}
