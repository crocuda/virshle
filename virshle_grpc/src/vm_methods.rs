// use crate::{CreateVmArgs, GetVmArgs, UserData, VmState, VmTable};
//
// // Methods builder
// use bon::bon;
//
// use uuid::Uuid;
//
// // Error
// use virshle_error::{VirshleError, WrapError};
//
// pub struct VmGetterMethods<'a> {
//     api: &'a Methods,
// }
// impl VmMethods<'_> {
//     pub fn get(&self) -> VmGetterMethods<'_> {
//         VmGetterMethods { api: self.api }
//     }
// }
// #[bon]
// impl VmGetterMethods<'_> {
//     #[builder(finish_fn = exec)]
//     pub async fn one(
//         &self,
//         id: Option<u64>,
//         name: Option<String>,
//         uuid: Option<Uuid>,
//     ) -> Result<VmTable, VirshleError> {
//         let vm = Self::_one(GetVmArgs { id, name, uuid }).await?;
//         let res = VmTable::from(&vm).await?;
//         Ok(res)
//     }
//     async fn _one(args: GetVmArgs) -> Result<Vm, VirshleError> {
//         let vm = Vm::database()
//             .await?
//             .one()
//             .maybe_id(args.id)
//             .maybe_name(args.name)
//             .maybe_uuid(args.uuid)
//             .get()
//             .await?;
//         Ok(vm)
//     }
//     #[builder(finish_fn = exec)]
//     pub async fn many(
//         &self,
//         state: Option<VmState>,
//         account: Option<Uuid>,
//     ) -> Result<Vec<VmTable>, VirshleError> {
//         let vms = Self::_many(GetManyVmArgs {
//             vm_state: state,
//             account_uuid: account,
//         })
//         .await?;
//         let res: Vec<VmTable> = VmTable::from_vec(&vms).await?;
//         Ok(res)
//     }
//     async fn _many(args: GetManyVmArgs) -> Result<Vec<Vm>, VirshleError> {
//         let vms = Vm::database()
//             .await?
//             .many()
//             .maybe_account_uuid(args.account_uuid)
//             .maybe_vm_state(args.vm_state)
//             .get()
//             .await?;
//         // println!("{:#?}", vms);
//         Ok(vms)
//     }
// }
