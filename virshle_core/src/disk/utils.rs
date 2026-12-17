// Process
use crate::exec::exec_cmds;

// Filesystem
// use tokio::fs::{self, File};
// use tokio::io::AsyncWrite;
use bytes::BytesMut;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use sys_mount::{FilesystemType, Mount, SupportedFilesystems};
use sys_mount::{UnmountFlags, unmount};

// Error Handling
use log::{error, trace};
use miette::Result;
use virshle_error::{LibError, VirshleError};

pub fn make_empty_file(path: &str) -> Result<(), VirshleError> {
    let cmds = vec![format!("dd if=/dev/null of={path} bs=1M seek=10")];
    exec_cmds("disk", cmds)?;
    Ok(())
}
/// Create a sparse file.
/// The fastest method to create file.
/// See: https://unix.stackexchange.com/questions/108858/seek-argument-in-command-dd
pub fn _make_empty_file(path: &str, block_size: &str, file_size: &str) -> Result<(), VirshleError> {
    //dd
    let bs = crate::utils::reverse_human_bytes("1MiB")?;
    let seek = 10;
    let bytes = BytesMut::with_capacity(bs as usize);
    // Truncate file if already exists.
    File::create(&path)?;
    let mut file = OpenOptions::new().write(true).append(true).open(&path)?;
    for i in 0..seek {
        file.write(&bytes);
        file.flush();
    }
    Ok(())
}
/// Create a vfat partition on empty file.
pub fn format_to_vfat(path: &str) -> Result<(), VirshleError> {
    let cmds = vec![format!("mkfs.vfat -F 32 -n INIT {path}")];
    exec_cmds("disk", cmds)?;
    Ok(())
}

/// Mount init disk to host filesystem.
pub fn mount(source: &str, target: &str) -> Result<(), VirshleError> {
    // Ensure mounting directory exists and nothing is already mounted.
    umount(target).ok();
    fs::create_dir_all(&target)?;

    let mut cmds = vec![];
    // Mount need root priviledge
    cmds.push(format!(
        "sudo mount -t vfat -o loop -o gid=users -o umask=007 {source} {target}"
    ));
    exec_cmds("disk", cmds)?;
    Ok(())
}
/// Mount filesystem with ffi bindings.
pub fn _mount(source: &str, target: &str) -> Result<(), VirshleError> {
    // Safeguard
    _umount(target).ok();

    // Ensure mounting dir exists.
    fs::create_dir_all(&target)?;

    // Fetch a listed of supported file systems on this system. This will be used
    // as the fstype to `Mount::new`, as the `Auto` mount parameter.
    let supported = match SupportedFilesystems::new() {
        Ok(supported) => supported,
        Err(why) => {
            error!("failed to mount filesystems: {}", why);
            return Err(VirshleError::from(why));
        }
    };

    // The source block will be mounted to the target directory, and the fstype is likely
    // one of the supported file systems.
    let result = Mount::builder()
        .fstype(FilesystemType::from(&supported))
        .explicit_loopback()
        .mount(source, target);

    match result {
        Ok(mount) => {
            let message = format!("[disk]: mounted init disk.");
            trace!("{}", &message);
        }
        Err(why) => {
            let message = format!("[disk]: couldn't mount init disk.");
            error!("{}:{}", &message, &why);
        }
    };
    Ok(())
}

/// Unmount init disk from host filesystem.
pub fn umount(path: &str) -> Result<(), VirshleError> {
    let mut cmds = vec![];

    // Umount need root priviledge
    cmds.push(format!("sudo umount {path}"));
    exec_cmds("disk", cmds)?;

    // Clean mount points
    fs::remove_dir_all(&path)?;

    Ok(())
}

/// Unmount filesystem with ffi bindings.
///
/// Not working yet for loopback devices, see:
/// https://github.com/pop-os/sys-mount
pub fn _umount(target: &str) -> Result<(), VirshleError> {
    match unmount(target, UnmountFlags::empty()) {
        Ok(_) => {
            let message = format!("[disk]: unmounted init disk.");
            trace!("{}", &message);
            Ok(())
        }
        Err(why) => {
            error!("failed to unmount filesystems: {}", why);
            Err(VirshleError::from(why))
        }
    }
}
