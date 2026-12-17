//!
//! A Virtual Machine definition.
//!
//! This structc is seldom used.
//! We usually create a VM from a base template and not from a pure definition.
//!
//! TIPS: Use it only to create a VM with specific needs.
//!
use crate::hypervisor::Vm;
use serde::{Deserialize, Serialize};
use std::fs;

// Error Handling
use miette::Result;
use virshle_error::{CastError, TomlError, VirshleError, WrapError};

#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
pub struct Definition {
    pub vm: Option<Vec<Vm>>,
}
impl Definition {
    pub fn from_file(file_path: &str) -> Result<Self, VirshleError> {
        let string = fs::read_to_string(file_path)?;
        Self::from_toml(&string)
    }
    pub fn from_toml(string: &str) -> Result<Self, VirshleError> {
        let res = toml::from_str::<Self>(&string);
        let item = match res {
            Ok(res) => res,
            Err(e) => {
                let err = CastError::TomlError(TomlError::new(e, &string));
                let err = WrapError::builder()
                    .msg("Couldn't convert definitions string to valid resources")
                    .help("")
                    .origin(err.into())
                    .build();
                return Err(err.into());
            }
        };
        Ok(item)
    }
    // Create
    pub async fn create_all(&mut self) -> Result<Self, VirshleError> {
        self.create_vms().await?;
        Ok(self.to_owned())
    }
    pub async fn create_vms(&mut self) -> Result<Self, VirshleError> {
        if let Some(vms) = &mut self.vm {
            for def in vms {
                def.create(None).await?;
            }
        }
        Ok(self.to_owned())
    }
    // Delete
    pub async fn delete_all(&mut self) -> Result<Self, VirshleError> {
        self.delete_vms().await?;
        Ok(self.to_owned())
    }
    pub async fn delete_vms(&mut self) -> Result<Self, VirshleError> {
        if let Some(ref mut vms) = self.vm {
            for vm in vms {
                vm.delete().await?;
            }
        }
        Ok(self.to_owned())
    }
    // Start
    pub async fn start_all(&mut self) -> Result<Self, VirshleError> {
        self.start_vms().await?;
        Ok(self.to_owned())
    }
    pub async fn start_vms(&mut self) -> Result<Self, VirshleError> {
        if let Some(vms) = &mut self.vm {
            for vm in vms {
                vm.start().exec().await?;
            }
        }
        Ok(self.to_owned())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::path::PathBuf;

    #[tokio::test]
    async fn set_vm_from_toml() -> Result<()> {
        let toml = r#"
            [[vm]]
            name = "default_xs"
            uuid = "402e13a9-9d29-7676-9c6e-101048f809a8"
            vcpu = 1
            vram = "2GiB"

            [[vm.net]]
            name = "default_tap"
            [vm.net.type.tap]
            ip = "192.168.200.1/24"
            mac = "22:60:ec:b7:7d:ed"

            [[vm.disk]]
            name = "os"
            path = "~/Iso/nixos.xxs.efi.img"
        "#;

        let mut def = Definition::from_toml(&toml)?;
        // Clean if existing definition.
        def.delete_all().await.ok();

        def.create_all().await?;
        def.delete_all().await?;

        Ok(())
    }
}
