//! Blocking WinRT work belongs to an MTA service thread, never the shell STA.
//! Timeouts release the waiter even if Windows completes the request later.
use crate::Result;
use serde_json::Value;
use std::{
    sync::{mpsc, Arc},
    time::Duration,
};
use windows::{
    core::RuntimeType,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

pub type Publisher = Arc<dyn Fn(Value) + Send + Sync>;
pub struct Apartment;
impl Apartment {
    pub fn start() -> Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
pub fn wait<T: RuntimeType + 'static>(operation: IAsyncOperation<T>, seconds: u64) -> Result<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    let complete = AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.try_send(());
        Ok(())
    });
    operation.SetCompleted(&complete)?;
    if rx.recv_timeout(Duration::from_secs(seconds)).is_err() {
        let _ = operation.Cancel();
        return Err("Windows 服务响应超时".into());
    }
    Ok(operation.GetResults()?)
}
