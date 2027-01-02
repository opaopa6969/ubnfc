//! 別のスレッドが子を起動し続けている間に、写した実行ファイルをすぐ起動しても
//! ETXTBSY（Text file busy）にならない（#311）。
//!
//! `install_executable` を `fs::copy` に置き換えると、この試験は手元（Linux 6.18）で 200 回中
//! 13 回 ETXTBSY になって落ちた（2000 回の試しでは 43〜121 回）。
#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use ubnfc_harness::runner::{install_executable, Scratch};

#[test]
fn installed_executable_starts_while_other_threads_spawn() {
    let source = Path::new("/bin/true");
    let scratch = Scratch::new().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let spawners: Vec<_> = (0..4)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    Command::new(source).status().unwrap();
                }
            })
        })
        .collect();
    let mut busy = 0;
    for i in 0..200 {
        let dest = scratch.0.join(format!("driver-{i}"));
        install_executable(source, &dest).unwrap();
        match Command::new(&dest).status() {
            Ok(status) => assert!(status.success()),
            Err(error) if error.raw_os_error() == Some(26) => busy += 1,
            Err(error) => panic!("{}: {error}", dest.display()),
        }
    }
    stop.store(true, Ordering::Relaxed);
    for spawner in spawners {
        spawner.join().unwrap();
    }
    assert_eq!(busy, 0, "ETXTBSY の回数");
}
