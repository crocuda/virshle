pub mod from;
pub mod getters;
pub mod init;

// High level methods to orchestrate VMs.
pub mod crud;

// Methods
// Lower level methods for:
// - cloud hypervisor API.
// - database operations.
// - host network manipulation.
pub mod database;
pub mod networks;

// Reexports
pub use crate::config::{Config, UserData};
pub use display::VmTable;
pub use getters::VmInfo;
pub use init::{InitData, VmData};

// Time
use chrono::{NaiveDateTime, Utc};

// Serde
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

// Socket
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use uuid::Uuid;

use super::rand::random_name;
use crate::disk::{self, Disk};

use pipelight_exec::Process;

// Error Handling
use miette::Result;
use virshle_error::{CastError, TomlError, VirshleError};

use crate::config::init::MANAGED_DIR;

#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Hash)]
pub struct Vm {
    // id from sqlite database
    pub id: Option<u64>,
    pub name: String,
    pub vcpu: u64,
    pub vram: String,
    pub net: Option<Vec<VmNet>>,
    pub uuid: Uuid,
    pub disk: Vec<Disk>,

    // Date
    #[serde(skip)]
    pub created_at: NaiveDateTime,
    #[serde(skip)]
    pub updated_at: NaiveDateTime,

    /// Catch extra undefined fields
    #[serde(flatten)]
    pub other: serde_json::Value,
}

impl Default for Vm {
    fn default() -> Self {
        let now: NaiveDateTime = Utc::now().naive_utc();

        Self {
            id: None,
            name: random_name().unwrap(),
            vcpu: 1,
            // vram in Gib
            vram: "1GiB".to_owned(),
            net: None,
            uuid: Uuid::new_v4(),
            disk: vec![],

            // Date
            created_at: now,
            updated_at: now,

            other: serde_json::Value::Null,
        }
    }
}
impl Vm {
    /// Widden vsock permissions to allow ssh connection from the owning group.
    ///
    /// Socket is not created on ch proc start, but after vm boot.
    /// So this function is to be used after vm boot.
    async fn set_vsock_permissions(&self) -> Result<(), VirshleError> {
        // Wait until socket is created
        let socket = self.get_vsocket()?;
        let path = Path::new(&socket);
        while !path.exists() {
            tokio::time::sleep(tokio::time::Duration::from_millis(25)).await;
        }

        // Set loose permission on vsocket.
        #[cfg(not(debug_assertions))]
        {
            let mut perms = fs::metadata(&path)?.permissions();
            perms.set_mode(0o774);
            fs::set_permissions(&path, perms)?;
        }
        #[cfg(debug_assertions)]
        Process::new()
            .stdin(&format!("sudo chmod 774 {}", &socket))
            .run()?;
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Hash)]
pub struct VmNet {
    pub name: String,
    #[serde(rename = "type")]
    pub _type: NetType,
}
#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum NetType {
    Vhost(Vhost),
    Tap(Tap),
    // Can't pass macvtap through the Cloud-hypervisor http API.
    // Must be deprecated because actual ch implementation sucks!
    #[serde(rename = "macvtap")]
    MacVTap(Tap),
}
impl std::fmt::Display for NetType {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let string = match self {
            NetType::Vhost(v) => "vhost".to_owned(),
            NetType::Tap(v) => "tap".to_owned(),
            NetType::MacVTap(v) => "macvtap".to_owned(),
        };
        write!(f, "{}", string)
    }
}
#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Hash)]
pub struct Tap {
    // Set static mac address or random if none.
    pub mac: Option<String>,
    // Request a static ipv4 ip on the interface.
    pub ip: Option<String>,
}
#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Hash)]
pub struct Vhost {
    // Set static mac address or random if none.
    pub mac: Option<String>,
    // Request a static ipv4 ip on the interface.
    pub ip: Option<String>,
}

/// A partial Vm definition, with optional disk, network...
/// All those usually mandatory fields will be handled by virshle with
/// autoconfigured default.
#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
pub struct VmTemplate {
    pub name: String,
    pub vcpu: u64,
    pub vram: String,
    pub uuid: Option<Uuid>,
    pub disk: Option<Vec<disk::parse::DiskTemplate>>,
    pub net: Option<Vec<VmNet>>,
}

impl VmTemplate {
    pub fn get_by_name(config: &Config, name: &str) -> Result<VmTemplate, VirshleError> {
        config.template(name)
    }
    pub fn from_file(file_path: &str) -> Result<Self, VirshleError> {
        let string = std::fs::read_to_string(file_path)?;
        Self::from_toml(&string)
    }
    pub fn from_toml(string: &str) -> Result<Self, VirshleError> {
        let res = toml::from_str::<Self>(string);
        let item: Self = match res {
            Ok(res) => res,
            Err(e) => {
                let err = CastError::TomlError(TomlError::new(e, string));
                return Err(err.into());
            }
        };
        Ok(item)
    }
}
impl TryInto<Vm> for VmTemplate {
    type Error = VirshleError;
    fn try_into(self) -> Result<super::Vm, Self::Error> {
        (&self).try_into()
    }
}
impl TryInto<Vm> for &VmTemplate {
    type Error = VirshleError;
    fn try_into(self) -> Result<super::Vm, Self::Error> {
        let mut vm = super::Vm {
            vcpu: self.vcpu.clone(),
            vram: self.vram.clone(),
            net: self.net.clone(),
            ..Default::default()
        };
        vm.ensure_directories()?;
        create_disks(&self, &mut vm)?;
        Ok(vm)
    }
}

/// Copy template disks (if some)
/// to vm storage directory and set file permissions.
pub fn create_disks(template: &VmTemplate, vm: &mut super::Vm) -> Result<(), VirshleError> {
    if let Some(disks) = &template.disk {
        for disk in disks {
            let source = disk::parse::DiskTemplate::shellexpand(&disk.path)?;
            let filename = Path::new(&source)
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            let target = format!("{MANAGED_DIR}/vm/{}/disk/{}", vm.uuid, filename);

            // Create disk on host drive
            let file = std::fs::File::create(&target)?;
            std::fs::copy(&source, &target)?;

            // Set permissions
            let mut perms = std::fs::metadata(&target)?.permissions();
            perms.set_mode(0o766);
            std::fs::set_permissions(&target, perms)?;

            // Push disk path to vm def
            vm.disk.push(Disk {
                name: disk.name.clone(),
                path: target,
                readonly: Some(false),
            })
        }
    }
    Ok(())
}

impl VmTemplate {
    pub async fn display(items: Vec<Self>) -> Result<()> {
        let mut table: Vec<display::VmTemplateTable> = vec![];
        for e in items {
            let vm_template_table: display::VmTemplateTable = e.try_into()?;
            table.push(vm_template_table);
            // table.push(display::VmTemplateTable::from(&e)?);
        }

        // Default sort templates by vram size
        table.sort_by(|a, b| a.vram.cmp(&b.vram));

        display::VmTemplateTable::display(table).await?;
        Ok(())
    }
}
impl TryInto<display::VmTemplateTable> for VmTemplate {
    type Error = VirshleError;
    fn try_into(self) -> Result<display::VmTemplateTable, Self::Error> {
        (&self).try_into()
    }
}
impl TryInto<display::VmTemplateTable> for &mut VmTemplate {
    type Error = VirshleError;
    fn try_into(self) -> Result<display::VmTemplateTable, Self::Error> {
        (&*self).try_into()
    }
}
impl TryInto<display::VmTemplateTable> for &VmTemplate {
    type Error = VirshleError;
    fn try_into(self) -> Result<display::VmTemplateTable, Self::Error> {
        let disks: Option<Vec<disk::display::DiskTable>> = self.disk.clone().map(|e| {
            e.iter()
                .map(|e| disk::display::DiskTable::from_template(&e).unwrap())
                .collect()
        });
        let table = display::VmTemplateTable {
            name: self.name.to_owned(),
            vcpu: self.vcpu,
            vram: self.vram.clone(),
            disk: disks,
        };
        Ok(table)
    }
}

pub mod display {
    use crate::Peer;
    use crate::disk;
    use crate::hypervisor::{Vm, VmState};
    use crate::utils::display;

    // Time
    use chrono::{NaiveDateTime, TimeDelta, Utc};
    use indexmap::IndexMap;
    use std::net::IpAddr;
    use uuid::Uuid;

    use crate::disk::display::DiskTable;

    use serde::{Deserialize, Serialize};
    use tabled::{
        Table, Tabled,
        settings::{Style, disable::Remove, location::ByColumnName},
    };

    // Error Handling
    use log::{Level, log_enabled};
    use miette::Result;
    use virshle_error::VirshleError;

    /// A struct that is used to send VM info between peers and display VM info.
    /// Peers do not send the raw VM struct over the wire
    /// because it lacks a lot of dynamicaly retrievable informations.
    /// See it as a snapshot of vm X at time T.
    #[derive(Default, Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Tabled)]
    pub struct VmTable {
        #[tabled(display("display::display_id"))]
        pub id: Option<u64>,
        pub name: String,

        pub vcpu: u64,
        pub vram: String,

        #[tabled(display("VmState::display"))]
        pub state: VmState,

        #[tabled(display("DiskTable::display_some_vec_short"))]
        pub disk: Option<Vec<disk::display::DiskTable>>,
        #[tabled(display("display::display_ips"))]
        pub ips: Option<Vec<IpAddr>>,

        #[tabled(display("display::display_datetime"))]
        pub created_at: NaiveDateTime,
        #[tabled(display("display::display_datetime"))]
        pub updated_at: NaiveDateTime,

        pub uuid: Uuid,
        #[tabled(display("display::display_account_uuid"))]
        pub account_uuid: Option<Uuid>,
    }

    impl VmTable {
        pub fn display_age(&self) -> Result<String, VirshleError> {
            Ok(display::display_duration(&self.age()?))
        }
        pub fn age(&self) -> Result<TimeDelta, VirshleError> {
            let now: NaiveDateTime = Utc::now().naive_utc();
            let created = self.created_at;
            let age = now - created;
            Ok(age)
        }
    }
    impl VmTable {
        /// WARNONG: Can't be converted to TryInto or From trait because
        /// conversion is async.
        pub async fn from(vm: &Vm) -> Result<Self, VirshleError> {
            let tmp = vm.get_info().await?;

            let ips = tmp
                .leases
                .map(|inner| inner.iter().map(|e| e.address).collect());

            let table = VmTable {
                id: vm.id,
                name: vm.name.to_owned(),
                vcpu: vm.vcpu,
                vram: vm.vram.clone(),
                state: tmp.state,
                ips,
                disk: Some(disk::display::DiskTable::from_vec(&vm.disk)?),
                created_at: vm.created_at,
                updated_at: vm.updated_at,
                uuid: vm.uuid,
                account_uuid: tmp.account_uuid,
            };
            Ok(table)
        }
        pub async fn from_vec(vms: &Vec<Vm>) -> Result<Vec<Self>, VirshleError> {
            let mut table_vms = vec![];
            for vm in vms {
                let e = VmTable::from(&vm).await?;
                table_vms.push(e);
            }
            Ok(table_vms)
        }
    }

    impl VmTable {
        // Display vms by peer with table header.
        pub async fn display_by_peer(
            items: &IndexMap<Peer, Vec<VmTable>>,
        ) -> Result<(), VirshleError> {
            for (peer, table) in items {
                // let header = peer.header()?;
                // VmTable::display_w_header(table, &header);
            }
            Ok(())
        }
        pub fn display_w_header(items: &Vec<Self>, header: &str) -> Result<(), VirshleError> {
            println!("\n{}", header);
            Self::display(items);
            Ok(())
        }
        pub fn display(items: &Vec<Self>) -> Result<(), VirshleError> {
            let mut res = Table::new(items);

            // Ips
            let some_ips: Vec<_> = items
                .clone()
                .into_iter()
                .map(|e| e.ips)
                // Has some leases
                .filter(|e| e.is_some())
                .collect();
            if some_ips.is_empty() {
                res.with(Remove::column(ByColumnName::new("ips")));
            }

            // Account
            let some_account: Vec<_> = items
                .into_iter()
                .map(|e| e.account_uuid)
                // Belongs to an account
                .filter(|e| e.is_some())
                .collect();
            if some_account.is_empty() {
                res.with(Remove::column(ByColumnName::new("account_uuid")));
            }

            if log_enabled!(Level::Trace) {
            } else if log_enabled!(Level::Debug) {
            } else if log_enabled!(Level::Info) {
                res.with(Remove::column(ByColumnName::new("account_uuid")));
                res.with(Remove::column(ByColumnName::new("uuid")));
            } else if log_enabled!(Level::Warn) {
                res.with(Remove::column(ByColumnName::new("account_uuid")));
                res.with(Remove::column(ByColumnName::new("uuid")));
                res.with(Remove::column(ByColumnName::new("created_at")));
                res.with(Remove::column(ByColumnName::new("updated_at")));
            } else {
                // if log_enabled!(Level::Error)
                // or log not enabled
                res.with(Remove::column(ByColumnName::new("account_uuid")));
                res.with(Remove::column(ByColumnName::new("uuid")));
                res.with(Remove::column(ByColumnName::new("created_at")));
                res.with(Remove::column(ByColumnName::new("updated_at")));
                res.with(Remove::column(ByColumnName::new("disk")));
                res.with(Remove::column(ByColumnName::new("ips")));
            }
            res.with(Style::rounded());
            println!("{}", res);
            Ok(())
        }
    }

    #[cfg(test)]
    mod test {
        use super::*;
        use crate::utils::testing;
        use miette::IntoDiagnostic;

        #[test]
        fn try_display_state() -> Result<()> {
            println!("\n{}", &VmState::Running.display());
            Ok(())
        }
        #[tokio::test]
        async fn display_mock() -> Result<()> {
            testing::logger()
                .verbosity(tracing::Level::INFO)
                .db(false)
                .set()?;
            // Get vms
            let vms = vec![
                VmTable {
                    id: Some(0),
                    name: "TestOs".to_owned(),
                    vcpu: 2,
                    vram: "4GiB".to_owned(),
                    state: VmState::Created,
                    uuid: Uuid::new_v4(),
                    ips: None,
                    ..Default::default()
                },
                VmTable {
                    id: None,
                    name: "NixOs".to_owned(),
                    vcpu: 2,
                    vram: "4GiB".to_owned(),
                    state: VmState::Running,
                    uuid: Uuid::new_v4(),
                    ips: Some(vec!["2001:db8a::1".parse().into_diagnostic()?]),
                    ..Default::default()
                },
            ];
            println!("");
            VmTable::display(&vms)?;
            Ok(())
        }
    }
    #[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Tabled)]
    pub struct VmTemplateTable {
        pub name: String,
        pub vcpu: u64,
        pub vram: String,
        #[tabled(display("DiskTable::display_some_vec"))]
        pub disk: Option<Vec<DiskTable>>,
    }
    impl VmTemplateTable {
        pub fn display_w_header(items: Vec<Self>, header: &str) -> Result<(), VirshleError> {
            println!("\n{}", header);
            let mut res = Table::new(&items);
            res.with(Style::modern_rounded());
            println!("{}", res);
            Ok(())
        }
        pub async fn display(items: Vec<Self>) -> Result<()> {
            let mut res = Table::new(&items);
            res.with(Style::modern_rounded());
            println!("{}", res);
            Ok(())
        }
    }
}

#[cfg(test)]
mod test {

    use crate::hypervisor::{Vm, VmState};

    use super::*;
    use crate::utils::testing;
    use miette::IntoDiagnostic;
    use std::path::PathBuf;

    // #[tokio::test]
    async fn set_vm_from_file() -> Result<()> {
        // Get file
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("../templates/ch/vm/xs.toml");
        let path = path.display().to_string();

        let mut item = Vm::from_file(&path)?;
        item.create(None).await?;
        Ok(())
    }

    #[tokio::test]
    async fn set_vm() -> Result<()> {
        let mut item = Vm::default();
        item.create(None).await?;
        Ok(())
    }
    // #[tokio::test]
    async fn delete_vm() -> Result<()> {
        let item = Vm::default();
        item.shutdown().await?;
        Ok(())
    }

    #[test]
    fn try_display_state() -> Result<()> {
        println!("\n{}", &VmState::Running.display());
        Ok(())
    }
    #[tokio::test]
    async fn display_mock() -> Result<()> {
        testing::logger()
            .verbosity(tracing::Level::INFO)
            .db(false)
            .set()?;
        // Get vms
        let vms = vec![
            VmTable {
                id: Some(0),
                name: "TestOs".to_owned(),
                vcpu: 2,
                vram: "4GiB".to_owned(),
                state: VmState::Created,
                uuid: Uuid::new_v4(),
                ips: None,
                ..Default::default()
            },
            VmTable {
                id: None,
                name: "NixOs".to_owned(),
                vcpu: 2,
                vram: "4GiB".to_owned(),
                state: VmState::Running,
                uuid: Uuid::new_v4(),
                ips: Some(vec!["2001:db8a::1".parse().into_diagnostic()?]),
                ..Default::default()
            },
        ];
        println!("");
        VmTable::display(&vms)?;
        Ok(())
    }
}
