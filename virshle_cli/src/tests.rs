use super::Cli;
use clap::Parser;
use miette::Result;
use std::path::PathBuf;
use virshle_core::utils::testing;

async fn exec(cmd: &str) -> Result<()> {
    println!("\n");
    println!("-> {}\n", cmd);
    let os_str: Vec<&str> = cmd.split(' ').collect();
    let cli = Cli::parse_from(os_str);
    Cli::switch(cli).await?;
    Ok(())
}

#[test]
fn help_displays_without_exiting() {
    let err = Cli::try_parse_from(["virshle", "--help"]).unwrap_err();
    assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
}

#[tokio::test]
async fn vm_ls() -> Result<()> {
    exec("vishle vm ls").await?;
    exec("vishle vm ls -v").await?;
    exec("vishle vm ls -vv").await?;
    Ok(())
}
// TODO
#[tokio::test]
async fn vm_ssh_helpers() -> Result<()> {
    // exec("vishle vm get-list-names").await?;
    Ok(())
}

#[tokio::test]
async fn vm_create() -> Result<()> {
    exec(&format!("vishle vm create -t xxs-test")).await?;
    Ok(())
}

#[tokio::test]
async fn vm_create_with_user_data() -> Result<()> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("../virshle_core/user-data.toml");
    let user_data_path = path.to_str().unwrap();
    exec(&format!("vishle vm create -t xxs-test -u {user_data_path}")).await?;
    Ok(())
}

#[tokio::test]
async fn template_ls() -> Result<()> {
    exec("vishle template ls").await?;
    exec("vishle template ls -v").await?;
    Ok(())
}

#[tokio::test]
async fn node_commands() -> Result<()> {
    exec("vishle node ls").await?;
    Ok(())
}
#[tokio::test]
async fn peer_commands() -> Result<()> {
    exec("vishle peer ping").await?;
    exec("vishle peer ls").await?;
    exec("vishle peer ls -vvvv").await?;
    exec("vishle peer ls --all").await?;
    exec("vishle peer ls --all -vvvv").await?;
    Ok(())
}
