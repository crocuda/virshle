mod definition;
mod user_data;

/// Initialize system directories, network, database...
pub mod init;

// Reexport
pub use crate::Node;
pub use definition::Definition;

use crate::disk;

pub use crate::hypervisor::vm::{NetType, VmNet, VmTemplate};
pub use crate::network::dhcp::Dhcp;

pub use user_data::{Account, SshParams, User, UserData};

use crate::Peer;

use bon::bon;
use indexmap::IndexMap;
use std::convert::Into;

// Error Handling
use miette::Result;
use virshle_error::{LibError, VirshleError};

/// The main virshle cli and daemon configuration struct.
#[derive(Debug, Clone)]
pub struct Config {
    // Server
    /// The local node configuration
    pub node: Node,
    /// Vm templates
    pub templates: IndexMap<String, VmTemplate>,
    /// Network configuration
    pub dhcp: Option<Dhcp>,

    // Client
    /// List of remote node
    peers: IndexMap<String, Peer>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            node: Node::default(),
            peers: IndexMap::new(),
            templates: IndexMap::new(),
            dhcp: None,
        }
    }
}
// Getters
// #[bon]
impl Config {
    pub fn get() -> Result<Config, VirshleError> {
        let res: Config = parse::Config::get()?.try_into()?;
        Ok(res)
    }
    // /// Return self node AND remote nodes.
    // pub fn peers(&self) -> Result<IndexMap<String, Peer>, VirshleError> {
    //     let mut node_and_peers: IndexMap<String, Peer> = IndexMap::new();
    //     // if !self.node.passive {
    //     //     let node: Peer = (&self.node).into();
    //     //     node_and_peers.insert(node.alias.clone(), node.clone());
    //     // }
    //     node_and_peers.extend(self.peers.to_owned());
    //     Ok(node_and_peers)
    // }
    // /// Returns peer definition from its alias.
    // #[builder(
    //     finish_fn = get,
    //     on(String,into),
    //     on(Option<String>,into)
    // )]
    // pub fn peer(&self, alias: Option<String>) -> Result<Peer, VirshleError> {
    //     let peers = self.peers()?;
    //     match alias {
    //         Some(alias) => {
    //             match peers.get(&alias) {
    //                 Some(v) => Ok(v.to_owned()),
    //                 None => {
    //                     let aliases: Vec<String> = peers.into_keys().collect();
    //                     let aliases: String = aliases.join(",");
    //
    //                     let message = format!("Couldn't find node with alias: {:#?}", alias);
    //                     let help = format!("Available nodes are:\n[{aliases}]");
    //                     let err = LibError::builder().msg(&message).help(&help).build();
    //                     return Err(err.into());
    //                 }
    //             }
    //         }
    //         None => Ok(self.node.clone().into()),
    //     }
    // }
    /// Get template by name.
    pub fn template(&self, name: &str) -> Result<VmTemplate, VirshleError> {
        let res = self.templates.get(name);
        match res {
            Some(res) => Ok(res.to_owned()),
            None => {
                let message = format!("Couldn't find template {:#?}", name);
                let templates_name = self
                    .templates
                    .iter()
                    .map(|(name, _)| name.to_owned())
                    .collect::<Vec<String>>()
                    .join(",");
                let help = format!("Available templates are:\n[{templates_name}]");
                let err = LibError::builder().msg(&message).help(&help).build();
                Err(err.into())
            }
        }
    }
}

mod parse {

    use crate::grpc::{node, peer};
    use crate::hypervisor::vm::VmTemplate;
    use crate::network::dhcp;

    // Config
    use serde::{Deserialize, Serialize};
    use std::convert::TryInto;
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    // Error Handling
    use miette::{Error, Result};
    use tracing::{error, trace};
    use virshle_error::{CastError, TomlError, VirshleError, WrapError};

    /// Virshle configuration file structure.
    /// This struct is used for deserialization only.
    /// It then needs to be converted into a Config struct for in code usage.
    #[derive(Default, Debug, Clone, Deserialize, Serialize)]
    pub struct Config {
        // Server
        /// The optional local node configuration
        node: Option<node::parse::Node>,
        /// Vm templates
        pub template: Option<VmTemplate>,
        /// Network configuration
        pub dhcp: Option<dhcp::Dhcp>,
        // Client
        /// List of remote node
        peer: Option<Vec<peer::parse::Peer>>,
    }

    impl TryInto<super::Config> for Config {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Config, Self::Error> {
            (&self).try_into()
        }
    }
    impl TryInto<super::Config> for &Config {
        type Error = VirshleError;
        #[tracing::instrument(skip_all)]
        fn try_into(self) -> Result<super::Config, Self::Error> {
            let mut config = super::Config {
                dhcp: self.dhcp.clone(),
                ..Default::default()
            };
            // Node conversion
            if let Some(node) = &self.node {
                config.node = node.try_into()?;
            }
            // Template conversion
            // if let Some(templates) = &self.template {
            //     if let Some(vm_templates) = &templates.vm {
            //         for e in vm_templates {
            //             config.templates.insert(e.name.clone(), e.clone());
            //         }
            //     }
            // }
            // Peer conversion
            if let Some(peer) = &self.peer {
                for e in peer {
                    config.peers.insert(e.address.clone(), e.try_into()?);
                }
            }
            Ok(config)
        }
    }

    impl Config {
        /// Get config from crate directory
        #[tracing::instrument(skip_all)]
        fn debug_path() -> Result<PathBuf, io::Error> {
            let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            path.push("./virshle.config.toml");
            path = path.as_path().canonicalize()?;
            trace!("Reading config file at {:#?}", path);
            Ok(path)
        }
        /// Get config from FHS path.
        #[tracing::instrument(skip_all)]
        fn release_path() -> Result<PathBuf, io::Error> {
            let mut path = PathBuf::new();
            path.push("/etc/virshle/config.toml");
            path = path.as_path().canonicalize()?;
            trace!("Reading config file at {:#?}", path);
            Ok(path)
        }

        /// Return configuration from default file path.
        #[tracing::instrument(skip_all)]
        pub fn get() -> Result<Self, VirshleError> {
            // Early return config if already stored in memory
            // let config = CONFIG.read().unwrap().clone();
            // match config {
            //     Some(v) => return Ok(v),
            //     None => {}
            // };

            #[cfg(debug_assertions)]
            let path = Self::debug_path()?;
            #[cfg(not(debug_assertions))]
            let path = Self::release_path()?;
            let path = path.display().to_string();
            match Self::from_file(&path) {
                Ok(v) => {
                    trace!("Loaded config file.");
                    // *CONFIG.write().unwrap() = Some(v.clone());
                    Ok(v)
                }
                Err(e) => {
                    let message = format!("Couldn't find a configuration file.",);
                    let help = format!("Create a configuration file at {:#?}", path);
                    let err = WrapError::builder()
                        .msg(&message)
                        .help(&help)
                        .origin(Error::from_err(e))
                        .build();

                    error!("{}", err);
                    Err(err.into())
                }
            }
        }
        pub fn from_file(path: &str) -> Result<Self, VirshleError> {
            let string = fs::read_to_string(path)?;
            Self::from_toml(&string)
        }
        pub fn from_toml(string: &str) -> Result<Self, VirshleError> {
            let res = toml::from_str::<Self>(&string);
            let item = match res {
                Ok(res) => res,
                Err(e) => {
                    let err = CastError::TomlError(TomlError::new(e, &string));
                    return Err(err.into());
                }
            };
            Ok(item)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miette::{Error, Result};

    use tracing_test::traced_test;

    #[test]
    fn get_config_from_file() -> Result<()> {
        let pre = Config::get()?;
        let config: Config = pre.try_into()?;
        Ok(())
    }

    #[test]
    fn get_config_from_toml() -> Result<()> {
        let toml = r#"

            [node]
            name = "self"
            url = "anon@localhost:22"
            private_key = "./keys/node_default"
            public_key = "./keys/node_default.pub"

            [dhcp.kea]
            url = "tcp://localhost:5547"
            suffix = "vm"

            [[peer]]
            alias = "remote"
            url = "ssh://anon@remote:22/var/lib/virshle/virshle.sock"
            weight = 20

            [template]
            # Vms
            # Standard sizes with decents presets.

            [[template.vm]]
            name = "xs"
            vcpu = 1
            vram = "2GiB"
            [[template.vm.disk]]
            name = "os"
            path = "~/Iso/nixos.efi.raw"
            size = "50G"

            [[template.vm]]
            name = "s"
            vcpu = 2
            vram = "4GiB"
            [[template.vm.disk]]
            name = "os"
            path = "~/Iso/nixos.efi.raw"
            size = "80G"

            [[template.vm]]
            name = "m"
            vcpu = 4
            vram = "8GiB"
            [[template.vm.disk]]
            name = "os"
            path = "~/Iso/nixos.efi.raw"
            size = "100G"

            [[template.vm]]
            name = "l"
            vcpu = 6
            vram = "10GiB"
            [[template.vm.disk]]
            name = "os"
            path = "~/Iso/nixos.efi.raw"
            size = "150G"

            [[template.vm]]
            name = "xl"
            vcpu = 8
            vram = "16GiB"
            [[template.vm.disk]]
            name = "os"
            path = "~/Iso/nixos.efi.raw"
            size = "180G"

        "#;

        let res = parse::Config::from_toml(&toml)?;
        println!("{:#?}", res);
        let config: Config = res.try_into()?;
        println!("{:#?}", config);
        Ok(())
    }
}
