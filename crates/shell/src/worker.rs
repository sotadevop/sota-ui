//! A thread that does slow work with parts of Windows, one question after the other.
//!
//! Such a thread may not simply sleep until the next question. Windows keeps things it made there,
//! for example the player's parts that were needed for a video's picture, and sends a message when
//! somebody else wants to use them. If nobody answered, the preview would wait for it forever.

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Hands questions to the thread. The thread ends when this is gone.
pub struct Worker<Q> {
    send: Option<Sender<Q>>,
    thread: u32,
}

/// The other end, on the thread itself.
pub struct Questions<Q>(Receiver<Q>);

impl<Q: Send + 'static> Worker<Q> {
    pub fn new(work: impl FnOnce(Questions<Q>) + Send + 'static) -> Self {
        let (send, questions) = channel();
        let (ready, wait) = channel();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            // From now on the thread can be woken up with a message.
            let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
            work(Questions(questions));
        });
        Self { send: Some(send), thread: wait.recv().unwrap_or(0) }
    }
}

impl<Q> Worker<Q> {
    pub fn ask(&self, question: Q) {
        if let Some(send) = &self.send {
            let _ = send.send(question);
            self.wake();
        }
    }

    fn wake(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

impl<Q> Drop for Worker<Q> {
    fn drop(&mut self) {
        self.send = None;
        self.wake();
    }
}

impl<Q> Questions<Q> {
    /// Waits for the next question. `None` means that nobody will ask any more.
    pub fn next(&self) -> Option<Q> {
        loop {
            match self.0.try_recv() {
                Ok(question) => return Some(question),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => unsafe {
                    let mut message = MSG::default();
                    if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                        return None;
                    }
                    DispatchMessageW(&message);
                },
            }
        }
    }

    pub fn try_next(&self) -> Result<Q, TryRecvError> {
        self.0.try_recv()
    }
}
