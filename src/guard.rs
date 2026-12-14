//! Red de seguridad: si Brisa se cierra de golpe, un proceso vigilante devuelve los
//! ventiladores a la BIOS. El vigilante duerme sobre el handle del proceso, sin gastar CPU.
//!
//! `guard.json` guarda el estado original del chip mientras Brisa tiene algún ventilador en
//! sus manos. Lleva el PID de su dueño: nadie más lo borra, y solo se borra tras restaurar.

use crate::config::{dir, write_atomic};
use crate::hw::nvml::Nvml;
use crate::hw::superio::{CHANNELS, ChannelRegs, SuperIo};
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::time::Duration;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

const FILE: &str = "guard.json";

#[derive(Serialize, Deserialize, Clone)]
pub struct Guard {
    pid: u32,
    boot: u64,
    pub board: Option<[ChannelRegs; CHANNELS]>,
    pub gpu: bool,
}

fn boot_time() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    now.saturating_sub(unsafe { GetTickCount64() } / 1000)
}

impl Guard {
    pub fn new() -> Self {
        Self { pid: std::process::id(), boot: boot_time(), board: None, gpu: false }
    }

    pub fn load() -> Option<Self> {
        serde_json::from_slice(&std::fs::read(dir().join(FILE)).ok()?).ok()
    }

    pub fn same_boot(&self) -> bool {
        self.boot.abs_diff(boot_time()) < 60
    }

    /// `true` solo si quedó escrito en disco. Sin eso no se debe tocar ningún ventilador.
    pub fn save(&self) -> bool {
        serde_json::to_vec(self).is_ok_and(|b| write_atomic(FILE, &b).is_ok())
    }

    /// Borra el archivo si sigue siendo del proceso indicado.
    pub fn clear(owner: u32) {
        if Self::load().is_some_and(|g| g.pid == owner) {
            let _ = std::fs::remove_file(dir().join(FILE));
        }
    }

    pub fn owner(&self) -> u32 {
        self.pid
    }

    /// Estado de partida al arrancar, reparando lo que dejó una sesión que murió sin restaurar.
    ///
    /// Un canal se repara si el archivo es de este arranque o, por si el reloj cambió, si está en
    /// manual cuando la BIOS lo tenía en automático. `None` si no se pudo dejar como estaba.
    pub fn recover(sio: &SuperIo, prev: Option<&Guard>) -> Option<[ChannelRegs; CHANNELS]> {
        let mut base = sio.read_channels()?;
        if let Some((g, saved)) = prev.and_then(|g| g.board.map(|b| (g, b))) {
            for i in 0..CHANNELS {
                if base[i] != saved[i] && (g.same_boot() || (base[i].manual() && !saved[i].manual())) {
                    if !sio.restore(i, saved[i]) {
                        return None;
                    }
                    base[i] = saved[i];
                }
            }
        }
        Some(base)
    }

    /// Devuelve todo a la BIOS. `true` solo si cada canal confirmó su valor.
    pub fn restore(&self, sio: Option<&SuperIo>, gpu: Option<&Nvml>) -> bool {
        self.restore_board(sio) & self.restore_gpu(gpu)
    }

    fn restore_board(&self, sio: Option<&SuperIo>) -> bool {
        match (&self.board, sio) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(b), Some(s)) => b.iter().enumerate().fold(true, |ok, (i, r)| s.restore(i, *r) && ok),
        }
    }

    fn restore_gpu(&self, gpu: Option<&Nvml>) -> bool {
        !self.gpu || gpu.is_some_and(|g| g.auto_fan() == 0)
    }
}

/// Lanza el vigilante, fuera del «job» de Brisa si Windows lo permite, para que no caigan juntos.
pub fn spawn_watchdog() -> Option<Child> {
    let exe = std::env::current_exe().ok()?;
    let start = |flags: u32| {
        Command::new(&exe).args(["--watchdog", &std::process::id().to_string()]).creation_flags(flags).spawn().ok()
    };
    start(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB).or_else(|| start(CREATE_NO_WINDOW))
}

pub fn watchdog(pid: u32) {
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            crate::win::trim_memory();
            WaitForSingleObject(h, u32::MAX);
            CloseHandle(h);
        }
    }
    // En un cierre normal Brisa ya restauró todo y borró el archivo. Si no, se insiste:
    // el bus puede estar ocupado por otro programa durante un rato.
    let mut gpu_done = false;
    for _ in 0..60 {
        let Some(g) = Guard::load().filter(|g| g.pid == pid) else { return };
        // La placa primero: si el driver gráfico causó el fallo, no debe retrasar al CPU.
        let board = g.board.is_none() || g.restore_board(SuperIo::detect().ok().as_ref());
        gpu_done = gpu_done || g.restore_gpu(g.gpu.then(Nvml::new).flatten().as_ref());
        if board && gpu_done {
            return Guard::clear(pid);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
