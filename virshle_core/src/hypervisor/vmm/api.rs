use super::VmmMethods;

use crate::config::init::MANAGED_DIR;
use crate::hypervisor::{
    Vm,
    vmm::{NetConfig, VmConfig, VmInfoResponse, VmRemoveDeviceData, VmState},
};

// Http
use reqwest::{Client, StatusCode};

use std::path::Path;
use std::time;
use tokio::time::timeout;

// Error Handling
use miette::Result;
use tracing::{debug, error, trace};
use virshle_error::{LibError, VirshleError};

// Convenience methods on top of raw simple cloud-hypervisor API methods.
impl VmmMethods<'_> {
    /// Return vm vsocket path for host guest (ssh) communication.
    /// Return vm socket path for ch REST API communication.
    pub fn get_socket_path(&self) -> Result<String, VirshleError> {
        let path = format!("{MANAGED_DIR}/vm/{}/ch.sock", self.vm.uuid);
        Ok(path)
    }
    pub async fn wait_until_socket_up(&self) -> Result<(), VirshleError> {
        let time: u64 = 2000;
        timeout(
            time::Duration::from_millis(time),
            self._wait_until_socket_up(),
        )
        .await
        .map_err(|e| {
            LibError::builder()
                .msg(&e.to_string())
                .help(&format!("Ch process not found before timeout ({time}ms)."))
                .build()
        })?;
        Ok(())
    }
    async fn _wait_until_socket_up(&self) -> Result<(), VirshleError> {
        // Wait until socket is created
        let socket = &self.get_socket_path()?;
        let path = Path::new(socket);
        while !path.exists() {
            tokio::time::sleep(tokio::time::Duration::from_millis(25)).await;
        }
        Ok(())
    }

    pub async fn ensure_networks(&mut self) -> Result<(), VirshleError> {
        self._remove_networks().await?;
        self._add_networks().await?;
        Ok(())
    }
    /// Remove networks:
    /// - remove config from vmm process.
    /// This function does not remove network device from host.
    pub async fn _remove_networks(&mut self) -> Result<(), VirshleError> {
        let response: VmInfoResponse = self.api()?.info().await?;
        let config = response.config;
        if let Some(networks) = config.net {
            for e in networks {
                if let Some(id) = e.id {
                    self.api()?.remove_device(&id).await?;
                }
            }
        }
        Ok(())
    }
    /// Add networks:
    /// - push config to vmm process.
    /// This function does not create network on host.
    pub async fn _add_networks(&mut self) -> Result<(), VirshleError> {
        let config = VmConfig::from(self.vm).await?;
        if let Some(networks) = config.net {
            for e in networks {
                self.api()?.add_net(&e).await?;
            }
        }
        Ok(())
    }
}

impl VmmMethods<'_> {
    pub fn api(&self) -> Result<VmmApiMethods<'_>, VirshleError> {
        let client: Client = self.vm.try_into()?;
        // rest.base_url("/api/v1");
        Ok(VmmApiMethods {
            vm: self.vm,
            client,
        })
    }
}
pub struct VmmApiMethods<'a> {
    vm: &'a Vm,
    client: Client,
}
/// See cloud-hypervisor docs/api
/// Some methods doesn't expect any answer in body.
impl VmmApiMethods<'_> {
    /// If we can't establish connection to socket,
    /// this means cloud-hypervisor is dead.
    /// We should start a new viable process.
    pub async fn ping(&mut self) -> Result<(), VirshleError> {
        self.client
            .get("http://localhost/api/v1/vmm.ping")
            .send()
            .await?;
        Ok(())
    }
    /// Create the virtual machine process, but do not boot.
    pub async fn create(&mut self) -> Result<(), VirshleError> {
        self.ping().await?;
        let config = VmConfig::from(self.vm).await?;
        debug!("Pushing config to vmm: {:#?}", config);

        let endpoint = "/vm.create";
        let res = self
            .client
            .put("http://localhost/api/v1/vm.create")
            .json::<Option<VmConfig>>(&Some(config))
            .send()
            .await?;

        Ok(())
    }
    /// Get info about the vm as json.
    pub async fn info(&mut self) -> Result<VmInfoResponse, VirshleError> {
        // Safeguard
        self.ping().await?;
        let res: VmInfoResponse = self
            .client
            .get("http://localhost/api/v1/vm.info")
            .send()
            .await?
            .json()
            .await?;
        Ok(res)
    }
    /// Return vm state,
    /// or the default state if couldn't connect to vm.
    pub async fn state(&mut self) -> Result<VmState, VirshleError> {
        // Safeguard
        let endpoint = "/vm.info";
        let state: VmState;

        match self
            .client
            .get("http://localhost/api/v1/vm.info")
            .send()
            .await
        {
            Ok(res) => {
                state = match res.status() {
                    StatusCode::OK => {
                        let res: VmInfoResponse = res.json().await?;
                        res.state
                    }
                    StatusCode::INTERNAL_SERVER_ERROR => VmState::NotCreated,
                    _ => VmState::NotCreated,
                };
            }
            Err(e) => {
                // Endpoint or socket do not exist.
                trace!("{:#?}", e);
                state = VmState::NotCreated
            }
        };
        Ok(state)
    }
    /// Bring the virtual machine up.
    pub async fn boot(&mut self) -> Result<(), VirshleError> {
        // Safeguard
        self.ping().await?;
        let endpoint = "/vm.boot";
        let res = self
            .client
            .put("http://localhost/api/v1/vm.boot")
            .json::<()>(&())
            .send()
            .await?;

        if res.status().is_success() {
            let msg = &res.text().await?;
            trace!("{}", msg);
        } else {
            let err_msg = &res.text().await?;
            error!("{}", &err_msg);
            let message = "Couldn't boot vm.";
            return Err(LibError::builder()
                .msg(&message)
                .help(&err_msg)
                .build()
                .into());
        }
        Ok(())
    }
    #[tracing::instrument(skip_all)]
    pub async fn pause(&mut self) -> Result<(), VirshleError> {
        // Safeguard
        self.ping().await?;
        let res = self
            .client
            .put("http://localhost/api/v1/vm.pause")
            .json::<()>(&())
            .send()
            .await?;
        trace!("paused vm {}", self.vm.name);
        Ok(())
    }
    /// Delete the virtual machine process.
    pub async fn delete(&mut self) -> Result<(), VirshleError> {
        // Safeguard
        self.ping().await?;
        let res = self
            .client
            .put("http://localhost/api/v1/vm.delete")
            .json::<()>(&())
            .send()
            .await?;
        Ok(())
    }
    pub async fn shutdown(&mut self) -> Result<(), VirshleError> {
        // Safeguard
        self.ping().await?;
        let res = self
            .client
            .put("http://localhost/api/v1/vm.shutdown")
            .json::<()>(&())
            .send()
            .await?;
        Ok(())
    }
    /// Remove a device from Vm.
    pub async fn remove_device(&mut self, device_id: &str) -> Result<(), VirshleError> {
        // Safeguard
        self.ping().await?;
        let res = self
            .client
            .put("http://localhost/api/v1/vm.remvoe-device")
            .json::<Option<VmRemoveDeviceData>>(&Some(VmRemoveDeviceData {
                id: device_id.to_owned(),
            }))
            .send()
            .await?;
        trace!("{:#?}", res.text().await?);
        Ok(())
    }
    pub async fn add_net(&mut self, net_config: &NetConfig) -> Result<(), VirshleError> {
        // Safeguard
        self.ping().await?;
        let res = self
            .client
            .put("http://localhost/api/v1/vm.add-net")
            .json::<Option<NetConfig>>(&Some(net_config.to_owned()))
            .send()
            .await?;
        trace!("{:#?}", res.text().await?);
        Ok(())
    }
}
