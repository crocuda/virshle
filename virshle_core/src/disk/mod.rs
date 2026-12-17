/// This crate contains every utilies to manage Virtual Machine disks.
mod utils;

// Struct
use crate::hypervisor::vm::{InitData, Vm};

// Filesystem
// use tokio::fs::{self, File};
// use tokio::io::AsyncWrite;
use std::io::Write;
use std::path::Path;

// Cloud Hypervisor

use serde::{Deserialize, Serialize};

// Error Handling
use miette::Result;
use virshle_error::{LibError, VirshleError};

#[derive(Default, Debug, Serialize, Deserialize, Clone, Eq, PartialEq, Hash)]
pub struct Disk {
    pub name: String,
    pub path: String,
    pub readonly: Option<bool>,
}
impl Disk {
    pub fn get_size(&self) -> Result<u64, VirshleError> {
        let path = Path::new(&self.path);
        if path.exists() && path.is_file() {
            let metadata = std::fs::metadata(path)?;
            let size = metadata.len();
            Ok(size)
        } else {
            Err(LibError::builder()
                .msg("Counldn't get disk file size.")
                .help("Disk doesn't exist or is unreachable")
                .build()
                .into())
        }
    }
}
impl TryInto<display::DiskTable> for Disk {
    type Error = VirshleError;
    fn try_into(self) -> Result<display::DiskTable, Self::Error> {
        (&self).try_into()
    }
}
impl TryInto<display::DiskTable> for &Disk {
    type Error = VirshleError;
    fn try_into(self) -> Result<display::DiskTable, Self::Error> {
        let table = display::DiskTable {
            name: self.name.clone(),
            path: self.path.clone(),
            size: self.get_size().ok(),
            readonly: self.readonly,
        };
        Ok(table)
    }
}

/// An ephemeral disk that is mounted/unmounted to VM on boot.
/// to provision with custom user_data.
#[derive(Debug, Eq, PartialEq)]
pub struct InitDisk<'a> {
    pub vm: &'a Vm,
}
impl<'a> From<&'a InitDisk<'a>> for Disk {
    fn from(e: &InitDisk) -> Self {
        let disk_dir = e.vm.get_disks_dir().unwrap();
        let path = format!("{disk_dir}/pipelight-init");
        Self {
            name: "init".to_owned(),
            path,
            // readonly: Some(true),
            ..Default::default()
        }
    }
}
impl InitDisk<'_> {
    /// Write pipelight configuration file to init disk.
    pub fn write_init_files(&self, init_data: &InitData) -> Result<&Self, VirshleError> {
        let mount_dir = self.vm.get_mount_dir()?;
        let target = format!("{mount_dir}/pipelight-init/pipelight.toml");

        // Remove old pipeline
        let path = Path::new(&target);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        // Write file to disk
        let p_config = init_data.to_pipelight_toml_config()?;
        let bytes = p_config.as_bytes();
        let mut file = std::fs::File::create(path)?;
        file.write_all(bytes)?;

        Ok(self)
    }
    /// Create an init disk on host filesystem.
    pub fn create(&self) -> Result<&Self, VirshleError> {
        let disk_dir = self.vm.get_disks_dir()?;
        let source = format!("{disk_dir}/pipelight-init");
        utils::make_empty_file(&source)?;
        utils::format_to_vfat(&source)?;
        Ok(self)
    }
    /// Mount the disk to specific directory in order to write user_data.
    pub fn mount(&self) -> Result<&Self, VirshleError> {
        let disk_dir = self.vm.get_disks_dir()?;
        let source = format!("{disk_dir}/pipelight-init");
        let mount_dir = self.vm.get_mount_dir()?;
        let target = format!("{mount_dir}/pipelight-init");
        utils::mount(&source, &target)?;
        Ok(self)
    }
    /// Unmount the disk once user_data have been written.
    pub fn umount(&self) -> Result<&Self, VirshleError> {
        let mount_dir = self.vm.get_mount_dir()?;
        let target = format!("{mount_dir}/pipelight-init");
        utils::umount(&target)?;
        Ok(self)
    }
}

pub mod display {
    use serde::{Deserialize, Serialize};

    use crate::utils::display::{display_some_bool, display_some_bytes};

    use human_bytes::human_bytes;
    use tabled::{Table, Tabled, settings::Style};

    // Error Handling
    use miette::Result;
    use virshle_error::VirshleError;

    #[derive(
        Default, Debug, Serialize, Deserialize, Clone, Ord, PartialOrd, Eq, PartialEq, Tabled,
    )]
    pub struct DiskTable {
        pub name: String,
        pub path: String,
        #[tabled(display = "display_some_bytes")]
        pub size: Option<u64>,
        #[tabled(display = "display_some_bool")]
        pub readonly: Option<bool>,
    }

    impl DiskTable {
        pub fn from_vec(e: &Vec<super::Disk>) -> Result<Vec<Self>, VirshleError> {
            let mut res = vec![];
            for disk in e {
                let table: DiskTable = disk.try_into()?;
                res.push(table);
            }
            Ok(res)
        }
        pub fn from_template(e: &super::parse::DiskTemplate) -> Result<Self, VirshleError> {
            let info = DiskTable {
                name: e.name.clone(),
                path: e.path.clone(),
                size: e.get_size().ok(),
                readonly: e.readonly,
            };
            Ok(info)
        }
    }

    impl DiskTable {
        pub fn display_some_vec(disks: &Option<Vec<DiskTable>>) -> String {
            let mut res = "".to_owned();
            if let Some(disks) = disks {
                let mut summary: Vec<String> = vec![];
                for e in disks {
                    if let Some(size) = e.size {
                        let size = human_bytes(size as f64);

                        let oneline = format!("{} -> {} ({size})", e.name, e.path);
                        summary.push(oneline);
                    } else {
                        let oneline = format!("{} -> {}", e.name, e.path);
                        summary.push(oneline);
                    }
                }
                res = summary.join("\n");
            }
            res
        }
        pub fn display_some_vec_short(disks: &Option<Vec<DiskTable>>) -> String {
            let mut res = "".to_owned();
            if let Some(disks) = disks {
                let mut summary: Vec<String> = vec![];
                for e in disks {
                    if let Some(size) = e.size {
                        let size = human_bytes(size as f64);

                        let oneline = format!("{} ({size})", e.name);
                        summary.push(oneline);
                    } else {
                        let oneline = format!("{}", e.name,);
                        summary.push(oneline);
                    }
                }
                res = summary.join("\n");
            }
            res
        }
    }
}

pub mod parse {

    use serde::{Deserialize, Serialize};
    use std::convert::Into;
    use std::path::Path;

    // Error Handling
    use miette::Result;
    use tracing::error;
    use virshle_error::{LibError, VirshleError};

    #[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
    pub struct DiskTemplate {
        pub name: String,
        pub path: String,
        pub readonly: Option<bool>,
    }
    impl DiskTemplate {
        pub fn get_size(&self) -> Result<u64, VirshleError> {
            let source = Self::shellexpand(&self.path)?;
            let path = Path::new(&source);
            if path.exists() && path.is_file() {
                let metadata = std::fs::metadata(path)?;
                let size = metadata.len();
                Ok(size)
            } else {
                Err(LibError::builder()
                    .msg("Counldn't get disk file size.")
                    .help("Disk doesn't exist or is unreachable")
                    .build()
                    .into())
            }
        }
        /// Expand tild "~" in file path.
        pub fn shellexpand(relpath: &str) -> Result<String, VirshleError> {
            let source: String = match relpath.starts_with("~") {
                false => relpath.to_owned(),
                true => relpath.replace("~", dirs::home_dir().unwrap().to_str().unwrap()),
            };

            let path = Path::new(&source);
            if path.exists() {
                Ok(source)
            } else {
                let message = format!("Couldn't find file {:#?} expended to {:#?}.", relpath, path);
                error!("{:#?}", message);
                let err = LibError::builder()
                    .msg(&message)
                    .help("Are you sure the file exist?")
                    .build();
                return Err(err.into());
            }
        }
    }
    impl TryInto<super::Disk> for &DiskTemplate {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Disk, Self::Error> {
            let disk = super::Disk {
                name: self.name.to_owned(),
                path: self.path.to_owned(),
                readonly: self.readonly,
            };
            Ok(disk)
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[tokio::test]
    async fn test_init_disk() -> Result<()> {
        let vms = Vm::database().await?.many().get().await?;
        let mut vm = vms.first().unwrap().to_owned();

        let init_disk = InitDisk { vm: &mut vm };
        let init_data = InitData::default();
        init_disk
            .create()?
            .mount()?
            .write_init_files(&init_data)?
            .umount()?;

        // println!("{:#?}", res);
        Ok(())
    }
}
