//! Вызовы Windows Runtime в фоновых потоках с ограничением времени ожидания.
use anyhow::Result;
use std::time::Instant;
use windows::Win32::System::WinRT::{
    RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED, RO_INIT_TYPE, RoInitialize, RoUninitialize,
};
use windows_future::IAsyncOperation;

// Инициализацию и завершение WinRT выполняет один и тот же поток.
pub struct Apartment(std::marker::PhantomData<*mut ()>);

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: создаётся только после успешного RoInitialize, не допускает Send.
        unsafe { RoUninitialize() };
    }
}

impl Apartment {
    pub fn new() -> Result<Self> {
        Self::init(RO_INIT_MULTITHREADED)
    }

    // Windows.ApplicationModel.DataTransfer.Clipboard требует STA (RO_E_UNSUPPORTED_FROM_MTA).
    pub fn clipboard() -> Result<Self> {
        Self::init(RO_INIT_SINGLETHREADED)
    }

    fn init(mode: RO_INIT_TYPE) -> Result<Self> {
        // SAFETY: вызывается в рабочем потоке. Успешный вызов сбалансирован в Drop.
        unsafe { RoInitialize(mode)? };
        Ok(Self(std::marker::PhantomData))
    }
}

pub fn wait<T: windows::core::RuntimeType + 'static>(
    op: IAsyncOperation<T>,
    deadline: Instant,
) -> Result<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    // Через канал передаём только сигнал. COM-интерфейс потока с данными
    // должен остаться в том же апартаменте, в котором был запрошен.
    op.SetCompleted(&windows_future::AsyncOperationCompletedHandler::<T>::new(
        move |_, _| {
            let _ = tx.send(());
            Ok(())
        },
    ))?;
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(()) => Ok(op.GetResults()?),
        Err(e) => {
            let _ = op.Cancel();
            Err(e.into())
        }
    }
}
