use super::peer;
use crate::config::{Config, VmTemplate};
use crate::hypervisor::{Vm, vm};
use crate::hypervisor::{vm::UserData, vmm::types::VmState};
use tokio::task::JoinError;

use bon::bon;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

// Error
use miette::Result;
use tracing;
use virshle_error::{LibError, VirshleError, WrapError};

pub use pipelight_exec::Status;

#[remoc::rtc::remote(tracing)]
pub trait VmMethods {
    /// Ping node (Test if node is up)
    #[tracing(level = "info")]
    async fn ping(&self) -> Result<(), VirshleError>;
}

impl VmMethods for Vm {
    async fn ping(&self) -> Result<(), VirshleError> {
        Ok(())
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct VmCrudStruct;
impl VmCrudStruct {
    pub fn get(&self) -> VmGetterStruct {
        VmGetterStruct::default()
    }
    pub fn create(&self) -> VmCreateStruct {
        VmCreateStruct::default()
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct VmGetterStruct;
#[remoc::rtc::remote(tracing)]
pub trait VmGetterMethods {
    async fn one_by_id(&self, id: u64) -> Result<Vm, VirshleError>;
    async fn one_by_uuid(&self, uuid: Uuid) -> Result<Vm, VirshleError>;
    async fn one_by_name(&self, name: String) -> Result<Vm, VirshleError>;
    async fn many_by_state(&self, state: VmState) -> Result<Vec<Vm>, VirshleError>;
    async fn many_by_account_uuid(&self, account_uuid: Uuid) -> Result<Vec<Vm>, VirshleError>;
}
impl VmGetterMethods for VmGetterStruct {
    async fn one_by_id(&self, id: u64) -> Result<Vm, VirshleError> {
        let vm = Vm::database().await?.one().id(id).get().await?;
        Ok(vm)
    }
    async fn one_by_uuid(&self, uuid: Uuid) -> Result<Vm, VirshleError> {
        let vm = Vm::database()
            .await?
            .one()
            .uuid(uuid.to_owned())
            .get()
            .await?;
        Ok(vm)
    }
    async fn one_by_name(&self, name: String) -> Result<Vm, VirshleError> {
        let vm = Vm::database().await?.one().name(name).get().await?;
        Ok(vm)
    }
    async fn many_by_state(&self, state: VmState) -> Result<Vec<Vm>, VirshleError> {
        let vms = Vm::database()
            .await?
            .many()
            .state(state.to_owned())
            .get()
            .await?;
        Ok(vms)
    }
    async fn many_by_account_uuid(&self, account_uuid: Uuid) -> Result<Vec<Vm>, VirshleError> {
        let vms = Vm::database()
            .await?
            .many()
            .account_uuid(account_uuid)
            .get()
            .await?;
        Ok(vms)
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct VmCreateStruct;
#[remoc::rtc::remote(tracing)]
pub trait VmCreateMethods {
    async fn one(
        &self,
        template_name: Option<String>,
        user_data: Option<UserData>,
    ) -> Result<Vm, VirshleError>;
    async fn many(
        &self,
        /// Create n times the same Vm.
        n: Option<u8>,
        template: Option<String>,
        user_data: Option<UserData>,
    ) -> Result<Vec<Vm>, VirshleError>;
}
impl VmCreateMethods for VmCreateStruct {
    async fn one(
        &self,
        template_name: Option<String>,
        user_data: Option<UserData>,
    ) -> Result<Vm, VirshleError> {
        match template_name {
            Some(name) => {
                let config = Config::get()?;
                let template = VmTemplate::get_by_name(&config, &name)?;
                let mut vm: Vm = template.try_into()?;

                // Safeguard before creating.
                // Peer::can_create_vm(&template).await?;

                // Warning when no user-data provided.
                match user_data {
                    Some(_) => {}
                    None => {
                        let err = LibError::builder()
                            .msg("Couldn't create Vm.")
                            .help("No user_data provided.")
                            .build();
                        tracing::warn!("{:#?}", err);
                        // Err(err.into())
                    }
                }

                let vm = vm.create(user_data).await?;
                Ok(vm)
            }
            None => Err(LibError::builder()
                .msg("Couldn't create Vm.")
                .help("No valid template provided.")
                .build()
                .into()),
        }
    }
    // TODO: Return Status + Reason
    // Add some reason to the operation state.
    //
    /// Return a VmTable (Vm informations at a specific timestamp).
    /// It is not possible to return a Result through Json, so we return a tuple
    /// of Vm info and the operation State
    async fn many(
        &self,
        ntimes: Option<u8>,
        template_name: Option<String>,
        user_data: Option<UserData>,
    ) -> Result<Vec<Vm>, VirshleError> {
        if let Some(name) = template_name
            && let Some(ntimes) = ntimes
        {
            let config = Config::get()?;
            let template = VmTemplate::get_by_name(&config, &name)?;
            let mut tasks = vec![];
            for i in 0..ntimes {
                // Peer::can_create_vm(&template).await?;
                let vm: Vm = template.clone().try_into()?;
                tasks.push(tokio::spawn({
                    let user_data = user_data.clone();
                    async move {
                        let mut vm = vm.clone();
                        vm.create(user_data).await
                    }
                }));
            }
            let results: Vec<Result<Result<Vm, VirshleError>, JoinError>> =
                futures::future::join_all(tasks).await;
            let mut res: Vec<Vm> = vec![];
            for result in results {
                match result? {
                    Ok(vm) => res.push(vm),
                    Err(_) => {}
                }
            }
            Ok(res)
        } else {
            Err(LibError::builder()
                .msg("Couldn't create Vm.")
                .help("No valid template provided")
                .build()
                .into())
        }
    }
}
